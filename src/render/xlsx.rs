//! The xlsx arm of the page renderer.
//!
//! A workbook is laid out from the package's own parts: `xl/workbook.xml` states the sheets in the
//! order the workbook keeps them and which of them it hides, `xl/_rels/workbook.xml.rels` names each
//! sheet's part, `xl/sharedStrings.xml` holds the text the `t="s"` cells index into, and
//! `xl/styles.xml` states what a cell's text is drawn in, how its value is formatted, what fill and
//! border stand around it, and the differential formats its conditional rules name. A worksheet
//! states its own page setup, the sheet's default column width and row height and the width and
//! height of each column range and row, its cells, the ranges they merge, its conditional formats,
//! its sparklines and where its pages break.
//!
//! # What it lays out
//!
//! The sheet's page as `pageSetup`, `pageMargins` and `sheetPr` state it — the size its `paperSize`
//! code names, or the vocabulary's own default page for a code the table does not know, landscape
//! swapped, the stated scale (or the uniform fit-to-page scale when `pageSetUpPr@fitToPage` is true,
//! never enlarging, holding the schema's one page across or down when the axis states none and
//! counting repeated titles and headings on every fitted page) applied to everything drawn, and
//! Excel's own sheet margins and header/footer distances where the sheet states none. The cells are
//! drawn down the sheet's rows and across its columns, each in its cell format's font, size, weight,
//! colour, fill, vertical and horizontal alignment, wrapping, rotation and inset, its value shown by
//! the number format its format names; a merged range is drawn once, across the whole box, and the
//! cells it covers draw neither text nor fill nor border — only the anchor's fill and borders are
//! drawn across the box. A border a cell's format states is drawn from its own style and colour, a
//! shared edge resolved once by weight with a left-over-above tie; `printOptions` `gridLines` draws
//! the sheet's grid at a quarter of a point when `gridLinesSet` is true or absent, `headings` draws
//! column letters and row numbers and shifts the cells,
//! `horizontalCentered`/`verticalCentered` centre each page's block, and `blackAndWhite` converts
//! the colours drawn to greyscale. A print area from the workbook's `_xlnm.Print_Area` limits what
//! is drawn and paginates each stated area in order; `_xlnm.Print_Titles` repeats its rows and
//! columns on every page. An area or title past the used grid is clipped to it and the clipping is
//! named as an unhonoured print option. A wrapped row with no stated height grows to fit its lines;
//! a stated height keeps its height and names the lines it clips. A row or a column range the sheet
//! hides takes no room and draws nothing: its cells' text is not drawn, and the rows and columns it
//! hides are named on the sheet's first page. A row or a column the sheet states no height or width
//! for is drawn at the sheet's own `sheetFormatPr` default, or at the vocabulary's when the sheet
//! states none, with an unstated row growing to fit wrapped lines. Pages break where `rowBreaks`
//! and `colBreaks` state — a break's id is a boundary, the number of rows or columns above it, so a
//! row break naming 5 ends the page after row 5 and a column break naming 3 ends it after column C —
//! and where the next row or column does not fit the printable area. Bands run down then over by
//! default, or over then down when `pageOrder` states it. Each page's printed header and footer
//! draws its selected variant's three sections and codes, an unmarked section centred; page
//! numbering runs across the document and restarts when `useFirstPageNumber` states, and `&N` is
//! the document's page count. Draft quality and the page-setup options this arm does not honour —
//! comment placement, error display, copies, printer defaults, resolution and paper dimensions —
//! are named as unhonoured print options.
//!
//! A merged range is consulted per cell, and both the ranges and the cells are the document's own:
//! the tests are spent from the vocabulary's budget rather than run once per cell over every range,
//! and the ranges a spent budget could not check are named.
//!
//! A `<cols>` block is applied where the format puts it — before the sheet's data. One written after
//! the data reaches no cell of it, and the reading applies it the same way, so the two halves agree
//! on what the sheet states.
//!
//! A cell's text is measured and drawn in the faces the set the arm was handed holds — a workbook
//! embeds none of its own — so the advance it is aligned by, its line's height and the baseline it
//! sits on all come from the glyphs that are drawn.
//!
//! # What a formula cell draws
//!
//! The rule for a formula cell — the engine's value, the file's cache when the engine has none, and
//! nothing (named) when neither exists — is [`crate::render`]'s module doc, stated once there.
//!
//! A chart sheet is a page of its own, drawn from the sheet's page setup.
//!
//! # What the report counts
//!
//! What this arm cannot draw is named by the level that owns it: [`crate::render`] states the rule
//! every family follows.
//!
//! # Where it deliberately differs
//!
//! * The page is the sheet's own only when the sheet states it: a workbook that states no paper is
//!   drawn on the vocabulary's default page, so the same document's absolute positions are this
//!   renderer's own. The page-layout comparison records that as a decision.
//! * A value is shown by the reading half's own number formatter, so a value reads and renders the
//!   same way: a date is drawn the way its format code spells it (`dd/mm/yy` as `02/01/26`), as the
//!   reading spells it too. A format that formatter does not reproduce shows the stored value.
//! * A cell's text is one run in its format's font, which names one family and no slot, so the run
//!   states its Latin face and leaves the other two to it. A cell's direction is the one its
//!   alignment states with `readingOrder`, else its first strong character's. Its own breaks are
//!   drawn as spaces.
//! * A pattern fill and a conditional rule the page cannot evaluate are named rather than drawn; a
//!   sparkline reads only ranges in its own sheet and is named unreadable otherwise.
//! * A printed header or footer code the page cannot draw or does not know is named on its page; a
//!   date or time field with no moment stated prints nothing and is named.
//! * A workbook cell carrying a comment draws the indicator an editor draws in the cell's corner,
//!   and the comment's own text is named as not drawn; a comment on a cell that is not drawn is
//!   named without an indicator.
//! * Margins that leave no room on the page — one wider than the paper itself — are the page's own,
//!   and the answer's notes say so: a page with no printable area draws nothing of the sheet.
//!
//! The bounds it enforces are the vocabulary's: the pages one call may produce, the largest page a
//! document may state, and the things one page may hold ([`Page::push`]). Names are resolved by
//! [`crate::names`], so a foreign element in a sheet, a style or a drawing is carried rather than
//! drawn.

use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};
use std::rc::Rc;

use quick_xml::Reader;
use quick_xml::events::{BytesEnd, BytesRef, BytesStart, Event};

use super::chart;
use super::diagram;
use super::frame::{Holds, Media, Stated};
use super::graphic;
use super::package::Package;
use super::package::ResolvedRelationship;
use super::shape::{Fill, Placement as GroupPlacement, apply_placement, paint};
use super::symbol;
use super::table::{self, BorderForm, Edge, VerticalAlign};
use super::xml::Node;
use crate::font::order::{self, Direction};
use crate::font::set::{Faces, Metrics, Named, Run, places};
use crate::formula;
use crate::names::{Fault, Scopes};
use crate::operation::Failure;
use crate::package::address::{Accept, leading_column, parse, parse_cell};
use crate::package::family::{
    REL_CHART, REL_CHART_EX, REL_CHARTSHEET, REL_DRAWING, REL_STYLES, SHARED_STRINGS_PART,
    WORKBOOK_PART, XLSX_BASE, XLSX_CHARTSHEETS_PREFIX, XLSX_STYLES_PART as STYLES_PART,
    XLSX_THEME_PART, XLSX_WORKSHEETS_PREFIX,
};
use crate::support::{
    GRID_COLUMNS, GRID_ROWS, Step, attr, canonical_sqref, column_letters, cut_short, fault_text,
    folded_lines, is_true, is_xml, local_name, mark, note_ending, one_line, plural, rel_id,
    sentence_value, step, unescaped_x_string,
};
use crate::unshown::UnshownKind;
use crate::vocabulary::{vocabulary, xlsx_data_bar_color_default};
use crate::writing::page::{FIT, held, size_pt};
use crate::xlsx_rule::{
    CfBuilder as CanonicalCfBuilder, CfRule as CanonicalCfRule, ExtKind, ExtRole, ExtWalk,
    RuleFingerprint, nearest_stated_sqref, resolve_sqref, walk_namespace_uri,
};

use super::page::{self, Canvas, Colour, EMU_PER_POINT, POINTS_PER_PIXEL, ROTATION_UNITS, Size};
use super::{Item, Laid, Page, Rule, Text, parsed};

// ── the numbers this arm states ────────────────────────────────────────────────────────────────
//
// Everything below is format knowledge — Excel's own conversions and the shape of a value's display —
// rather than a bound this engine enforces.

/// The points in an inch: 96 of those pixels.
const POINTS_PER_INCH: f64 = 96.0 * POINTS_PER_PIXEL;

/// The room a cell leaves on its left and its right, and at its top and bottom: Excel's own
/// two-pixel and one-pixel cell inset, inside the box the column model already pads.
const CELL_INSET_X_PT: f64 = 2.0 * POINTS_PER_PIXEL;
const CELL_INSET_Y_PT: f64 = POINTS_PER_PIXEL;

/// The twips one point is worth: a worksheet's own lengths are counted in them.
const TWIPS_PER_POINT: f64 = 20.0;

/// The pixels a column's stated width in characters is widened by, the padding Excel adds.
const COLUMN_PADDING_PX: f64 = 5.0;

/// The pixels one character of a column's width is worth at Calibri 11's maximum digit width.
const COLUMN_CHARACTER_PX: f64 = 7.0;

/// The thickness a printed gridline is drawn at, in points.
const GRIDLINE_PT: f64 = 0.25;

/// The grey a printed gridline is drawn in.
const GRIDLINE_COLOUR: Colour = [0.75, 0.75, 0.75];

/// The blue a sparkline uses when its group states no colour.
const SPARKLINE_BLUE: Colour = [0.215, 0.376, 0.573];

/// The blue a data bar uses when its rule states no colour, from the vocabulary's own value.
fn data_bar_blue() -> Colour {
    argb(xlsx_data_bar_color_default())
        .expect("the vocabulary's default data-bar colour is six hex digits")
        .0
}

/// The heading bands printed when `printOptions@headings` is true: the width of the row-number
/// band and the height of the column-letter band, in points.
const HEADING_COLUMN_PT: f64 = 30.0;
const HEADING_ROW_PT: f64 = 15.0;

/// The size a cell, printed heading or printed header whose format names no size is drawn at:
/// Calibri 11, a workbook's own default.
const CELL_SIZE_PT: f64 = 11.0;

/// The face a cell whose format names none is drawn in.
const DEFAULT_FACE: &str = "Calibri";

/// One percent as a fraction: the unit a `pageSetup` scale states its percentage in.
const PERCENT: f64 = 0.01;

/// The resolution `pageSetup` assumes when it states none, the format's own 600 dpi.
const DEFAULT_PRINT_DPI: f64 = 600.0;

/// The paper sizes a `pageSetup`'s `paperSize` code names, from the vocabulary: the ISO and ANSI
/// sizes a spreadsheet is usually printed on. A code naming A4 answers the vocabulary's own page
/// rather than a second statement of it, and a code the table does not hold is stated as unknown and
/// drawn on that page.
fn paper_size(code: u32) -> Option<Size> {
    size_pt(code).map(|(width, height)| Size { width, height })
}

/// The width of a spreadsheet column that states none, in points: the vocabulary's twips over the
/// twenty a point holds.
fn default_column_width() -> f64 {
    vocabulary().page.column_width_twips / TWIPS_PER_POINT
}

/// The height of a spreadsheet row that states none, in points.
fn default_row_height() -> f64 {
    vocabulary().page.row_height_twips / TWIPS_PER_POINT
}

/// The name of a `<row>` element, as the part writes it.
const ROW: &str = "row";

/// The character data a reference stands for, appended to `text`.
fn append_entity(text: &mut String, reference: &BytesRef<'_>) {
    if let Some(character) = super::xml::entity(reference) {
        text.push(character);
    }
}

// ── the workbook ───────────────────────────────────────────────────────────────────────────────

/// What the workbook part states: its sheets in order, its date system, and the built-in print
/// names its sheets carry.
struct Book {
    sheets: Vec<SheetRef>,
    date1904: bool,
    defined_names: Vec<DefinedName>,
}

/// One `<sheet>` entry of the workbook.
struct SheetRef {
    name: String,
    id: String,
    hidden: Option<String>,
}

/// Whether the workbook hides `entry`: `state="visible"` is a drawn sheet like an absent state.
fn sheet_hidden(entry: &SheetRef) -> bool {
    matches!(entry.hidden.as_deref(), Some("hidden" | "veryHidden"))
}

/// A built-in print name the workbook defines: its kind, the sheet its `localSheetId` indexes,
/// and its formula text.
struct DefinedName {
    kind: PrintName,
    local_sheet: Option<u32>,
    text: String,
}

/// Which built-in print name a `<definedName>` states.
#[derive(Clone, Copy, PartialEq, Eq)]
enum PrintName {
    Area,
    Titles,
}

/// One `<definedName>` when it is a built-in print name this arm reads.
fn defined_name(scopes: &Scopes, event: &BytesStart<'_>) -> Option<DefinedName> {
    let name = attr(scopes, event, "name")?;
    let name = unescaped_x_string(&name);
    let kind = if name.eq_ignore_ascii_case("_xlnm.Print_Area") {
        PrintName::Area
    } else if name.eq_ignore_ascii_case("_xlnm.Print_Titles") {
        PrintName::Titles
    } else {
        return None;
    };
    Some(DefinedName {
        kind,
        local_sheet: attr(scopes, event, "localSheetId")
            .and_then(|value| value.trim().parse::<u32>().ok()),
        text: String::new(),
    })
}

/// The workbook part, or `None` when the package holds no such part, its bytes are not readable
/// XML (recorded on `package` with the fault the reader found), or it carries no workbook element
/// at all.
fn book(package: &Package<'_>) -> Option<Book> {
    let xml = package.part(WORKBOOK_PART)?;
    let mut book = Book {
        sheets: Vec::new(),
        date1904: false,
        defined_names: Vec::new(),
    };
    let mut seen = false;
    let mut current: Option<DefinedName> = None;
    let mut text = String::new();
    let mut reader = Reader::from_reader(xml);
    let mut buffer = Vec::new();
    let mut scopes = Scopes::new();
    let mut lost_chunk = false;
    loop {
        let event = match step(&mut reader, &mut buffer) {
            Step::Event(event) => event,
            Step::LostChunk => {
                lost_chunk = true;
                package.reach(WORKBOOK_PART, super::PartBound::LostChunk);
                continue;
            }
            // A part cut inside a tag is a cut, not a malformed part: the sheets read before it
            // stand, and the cut is named with the part.
            Step::Cut => {
                package.reach(WORKBOOK_PART, super::PartBound::CutShort);
                break;
            }
            Step::Malformed(reason) => {
                package.malformed(WORKBOOK_PART, reason);
                return None;
            }
        };
        if let Err(fault) = scopes.advance(&event) {
            // The part reached a bound: the walk stops there, and the part is named with the
            // bound it reached rather than passed off as a workbook that states no more sheets.
            package.faulted(WORKBOOK_PART, &fault);
            break;
        }
        match &event {
            Event::Start(element) | Event::Empty(element)
                if stated(&scopes, element.name().as_ref(), "spreadsheetml") =>
            {
                match element.local_name().as_ref() {
                    "workbook" => seen = true,
                    "sheet" => {
                        if let Some(name) = attr(&scopes, element, "name") {
                            // The whole list is kept rather than the first `pages_max`: the
                            // truncation mark counts the sheets the render did not draw — naming
                            // the first few — and how many there are is only knowable by the walk
                            // of the part itself.
                            book.sheets.push(SheetRef {
                                name: unescaped_x_string(&name).into_owned(),
                                id: rel_id(&scopes, element).unwrap_or_default(),
                                hidden: attr(&scopes, element, "state"),
                            });
                        }
                    }
                    "workbookPr" => {
                        book.date1904 = attr(&scopes, element, "date1904")
                            .as_deref()
                            .is_some_and(is_true);
                    }
                    "definedName" if matches!(&event, Event::Start(_)) => {
                        text.clear();
                        current = defined_name(&scopes, element);
                    }
                    _ => {}
                }
            }
            Event::Text(event) if current.is_some() => {
                text.push_str(&event.xml10_content());
            }
            Event::CData(event) if current.is_some() => {
                text.push_str(&event.xml10_content());
            }
            Event::GeneralRef(event) if current.is_some() => {
                append_entity(&mut text, event);
            }
            Event::End(event)
                if stated(&scopes, event.name().as_ref(), "spreadsheetml")
                    && event.local_name().as_ref() == "definedName" =>
            {
                if let Some(mut name) = current.take() {
                    name.text = unescaped_x_string(text.trim()).into_owned();
                    book.defined_names.push(name);
                }
            }
            _ => {}
        }
        if matches!(event, Event::Eof) {
            if cut_short(false, &scopes, lost_chunk) {
                package.reach(WORKBOOK_PART, super::PartBound::CutShort);
            }
            break;
        }
        buffer.clear();
    }
    seen.then_some(book)
}

/// The print areas and repeated titles the workbook's defined names state for the sheet at `index`.
fn print_names(
    defined: &[DefinedName],
    sheets: &[SheetRef],
    index: usize,
) -> (Vec<PrintRange>, PrintTitles) {
    let mut areas = Vec::new();
    let mut titles = PrintTitles::default();
    for name in defined {
        let (formula_sheet, ranges) = parse_print_formula(&name.text);
        let local = name
            .local_sheet
            .and_then(|local| usize::try_from(local).ok())
            .filter(|local| *local < sheets.len());
        let named = formula_sheet.as_deref().and_then(|wanted| {
            sheets
                .iter()
                .position(|sheet| sheet.name == wanted || sheet.name.eq_ignore_ascii_case(wanted))
        });
        if local.or(named) != Some(index) {
            continue;
        }
        match name.kind {
            PrintName::Area => areas.extend(ranges),
            PrintName::Titles => {
                for range in ranges {
                    if let Some(columns) = range.columns {
                        titles.columns.push(columns);
                    }
                    if let Some(rows) = range.rows {
                        titles.rows.push(rows);
                    }
                }
            }
        }
    }
    (areas, titles)
}

/// Each sheet's print areas as inclusive cell bounds, from the renderer's own print-name parser;
/// test-only, so a test can read the parser's view without repeating it.
#[cfg(any(test, feature = "test-support"))]
pub(crate) fn print_areas(
    parts: &[(String, Vec<u8>)],
) -> BTreeMap<String, Vec<(u32, u32, u32, u32)>> {
    let package = Package::new(parts);
    let Some(workbook) = book(&package) else {
        return BTreeMap::new();
    };
    let mut areas = BTreeMap::new();
    for (index, sheet) in workbook.sheets.iter().enumerate() {
        let (ranges, _) = print_names(&workbook.defined_names, &workbook.sheets, index);
        let ranges: Vec<_> = ranges
            .into_iter()
            .map(|range| {
                let (first_column, last_column) =
                    range.columns.map_or((0, u32::MAX), |(first, last)| {
                        (first, last.saturating_sub(1))
                    });
                let (first_row, last_row) = range.rows.map_or((1, u32::MAX), |(first, last)| {
                    (first, last.saturating_sub(1))
                });
                (first_column, first_row, last_column, last_row)
            })
            .collect();
        if !ranges.is_empty() {
            areas.insert(sheet.name.clone(), ranges);
        }
    }
    areas
}

/// Split a print formula on the commas separating its ranges, ignoring commas inside a quoted sheet
/// name.
fn split_formula_items(text: &str) -> Vec<&str> {
    let bytes = text.as_bytes();
    let mut items = Vec::new();
    let mut start = 0;
    let mut quoted = false;
    let mut index = 0;
    while index < bytes.len() {
        match bytes[index] {
            b'\'' if quoted && bytes.get(index + 1) == Some(&b'\'') => index += 2,
            b'\'' => {
                quoted = !quoted;
                index += 1;
            }
            b',' if !quoted => {
                items.push(&text[start..index]);
                start = index + 1;
                index += 1;
            }
            _ => index += 1,
        }
    }
    items.push(&text[start..]);
    items
}

/// A print formula's sheet-name prefix, unquoted, and the ranges after its `!`.
fn split_sheet(part: &str) -> (Option<String>, &str) {
    let part = part.trim();
    let part = part.strip_prefix('=').unwrap_or(part);
    if let Some(rest) = part.strip_prefix('\'') {
        let mut name = String::new();
        let mut characters = rest.char_indices().peekable();
        while let Some((index, character)) = characters.next() {
            if character == '\'' {
                if matches!(characters.peek(), Some((_, '\''))) {
                    characters.next();
                    name.push('\'');
                    continue;
                }
                let after = &rest[index + 1..];
                return (Some(name), after.strip_prefix('!').unwrap_or(after));
            }
            name.push(character);
        }
        return (None, part);
    }
    match part.split_once('!') {
        Some((name, rest)) => (Some(name.to_string()), rest),
        None => (None, part),
    }
}

/// The sheet a print formula names and the ranges it states on that sheet, in the order it states
/// them. A range naming another sheet is not one of them.
fn parse_print_formula(text: &str) -> (Option<String>, Vec<PrintRange>) {
    let mut sheet: Option<String> = None;
    let mut ranges = Vec::new();
    for item in split_formula_items(text) {
        let (named, rest) = split_sheet(item);
        if let Some(named) = &named {
            match &sheet {
                Some(current) if !current.eq_ignore_ascii_case(named) => continue,
                Some(_) => {}
                None => sheet = Some(named.clone()),
            }
        }
        let rest = rest.trim();
        if rest.is_empty() {
            continue;
        }
        if let Some(range) = parse_range(rest) {
            ranges.push(range);
        }
    }
    (sheet, ranges)
}

/// One range of a print name: `$A$1:$C$5`, `$1:$2`, `$A:$B` or a single cell, row or column.
fn parse_range(text: &str) -> Option<PrintRange> {
    let text = text.trim();
    if text.is_empty() {
        return None;
    }
    let (left, right) = text.split_once(':').unwrap_or((text, text));
    let (left_column, left_row) = address_axes(left)?;
    let (right_column, right_row) = address_axes(right)?;
    let columns = match (left_column, right_column) {
        (Some(first), Some(last)) => Some((first.min(last), first.max(last).saturating_add(1))),
        _ => None,
    };
    let rows = match (left_row, right_row) {
        (Some(first), Some(last)) => Some((first.min(last), first.max(last).saturating_add(1))),
        _ => None,
    };
    (columns.is_some() || rows.is_some()).then_some(PrintRange { columns, rows })
}

/// The column and row an address states, each absent when the address names only the other axis.
fn address_axes(text: &str) -> Option<(Option<u32>, Option<u32>)> {
    let address = parse(text.trim(), Accept::FORMULA)?;
    let axes = (address.column(), address.row());
    (axes.0.is_some() || axes.1.is_some()).then_some(axes)
}

/// Whether an element is in the namespace the engine calls `namespace`, by the rule
/// [`crate::names`] states.
fn stated(scopes: &Scopes, name: &str, namespace: &str) -> bool {
    scopes.namespace(name) == Some(namespace)
}

/// The part one sheet's cells stand in: the one its relationship names, or the name a producer lays
/// the first sheet's part out at when the list does not name it.
fn sheet_part(
    relationships: &BTreeMap<String, ResolvedRelationship>,
    sheet: &SheetRef,
    index: usize,
) -> String {
    relationships.get(&sheet.id).map_or_else(
        || format!("{XLSX_WORKSHEETS_PREFIX}sheet{}.xml", index + 1),
        |relationship| relationship.target.clone(),
    )
}

/// The strings the `t="s"` cells index into, in the order the table holds them: a phonetic run is
/// a reading of the cell drawn above it, not part of its text, so it is left out.
///
/// # Errors
///
/// The part is not readable XML, with the fault the reader found — the caller names the part. A part
/// cut short — after its `<sst>` element or before it — answers the strings it read and says it
/// stopped, so the caller names the cut with the part. The answer's second and third values are the
/// losses the part's own walk met — a cut, and a chunk that is not valid UTF-8 — for the caller to
/// record against the part.
fn shared_strings(xml: &[u8]) -> Result<(Vec<String>, bool, bool), super::PartBound> {
    let mut strings = Vec::new();
    let mut current = String::new();
    let mut phonetic = 0usize;
    let mut in_text = false;
    let mut stopped = false;
    let mut lost_chunk = false;
    let mut reader = Reader::from_reader(xml);
    let mut buffer = Vec::new();
    let mut scopes = Scopes::new();
    loop {
        match step(&mut reader, &mut buffer) {
            Step::Event(event) => {
                if let Err(fault) = scopes.advance(&event) {
                    return Err(super::PartBound::of(&fault));
                }
                match &event {
                    Event::Start(event) => {
                        if stated(&scopes, event.name().as_ref(), "spreadsheetml") {
                            match event.local_name().as_ref() {
                                "si" => current.clear(),
                                "rPh" => phonetic += 1,
                                "t" => in_text = true,
                                _ => {}
                            }
                        }
                    }
                    Event::Text(event) if in_text && phonetic == 0 => {
                        current.push_str(&event.xml10_content());
                    }
                    Event::GeneralRef(event) if in_text && phonetic == 0 => {
                        append_entity(&mut current, event);
                    }
                    Event::End(event) => {
                        if stated(&scopes, event.name().as_ref(), "spreadsheetml") {
                            match event.local_name().as_ref() {
                                "t" => in_text = false,
                                "rPh" => phonetic = phonetic.saturating_sub(1),
                                "si" => strings.push(std::mem::take(&mut current)),
                                _ => {}
                            }
                        }
                    }
                    // A self-closed `<si/>` is still a string: it must hold its index rather than
                    // shift every later one.
                    Event::Empty(event) => {
                        if stated(&scopes, event.name().as_ref(), "spreadsheetml")
                            && event.local_name().as_ref() == "si"
                        {
                            strings.push(std::mem::take(&mut current));
                        }
                    }
                    Event::Eof => break,
                    _ => {}
                }
            }
            Step::Cut => {
                stopped = true;
                break;
            }
            Step::LostChunk => lost_chunk = true,
            Step::Malformed(reason) => return Err(super::PartBound::Malformed(reason)),
        }
        buffer.clear();
    }
    Ok((strings, cut_short(stopped, &scopes, lost_chunk), lost_chunk))
}

// ── the styles ────────────────────────────────────────────────────────────────────────────────

/// One colour a styles part states: its source, its tint, and whether it is automatic.
#[derive(Clone, Copy, Debug, PartialEq)]
enum ColourSource {
    Rgb(Colour, f64),
    Indexed(u32),
    Theme(u32),
    Auto,
}

/// A colour element as `styles.xml` writes one, resolved through the workbook's theme and palette.
#[derive(Clone, Copy, Debug, PartialEq)]
struct ColourElement {
    source: ColourSource,
    tint: f64,
}

impl ColourElement {
    /// The black a colour element that states nothing is drawn in.
    fn black() -> Self {
        Self {
            source: ColourSource::Rgb(page::BLACK, 1.0),
            tint: 0.0,
        }
    }

    /// The ink this element states, or `None` when it resolves to nothing; `auto` is what the
    /// context draws for an automatic colour (`None` for a fill).
    fn resolve(
        &self,
        styles: &Styles,
        theme: &paint::ThemeScheme,
        auto: Option<Colour>,
    ) -> Option<page::Ink> {
        let (colour, alpha) = match self.source {
            ColourSource::Rgb(colour, alpha) => (colour, alpha),
            ColourSource::Indexed(index) => (*styles.palette.get(index as usize)?, 1.0),
            ColourSource::Theme(index) => (theme_colour(theme, index)?, 1.0),
            ColourSource::Auto => (auto?, 1.0),
        };
        Some(page::Ink {
            colour: apply_tint(colour, self.tint),
            alpha,
        })
    }
}

/// The theme slot a SpreadsheetML theme index names.
fn theme_colour(theme: &paint::ThemeScheme, index: u32) -> Option<Colour> {
    let slot = match index {
        0 => "lt1",
        1 => "dk1",
        2 => "lt2",
        3 => "dk2",
        4 => "accent1",
        5 => "accent2",
        6 => "accent3",
        7 => "accent4",
        8 => "accent5",
        9 => "accent6",
        10 => "hlink",
        11 => "folHlink",
        _ => return None,
    };
    theme.colours.get(slot)
}

/// Excel's tint of a colour: a negative tint darkens toward black, a positive one lightens toward
/// white, each channel clamped to the colour range.
fn apply_tint(colour: Colour, tint: f64) -> Colour {
    if tint == 0.0 {
        return colour;
    }
    let tint = tint.clamp(-1.0, 1.0);
    let adjust = |channel: f64| {
        let value = if tint < 0.0 {
            channel * (1.0 + tint)
        } else {
            channel + (1.0 - channel) * tint
        };
        value.clamp(0.0, 1.0)
    };
    [adjust(colour[0]), adjust(colour[1]), adjust(colour[2])]
}

/// A colour from `rgb`: six digits are RGB and eight are ARGB with the leading byte as alpha.
fn argb(value: &str) -> Option<(Colour, f64)> {
    let digits = value.trim();
    if !digits.bytes().all(|byte| byte.is_ascii_hexdigit()) {
        return None;
    }
    let channel = |at: usize| -> Option<f64> {
        u8::from_str_radix(digits.get(at..at + 2)?, 16)
            .ok()
            .map(|value| f64::from(value) / 255.0)
    };
    match digits.len() {
        6 => Some(([channel(0)?, channel(2)?, channel(4)?], 1.0)),
        8 => Some(([channel(2)?, channel(4)?, channel(6)?], channel(0)?)),
        _ => None,
    }
}

/// The default BIFF8 indexed palette a workbook starts with, in index order.
fn default_indexed() -> Vec<Colour> {
    const PALETTE: [u32; 66] = [
        0x00_00_00, 0xFF_FF_FF, 0xFF_00_00, 0x00_FF_00, 0x00_00_FF, 0xFF_FF_00, 0xFF_00_FF,
        0x00_FF_FF, 0x00_00_00, 0xFF_FF_FF, 0xFF_00_00, 0x00_FF_00, 0x00_00_FF, 0xFF_FF_00,
        0xFF_00_FF, 0x00_FF_FF, 0x80_00_00, 0x00_80_00, 0x00_00_80, 0x80_80_00, 0x80_00_80,
        0x00_80_80, 0xC0_C0_C0, 0x80_80_80, 0x99_99_FF, 0x99_33_66, 0xFF_FF_CC, 0xCC_FF_FF,
        0x66_00_66, 0xFF_80_80, 0x00_66_CC, 0xCC_CC_FF, 0x00_00_80, 0xFF_00_FF, 0xFF_FF_00,
        0x00_FF_FF, 0x80_00_80, 0x80_00_00, 0x00_80_80, 0x00_00_FF, 0x00_CC_FF, 0xCC_FF_FF,
        0xCC_FF_CC, 0xFF_FF_99, 0x99_CC_FF, 0xFF_99_CC, 0xCC_99_FF, 0xFF_CC_99, 0x33_66_FF,
        0x33_CC_CC, 0x99_CC_00, 0xFF_CC_00, 0xFF_99_00, 0xFF_66_00, 0x66_66_99, 0x96_96_96,
        0x00_33_66, 0x33_99_66, 0x00_33_00, 0x33_33_00, 0x99_33_00, 0x99_33_66, 0x33_33_99,
        0x33_33_33, 0x00_00_00, 0xFF_FF_FF,
    ];
    PALETTE
        .iter()
        .map(|value| {
            [
                f64::from((value >> 16) & 0xFF) / 255.0,
                f64::from((value >> 8) & 0xFF) / 255.0,
                f64::from(value & 0xFF) / 255.0,
            ]
        })
        .collect()
}

/// A cell fill as its style states it.
#[derive(Clone, Debug, Default)]
enum CellFill {
    #[default]
    None,
    Solid(ColourElement),
    Pattern {
        pattern: String,
    },
    Gradient {
        kind: page::GradientKind,
        stops: Vec<(f64, ColourElement)>,
    },
}

/// One side of a border: its stated style and colour.
#[derive(Clone, Debug)]
struct BorderSide {
    style: String,
    colour: ColourElement,
}

/// The four sides and diagonals of a cell border.
#[derive(Clone, Debug, Default)]
struct Border {
    left: Option<BorderSide>,
    right: Option<BorderSide>,
    top: Option<BorderSide>,
    bottom: Option<BorderSide>,
    diagonal: Option<BorderSide>,
    diagonal_up: bool,
    diagonal_down: bool,
}

impl Border {
    /// Draw one side in `colour`, if its style draws a line.
    fn set(&mut self, side: Side, style: String, colour: ColourElement) {
        let line = BorderSide { style, colour };
        match side {
            Side::Left => self.left = Some(line),
            Side::Right => self.right = Some(line),
            Side::Top => self.top = Some(line),
            Side::Bottom => self.bottom = Some(line),
            Side::Diagonal => self.diagonal = Some(line),
        }
    }
}

/// A differential format (`<dxf>`) a conditional rule names by `dxfId`.
#[derive(Clone, Debug, Default)]
struct Dxf {
    fill: Option<CellFill>,
    font: Option<Face>,
}

/// A workbook's cell formats, as `xl/styles.xml` states them.
struct Styles {
    /// Declared number-format codes by id.
    num_fmts: HashMap<u32, String>,
    /// The fonts a cell format may name.
    faces: Vec<Face>,
    /// The fills a cell format may name.
    fills: Vec<CellFill>,
    /// The borders a cell format may name.
    borders: Vec<Border>,
    /// The base styles a cell format inherits its font and number format from.
    base_formats: Vec<Format>,
    /// The cell formats themselves: a cell's `s` indexes this.
    formats: Vec<Format>,
    /// The differential formats a conditional rule names.
    dxfs: Vec<Dxf>,
    /// The indexed colour palette, with the workbook's own overrides applied.
    palette: Vec<Colour>,
    /// Whether the workbook's formats were there to read and no table came back: the part is
    /// missing, will not parse, or declares a format but no cell format to name it from. Every
    /// cell then shows the value it has under a mark, not one of a workbook declaring no format.
    lost: bool,
}

impl Default for Styles {
    fn default() -> Self {
        Self {
            num_fmts: HashMap::new(),
            faces: Vec::new(),
            fills: Vec::new(),
            borders: Vec::new(),
            base_formats: Vec::new(),
            formats: Vec::new(),
            dxfs: Vec::new(),
            palette: default_indexed(),
            lost: false,
        }
    }
}

/// A font a cell format names.
#[derive(Clone, Debug)]
struct Face {
    name: String,
    size_pt: f64,
    bold: bool,
    italic: bool,
    colour: ColourElement,
}

impl Default for Face {
    fn default() -> Self {
        Self {
            name: DEFAULT_FACE.to_string(),
            size_pt: CELL_SIZE_PT,
            bold: false,
            italic: false,
            colour: ColourElement::black(),
        }
    }
}

/// One cell format's own statement: the number format its value is shown by, the font it is drawn
/// in, the fill and border around it, and the alignment it is placed with.
#[derive(Clone, Copy, Default)]
#[expect(
    clippy::struct_excessive_bools,
    reason = "a cell format states wrap, applyFont and applyNumberFormat independently"
)]
struct Format {
    /// The number-format id the format resolves to, or `None` when its declaration or inherited
    /// base cannot be read.
    num_fmt: Option<u32>,
    /// The font index the format resolves to, or `None` when its declaration or inherited base
    /// cannot be read.
    font: Option<usize>,
    /// The base style this format inherits from when it applies neither its font nor its number
    /// format.
    base: BaseStyle,
    /// Whether it applies its own font and number format.
    applies_font: bool,
    applies_number: bool,
    fill: usize,
    border: usize,
    horizontal: Option<Horizontal>,
    vertical: Option<VerticalAlign>,
    wrap: bool,
    /// The text rotation in degrees, positive counter-clockwise and negative clockwise.
    rotation: Option<f64>,
    /// Whether the text is drawn vertically stacked, one character per line (`textRotation=255`).
    stacked: bool,
    /// How many character widths the format indents the text by.
    indent: u32,
    /// Whether the format states the cell right-to-left: `readingOrder="2"` in its alignment. A
    /// workbook states no kerning and no ligature setting, so a cell's run states neither.
    right_to_left: Option<bool>,
}

/// How a cell's text is placed across its box.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Horizontal {
    Left,
    Center,
    Right,
}

/// The block of the styles part being read.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Block {
    Fonts,
    Fills,
    Borders,
    BaseFormats,
    Formats,
    Dxfs,
    Colors,
}

/// The base style a `cellXfs` entry names by its `xfId`.
#[derive(Clone, Copy, Default)]
enum BaseStyle {
    #[default]
    None,
    Index(usize),
    Unread,
}

/// The part of a `<dxf>` being read.
#[derive(Clone, Copy, PartialEq, Eq)]
enum DxfPart {
    Font,
    Fill,
}

/// One side of a border being read.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Side {
    Left,
    Right,
    Top,
    Bottom,
    Diagonal,
}

/// The styles part read in one walk, its entries collected as each closes.
struct StyleWalk {
    styles: Styles,
    block: Option<Block>,
    face: Face,
    border: Border,
    format: Format,
    fill_pattern: Option<String>,
    fill_fg: Option<ColourElement>,
    fill_bg: Option<ColourElement>,
    fill_gradient: Option<page::GradientKind>,
    fill_stops: Vec<(f64, ColourElement)>,
    stop_pos: f64,
    side: Option<Side>,
    side_style: Option<String>,
    side_colour: Option<ColourElement>,
    dxf: Option<Dxf>,
    dxf_part: Option<DxfPart>,
    in_indexed: bool,
    indexed_next: usize,
    /// Whether the part declares any format at all — a `numFmt`, a cell-format list or a base-style
    /// list — so a stylesheet that declares one but no cell format is treated as lost.
    declares_formats: bool,
    /// Whether the walk found a `<styleSheet>` element.
    kind_seen: bool,
    /// The prefixes in scope.
    scopes: Scopes,
}

impl StyleWalk {
    /// The styles part read from its bytes.
    ///
    /// # Errors
    ///
    /// The part is not readable XML, with the fault the reader found — the caller names the part. A
    /// part cut short after its `<styleSheet>` element is a cut: the walk ends there, answers the
    /// formats it read and says it stopped, so the caller names the cut with the part. A part cut
    /// before that element, or carrying anything else, loses its formats as the reading treats it. A
    /// blank part is the part with nothing stated. The answer's second and third values are the losses
    /// the walk met — a cut, and a chunk that is not valid UTF-8 — for the caller to record against
    /// the part.
    fn read(xml: &[u8]) -> Result<(Styles, bool, bool), super::PartBound> {
        let mut walk = Self {
            styles: Styles::default(),
            block: None,
            face: Face::default(),
            border: Border::default(),
            format: Format::default(),
            fill_pattern: None,
            fill_fg: None,
            fill_bg: None,
            fill_gradient: None,
            fill_stops: Vec::new(),
            stop_pos: 0.0,
            side: None,
            side_style: None,
            side_colour: None,
            dxf: None,
            dxf_part: None,
            in_indexed: false,
            indexed_next: 0,
            declares_formats: false,
            kind_seen: false,
            scopes: Scopes::new(),
        };
        let mut reader = Reader::from_reader(xml);
        let mut buffer = Vec::new();
        let mut stopped = false;
        let mut lost_chunk = false;
        loop {
            let event = match step(&mut reader, &mut buffer) {
                Step::Event(event) => event,
                Step::LostChunk => {
                    lost_chunk = true;
                    buffer.clear();
                    continue;
                }
                Step::Cut => {
                    stopped = true;
                    break;
                }
                Step::Malformed(reason) => return Err(super::PartBound::Malformed(reason)),
            };
            if let Err(fault) = walk.scopes.advance(&event) {
                return Err(super::PartBound::of(&fault));
            }
            match event {
                Event::Start(event) => walk.start(&event, false),
                Event::Empty(event) => walk.start(&event, true),
                Event::End(event) => walk.end(&event),
                Event::Eof => break,
                _ => {}
            }
            buffer.clear();
        }
        let cut = cut_short(stopped, &walk.scopes, lost_chunk);
        // A stylesheet declaring a format but no cell format to name it from loses its formats, as
        // the reading treats it: no cell takes a face or number format from it.
        let blank = xml
            .strip_prefix(b"\xEF\xBB\xBF")
            .unwrap_or(xml)
            .iter()
            .all(u8::is_ascii_whitespace);
        if (!walk.kind_seen && !blank) || (walk.declares_formats && walk.styles.formats.is_empty())
        {
            return Ok((
                Styles {
                    lost: true,
                    ..Styles::default()
                },
                cut,
                lost_chunk,
            ));
        }
        let bases = walk.styles.base_formats.clone();
        for format in &mut walk.styles.formats {
            let base = |index: usize| bases.get(index).copied();
            if format.font == Some(0) && !format.applies_font {
                format.font = match format.base {
                    BaseStyle::Unread => None,
                    BaseStyle::None => Some(0),
                    BaseStyle::Index(index) => {
                        base(index).map_or_else(|| (index == 0).then_some(0), |base| base.font)
                    }
                };
            }
            if format.num_fmt == Some(0) && !format.applies_number {
                format.num_fmt = match format.base {
                    BaseStyle::Unread => None,
                    BaseStyle::None => Some(0),
                    BaseStyle::Index(index) => {
                        base(index).map_or_else(|| (index == 0).then_some(0), |base| base.num_fmt)
                    }
                };
            }
        }
        Ok((walk.styles, cut, lost_chunk))
    }

    /// Whether the walk is inside a `<fonts>` or a `<dxf>`'s `<font>`.
    fn fonts_active(&self) -> bool {
        self.block == Some(Block::Fonts)
            || (self.block == Some(Block::Dxfs) && self.dxf_part == Some(DxfPart::Font))
    }

    /// Whether the walk is inside a `<fills>` or a `<dxf>`'s `<fill>`.
    fn fills_active(&self) -> bool {
        self.block == Some(Block::Fills)
            || (self.block == Some(Block::Dxfs) && self.dxf_part == Some(DxfPart::Fill))
    }

    /// Whether the walk is inside a `<borders>`.
    fn borders_active(&self) -> bool {
        self.block == Some(Block::Borders)
    }

    /// Close the font being read.
    fn finish_font(&mut self) {
        if self.block == Some(Block::Fonts) {
            self.styles.faces.push(self.face.clone());
        } else if self.block == Some(Block::Dxfs)
            && self.dxf_part == Some(DxfPart::Font)
            && let Some(dxf) = self.dxf.as_mut()
        {
            dxf.font = Some(self.face.clone());
            self.dxf_part = None;
        }
    }

    /// Close the border being read.
    fn finish_border(&mut self) {
        if self.block == Some(Block::Borders) {
            self.styles.borders.push(self.border.clone());
        }
    }

    /// Close the fill being read.
    fn finish_fill(&mut self) {
        let fill = if let Some(kind) = self.fill_gradient.take() {
            let stops = std::mem::take(&mut self.fill_stops);
            if stops.is_empty() {
                CellFill::None
            } else {
                CellFill::Gradient { kind, stops }
            }
        } else {
            match self.fill_pattern.take().as_deref() {
                None | Some("none") => CellFill::None,
                Some("solid") => self.fill_fg.take().map_or(CellFill::None, CellFill::Solid),
                Some(pattern) => CellFill::Pattern {
                    pattern: pattern.to_string(),
                },
            }
        };
        self.fill_fg = None;
        self.fill_bg = None;
        if self.block == Some(Block::Fills) {
            self.styles.fills.push(fill);
        } else if self.block == Some(Block::Dxfs)
            && self.dxf_part == Some(DxfPart::Fill)
            && let Some(dxf) = self.dxf.as_mut()
        {
            dxf.fill = Some(fill);
            self.dxf_part = None;
        }
    }

    /// Close the border side being read.
    fn finish_side(&mut self) {
        if let Some(side) = self.side.take()
            && let Some(style) = self.side_style.take()
            && draws(&style)
        {
            let colour = self.side_colour.take().unwrap_or(ColourElement::black());
            self.border.set(side, style, colour);
        }
        self.side_style = None;
        self.side_colour = None;
    }

    /// Close the cell format being read.
    fn finish_format(&mut self) {
        if self.block == Some(Block::BaseFormats) {
            self.styles.base_formats.push(self.format);
        } else if self.block == Some(Block::Formats) {
            self.styles.formats.push(self.format);
        }
    }

    /// Close the differential format being read.
    fn finish_dxf(&mut self) {
        if let Some(dxf) = self.dxf.take() {
            self.styles.dxfs.push(dxf);
        }
    }

    /// One element opening. `empty` says whether it closes at once.
    #[expect(
        clippy::too_many_lines,
        reason = "one streaming walk reads every style element's attributes in one match"
    )]
    fn start(&mut self, event: &BytesStart<'_>, empty: bool) {
        if !stated(&self.scopes, event.name().as_ref(), "spreadsheetml") {
            return;
        }
        match event.local_name().as_ref() {
            "styleSheet" => self.kind_seen = true,
            "fonts" => self.block = Some(Block::Fonts),
            "fills" => self.block = Some(Block::Fills),
            "borders" => self.block = Some(Block::Borders),
            "cellStyleXfs" => {
                self.block = Some(Block::BaseFormats);
                self.declares_formats = true;
            }
            "cellXfs" => {
                self.block = Some(Block::Formats);
                self.declares_formats = true;
            }
            "dxfs" => self.block = Some(Block::Dxfs),
            "colors" => self.block = Some(Block::Colors),
            "indexedColors" => {
                self.in_indexed = true;
                self.indexed_next = 0;
            }
            "rgbColor" if self.in_indexed => {
                if let Some(rgb) = attr(&self.scopes, event, "rgb")
                    && let Some((colour, _)) = argb(&rgb)
                {
                    if let Some(slot) = self.styles.palette.get_mut(self.indexed_next) {
                        *slot = colour;
                    } else {
                        self.styles.palette.push(colour);
                    }
                }
                self.indexed_next = self.indexed_next.saturating_add(1);
            }
            "dxf" if self.block == Some(Block::Dxfs) => {
                self.dxf = Some(Dxf::default());
                if empty {
                    self.finish_dxf();
                }
            }
            "numFmt" => {
                self.declares_formats = true;
                if let (Some(id), Some(code)) = (
                    attr(&self.scopes, event, "numFmtId")
                        .and_then(|id| id.trim().parse::<u32>().ok()),
                    attr(&self.scopes, event, "formatCode"),
                ) {
                    self.styles
                        .num_fmts
                        .insert(id, unescaped_x_string(&code).into_owned());
                }
            }
            "font" if self.block == Some(Block::Fonts) || self.block == Some(Block::Dxfs) => {
                self.face = Face::default();
                if self.block == Some(Block::Dxfs) {
                    self.dxf_part = Some(DxfPart::Font);
                }
                if empty {
                    self.finish_font();
                }
            }
            "sz" if self.fonts_active() => {
                // A stated size is held to the largest page the vocabulary allows, as a stated row
                // height and column width are, so no size reaches the content stream that a page
                // cannot hold.
                if let Some(size) = attr(&self.scopes, event, "val").and_then(|val| parsed(&val)) {
                    self.face.size_pt = size.clamp(0.0, vocabulary().render.page_pt_max);
                }
            }
            "name" if self.fonts_active() => {
                if let Some(name) = attr(&self.scopes, event, "val") {
                    self.face.name = unescaped_x_string(&name).into_owned();
                }
            }
            "b" if self.fonts_active() => {
                self.face.bold = attr(&self.scopes, event, "val")
                    .as_deref()
                    .is_none_or(is_true);
            }
            "i" if self.fonts_active() => {
                self.face.italic = attr(&self.scopes, event, "val")
                    .as_deref()
                    .is_none_or(is_true);
            }
            "color" if self.fonts_active() => {
                if let Some(colour) = colour_element(&self.scopes, event) {
                    self.face.colour = colour;
                }
            }
            "fill" if self.block == Some(Block::Fills) || self.block == Some(Block::Dxfs) => {
                if self.block == Some(Block::Dxfs) {
                    self.dxf_part = Some(DxfPart::Fill);
                }
                self.fill_pattern = None;
                self.fill_fg = None;
                self.fill_bg = None;
                self.fill_gradient = None;
                self.fill_stops.clear();
                if empty {
                    self.finish_fill();
                }
            }
            "patternFill" if self.fills_active() => {
                self.fill_pattern = Some(
                    attr(&self.scopes, event, "patternType").unwrap_or_else(|| "none".to_string()),
                );
                self.fill_gradient = None;
            }
            "gradientFill" if self.fills_active() => {
                let kind = if attr(&self.scopes, event, "type").as_deref() == Some("path") {
                    page::GradientKind::Path { cx: 0.5, cy: 0.5 }
                } else {
                    page::GradientKind::Linear {
                        angle_deg: attr(&self.scopes, event, "degree")
                            .and_then(|value| parsed(&value))
                            .unwrap_or(0.0),
                    }
                };
                self.fill_gradient = Some(kind);
                self.fill_stops.clear();
                self.fill_pattern = None;
            }
            "stop" if self.fills_active() => {
                self.stop_pos = attr(&self.scopes, event, "position")
                    .and_then(|value| parsed(&value))
                    .unwrap_or(0.0)
                    .clamp(0.0, 1.0);
            }
            "fgColor" if self.fills_active() => {
                self.fill_fg = colour_element(&self.scopes, event);
            }
            "bgColor" if self.fills_active() => {
                self.fill_bg = colour_element(&self.scopes, event);
            }
            "color" if self.fills_active() && self.fill_gradient.is_some() => {
                if let Some(colour) = colour_element(&self.scopes, event) {
                    self.fill_stops.push((self.stop_pos, colour));
                }
            }
            "border" if self.block == Some(Block::Borders) => {
                self.border = Border::default();
                self.border.diagonal_up = attr(&self.scopes, event, "diagonalUp")
                    .as_deref()
                    .is_some_and(is_true);
                self.border.diagonal_down = attr(&self.scopes, event, "diagonalDown")
                    .as_deref()
                    .is_some_and(is_true);
                if empty {
                    self.finish_border();
                }
            }
            "left" if self.borders_active() => self.open_side(event, Side::Left, empty),
            "right" if self.borders_active() => self.open_side(event, Side::Right, empty),
            "top" if self.borders_active() => self.open_side(event, Side::Top, empty),
            "bottom" if self.borders_active() => self.open_side(event, Side::Bottom, empty),
            "diagonal" if self.borders_active() => self.open_side(event, Side::Diagonal, empty),
            "color" if self.borders_active() => {
                self.side_colour = colour_element(&self.scopes, event);
            }
            "xf" if matches!(self.block, Some(Block::BaseFormats | Block::Formats)) => {
                self.format = Format {
                    num_fmt: num_fmt_attr(&self.scopes, event, "numFmtId"),
                    font: font_attr(&self.scopes, event, "fontId"),
                    base: base_style(&self.scopes, event),
                    applies_font: attr(&self.scopes, event, "applyFont")
                        .as_deref()
                        .is_some_and(is_true),
                    applies_number: attr(&self.scopes, event, "applyNumberFormat")
                        .as_deref()
                        .is_some_and(is_true),
                    fill: usize::try_from(number_attr(&self.scopes, event, "fillId"))
                        .unwrap_or_default(),
                    border: usize::try_from(number_attr(&self.scopes, event, "borderId"))
                        .unwrap_or_default(),
                    horizontal: None,
                    vertical: None,
                    wrap: false,
                    rotation: None,
                    stacked: false,
                    indent: 0,
                    right_to_left: None,
                };
                if empty {
                    self.finish_format();
                }
            }
            "alignment" if self.block == Some(Block::Formats) => {
                self.format.horizontal = attr(&self.scopes, event, "horizontal")
                    .as_deref()
                    .and_then(alignment);
                self.format.vertical = attr(&self.scopes, event, "vertical")
                    .as_deref()
                    .and_then(vertical_alignment);
                self.format.wrap = attr(&self.scopes, event, "wrapText")
                    .as_deref()
                    .is_some_and(is_true);
                self.format.rotation = attr(&self.scopes, event, "textRotation")
                    .and_then(|value| value.trim().parse::<i32>().ok())
                    .and_then(|value| match value {
                        1..=90 => Some(f64::from(value)),
                        91..=180 => Some(-f64::from(value - 90)),
                        _ => None,
                    });
                self.format.stacked = attr(&self.scopes, event, "textRotation")
                    .and_then(|value| value.trim().parse::<i32>().ok())
                    == Some(255);
                self.format.indent = attr(&self.scopes, event, "indent")
                    .and_then(|value| value.trim().parse::<u32>().ok())
                    .unwrap_or(0);
                // The reading order a cell states: 1 is left to right and 2 right to left, and any
                // other value — or none — leaves the direction to the text's own first character.
                self.format.right_to_left =
                    match attr(&self.scopes, event, "readingOrder").as_deref() {
                        Some("1") => Some(false),
                        Some("2") => Some(true),
                        _ => None,
                    };
            }
            _ => {}
        }
    }

    /// One border side opening: its style decides whether the side is drawn at all.
    fn open_side(&mut self, event: &BytesStart<'_>, side: Side, empty: bool) {
        self.side = Some(side);
        self.side_style = attr(&self.scopes, event, "style");
        self.side_colour = None;
        if empty {
            self.finish_side();
        }
    }

    /// One element closing.
    fn end(&mut self, event: &BytesEnd<'_>) {
        if !stated(&self.scopes, event.name().as_ref(), "spreadsheetml") {
            return;
        }
        match event.local_name().as_ref() {
            "fonts" | "fills" | "borders" | "cellStyleXfs" | "cellXfs" | "dxfs" | "colors" => {
                self.block = None;
            }
            "indexedColors" => self.in_indexed = false,
            "font" if self.fonts_active() => self.finish_font(),
            "fill" if self.fills_active() => self.finish_fill(),
            "border" if self.borders_active() => self.finish_border(),
            "dxf" if self.block == Some(Block::Dxfs) => self.finish_dxf(),
            "left" | "right" | "top" | "bottom" | "diagonal"
                if self.borders_active() && self.side.is_some() =>
            {
                self.finish_side();
            }
            "xf" if matches!(self.block, Some(Block::BaseFormats | Block::Formats)) => {
                self.finish_format();
            }
            _ => {}
        }
    }
}

/// A colour element as its attributes state it.
fn colour_element(scopes: &Scopes, event: &BytesStart<'_>) -> Option<ColourElement> {
    let tint = attr(scopes, event, "tint")
        .and_then(|value| parsed(&value))
        .unwrap_or(0.0)
        .clamp(-1.0, 1.0);
    let source = if let Some(rgb) = attr(scopes, event, "rgb") {
        let (colour, alpha) = argb(&rgb)?;
        ColourSource::Rgb(colour, alpha)
    } else if let Some(index) =
        attr(scopes, event, "indexed").and_then(|value| value.trim().parse::<u32>().ok())
    {
        ColourSource::Indexed(index)
    } else if let Some(theme) =
        attr(scopes, event, "theme").and_then(|value| value.trim().parse::<u32>().ok())
    {
        ColourSource::Theme(theme)
    } else if attr(scopes, event, "auto").is_some_and(|value| value.is_empty() || is_true(&value)) {
        ColourSource::Auto
    } else {
        return None;
    };
    Some(ColourElement { source, tint })
}

/// The base style an `xf` names by its `xfId`.
fn base_style(scopes: &Scopes, event: &BytesStart<'_>) -> BaseStyle {
    match attr(scopes, event, "xfId") {
        None => BaseStyle::None,
        Some(id) => id
            .trim()
            .parse()
            .map_or(BaseStyle::Unread, BaseStyle::Index),
    }
}

/// One numeric attribute as the index it states.
fn number_attr(scopes: &Scopes, event: &BytesStart<'_>, name: &str) -> u32 {
    attr(scopes, event, name)
        .and_then(|value| value.trim().parse().ok())
        .unwrap_or_default()
}

/// A `numFmtId`: the schema default 0 when the attribute is absent, and `None` when it is present
/// and cannot be read.
fn num_fmt_attr(scopes: &Scopes, event: &BytesStart<'_>, name: &str) -> Option<u32> {
    match attr(scopes, event, name) {
        None => Some(0),
        Some(value) => value.trim().parse().ok(),
    }
}

/// A `fontId`: the schema default 0 when the attribute is absent, and `None` when it is present and
/// cannot be read.
fn font_attr(scopes: &Scopes, event: &BytesStart<'_>, name: &str) -> Option<usize> {
    match attr(scopes, event, name) {
        None => Some(0),
        Some(value) => value
            .trim()
            .parse::<u32>()
            .ok()
            .and_then(|index| usize::try_from(index).ok()),
    }
}

/// The alignment an `horizontal` attribute names, for the three this arm places text by.
fn alignment(value: &str) -> Option<Horizontal> {
    match value {
        "left" => Some(Horizontal::Left),
        "center" | "centerContinuous" => Some(Horizontal::Center),
        "right" => Some(Horizontal::Right),
        _ => None,
    }
}

/// The vertical alignment a `vertical` attribute names.
fn vertical_alignment(value: &str) -> Option<VerticalAlign> {
    match value {
        "top" => Some(VerticalAlign::Top),
        "center" => Some(VerticalAlign::Center),
        "bottom" => Some(VerticalAlign::Bottom),
        "justify" | "distributed" => Some(VerticalAlign::Distributed),
        _ => None,
    }
}

/// Whether a border side's style draws a line. `ST_BorderStyle`'s drawing styles are these; a side
/// stating any other value — the one that draws nothing among them — is not drawn at all.
fn draws(style: &str) -> bool {
    matches!(
        style,
        "thin"
            | "medium"
            | "thick"
            | "double"
            | "dotted"
            | "dashed"
            | "hair"
            | "dashDot"
            | "dashDotDot"
            | "mediumDashed"
            | "mediumDashDot"
            | "mediumDashDotDot"
            | "slantDashDot"
    )
}

impl Styles {
    /// The format a cell's style names, or the schema's default for one it does not.
    fn format(&self, style: Style) -> Format {
        let default = Format {
            num_fmt: (!self.lost).then_some(0),
            font: (!self.lost).then_some(0),
            ..Format::default()
        };
        match style {
            Style::Index(index) => self.formats.get(index).copied().unwrap_or(Format {
                num_fmt: (index == 0 && !self.lost).then_some(0),
                font: (index == 0 && !self.lost).then_some(0),
                ..Format::default()
            }),
            Style::None => self.formats.first().copied().unwrap_or(default),
            Style::Unread => Format::default(),
        }
    }

    /// The font a format's `fontId` names, or the default for one the part does not hold or a
    /// format whose font cannot be derived.
    fn face(&self, index: Option<usize>) -> Face {
        index
            .and_then(|index| self.faces.get(index))
            .cloned()
            .unwrap_or_default()
    }

    /// The border a format's `borderId` names, or none at all.
    fn border(&self, index: usize) -> Border {
        self.borders.get(index).cloned().unwrap_or_default()
    }

    /// The fill a format's `fillId` names, or none at all.
    fn fill(&self, index: usize) -> CellFill {
        self.fills.get(index).cloned().unwrap_or_default()
    }

    /// The differential format a conditional rule's `dxfId` names.
    fn dxf(&self, index: usize) -> Option<Dxf> {
        self.dxfs.get(index).cloned()
    }

    /// The code a number-format id is declared with.
    fn code(&self, id: u32) -> Option<&String> {
        self.num_fmts.get(&id)
    }

    /// Resolve a colour element against this workbook's palette and `theme`.
    fn ink(
        &self,
        colour: ColourElement,
        theme: &paint::ThemeScheme,
        auto: Option<Colour>,
    ) -> Option<page::Ink> {
        colour.resolve(self, theme, auto)
    }

    /// Resolve a colour element to a solid colour, falling back to `auto`.
    fn solid_colour(
        &self,
        colour: ColourElement,
        theme: &paint::ThemeScheme,
        auto: Colour,
    ) -> Colour {
        self.ink(colour, theme, Some(auto))
            .map_or(auto, |ink| ink.colour)
    }
}

// ── the number format ─────────────────────────────────────────────────────────────────────────

/// A cell's number as its format shows it: General's fifteen significant digits, a format's own
/// display, and the file's own stored text where the format cannot be reproduced. One formatter for
/// one number: the reading shows a value this way, and a page must show it the same way.
fn format_number(stored: &str, id: u32, code: Option<&String>, date1904: bool) -> String {
    let text = unescaped_x_string(stored.trim());
    let Some(value) = parsed(&text) else {
        return text.into_owned();
    };
    crate::numfmt::general_or_display(value, id, code.map(String::as_str), date1904)
        .unwrap_or_else(|| text.into_owned())
}

/// A value the formula engine computed, as the cell that holds it shows it: its number by the
/// cell's own format, its text as it stands, and Excel's spelling for everything else.
///
/// `style` is the cell's `s` index, resolved through the cell formats alone — the same resolution
/// [`format_number`] uses, so a computed number and a stored one are shown by one format.
fn format_value(value: &formula::Value, style: Style, styles: &Styles, date1904: bool) -> String {
    match value {
        formula::Value::Empty => String::new(),
        formula::Value::Number(number) => {
            let format = styles.format(style);
            let Some(id) = format.num_fmt else {
                return crate::number::general(*number);
            };
            let code = styles.code(id);
            let code = code.map(String::as_str);
            crate::numfmt::general_or_display(*number, id, code, date1904)
                .unwrap_or_else(|| crate::number::general(*number))
        }
        // A cell draws its text as one line, and its own breaks as spaces, whether the file states
        // the text or a formula computed it.
        formula::Value::Text(text) => one_cell_line(text),
        formula::Value::Bool(true) => mark("xlsx_boolean_true").to_owned(),
        formula::Value::Bool(false) => mark("xlsx_boolean_false").to_owned(),
        formula::Value::Error(error) => error.literal().to_owned(),
        // A cell draws one element of an array, which every caller picks at the cell's own position;
        // the type's own fallback is the top-left.
        formula::Value::Array(_) => format_value(value.scalar(), style, styles, date1904),
    }
}

// ── the worksheet ──────────────────────────────────────────────────────────────────────────────

/// Where a cell's format comes from.
#[derive(Clone, Copy, Default, PartialEq, Eq)]
enum Style {
    /// The cell format a cell shows: the index its own `s` names, else the one its row or column
    /// gives it.
    Index(usize),
    /// The cell, its row or its column names a style this reader cannot read.
    Unread,
    /// The cell names no style of its own and neither its row nor its column gives it one.
    #[default]
    None,
}

/// One `<col>` range: the zero-based columns it covers and the width it gives them, when it states
/// one.
struct ColumnSpan {
    min: u32,
    max: u32,
    width_pt: Option<f64>,
    hidden: bool,
    style: Option<Style>,
}

/// One `<row>` the sheet states.
#[derive(Clone, Copy)]
struct RowSpan {
    height_pt: Option<f64>,
    hidden: bool,
    style: Option<Style>,
}

/// One cell carrying a value, its text already shown by its number format.
struct Cell {
    row: u32,
    column: u32,
    text: String,
    /// Whether the cell holds a number, which is right-aligned unless its format states otherwise.
    numeric: bool,
    /// The numeric value the cell holds, when it holds one, for conditional formats and sparklines.
    number: Option<f64>,
    /// The cell format its `s` names.
    style: Style,
}

/// One merged range, as its first and last cell.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
struct Merge {
    first: (u32, u32),
    last: (u32, u32),
}

/// One conditional-format threshold (`<cfvo>`).
#[derive(Clone, Debug, Default)]
struct Cfvo {
    kind: String,
    val: Option<f64>,
}

/// One conditional-format rule (`<cfRule>`).
#[derive(Clone, Debug, Default)]
struct CfRule {
    kind: String,
    priority: i32,
    dxf: Option<usize>,
    cfvos: Vec<Cfvo>,
    colours: Vec<ColourElement>,
    icon_set: Option<String>,
    canonical: CanonicalCfRule,
    /// The rule's place in the worksheet's document order, so the rules the page does not draw
    /// are named in the order the reader lists them.
    sequence: u64,
}

/// One `<conditionalFormatting>` block and the rules it states.
#[derive(Clone, Debug, Default)]
struct ConditionalFormat {
    sqref: String,
    ranges: Vec<Merge>,
    rules: Vec<CfRule>,
}

/// One sparkline, with the range it reads and the range it is drawn over.
#[derive(Clone, Debug, Default)]
struct Sparkline {
    data: String,
    location: String,
    location_range: Option<Merge>,
    values: Option<Vec<f64>>,
    colour: Option<ColourElement>,
}

/// A sparkline group being read from a worksheet's extension list.
#[derive(Clone, Debug, Default)]
struct SparklineGroup {
    colour: Option<ColourElement>,
    sparklines: Vec<Sparkline>,
}

/// One field of a sparkline being read.
#[derive(Clone, Copy, PartialEq, Eq)]
enum SparklineField {
    Data,
    Location,
}

/// The streaming state for a worksheet's sparkline extension list.
#[derive(Default)]
struct SparklineWalk {
    in_groups: bool,
    group: Option<SparklineGroup>,
    sparkline: Option<Sparkline>,
    capture: Option<SparklineField>,
    output: Vec<SparklineGroup>,
}

impl SparklineWalk {
    /// One opening element in the extension list, answering whether it was a sparkline element.
    fn start(&mut self, scopes: &Scopes, event: &BytesStart<'_>, empty: bool) -> bool {
        let namespace = scopes.namespace(event.name().as_ref());
        match (namespace, event.local_name().as_ref()) {
            (Some("x14"), "sparklineGroups") => {
                let _ = empty;
                self.in_groups = true;
                true
            }
            (Some("x14"), "sparklineGroup") if self.in_groups => {
                self.group = Some(SparklineGroup::default());
                if empty && let Some(group) = self.group.take() {
                    self.output.push(group);
                }
                true
            }
            (Some("x14"), "sparkline") if self.group.is_some() => {
                self.sparkline = Some(Sparkline::default());
                if empty
                    && let Some(sparkline) = self.sparkline.take()
                    && let Some(group) = self.group.as_mut()
                {
                    group.sparklines.push(sparkline);
                }
                true
            }
            (Some("x14"), "colorSeries") if self.group.is_some() => {
                if let Some(colour) = colour_element(scopes, event)
                    && let Some(group) = self.group.as_mut()
                {
                    group.colour = Some(colour);
                }
                true
            }
            (Some("xm"), "f") if self.sparkline.is_some() => {
                self.capture = Some(SparklineField::Data);
                true
            }
            (Some("xm"), "sqref") if self.sparkline.is_some() => {
                self.capture = Some(SparklineField::Location);
                true
            }
            _ => false,
        }
    }

    /// Append text to the sparkline field being read.
    fn text(&mut self, text: &str) {
        if let Some(field) = self.capture
            && let Some(sparkline) = self.sparkline.as_mut()
        {
            match field {
                SparklineField::Data => sparkline.data.push_str(text),
                SparklineField::Location => sparkline.location.push_str(text),
            }
        }
    }

    /// Append an entity reference to the sparkline field being read.
    fn reference(&mut self, reference: &BytesRef<'_>) {
        let mut chunk = String::new();
        append_entity(&mut chunk, reference);
        self.text(&chunk);
    }

    /// One closing element in the extension list.
    fn end(&mut self, scopes: &Scopes, event: &BytesEnd<'_>) {
        let namespace = scopes.namespace(event.name().as_ref());
        match (namespace, event.local_name().as_ref()) {
            (Some("xm"), "f") if self.capture == Some(SparklineField::Data) => {
                self.capture = None;
            }
            (Some("xm"), "sqref") if self.capture == Some(SparklineField::Location) => {
                self.capture = None;
            }
            (Some("x14"), "sparkline") => {
                if let Some(sparkline) = self.sparkline.take()
                    && let Some(group) = self.group.as_mut()
                {
                    group.sparklines.push(sparkline);
                }
            }
            (Some("x14"), "sparklineGroup") => {
                if let Some(group) = self.group.take() {
                    self.output.push(group);
                }
            }
            (Some("x14"), "sparklineGroups") => self.in_groups = false,
            _ => {}
        }
    }
}

/// Which capture an extended conditional-format element is filling.
#[derive(Clone, Copy, PartialEq, Eq)]
enum ExtendedCapture {
    EntrySqref,
    RuleSqref,
}

fn begin_capture(
    capture: &mut Option<ExtendedCapture>,
    buffer: &mut String,
    kind: ExtendedCapture,
) {
    if capture.is_none() {
        *capture = Some(kind);
        buffer.clear();
    }
}

/// The extended (`x14`) conditional-format rules of a worksheet's extension list, read by the
/// same walk as the base rules so the page draws or names them alike.
#[derive(Default)]
struct ExtendedConditionalWalk {
    output: Vec<ConditionalFormat>,
    canonical: Option<CanonicalCfBuilder>,
    container_sqref: Vec<Option<String>>,
    entry_attr: String,
    entry_child: String,
    entry_rules: Vec<(CfRule, Option<String>)>,
    rule_depth: usize,
    rule: Option<CfRule>,
    rule_sqref: Option<String>,
    capture: Option<ExtendedCapture>,
    capture_buf: String,
    cfvo: Option<Cfvo>,
    cfvo_buf: String,
    cfvo_depth: usize,
}

/// The next document-order number a conditional rule takes.
fn next_cf_sequence(sequence: &mut u64) -> u64 {
    let current = *sequence;
    *sequence = sequence.saturating_add(1);
    current
}

impl ExtendedConditionalWalk {
    fn start(
        &mut self,
        scopes: &Scopes,
        event: &BytesStart<'_>,
        empty: bool,
        ext_role: Option<ExtRole>,
        sequence: &mut u64,
    ) {
        let namespace = scopes.namespace(event.name().as_ref());
        let local = event.local_name();
        let local = local.as_ref();
        let rule_root = matches!(ext_role, Some(ExtRole::Rule(ExtKind::Conditional)));
        match ext_role {
            Some(ExtRole::Container(ExtKind::Conditional)) if !empty => {
                let own = attr(scopes, event, "sqref").filter(|range| !range.trim().is_empty());
                self.container_sqref.push(own);
            }
            Some(ExtRole::Entry) if !empty => {
                self.entry_attr = attr(scopes, event, "sqref").unwrap_or_default();
                self.entry_child.clear();
                self.entry_rules.clear();
            }
            Some(ExtRole::Rule(ExtKind::Conditional)) => {
                if empty {
                    let mut rule = cf_rule_of(scopes, event);
                    rule.sequence = next_cf_sequence(sequence);
                    rule.canonical = CanonicalCfBuilder::new(scopes, event, true, String::new())
                        .finish()
                        .1;
                    self.entry_rules.push((rule, None));
                } else {
                    let mut rule = cf_rule_of(scopes, event);
                    rule.sequence = next_cf_sequence(sequence);
                    self.rule = Some(rule);
                    self.canonical =
                        Some(CanonicalCfBuilder::new(scopes, event, true, String::new()));
                    self.rule_sqref = None;
                    self.rule_depth = 1;
                }
            }
            Some(ExtRole::EntrySqref) if !empty => begin_capture(
                &mut self.capture,
                &mut self.capture_buf,
                ExtendedCapture::EntrySqref,
            ),
            Some(ExtRole::RuleSqref) if !empty => begin_capture(
                &mut self.capture,
                &mut self.capture_buf,
                ExtendedCapture::RuleSqref,
            ),
            _ => {
                if self.rule_depth > 0 && namespace == Some("x14") && local == "cfRule" && !empty {
                    self.rule_depth = self.rule_depth.saturating_add(1);
                }
                match (namespace, local) {
                    (Some("x14"), "cfvo") if self.rule_depth == 1 => {
                        let cfvo = cfvo_of(scopes, event);
                        if empty {
                            if let Some(rule) = self.rule.as_mut() {
                                rule.cfvos.push(cfvo);
                            }
                        } else {
                            self.cfvo = Some(cfvo);
                            self.cfvo_buf.clear();
                            self.cfvo_depth = 0;
                        }
                    }
                    (Some("x14"), "color" | "fillColor") if self.rule_depth == 1 => {
                        if let Some(colour) = colour_element(scopes, event)
                            && let Some(rule) = self.rule.as_mut()
                        {
                            rule.colours.push(colour);
                        }
                    }
                    (Some("x14"), "iconSet") if self.rule_depth == 1 => {
                        if let Some(set) = attr(scopes, event, "iconSet")
                            && let Some(rule) = self.rule.as_mut()
                        {
                            rule.icon_set = Some(set);
                        }
                    }
                    (Some("xm"), "f") if !empty && self.cfvo.is_some() && self.rule_depth == 1 => {
                        self.cfvo_depth = self.cfvo_depth.saturating_add(1);
                        if self.cfvo_depth == 1 {
                            self.cfvo_buf.clear();
                        }
                    }
                    _ => {}
                }
            }
        }
        if !rule_root
            && self.rule_depth <= 1
            && let Some(builder) = self.canonical.as_mut()
        {
            builder.open(scopes, event, local);
            if empty {
                builder.close(local);
            }
        }
    }

    fn text(&mut self, text: &str) {
        if self.rule_depth <= 1 {
            if let Some(builder) = self.canonical.as_mut() {
                builder.text(text);
            }
            if self.cfvo_depth > 0 {
                self.cfvo_buf.push_str(text);
            } else if self.capture.is_some() {
                self.capture_buf.push_str(text);
            }
        }
    }

    fn reference(&mut self, reference: &BytesRef<'_>) {
        if self.rule_depth <= 1 {
            if let Some(builder) = self.canonical.as_mut() {
                builder.entity(reference);
            }
            if self.cfvo_depth > 0 {
                append_entity(&mut self.cfvo_buf, reference);
            } else if self.capture.is_some() {
                append_entity(&mut self.capture_buf, reference);
            }
        }
    }

    fn end(&mut self, scopes: &Scopes, event: &BytesEnd<'_>, ext_role: Option<ExtRole>) {
        let namespace = scopes.namespace(event.name().as_ref());
        let local = event.local_name();
        let local = local.as_ref();
        let rule_root =
            matches!(ext_role, Some(ExtRole::Rule(ExtKind::Conditional))) && self.rule_depth == 1;
        if !rule_root
            && self.rule_depth <= 1
            && let Some(builder) = self.canonical.as_mut()
        {
            builder.close(local);
        }
        match ext_role {
            Some(ExtRole::EntrySqref) => {
                if let Some(ExtendedCapture::EntrySqref) = self.capture.take() {
                    let value = one_line(self.capture_buf.trim().to_owned());
                    self.capture_buf.clear();
                    if !value.is_empty() && self.entry_child.is_empty() {
                        self.entry_child = value;
                    }
                }
            }
            Some(ExtRole::RuleSqref) => {
                if let Some(ExtendedCapture::RuleSqref) = self.capture.take() {
                    let value = one_line(self.capture_buf.trim().to_owned());
                    self.capture_buf.clear();
                    if !value.is_empty() && self.rule_sqref.is_none() && self.rule_depth == 1 {
                        self.rule_sqref = Some(value);
                    }
                }
            }
            Some(ExtRole::Container(ExtKind::Conditional)) => {
                self.container_sqref.pop();
            }
            Some(ExtRole::Entry) => self.finish_entry(),
            Some(ExtRole::Rule(ExtKind::Conditional)) => {
                if self.rule_depth == 1 {
                    self.finish_rule();
                    self.rule_depth = 0;
                }
            }
            _ => {
                if namespace == Some("x14") && local == "cfRule" && self.rule_depth > 1 {
                    self.rule_depth -= 1;
                }
                match (namespace, local) {
                    (Some("xm"), "f") => {
                        if self.cfvo_depth > 0 && self.rule_depth == 1 {
                            self.cfvo_depth -= 1;
                            if self.cfvo_depth == 0
                                && let Some(cfvo) = self.cfvo.as_mut()
                                && let Some(value) = parsed(self.cfvo_buf.trim())
                            {
                                cfvo.val = Some(value);
                            }
                        }
                    }
                    (Some("x14"), "cfvo") if self.rule_depth == 1 => {
                        if let Some(cfvo) = self.cfvo.take()
                            && let Some(rule) = self.rule.as_mut()
                        {
                            rule.cfvos.push(cfvo);
                        }
                    }
                    _ => {}
                }
            }
        }
    }

    fn finish_rule(&mut self) {
        let Some(mut rule) = self.rule.take() else {
            return;
        };
        if let Some(builder) = self.canonical.take() {
            rule.canonical = builder.finish().1;
        }
        self.entry_rules.push((rule, self.rule_sqref.take()));
    }

    fn finish_entry(&mut self) {
        let container = nearest_stated_sqref(self.container_sqref.iter().map(Option::as_deref));
        let inherited = resolve_sqref(&[
            (!self.entry_child.is_empty()).then_some(self.entry_child.as_str()),
            (!self.entry_attr.is_empty()).then_some(self.entry_attr.as_str()),
            container,
        ]);
        let rules: Vec<(CfRule, String)> = std::mem::take(&mut self.entry_rules)
            .into_iter()
            .map(|(rule, own)| {
                let resolved = own
                    .as_deref()
                    .map(|range| resolve_sqref(&[Some(range)]))
                    .filter(|range| !range.is_empty())
                    .unwrap_or_else(|| inherited.clone());
                (rule, resolved)
            })
            .filter(|(_, resolved)| !resolved.is_empty())
            .collect();
        let start = self.output.len();
        if rules.iter().any(|(_, resolved)| resolved == &inherited) {
            self.output.push(ConditionalFormat {
                ranges: ranges_of(&inherited),
                sqref: inherited.clone(),
                rules: Vec::new(),
            });
        }
        for (mut rule, resolved) in rules {
            rule.canonical.range.clone_from(&resolved);
            let index = self.output[start..]
                .iter()
                .position(|format| format.sqref == resolved)
                .map_or_else(
                    || {
                        self.output.push(ConditionalFormat {
                            ranges: ranges_of(&resolved),
                            sqref: resolved,
                            rules: Vec::new(),
                        });
                        self.output.len().saturating_sub(1)
                    },
                    |index| start.saturating_add(index),
                );
            self.output[index].rules.push(rule);
        }
        self.entry_child.clear();
        self.entry_attr.clear();
    }
}

/// One half-open range of sheet columns or rows: its first index and one past its last.
type Span = (u32, u32);

/// One range a built-in print name states: the columns and rows it covers, each absent when the
/// range names only the other axis.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
struct PrintRange {
    columns: Option<Span>,
    rows: Option<Span>,
}

/// The repeated rows and columns a sheet's print titles name.
#[derive(Clone, Default)]
struct PrintTitles {
    columns: Vec<Span>,
    rows: Vec<Span>,
}

/// The order a sheet's pages take when both axes band: down then over is the format's default,
/// columns outer and rows inner; over then down swaps them.
#[derive(Clone, Copy, PartialEq, Eq)]
enum PageOrder {
    DownThenOver,
    OverThenDown,
}

/// The printed header and footer variants a sheet states.
#[expect(
    clippy::struct_excessive_bools,
    reason = "each print option is the document's own independent flag"
)]
struct HeaderFooter {
    different_odd_even: bool,
    different_first: bool,
    scale_with_doc: bool,
    align_with_margins: bool,
    odd_header: Option<String>,
    odd_footer: Option<String>,
    even_header: Option<String>,
    even_footer: Option<String>,
    first_header: Option<String>,
    first_footer: Option<String>,
}

impl Default for HeaderFooter {
    fn default() -> Self {
        Self {
            different_odd_even: false,
            different_first: false,
            scale_with_doc: true,
            align_with_margins: true,
            odd_header: None,
            odd_footer: None,
            even_header: None,
            even_footer: None,
            first_header: None,
            first_footer: None,
        }
    }
}

/// Which header or footer child a worksheet walk is reading.
#[derive(Clone, Copy, PartialEq, Eq)]
enum HeaderSlot {
    OddHeader,
    OddFooter,
    EvenHeader,
    EvenFooter,
    FirstHeader,
    FirstFooter,
}

/// The header or footer child a worksheet element names, when it is one.
fn header_slot_of(local: &str) -> Option<HeaderSlot> {
    match local {
        "oddHeader" => Some(HeaderSlot::OddHeader),
        "oddFooter" => Some(HeaderSlot::OddFooter),
        "evenHeader" => Some(HeaderSlot::EvenHeader),
        "evenFooter" => Some(HeaderSlot::EvenFooter),
        "firstHeader" => Some(HeaderSlot::FirstHeader),
        "firstFooter" => Some(HeaderSlot::FirstFooter),
        _ => None,
    }
}

impl HeaderFooter {
    /// Store one stated header or footer text.
    fn set(&mut self, slot: HeaderSlot, text: String) {
        let field = match slot {
            HeaderSlot::OddHeader => &mut self.odd_header,
            HeaderSlot::OddFooter => &mut self.odd_footer,
            HeaderSlot::EvenHeader => &mut self.even_header,
            HeaderSlot::EvenFooter => &mut self.even_footer,
            HeaderSlot::FirstHeader => &mut self.first_header,
            HeaderSlot::FirstFooter => &mut self.first_footer,
        };
        *field = Some(text);
    }
}

/// What one worksheet states, as this arm lays it out.
#[expect(
    clippy::struct_excessive_bools,
    reason = "each print option is the document's own independent flag"
)]
struct Worksheet {
    geometry: Canvas,
    /// The scale its page setup states, as a fraction: 1.0 when it states none.
    scale: f64,
    /// The pages across and down its page setup asks its content to fit: absent is the schema's one
    /// page, and zero leaves the axis unconstrained.
    fit: (Option<u32>, Option<u32>),
    /// Whether `sheetPr/pageSetUpPr@fitToPage` asks the content to be scaled to fit.
    fit_to_page: bool,
    /// The order its pages take when both axes band.
    page_order: PageOrder,
    /// Whether its pages are drawn without colour.
    black_and_white: bool,
    /// Whether its page setup states draft quality.
    draft: bool,
    /// Print options its setup states that this arm does not honour.
    unhonoured_print_options: usize,
    /// Whether its printed pages carry column letters and row numbers.
    print_headings: bool,
    horizontal_centered: bool,
    vertical_centered: bool,
    /// The print areas its workbook names, in the order it states them.
    print_areas: Vec<PrintRange>,
    /// The repeated rows and columns its workbook names.
    print_titles: PrintTitles,
    /// The printed header and footer variants it states.
    header_footer: HeaderFooter,
    /// Whether its printed page numbering restarts at `first_page_number`.
    use_first_page_number: bool,
    first_page_number: Option<u32>,
    columns: Vec<ColumnSpan>,
    /// The `<col>` range each column falls in, resolved once: the last range stating a column wins,
    /// and a column no range states is `None`. Resolving costs one pass over the grid, not one pass
    /// over the ranges per column.
    column_of: Vec<Option<usize>>,
    rows: HashMap<u32, RowSpan>,
    cells: HashMap<u32, Vec<Cell>>,
    merges: Vec<Merge>,
    /// Each merged range's box, by its own first cell: column and row.
    merged: HashMap<(u32, u32), (u32, u32)>,
    row_breaks: Vec<u32>,
    col_breaks: Vec<u32>,
    gridlines: bool,
    /// The height a row that states none is drawn at, in points: the sheet's own default or the
    /// vocabulary's.
    default_row_height: f64,
    /// The width a column that states none is drawn at, in points.
    default_column_width: f64,
    max_row: u32,
    max_column: u32,
    /// The conditional formats the sheet states.
    conditional: Vec<ConditionalFormat>,
    /// The sparklines the sheet states.
    sparklines: Vec<Sparkline>,
    formulas: usize,
    /// The formula cells this sheet drew from the value the file stores, because the engine could
    /// not compute one. A note of the document's — the page drew what the file stated — so the
    /// sheets' counts are summed into the document's one line rather than repeated per sheet.
    cached: usize,
    /// The range-to-cell tests this sheet's drawing may still spend on merged and conditional
    /// ranges: a sheet stating millions of ranges over millions of cells is bounded by the
    /// vocabulary's own probe budget, and the ranges it could not check are named.
    probes: std::cell::Cell<usize>,
    /// Whether the probe budget ran out while checking merged ranges.
    merges_truncated: std::cell::Cell<bool>,
    /// Whether the probe budget ran out while checking conditional ranges.
    conditional_truncated: std::cell::Cell<bool>,
    /// Lines this sheet's pages state in this module's own words, naming a loss.
    stated: Vec<String>,
    /// Each cell's comments, by its column and row, whose text the page names as not drawn.
    comments: HashMap<(u32, u32), Vec<String>>,
}

impl Worksheet {
    /// The height of `row`, in points: zero for a row the sheet hides.
    ///
    /// A stated height is held to the largest page the vocabulary allows, so no sum of them can
    /// overflow into a position no page has.
    fn row_height(&self, row: u32) -> f64 {
        let height = match self.rows.get(&row) {
            Some(span) if span.hidden => 0.0,
            Some(span) => span.height_pt.unwrap_or(self.default_row_height),
            None => self.default_row_height,
        };
        height.clamp(0.0, vocabulary().render.page_pt_max)
    }

    /// Whether the sheet hides `row`, which draws nothing.
    fn hidden_row(&self, row: u32) -> bool {
        self.rows.get(&row).is_some_and(|span| span.hidden)
    }

    /// Whether a merged range covers the cell, which its own first cell is drawn across.
    ///
    /// Both the ranges and the cells are document-controlled, so the tests are spent from the
    /// vocabulary's budget rather than run once per cell over every range.
    fn covered(&self, row: u32, column: u32) -> bool {
        self.merge_at(row, column)
            .is_some_and(|range| range.first != (column, row))
    }

    /// Spend one range-to-cell probe, if the sheet's shared budget has one left.
    fn spend_probe(&self) -> bool {
        let left = self.probes.get();
        if left == 0 {
            false
        } else {
            self.probes.set(left - 1);
            true
        }
    }

    /// The merged range covering `(row, column)`, if any, spending one probe per range tested.
    fn merge_at(&self, row: u32, column: u32) -> Option<Merge> {
        if let Some(&(last_column, last_row)) = self.merged.get(&(column, row)) {
            return Some(Merge {
                first: (column, row),
                last: (last_column, last_row),
            });
        }
        for range in &self.merges {
            if !self.spend_probe() {
                self.merges_truncated.set(true);
                return None;
            }
            if range_contains(range, row, column) {
                return Some(*range);
            }
        }
        None
    }

    /// The conditional formats' thresholds, the formats covering each stored cell, and the rules
    /// the sheet states that this renderer does not draw.
    fn conditional_data(&self, styles: &Styles, theme: &paint::ThemeScheme) -> ConditionalData {
        if self.conditional.is_empty() {
            return ConditionalData {
                plans: Vec::new(),
                membership: HashMap::new(),
                unsupported: Vec::new(),
            };
        }
        let mut membership: HashMap<(u32, u32), Vec<usize>> = HashMap::new();
        let mut values: Vec<Vec<f64>> = vec![Vec::new(); self.conditional.len()];
        let mut cells: Vec<&Cell> = self.cells.values().flatten().collect();
        cells.sort_by_key(|cell| (cell.row, cell.column));
        'cells: for cell in cells {
            let mut matched = Vec::new();
            for (index, format) in self.conditional.iter().enumerate() {
                let mut hit = false;
                for range in &format.ranges {
                    if !self.spend_probe() {
                        self.conditional_truncated.set(true);
                        break 'cells;
                    }
                    if range_contains(range, cell.row, cell.column) {
                        hit = true;
                        break;
                    }
                }
                if hit {
                    matched.push(index);
                    if let Some(number) = cell.number {
                        values[index].push(number);
                    }
                }
            }
            if !matched.is_empty() {
                membership.insert((cell.row, cell.column), matched);
            }
        }
        let plans = self
            .conditional
            .iter()
            .zip(values)
            .map(|(format, values)| cf_plan(format, values))
            .collect();
        let mut unsupported_rules: Vec<(u64, &ConditionalFormat, &CfRule)> = Vec::new();
        for format in &self.conditional {
            for rule in &format.rules {
                let cfvos_ok = !rule.cfvos.is_empty() && rule.cfvos.iter().all(cfvo_evaluable);
                let drawable = match rule.kind.as_str() {
                    "dataBar" => rule.cfvos.len() >= 2 && cfvos_ok,
                    "colorScale" => {
                        rule.cfvos.len() >= 2
                            && cfvos_ok
                            && rule
                                .colours
                                .iter()
                                .filter(|colour| styles.ink(**colour, theme, None).is_some())
                                .count()
                                >= 2
                    }
                    "iconSet" => cfvos_ok,
                    _ => false,
                };
                if !drawable {
                    unsupported_rules.push((rule.sequence, format, rule));
                }
            }
        }
        unsupported_rules.sort_by_key(|(sequence, _, _)| *sequence);
        let unsupported = unsupported_rules
            .into_iter()
            .map(|(_, format, rule)| UnsupportedConditional {
                ranges: format.ranges.clone(),
                sqref: format.sqref.clone(),
                kind: rule.kind.clone(),
            })
            .collect();
        ConditionalData {
            plans,
            membership,
            unsupported,
        }
    }

    /// The `<col>` range a column falls in, if the sheet states one.
    fn span(&self, column: u32) -> Option<&ColumnSpan> {
        self.column_of
            .get(column as usize)
            .copied()
            .flatten()
            .map(|index| &self.columns[index])
    }

    /// The width of `column`, in points: zero for a column range the sheet hides. A stated width is
    /// held to the largest page, as a stated height is.
    fn column_width(&self, column: u32) -> f64 {
        let width = match self.span(column) {
            Some(span) if span.hidden => 0.0,
            Some(span) => span.width_pt.unwrap_or(self.default_column_width),
            None => self.default_column_width,
        };
        width.clamp(0.0, vocabulary().render.page_pt_max)
    }

    /// Whether the sheet hides `column`, which draws nothing and takes no width.
    fn hidden_column(&self, column: u32) -> bool {
        self.span(column).is_some_and(|span| span.hidden)
    }
}

/// The `<col>` range each column falls in, resolved once: a later range overrides an earlier one for
/// the columns they share, as a spreadsheet's own column list does.
///
/// `next_free` is a union-find over the grid's columns, so a column a later range already claimed is
/// never visited again: the pass costs the grid's width plus the ranges it states, whatever ranges
/// they are.
fn resolve_columns(columns: &[ColumnSpan], max_column: u32) -> Vec<Option<usize>> {
    if columns.is_empty() {
        // A sheet stating no `<col>` range resolves nothing: the map stays empty and every column
        // falls on the sheet's own default width, so the grid is never allocated for a statement
        // the sheet does not make.
        return Vec::new();
    }
    let mut resolved = vec![None; max_column as usize + 1];
    let mut next_free: Vec<usize> = (0..=resolved.len()).collect();
    for (index, span) in columns.iter().enumerate().rev() {
        // A range that starts past the sheet's own last column states nothing about any column the
        // sheet holds: a trailing `<col min="5" max="16384"/>` is not a statement about column 3.
        if span.min > max_column {
            continue;
        }
        let to = usize::try_from(span.max.min(max_column)).unwrap_or(usize::MAX);
        let mut column = free(&mut next_free, usize::try_from(span.min).unwrap_or(0));
        while column <= to {
            resolved[column] = Some(index);
            next_free[column] = free(&mut next_free, column + 1);
            column = free(&mut next_free, column);
        }
    }
    resolved
}

/// The first column at or after `column` that no later range has claimed, path-compressed so the
/// walk stays flat.
fn free(next_free: &mut [usize], mut column: usize) -> usize {
    while next_free[column] != column {
        next_free[column] = next_free[next_free[column]];
        column = next_free[column];
    }
    column
}

/// The value a `<c>` held, as the cell kind its `t` names.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Kind {
    Number,
    Shared,
    Inline,
    Text,
    Boolean,
    Error,
}

/// A cell being read.
struct Pending {
    column: u32,
    style: Style,
    styled: bool,
    kind: Kind,
    value: String,
    inline: String,
    formula: bool,
}

/// The sheet's part read into the shape this arm lays out, or `None` when the package holds no such
/// part or it carries no worksheet element at all. A part whose bytes are not readable XML is
/// recorded on `package` with the fault the reader found; a part cut inside a tag is a cut rather
/// than a malformed part, and the rows read before it stand.
#[expect(
    clippy::too_many_arguments,
    clippy::too_many_lines,
    reason = "one walk of the worksheet part, whose state is the part's own nesting and whose \
              arguments are the package, what the workbook states for the sheet, the model's \
              answer and the notes it adds to"
)]
fn worksheet(
    package: &Package<'_>,
    target: &str,
    sheet_name: &str,
    print_areas: Vec<PrintRange>,
    print_titles: PrintTitles,
    shared: &[String],
    styles: &Styles,
    date1904: bool,
    placements: &[Placement],
    computed: Option<&formula::SheetComputed>,
    notes: &mut Vec<String>,
) -> Option<Worksheet> {
    let xml = package.part(target)?;
    let mut columns = Vec::new();
    let mut rows = HashMap::new();
    let mut cells: HashMap<u32, Vec<Cell>> = HashMap::new();
    let mut merges = Vec::new();
    let mut row_breaks = Vec::new();
    let mut col_breaks = Vec::new();
    let mut conditional: Vec<ConditionalFormat> = Vec::new();
    let mut cf_rule: Option<CfRule> = None;
    let mut canonical_cf: Option<CanonicalCfBuilder> = None;
    let mut depth = 0usize;
    let mut in_extension = false;
    let mut base_cf_blocks: Vec<(usize, usize)> = Vec::new();
    let mut cf_rule_depth: Option<usize> = None;
    let mut cf_nested = 0usize;
    let mut cf_sequence = 0u64;
    let mut sparkline_walk = SparklineWalk::default();
    let mut extended_conditional = ExtendedConditionalWalk::default();
    let mut ext_walk = ExtWalk::default();
    let mut settings = Settings::default();
    let mut seen = false;
    let (mut in_columns, mut in_merges) = (false, false);
    // The format puts `<cols>` before the sheet's data, and the reading applies only those; a block
    // written after the data reaches no cell of it, so this arm applies only the ones before.
    let mut data = false;
    let (mut in_rows_break, mut in_columns_break) = (false, false);
    let (mut in_value, mut in_inline, mut in_text) = (false, false, false);
    let mut in_header_footer = false;
    let mut header_slot: Option<HeaderSlot> = None;
    let mut header_text = String::new();
    // A phonetic run inside an inline string is a reading of the cell, not its text.
    let mut phonetic = 0usize;
    let mut row = 0_u32;
    let mut row_style: Option<Style> = None;
    let mut next_column = 0_u32;
    let mut cell: Option<Pending> = None;
    let (mut max_row, mut max_column) = (0_u32, 0_u32);
    let mut formulas = 0_usize;
    let mut cached = 0_usize;

    let mut reader = Reader::from_reader(xml);
    let mut buffer = Vec::new();
    let mut scopes = Scopes::new();
    let mut lost_chunk = false;
    loop {
        let event = match step(&mut reader, &mut buffer) {
            Step::Event(event) => event,
            Step::LostChunk => {
                lost_chunk = true;
                package.reach(target, super::PartBound::LostChunk);
                buffer.clear();
                continue;
            }
            // A part cut inside a tag is a cut, not a malformed part: the rows read before it
            // stand, and the cut is named with the part.
            Step::Cut => {
                package.reach(target, super::PartBound::CutShort);
                break;
            }
            Step::Malformed(reason) => {
                // The part is present but not readable XML: the fault the reader found is recorded,
                // so the report names the part instead of the walk stopping in silence.
                package.malformed(target, reason);
                break;
            }
        };
        if let Err(fault) = scopes.advance(&event) {
            package.faulted(target, &fault);
            break;
        }
        match event {
            Event::Start(event) => {
                let local = event.local_name();
                let ext_role = ext_walk.enter(
                    walk_namespace_uri(&scopes, event.name().as_ref()),
                    local.as_ref(),
                    false,
                );
                if ext_role == Some(ExtRole::ExtLst) {
                    in_extension = true;
                }
                if !stated(&scopes, event.name().as_ref(), "spreadsheetml") {
                    extended_conditional.start(&scopes, &event, false, ext_role, &mut cf_sequence);
                    let _ = sparkline_walk.start(&scopes, &event, false);
                    buffer.clear();
                    depth = depth.saturating_add(1);
                    continue;
                }
                settings.read(&event, &scopes);
                if let Some(builder) = canonical_cf.as_mut() {
                    builder.open(&scopes, &event, event.local_name().as_ref());
                }
                if in_header_footer && let Some(slot) = header_slot_of(event.local_name().as_ref())
                {
                    header_slot = Some(slot);
                    header_text.clear();
                }
                match event.local_name().as_ref() {
                    name if name == ROW => {
                        let (number, span) = row_span(&scopes, &event, row);
                        row = number;
                        row_style = span.style;
                        next_column = 0;
                        data = true;
                        rows.insert(row, span);
                    }
                    "worksheet" => seen = true,
                    "headerFooter" => {
                        in_header_footer = true;
                        header_slot = None;
                        header_text.clear();
                    }
                    "sheetData" => data = true,
                    "cols" if !data => in_columns = true,
                    "col" if in_columns && !data => {
                        if let Some(span) = column_span(&scopes, &event) {
                            columns.push(span);
                        }
                    }
                    "c" => {
                        let column = attr(&scopes, &event, "r")
                            .as_deref()
                            .and_then(leading_column)
                            .unwrap_or(next_column)
                            .min(GRID_COLUMNS - 1);
                        next_column = column + 1;
                        let style = cell_style(&scopes, &event, row_style, &columns, column);
                        cell = Some(Pending {
                            column,
                            style,
                            styled: attr(&scopes, &event, "s").is_some(),
                            kind: kind_of(attr(&scopes, &event, "t").as_deref()),
                            value: String::new(),
                            inline: String::new(),
                            formula: false,
                        });
                    }
                    "v" => in_value = true,
                    "f" => {
                        if let Some(cell) = cell.as_mut() {
                            cell.formula = true;
                        }
                    }
                    "is" => in_inline = true,
                    "t" if in_inline => in_text = true,
                    "rPh" if in_inline => phonetic += 1,
                    "mergeCells" => in_merges = true,
                    "mergeCell" if in_merges => {
                        if let Some(range) =
                            attr(&scopes, &event, "ref").as_deref().and_then(merge_of)
                        {
                            merges.push(range);
                        }
                    }
                    "conditionalFormatting" if !in_extension => {
                        let own = attr(&scopes, &event, "sqref").unwrap_or_default();
                        let sqref = if own.trim().is_empty() {
                            base_cf_blocks
                                .last()
                                .and_then(|(_, index)| conditional.get(*index))
                                .map_or_else(String::new, |format| format.sqref.clone())
                        } else {
                            own
                        };
                        let index = conditional.len();
                        conditional.push(ConditionalFormat {
                            ranges: ranges_of(&sqref),
                            sqref,
                            rules: Vec::new(),
                        });
                        base_cf_blocks.push((depth + 1, index));
                    }
                    "cfRule"
                        if !in_extension
                            && base_cf_blocks
                                .last()
                                .is_some_and(|(block_depth, _)| *block_depth == depth)
                            && canonical_cf.is_none() =>
                    {
                        let sqref = base_cf_blocks
                            .last()
                            .and_then(|(_, index)| conditional.get(*index))
                            .map_or_else(String::new, |format| format.sqref.clone());
                        canonical_cf = Some(CanonicalCfBuilder::new(&scopes, &event, false, sqref));
                        let mut rule = cf_rule_of(&scopes, &event);
                        rule.sequence = next_cf_sequence(&mut cf_sequence);
                        cf_rule = Some(rule);
                        cf_rule_depth = Some(depth + 1);
                        cf_nested = 0;
                    }
                    "cfRule" if cf_rule.is_some() => {
                        cf_nested = cf_nested.saturating_add(1);
                    }
                    "cfvo" if cf_rule.is_some() && cf_nested == 0 => {
                        if let Some(rule) = cf_rule.as_mut() {
                            rule.cfvos.push(cfvo_of(&scopes, &event));
                        }
                    }
                    "color" if cf_rule.is_some() && cf_nested == 0 => {
                        if let Some(colour) = colour_element(&scopes, &event)
                            && let Some(rule) = cf_rule.as_mut()
                        {
                            rule.colours.push(colour);
                        }
                    }
                    "iconSet" if cf_rule.is_some() && cf_nested == 0 => {
                        if let Some(set) = attr(&scopes, &event, "iconSet")
                            && let Some(rule) = cf_rule.as_mut()
                        {
                            rule.icon_set = Some(set);
                        }
                    }
                    "rowBreaks" => in_rows_break = true,
                    "colBreaks" => in_columns_break = true,
                    "brk" if in_rows_break => row_breaks.extend(break_of(&scopes, &event)),
                    "brk" if in_columns_break => col_breaks.extend(break_of(&scopes, &event)),
                    _ => {}
                }
                depth = depth.saturating_add(1);
            }
            Event::Empty(event) => {
                let local = event.local_name();
                let ext_role = ext_walk.enter(
                    walk_namespace_uri(&scopes, event.name().as_ref()),
                    local.as_ref(),
                    true,
                );
                if stated(&scopes, event.name().as_ref(), "spreadsheetml") {
                    settings.read(&event, &scopes);
                    if let Some(builder) = canonical_cf.as_mut() {
                        builder.open(&scopes, &event, event.local_name().as_ref());
                        builder.close(event.local_name().as_ref());
                    }
                    if in_header_footer
                        && let Some(slot) = header_slot_of(event.local_name().as_ref())
                    {
                        settings.header_footer.set(slot, String::new());
                    }
                    match event.local_name().as_ref() {
                        name if name == ROW => {
                            let (number, span) = row_span(&scopes, &event, row);
                            row = number;
                            row_style = span.style;
                            rows.insert(row, span);
                        }
                        "worksheet" => seen = true,
                        "f" => {
                            if let Some(cell) = cell.as_mut() {
                                cell.formula = true;
                            }
                        }
                        "c" => {
                            let column = attr(&scopes, &event, "r")
                                .as_deref()
                                .and_then(leading_column)
                                .unwrap_or(next_column)
                                .min(GRID_COLUMNS - 1);
                            next_column = column + 1;
                            if attr(&scopes, &event, "s").is_some() {
                                let style =
                                    cell_style(&scopes, &event, row_style, &columns, column);
                                max_row = max_row.max(row);
                                max_column = max_column.max(column);
                                cells.entry(row).or_default().push(Cell {
                                    row,
                                    column,
                                    text: String::new(),
                                    numeric: false,
                                    number: None,
                                    style,
                                });
                            }
                        }
                        "col" if in_columns && !data => {
                            if let Some(span) = column_span(&scopes, &event) {
                                columns.push(span);
                            }
                        }
                        "mergeCell" if in_merges => {
                            if let Some(range) =
                                attr(&scopes, &event, "ref").as_deref().and_then(merge_of)
                            {
                                merges.push(range);
                            }
                        }
                        "cfRule"
                            if !in_extension
                                && base_cf_blocks
                                    .last()
                                    .is_some_and(|(block_depth, _)| *block_depth == depth)
                                && cf_rule_depth.is_none() =>
                        {
                            let mut rule = cf_rule_of(&scopes, &event);
                            rule.sequence = next_cf_sequence(&mut cf_sequence);
                            let sqref = base_cf_blocks
                                .last()
                                .and_then(|(_, index)| conditional.get(*index))
                                .map_or_else(String::new, |format| format.sqref.clone());
                            let builder = CanonicalCfBuilder::new(&scopes, &event, false, sqref);
                            rule.canonical = builder.finish().1;
                            if let Some(format) = base_cf_blocks
                                .last()
                                .and_then(|(_, index)| conditional.get_mut(*index))
                                && !format.sqref.is_empty()
                            {
                                format.rules.push(rule);
                            }
                        }
                        "cfvo" if cf_rule.is_some() && cf_nested == 0 => {
                            if let Some(rule) = cf_rule.as_mut() {
                                rule.cfvos.push(cfvo_of(&scopes, &event));
                            }
                        }
                        "color" if cf_rule.is_some() && cf_nested == 0 => {
                            if let Some(colour) = colour_element(&scopes, &event)
                                && let Some(rule) = cf_rule.as_mut()
                            {
                                rule.colours.push(colour);
                            }
                        }
                        "iconSet" if cf_rule.is_some() && cf_nested == 0 => {
                            if let Some(set) = attr(&scopes, &event, "iconSet")
                                && let Some(rule) = cf_rule.as_mut()
                            {
                                rule.icon_set = Some(set);
                            }
                        }
                        "brk" if in_rows_break => row_breaks.extend(break_of(&scopes, &event)),
                        "brk" if in_columns_break => col_breaks.extend(break_of(&scopes, &event)),
                        _ => {}
                    }
                } else {
                    extended_conditional.start(&scopes, &event, true, ext_role, &mut cf_sequence);
                    let _ = sparkline_walk.start(&scopes, &event, true);
                }
            }
            Event::Text(event) => {
                let chunk = event.xml10_content();
                if let Some(builder) = canonical_cf.as_mut() {
                    builder.text(&chunk);
                }
                extended_conditional.text(&chunk);
                if header_slot.is_some() {
                    header_text.push_str(&chunk);
                } else if sparkline_walk.capture.is_some() {
                    sparkline_walk.text(&chunk);
                } else if in_value && let Some(cell) = cell.as_mut() {
                    cell.value.push_str(&chunk);
                } else if in_text
                    && phonetic == 0
                    && let Some(cell) = cell.as_mut()
                {
                    cell.inline.push_str(&chunk);
                }
            }
            Event::CData(event) => {
                let chunk = event.xml10_content();
                if let Some(builder) = canonical_cf.as_mut() {
                    builder.text(&chunk);
                }
                extended_conditional.text(&chunk);
                if header_slot.is_some() {
                    header_text.push_str(&chunk);
                }
            }
            Event::GeneralRef(event) => {
                if let Some(builder) = canonical_cf.as_mut() {
                    builder.entity(&event);
                }
                extended_conditional.reference(&event);
                if header_slot.is_some() {
                    append_entity(&mut header_text, &event);
                } else if sparkline_walk.capture.is_some() {
                    sparkline_walk.reference(&event);
                } else if let Some(cell) = cell.as_mut() {
                    if in_value {
                        append_entity(&mut cell.value, &event);
                    } else if in_text && phonetic == 0 {
                        append_entity(&mut cell.inline, &event);
                    }
                }
            }
            Event::End(event) => {
                let ext_role = ext_walk.leave();
                if ext_role == Some(ExtRole::ExtLst) {
                    in_extension = false;
                }
                if !stated(&scopes, event.name().as_ref(), "spreadsheetml") {
                    extended_conditional.end(&scopes, &event, ext_role);
                    sparkline_walk.end(&scopes, &event);
                    depth = depth.saturating_sub(1);
                    buffer.clear();
                    continue;
                }
                if let Some(builder) = canonical_cf.as_mut() {
                    builder.close(event.local_name().as_ref());
                }
                if event.local_name().as_ref() == "conditionalFormatting"
                    && base_cf_blocks
                        .last()
                        .is_some_and(|(block_depth, _)| *block_depth == depth)
                {
                    base_cf_blocks.pop();
                }
                match event.local_name().as_ref() {
                    "headerFooter" => {
                        in_header_footer = false;
                        header_slot = None;
                        header_text.clear();
                    }
                    name if header_slot.is_some() && header_slot == header_slot_of(name) => {
                        if let Some(slot) = header_slot.take() {
                            settings
                                .header_footer
                                .set(slot, unescaped_x_string(&header_text).into_owned());
                        }
                        header_text.clear();
                    }
                    "cols" => in_columns = false,
                    "mergeCells" => in_merges = false,
                    "cfRule" if cf_nested > 0 => {
                        cf_nested = cf_nested.saturating_sub(1);
                    }
                    "cfRule"
                        if cf_rule.is_some() && cf_rule_depth == Some(depth) && cf_nested == 0 =>
                    {
                        cf_rule_depth = None;
                        let canonical = canonical_cf.take().map(|builder| builder.finish().1);
                        if let Some(mut rule) = cf_rule.take() {
                            if let Some(canonical) = canonical {
                                rule.canonical = canonical;
                            }
                            if let Some(format) = base_cf_blocks
                                .last()
                                .and_then(|(_, index)| conditional.get_mut(*index))
                                && !format.sqref.is_empty()
                            {
                                format.rules.push(rule);
                            }
                        }
                    }
                    "rowBreaks" => in_rows_break = false,
                    "colBreaks" => in_columns_break = false,
                    "v" => in_value = false,
                    "is" => in_inline = false,
                    "t" => in_text = false,
                    "rPh" => phonetic = phonetic.saturating_sub(1),
                    "c" => {
                        if let Some(pending) = cell.take() {
                            // What the model holds for this cell, when it holds a formula or a spilled
                            // array there: the value the engine computed, the value the file stores, or
                            // neither. A cell the model holds as neither is drawn from the part's own
                            // statement, which is what the reading draws it from too.
                            let model = computed.and_then(|sheet| {
                                let column = pending.column.saturating_add(1);
                                let held = sheet.cell(column, row)?;
                                (held.formula.is_some() || held.spill)
                                    .then(|| (held, sheet.spill(column, row)))
                            });
                            let mut shown: Option<(String, bool, Option<f64>)> = None;
                            if let Some((held, spill)) = model {
                                if let Some(value) = &held.value {
                                    let value = formula::Spill::shown(spill, value).scalar();
                                    let text = format_value(value, pending.style, styles, date1904);
                                    // A value that shows as nothing — an empty cell, an empty string
                                    // — is a blank cell rather than a value not drawn.
                                    if !text.is_empty() {
                                        shown =
                                            Some((text, value.number().is_some(), value.number()));
                                    }
                                } else if let Some(stated) = &held.stated {
                                    let stated = stated.scalar();
                                    let text =
                                        format_value(stated, pending.style, styles, date1904);
                                    if !text.is_empty() {
                                        cached = cached.saturating_add(1);
                                        shown = Some((
                                            text,
                                            stated.number().is_some(),
                                            stated.number(),
                                        ));
                                    }
                                } else {
                                    // Neither the engine nor the file states a value for the cell: the
                                    // page has nothing to draw and says so.
                                    formulas = formulas.saturating_add(1);
                                }
                            } else {
                                let text = pending_text(&pending, shared, styles, date1904);
                                if pending.formula && pending.value.is_empty() {
                                    formulas = formulas.saturating_add(1);
                                }
                                if !text.is_empty() {
                                    let number = (pending.kind == Kind::Number)
                                        .then(|| {
                                            let stored = unescaped_x_string(pending.value.trim());
                                            parsed(&stored)
                                        })
                                        .flatten();
                                    shown = Some((text, pending.kind == Kind::Number, number));
                                }
                            }
                            if let Some((text, numeric, number)) = shown {
                                max_row = max_row.max(row);
                                max_column = max_column.max(pending.column);
                                cells.entry(row).or_default().push(Cell {
                                    row,
                                    column: pending.column,
                                    numeric,
                                    number,
                                    text,
                                    style: pending.style,
                                });
                            } else if pending.styled {
                                max_row = max_row.max(row);
                                max_column = max_column.max(pending.column);
                                cells.entry(row).or_default().push(Cell {
                                    row,
                                    column: pending.column,
                                    numeric: false,
                                    number: None,
                                    text: String::new(),
                                    style: pending.style,
                                });
                            }
                        }
                    }
                    _ => {}
                }
                depth = depth.saturating_sub(1);
            }
            Event::Eof => {
                if cut_short(false, &scopes, lost_chunk) {
                    package.reach(target, super::PartBound::CutShort);
                }
                break;
            }
            _ => {}
        }
        buffer.clear();
    }
    if !seen {
        return None;
    }
    let mut extended = std::mem::take(&mut extended_conditional.output);
    let base_keys: HashSet<RuleFingerprint> = conditional
        .iter()
        .flat_map(|format| format.rules.iter().map(|rule| rule.canonical.fingerprint()))
        .collect();
    let mut extended_keys: HashSet<RuleFingerprint> = HashSet::new();
    for format in &mut extended {
        let range_sqref = format.sqref.clone();
        format.rules.retain(|rule| {
            let mut canonical = rule.canonical.clone();
            if canonical.range.is_empty() {
                canonical.range = canonical_sqref(&range_sqref);
            }
            let key = canonical.fingerprint();
            !base_keys.contains(&key) && extended_keys.insert(key)
        });
    }
    extended.retain(|format| !format.rules.is_empty());
    conditional.extend(extended);
    conditional.retain(|format| !format.rules.is_empty() && !format.sqref.is_empty());
    // The breaks are a set, not a list: the walk that bands the page asks whether a row or a column
    // is one, so they are sorted once here and searched, and the count is held to the pages a render
    // may produce — more breaks than pages cannot be drawn anyway.
    for breaks in [&mut row_breaks, &mut col_breaks] {
        breaks.sort_unstable();
        breaks.dedup();
        breaks.truncate(vocabulary().render.pages_max);
    }
    // A spill target is drawn as the cell it would have been, in the anchor's own number format: a
    // spilled date or currency column would otherwise draw its raw serials, and a target the part
    // states itself is already a cell the page holds. The walk goes spill by spill over the
    // rectangle the model recorded, so the pass is linear in the cells it adds.
    if let Some(computed) = computed {
        // The columns a row already draws, so a target the part states is not drawn twice.
        let mut drawn: HashMap<u32, HashSet<u32>> = HashMap::new();
        for spill in &computed.spills {
            let Some((first_column, first_row, last_column, last_row)) = spill.filled else {
                continue;
            };
            let (anchor_column, anchor_row) = spill.anchor;
            // The anchor is the cell that states the formula, and its format is the one the result
            // is shown under; a target whose anchor is not among the drawn cells falls back to the
            // sheet's default format.
            let style = cells
                .get(&anchor_row)
                .and_then(|row_cells| {
                    row_cells
                        .iter()
                        .find(|cell| cell.column == anchor_column.saturating_sub(1))
                })
                .map_or(Style::default(), |cell| cell.style);
            for row in first_row..=last_row {
                for column in first_column..=last_column {
                    // The anchor states the formula itself rather than a target of it.
                    if (column, row) == spill.anchor {
                        continue;
                    }
                    let Some(held) = computed.cell(column, row) else {
                        continue;
                    };
                    if !held.spill {
                        continue;
                    }
                    let Some(value) = held.value.as_ref().map(formula::Value::scalar) else {
                        continue;
                    };
                    let column = column.saturating_sub(1);
                    if drawn
                        .entry(row)
                        .or_insert_with(|| {
                            cells.get(&row).map_or_else(HashSet::new, |row_cells| {
                                row_cells.iter().map(|cell| cell.column).collect()
                            })
                        })
                        .contains(&column)
                    {
                        continue;
                    }
                    let text = format_value(value, style, styles, date1904);
                    if text.is_empty() {
                        continue;
                    }
                    rows.entry(row).or_insert(RowSpan {
                        height_pt: None,
                        hidden: false,
                        style: None,
                    });
                    cells.entry(row).or_default().push(Cell {
                        row,
                        column,
                        numeric: value.number().is_some(),
                        number: value.number(),
                        text,
                        style,
                    });
                    // The row's set holds what it draws, so a cell two spills cover is drawn once.
                    drawn.entry(row).or_default().insert(column);
                    max_row = max_row.max(row);
                    max_column = max_column.max(column);
                }
            }
        }
    }
    for held in cells.values_mut() {
        // A stable sort, so a row the part states keeps its own order and a spilled cell lands
        // where its column puts it.
        held.sort_by_key(|cell| cell.column);
    }
    let mut numeric: Vec<(u32, u32, f64)> = Vec::new();
    for (&row, row_cells) in &cells {
        for cell in row_cells {
            if let Some(number) = cell.number {
                numeric.push((row, cell.column, number));
            }
        }
    }
    numeric.sort_by_key(|&(row, column, _)| (row, column));
    numeric.dedup_by_key(|cell| (cell.0, cell.1));
    let mut sparklines = Vec::new();
    for group in &sparkline_walk.output {
        for spark in &group.sparklines {
            let mut spark = spark.clone();
            spark.location_range = range_of(&spark.location);
            spark.colour = group.colour;
            spark.values = sparkline_values(&spark.data, sheet_name, &numeric);
            if let Some(location) = spark.location_range {
                max_row = max_row.max(location.last.1);
                max_column = max_column.max(location.last.0);
            }
            sparklines.push(spark);
        }
    }
    let canvas = sheet_geometry(settings.paper, settings.landscape, settings.margins, notes);
    let mut sheet = Worksheet {
        geometry: canvas,
        scale: settings.scale,
        fit: settings.fit,
        fit_to_page: settings.fit_to_page,
        page_order: settings.page_order,
        black_and_white: settings.black_and_white,
        draft: settings.draft,
        unhonoured_print_options: settings.unhonoured,
        print_headings: settings.headings,
        horizontal_centered: settings.horizontal_centered,
        vertical_centered: settings.vertical_centered,
        print_areas,
        print_titles,
        header_footer: settings.header_footer,
        use_first_page_number: settings.use_first_page_number,
        first_page_number: settings.first_page_number,
        columns,
        column_of: Vec::new(),
        rows,
        cells,
        merges,
        merged: HashMap::new(),
        row_breaks,
        col_breaks,
        gridlines: settings.gridlines && settings.gridlines_set,
        default_row_height: settings
            .default_row_height
            .unwrap_or_else(default_row_height),
        default_column_width: settings
            .default_column_width
            .unwrap_or_else(default_column_width),
        max_row,
        max_column,
        conditional,
        sparklines,
        formulas,
        cached,
        probes: std::cell::Cell::new(vocabulary().limits.xlsx_range_probes_max),
        merges_truncated: std::cell::Cell::new(false),
        conditional_truncated: std::cell::Cell::new(false),
        stated: Vec::new(),
        comments: HashMap::new(),
    };
    // A merged range draws its first cell across the whole box, so the cells under it are skipped
    // and the box reaches as far as the range does. The box is not expanded into the cells it
    // covers: a merge may span a million rows, and the cells that exist are checked against the
    // ranges instead. Ranges stating the same box are kept once.
    let mut merges = sheet.merges.clone();
    merges.sort_unstable();
    merges.dedup();
    sheet.merges = merges;
    for range in &sheet.merges {
        sheet.merged.insert(range.first, range.last);
        max_row = max_row.max(range.last.1);
        max_column = max_column.max(range.last.0);
    }
    for placement in placements {
        let (column, row) = placement.anchor();
        let (end_column, end_row) = placement.span();
        max_row = max_row.max(row).max(end_row + 1);
        max_column = max_column.max(column).max(end_column);
    }
    sheet.max_row = max_row;
    sheet.max_column = max_column;
    sheet.column_of = resolve_columns(&sheet.columns, max_column);
    for line in [
        hidden(&sheet, Hidden::Columns),
        hidden(&sheet, Hidden::Rows),
    ]
    .into_iter()
    .flatten()
    {
        sheet.stated.push(line);
    }
    Some(sheet)
}

/// The positions a sheet hides, and the words its line names them in.
#[derive(Clone, Copy)]
enum Hidden {
    Columns,
    Rows,
}

/// The line naming the columns or rows the sheet hides, or `None` when it hides none it could draw.
///
/// The hidden positions are named as the ranges they form rather than one at a time: a part may
/// state one `<col>` element over the whole grid, and expanding it into sixteen thousand letters
/// would say no more than `A:XFD` does. A range is named where the sheet states it — the reading
/// names the same ranges — so a range past the sheet's last cell is not reported as one that holds
/// data. A sheet hiding more ranges than one line lists names the first few and counts the rest.
fn hidden(sheet: &Worksheet, what: Hidden) -> Option<String> {
    let (ranges, mark, key) = match what {
        Hidden::Columns => (
            merged_ranges(
                sheet
                    .columns
                    .iter()
                    .filter(|span| span.hidden)
                    .map(|span| (span.min, span.max)),
            ),
            "render_sheet_hidden_columns",
            "columns",
        ),
        Hidden::Rows => (
            merged_ranges(
                sheet
                    .rows
                    .iter()
                    .filter(|(_, span)| span.hidden)
                    .map(|(row, _)| (*row, *row)),
            ),
            "render_sheet_hidden_rows",
            "rows",
        ),
    };
    if ranges.is_empty() {
        return None;
    }
    let list = names(
        ranges.iter().map(|range| range_name(*range, what)),
        ranges.len(),
    );
    // The positions the ranges cover, not the ranges themselves: `C:D` is two columns.
    let count: usize = ranges
        .iter()
        .map(|(first, last)| usize::try_from(last - first + 1).unwrap_or_default())
        .sum();
    Some(vocabulary().marks.format(
        mark,
        &[
            ("count", &count.to_string()),
            ("s", plural(count)),
            ("are", if count == 1 { "is" } else { "are" }),
            (key, &list),
        ],
    ))
}

/// One hidden range as the line names it: `C:D` for columns and `3-4` for rows.
fn range_name((first, last): (u32, u32), what: Hidden) -> String {
    let (first, last) = match what {
        Hidden::Columns => (
            column_letters(usize::try_from(first).unwrap_or_default()),
            column_letters(usize::try_from(last).unwrap_or_default()),
        ),
        Hidden::Rows => (first.to_string(), last.to_string()),
    };
    if first == last {
        return first;
    }
    let separator = match what {
        Hidden::Columns => ":",
        Hidden::Rows => "-",
    };
    format!("{first}{separator}{last}")
}

/// The ranges `spans` states, sorted and with overlapping or touching ones merged, so a list of
/// ranges costs the ranges it forms rather than every position it covers.
fn merged_ranges(spans: impl Iterator<Item = (u32, u32)>) -> Vec<(u32, u32)> {
    let mut spans: Vec<(u32, u32)> = spans.filter(|(first, last)| first <= last).collect();
    spans.sort_unstable();
    let mut merged: Vec<(u32, u32)> = Vec::with_capacity(spans.len());
    for (first, last) in spans {
        match merged.last_mut() {
            Some((_, end)) if first <= end.saturating_add(1) => *end = (*end).max(last),
            _ => merged.push((first, last)),
        }
    }
    merged
}

/// The page setup a worksheet states: its paper, orientation, scale, the pages it fits its content
/// to, its margins, whether it prints its grid and headings, how it centres and orders its pages,
/// its printed headers and footers, and the defaults it states for the rows and columns that state
/// none.
#[expect(
    clippy::struct_excessive_bools,
    reason = "each print option is the document's own independent flag"
)]
struct Settings {
    paper: Option<u32>,
    landscape: bool,
    /// The scale as a fraction: 1.0 when the sheet states none.
    scale: f64,
    /// The pages across and down the sheet asks its content to fit: absent is the schema's one
    /// page, and zero leaves the axis unconstrained.
    fit: (Option<u32>, Option<u32>),
    fit_to_page: bool,
    page_order: PageOrder,
    black_and_white: bool,
    draft: bool,
    /// Print options its setup states that this arm does not honour.
    unhonoured: usize,
    first_page_number: Option<u32>,
    use_first_page_number: bool,
    /// The room it leaves on each side, in points.
    margins: Margins,
    gridlines: bool,
    gridlines_set: bool,
    headings: bool,
    horizontal_centered: bool,
    vertical_centered: bool,
    header_footer: HeaderFooter,
    /// The height `sheetFormatPr` states for a row that states none, in points.
    default_row_height: Option<f64>,
    /// The width it states for a column that states none, in points.
    default_column_width: Option<f64>,
}

/// The room a page leaves on each side, in points: `None` for a side the sheet states none for.
#[derive(Clone, Copy, Default)]
struct Margins {
    left: Option<f64>,
    right: Option<f64>,
    top: Option<f64>,
    bottom: Option<f64>,
    header: Option<f64>,
    footer: Option<f64>,
}

impl Default for Settings {
    /// A sheet stating no page setup at all.
    fn default() -> Self {
        Self {
            paper: None,
            landscape: false,
            scale: 1.0,
            fit: (None, None),
            fit_to_page: false,
            page_order: PageOrder::DownThenOver,
            black_and_white: false,
            draft: false,
            unhonoured: 0,
            first_page_number: None,
            use_first_page_number: false,
            margins: Margins::default(),
            gridlines: false,
            gridlines_set: true,
            headings: false,
            horizontal_centered: false,
            vertical_centered: false,
            header_footer: HeaderFooter::default(),
            default_row_height: None,
            default_column_width: None,
        }
    }
}

impl Settings {
    /// Read whichever of the page's own elements `event` is. A foreign element is not one of them.
    fn read(&mut self, event: &BytesStart<'_>, scopes: &Scopes) {
        if !stated(scopes, event.name().as_ref(), "spreadsheetml") {
            return;
        }
        match event.local_name().as_ref() {
            "pageSetup" => {
                self.read_page_setup(|name| attr(scopes, event, name));
                self.unhonoured += unhonoured_page_setup(|name| attr(scopes, event, name));
            }
            "pageSetUpPr" => {
                self.fit_to_page = attr(scopes, event, "fitToPage")
                    .as_deref()
                    .is_some_and(is_true);
                if attr(scopes, event, "autoPageBreaks")
                    .as_deref()
                    .is_some_and(|value| !is_true(value))
                {
                    self.unhonoured += 1;
                }
            }
            "pageMargins" => {
                self.read_margins(|name| attr(scopes, event, name));
            }
            "printOptions" => {
                self.gridlines = attr(scopes, event, "gridLines")
                    .as_deref()
                    .is_some_and(is_true);
                self.gridlines_set = attr(scopes, event, "gridLinesSet")
                    .as_deref()
                    .is_none_or(is_true);
                self.headings = attr(scopes, event, "headings")
                    .as_deref()
                    .is_some_and(is_true);
                self.horizontal_centered = attr(scopes, event, "horizontalCentered")
                    .as_deref()
                    .is_some_and(is_true);
                self.vertical_centered = attr(scopes, event, "verticalCentered")
                    .as_deref()
                    .is_some_and(is_true);
            }
            "headerFooter" => {
                self.header_footer.different_odd_even = attr(scopes, event, "differentOddEven")
                    .as_deref()
                    .is_some_and(is_true);
                self.header_footer.different_first = attr(scopes, event, "differentFirst")
                    .as_deref()
                    .is_some_and(is_true);
                self.header_footer.scale_with_doc = attr(scopes, event, "scaleWithDoc")
                    .as_deref()
                    .is_none_or(is_true);
                self.header_footer.align_with_margins = attr(scopes, event, "alignWithMargins")
                    .as_deref()
                    .is_none_or(is_true);
            }
            "sheetFormatPr" => {
                // The height is stated in points; the width in the characters a `<col>` range's own
                // width is stated in, so it is read through that same conversion.
                if let Some(height) =
                    attr(scopes, event, "defaultRowHeight").and_then(|value| parsed(&value))
                {
                    self.default_row_height = Some(height);
                }
                if let Some(width) =
                    attr(scopes, event, "defaultColWidth").and_then(|value| parsed(&value))
                {
                    self.default_column_width = Some(column_width_pt(width));
                }
            }
            _ => {}
        }
    }

    /// Read one `pageSetup` element's attributes, from either the streaming reader or a tree.
    fn read_page_setup(&mut self, attribute: impl Fn(&str) -> Option<String>) {
        if let Some(code) =
            attribute("paperSize").and_then(|value| value.trim().parse::<u32>().ok())
        {
            self.paper = Some(code);
        }
        self.landscape =
            attribute("orientation").is_some_and(|value| value.eq_ignore_ascii_case("landscape"));
        if let Some(percent) = attribute("scale")
            .and_then(|value| parsed(&value))
            .filter(|percent| *percent > 0.0)
        {
            // The format's own range, so a percentage no page could be drawn at is drawn at the
            // nearest one it could.
            let limits = &vocabulary().limits;
            self.scale = percent.clamp(
                limits.sheet_scale_percent_min,
                limits.sheet_scale_percent_max,
            ) * PERCENT;
        }
        self.fit.0 = attribute("fitToWidth").and_then(|value| value.trim().parse().ok());
        self.fit.1 = attribute("fitToHeight").and_then(|value| value.trim().parse().ok());
        self.page_order = if attribute("pageOrder")
            .is_some_and(|value| value.eq_ignore_ascii_case("overThenDown"))
        {
            PageOrder::OverThenDown
        } else {
            PageOrder::DownThenOver
        };
        self.black_and_white = attribute("blackAndWhite").as_deref().is_some_and(is_true);
        self.draft = attribute("draft").as_deref().is_some_and(is_true);
        self.first_page_number = attribute("firstPageNumber")
            .and_then(|value| value.trim().parse::<u32>().ok())
            .filter(|number| *number > 0);
        self.use_first_page_number = attribute("useFirstPageNumber")
            .as_deref()
            .is_some_and(is_true);
    }

    /// Read one `pageMargins` element's attributes, from either the streaming reader or a tree.
    fn read_margins(&mut self, attribute: impl Fn(&str) -> Option<String>) {
        self.margins = Margins {
            left: margin_points(attribute("left")),
            right: margin_points(attribute("right")),
            top: margin_points(attribute("top")),
            bottom: margin_points(attribute("bottom")),
            header: margin_points(attribute("header")),
            footer: margin_points(attribute("footer")),
        };
    }

    /// Read the page setup and margins a chart sheet's tree states.
    fn read_tree(&mut self, root: &Node) {
        if let Some(pr) = root.find("pageSetUpPr") {
            self.fit_to_page = pr.attribute("fitToPage").is_some_and(is_true);
            if pr
                .attribute("autoPageBreaks")
                .is_some_and(|value| !is_true(value))
            {
                self.unhonoured += 1;
            }
        }
        if let Some(setup) = root.find("pageSetup") {
            self.read_page_setup(|name| setup.attribute(name).map(str::to_string));
            self.unhonoured +=
                unhonoured_page_setup(|name| setup.attribute(name).map(str::to_string));
        }
        if let Some(margins) = root.find("pageMargins") {
            self.read_margins(|name| margins.attribute(name).map(str::to_string));
        }
        if let Some(options) = root.find("printOptions") {
            self.unhonoured += unhonoured_chart_sheet_print_options(options);
        }
    }
}

/// The print options a chart sheet's page states that its chart page does not honour.
fn unhonoured_chart_sheet_print_options(options: &Node) -> usize {
    let on = |name: &str| options.attribute(name).is_some_and(is_true);
    usize::from(on("gridLines"))
        + usize::from(on("headings"))
        + usize::from(on("horizontalCentered"))
        + usize::from(on("verticalCentered"))
}

/// The `pageSetup` attributes this arm does not honour that `event` states: comment placement,
/// error display, multiple copies, printer defaults, printer resolution and explicit paper
/// dimensions. An attribute stating the format's own default asks for nothing and is not named.
fn unhonoured_page_setup(attribute: impl Fn(&str) -> Option<String>) -> usize {
    let comments =
        attribute("cellComments").is_some_and(|value| !value.eq_ignore_ascii_case("none"));
    let errors = attribute("errors").is_some_and(|value| !value.eq_ignore_ascii_case("displayed"));
    let copies = attribute("copies")
        .and_then(|value| value.trim().parse::<u32>().ok())
        .is_some_and(|copies| copies > 1);
    let printer_defaults = attribute("usePrinterDefaults")
        .as_deref()
        .is_some_and(|value| !is_true(value));
    let resolution = ["horizontalDpi", "verticalDpi"].iter().any(|name| {
        attribute(name)
            .and_then(|value| parsed(&value))
            .is_some_and(|dpi| (dpi - DEFAULT_PRINT_DPI).abs() > f64::EPSILON)
    });
    let paper = ["paperWidth", "paperHeight"].iter().any(|name| {
        attribute(name)
            .is_some_and(|value| parsed(&value).is_none_or(|paper| paper.abs() > f64::EPSILON))
    });
    usize::from(comments)
        + usize::from(errors)
        + usize::from(copies)
        + usize::from(printer_defaults)
        + usize::from(resolution)
        + usize::from(paper)
}

/// One margin attribute as points: the sheet states it in inches. The page is held to the largest a
/// render draws, so an inch count that overflows on multiplication never becomes an infinity a
/// column is placed at.
fn margin_points(value: Option<String>) -> Option<f64> {
    value
        .and_then(|value| parsed(&value))
        .filter(|inches| *inches >= 0.0)
        .map(|inches| (inches * POINTS_PER_INCH).min(vocabulary().render.page_pt_max))
}

/// One `<row>` element's number and what it states about its height. A number past the grid the
/// part was written for is held at the grid's last row rather than trusted.
fn row_span(scopes: &Scopes, event: &BytesStart<'_>, previous: u32) -> (u32, RowSpan) {
    let number = attr(scopes, event, "r")
        .and_then(|value| value.trim().parse().ok())
        .unwrap_or(previous.saturating_add(1))
        .clamp(1, GRID_ROWS);
    (
        number,
        RowSpan {
            // A height the part states is drawn from, so a NaN or an infinity falls back to the
            // default rather than reaching the page.
            height_pt: attr(scopes, event, "ht").and_then(|value| parsed(&value)),
            hidden: attr(scopes, event, "hidden")
                .as_deref()
                .is_some_and(is_true),
            style: row_default_style(scopes, event),
        },
    )
}

/// A style attribute as the style it names, or `Unread` when it does not parse.
fn style_attr(scopes: &Scopes, event: &BytesStart<'_>, name: &str) -> Option<Style> {
    attr(scopes, event, name).map(|value| value.trim().parse().map_or(Style::Unread, Style::Index))
}

/// The style a row gives its own cells: `<row s customFormat="1"/>` styles every cell of the row
/// declaring none, and wins over a covering `<col>`.
fn row_default_style(scopes: &Scopes, event: &BytesStart<'_>) -> Option<Style> {
    if !attr(scopes, event, "customFormat")
        .as_deref()
        .is_some_and(is_true)
    {
        return None;
    }
    Some(style_attr(scopes, event, "s").unwrap_or(Style::Index(0)))
}

/// The style a column gives its cells when it declares none, the last range stating one winning.
fn column_default_style(columns: &[ColumnSpan], column: u32) -> Option<Style> {
    columns
        .iter()
        .rev()
        .find(|span| span.style.is_some() && span.min <= column && column <= span.max)
        .and_then(|span| span.style)
}

/// The style a cell takes: its own `s`, else its row's or column's default, else none.
fn cell_style(
    scopes: &Scopes,
    event: &BytesStart<'_>,
    row_style: Option<Style>,
    columns: &[ColumnSpan],
    column: u32,
) -> Style {
    style_attr(scopes, event, "s")
        .or(row_style)
        .or_else(|| column_default_style(columns, column))
        .unwrap_or_default()
}

/// The row or column a `<brk>` element breaks after.
fn break_of(scopes: &Scopes, event: &BytesStart<'_>) -> Option<u32> {
    attr(scopes, event, "id")
        .and_then(|id| id.trim().parse().ok())
        .map(|id: u32| id.min(GRID_ROWS))
}

/// One `<col>` range as the width it gives its columns, in points. The range is stated in Excel's
/// own one-based column numbers and held here as the zero-based index a cell's reference gives.
fn column_span(scopes: &Scopes, event: &BytesStart<'_>) -> Option<ColumnSpan> {
    // A range whose first column cannot be placed states nothing about any column the grid holds: a
    // `min` that is not a number, or one past the grid's last column, is no range at all.
    let min = attr(scopes, event, "min")
        .and_then(|value| value.trim().parse::<u32>().ok())?
        .checked_sub(1)
        .filter(|min| *min < GRID_COLUMNS)?;
    Some(ColumnSpan {
        min,
        max: attr(scopes, event, "max")
            .and_then(|value| value.trim().parse::<u32>().ok())
            .map_or(min, |max| {
                max.saturating_sub(1).clamp(min, GRID_COLUMNS - 1)
            }),
        // A range that states no width — one that states only a style — leaves its columns on the
        // sheet's own default rather than collapsing them.
        width_pt: attr(scopes, event, "width")
            .and_then(|value| parsed(&value))
            .map(column_width_pt),
        hidden: attr(scopes, event, "hidden")
            .as_deref()
            .is_some_and(is_true),
        style: style_attr(scopes, event, "style"),
    })
}

/// A column width as a page draws it, in points. Excel states a column's width in characters of
/// Calibri 11's maximum digit width — in a `<col>` range and in `sheetFormatPr`'s own default alike —
/// and draws it at a whole number of pixels padded by five: the crate's own reading of the same
/// conversion the writer states.
fn column_width_pt(characters: f64) -> f64 {
    (characters.mul_add(COLUMN_CHARACTER_PX, 0.0).round() + COLUMN_PADDING_PX) * POINTS_PER_PIXEL
}

/// The cell kind a `t` attribute names.
fn kind_of(value: Option<&str>) -> Kind {
    match value {
        Some("s") => Kind::Shared,
        Some("inlineStr") => Kind::Inline,
        Some("str") => Kind::Text,
        Some("b") => Kind::Boolean,
        Some("e") => Kind::Error,
        _ => Kind::Number,
    }
}

/// A cell's text, as its kind and its cell format show it.
fn pending_text(cell: &Pending, shared: &[String], styles: &Styles, date1904: bool) -> String {
    let stored = cell.value.trim();
    match cell.kind {
        Kind::Shared => stored
            .parse::<usize>()
            .ok()
            .and_then(|index| shared.get(index))
            .map_or_else(String::new, |text| one_cell_line(&unescaped_x_string(text))),
        Kind::Inline => one_cell_line(&unescaped_x_string(&cell.inline)),
        Kind::Text | Kind::Error => one_cell_line(&unescaped_x_string(stored)),
        Kind::Boolean => {
            let stored = unescaped_x_string(stored);
            if stored == "1" || is_true(&stored) {
                mark("xlsx_boolean_true")
            } else {
                mark("xlsx_boolean_false")
            }
            .to_owned()
        }
        Kind::Number => {
            if stored.is_empty() {
                return String::new();
            }
            let format = styles.format(cell.style);
            match format.num_fmt {
                Some(id) => format_number(stored, id, styles.code(id), date1904),
                None => one_cell_line(&unescaped_x_string(stored)),
            }
        }
    }
}

/// `text` as the page draws it: every break [`one_line`](one_line) folds for a
/// report becomes a space, so a value spelling `_x2028_` or a CRLF reads as one line on the page and
/// in the reading.
fn one_cell_line(text: &str) -> String {
    let text = text.trim();
    folded_lines(text, " ").unwrap_or_else(|| text.to_owned())
}

/// A merged range's first and last cell, from the `ref` it states.
fn merge_of(reference: &str) -> Option<Merge> {
    let (first, last) = reference.split_once(':').unwrap_or((reference, reference));
    let first = cell_address(first)?;
    let last = cell_address(last)?;
    Some(Merge {
        first: (first.0.min(last.0), first.1.min(last.1)),
        last: (first.0.max(last.0), first.1.max(last.1)),
    })
}

/// One cell reference as its zero-based column and one-based row, held inside the grid a part is
/// written for.
fn cell_address(reference: &str) -> Option<(u32, u32)> {
    parse_cell(reference, Accept::RENDER)?.cell()
}

/// The text an element holds, including its descendants' text.
fn node_text(node: &Node) -> String {
    let mut text = node.text.clone();
    for child in &node.children {
        let part = node_text(child);
        if !text.is_empty()
            && !part.is_empty()
            && !text.ends_with(char::is_whitespace)
            && !part.starts_with(char::is_whitespace)
        {
            text.push(' ');
        }
        text.push_str(&part);
    }
    text
}

/// Collect the comment entries of `local` in `node`, keyed by their cell.
fn collect_comment_nodes(
    node: &Node,
    local: &str,
    comments: &mut HashMap<(u32, u32), Vec<String>>,
) {
    for child in &node.children {
        if local_name(&child.name) == local
            && let Some(cell) = child.attribute("ref").and_then(cell_address)
        {
            let text = one_line(node_text(child));
            if !text.trim().is_empty() {
                let entry = comments.entry(cell).or_default();
                if !entry.contains(&text) {
                    entry.push(text);
                }
            }
        }
        collect_comment_nodes(child, local, comments);
    }
}

/// The comments a sheet's relationships name: legacy comments and threaded comments alike.
fn sheet_comments(package: &Package<'_>, target: &str) -> HashMap<(u32, u32), Vec<String>> {
    let mut comments = HashMap::new();
    for relationship in package.relationships(target).values() {
        let kind = relationship.kind.as_str();
        let threaded = kind.ends_with("/threadedComment");
        if !threaded && !kind.ends_with("/comments") {
            continue;
        }
        let Some(root) = package.tree(&relationship.target) else {
            continue;
        };
        let local = if threaded {
            "threadedComment"
        } else {
            "comment"
        };
        collect_comment_nodes(&root, local, &mut comments);
    }
    comments
}

/// One range reference as the first and last cell, accepting the `$` markers a formula writes.
fn range_of(reference: &str) -> Option<Merge> {
    let cleaned: String = reference
        .trim()
        .chars()
        .filter(|character| *character != '$')
        .collect();
    merge_of(&cleaned)
}

/// Every range a `sqref` names, separated by whitespace.
fn ranges_of(sqref: &str) -> Vec<Merge> {
    sqref.split_whitespace().filter_map(range_of).collect()
}

/// One conditional-format rule from its opening element.
fn cf_rule_of(scopes: &Scopes, event: &BytesStart<'_>) -> CfRule {
    CfRule {
        kind: attr(scopes, event, "type").unwrap_or_default(),
        priority: attr(scopes, event, "priority")
            .and_then(|value| value.trim().parse::<i32>().ok())
            .unwrap_or(0),
        dxf: attr(scopes, event, "dxfId").and_then(|value| value.trim().parse::<usize>().ok()),
        cfvos: Vec::new(),
        colours: Vec::new(),
        icon_set: attr(scopes, event, "iconSet"),
        canonical: CanonicalCfRule::default(),
        sequence: 0,
    }
}

/// One conditional-format value object (`<cfvo>`).
fn cfvo_of(scopes: &Scopes, event: &BytesStart<'_>) -> Cfvo {
    let kind = attr(scopes, event, "type").unwrap_or_default();
    let kind = match kind.as_str() {
        "autoMin" => "min".to_string(),
        "autoMax" => "max".to_string(),
        _ => kind,
    };
    Cfvo {
        kind,
        val: attr(scopes, event, "val").and_then(|value| parsed(&value)),
    }
}

/// The numeric values a sparkline's data reference names, or `None` when the reference cannot be
/// read or names no numeric value.
fn sparkline_values(data: &str, sheet_name: &str, numeric: &[(u32, u32, f64)]) -> Option<Vec<f64>> {
    let mut values = Vec::new();
    let text = data.trim().trim_start_matches('=');
    if text.is_empty() {
        return None;
    }
    let mut seen = false;
    for token in text
        .split([',', ' ', '\t', '\n', '\r'])
        .filter(|part| !part.is_empty())
    {
        let reference = if let Some((sheet, range)) = token.rsplit_once('!') {
            let sheet = sheet.trim().trim_matches('\'');
            if !sheet.eq_ignore_ascii_case(sheet_name) {
                return None;
            }
            range
        } else {
            token
        };
        let range = range_of(reference)?;
        seen = true;
        let start = numeric.partition_point(|&(row, _, _)| row < range.first.1);
        let end = numeric.partition_point(|&(row, _, _)| row <= range.last.1);
        if start >= end {
            continue;
        }
        let slice = &numeric[start..end];
        let mut index = 0;
        while index < slice.len() {
            let row = slice[index].0;
            let row_end = index + slice[index..].partition_point(|&(r, _, _)| r == row);
            let row_slice = &slice[index..row_end];
            let column_start = row_slice.partition_point(|&(_, column, _)| column < range.first.0);
            let column_end = row_slice.partition_point(|&(_, column, _)| column <= range.last.0);
            if column_start < column_end {
                values.extend(
                    row_slice[column_start..column_end]
                        .iter()
                        .map(|&(_, _, number)| number),
                );
            }
            index = row_end;
        }
    }
    (seen && !values.is_empty()).then_some(values)
}

/// The vertical position of a sparkline value within `top..bottom`, held finite.
fn sparkline_y(top: f64, bottom: f64, min: f64, max: f64, value: f64) -> f64 {
    let span = max - min;
    if span.is_finite() && span.abs() > FIT {
        let fraction = (value - min) / span;
        if fraction.is_finite() {
            return bottom - (bottom - top) * fraction.clamp(0.0, 1.0);
        }
    }
    f64::midpoint(top, bottom)
}

/// The page a sheet stating no margins is drawn on: the vocabulary's own sheet margins and
/// header/footer distances, on the vocabulary's default paper.
fn sheet_canvas() -> Canvas {
    let page = &vocabulary().page;
    Canvas {
        size: Size {
            width: page.width_pt,
            height: page.height_pt,
        },
        left: page.sheet_margin_left_pt,
        right: page.sheet_margin_right_pt,
        top: page.sheet_margin_top_pt,
        bottom: page.sheet_margin_bottom_pt,
        header: page.sheet_header_pt,
        footer: page.sheet_footer_pt,
    }
}

/// A sheet's page geometry: the paper its `pageSetup` names, or the vocabulary's own page for one
/// that names none, with its orientation and the margins it states. Code 0 states the printer's own
/// default and is drawn on that same page.
///
/// Margins that leave no room on the page are the page's own rather than the sheet's: a margin
/// wider than its paper states no printable area at all, so it is named and the page is drawn with
/// the room it has.
fn geometry(paper: Option<u32>, landscape: bool, margins: Margins) -> (Canvas, bool) {
    let default = sheet_canvas();
    let size = paper.and_then(paper_size).unwrap_or(default.size);
    let size = if landscape {
        Size {
            width: size.height,
            height: size.width,
        }
    } else {
        size
    };
    let stated = Canvas {
        size,
        left: margins.left.unwrap_or(default.left),
        right: margins.right.unwrap_or(default.right),
        top: margins.top.unwrap_or(default.top),
        bottom: margins.bottom.unwrap_or(default.bottom),
        header: margins.header.unwrap_or(default.header),
        footer: margins.footer.unwrap_or(default.footer),
    };
    let roomy = stated.across() > 0.0 && stated.down() > 0.0;
    let canvas = if roomy {
        stated
    } else {
        Canvas {
            size,
            left: default.left,
            right: default.right,
            top: default.top,
            bottom: default.bottom,
            header: default.header,
            footer: default.footer,
        }
    };
    (canvas, !roomy)
}

/// A sheet's page geometry and the notes its page setup states: a margin that leaves no room is
/// refused and an unknown paper code is named, whichever family of sheet states it.
fn sheet_geometry(
    paper: Option<u32>,
    landscape: bool,
    margins: Margins,
    notes: &mut Vec<String>,
) -> Canvas {
    let (canvas, margins_refused) = geometry(paper, landscape, margins);
    if margins_refused {
        notes.push(vocabulary().marks.get("render_margins_refused").to_string());
    }
    if let Some(code) = paper.filter(|code| *code != 0 && paper_size(*code).is_none()) {
        notes.push(
            vocabulary()
                .marks
                .format("render_paper_unknown", &[("code", &code.to_string())]),
        );
    }
    canvas
}

/// The page a chart sheet states, read from its own part as its page setup states it, or the
/// vocabulary's own page when its part states none or cannot be read; the flag says its stated
/// scaling is not applied.
fn chart_sheet_geometry(root: Option<&Node>, notes: &mut Vec<String>) -> (Canvas, usize, bool) {
    let mut settings = Settings::default();
    if let Some(root) = root {
        settings.read_tree(root);
    }
    (
        sheet_geometry(settings.paper, settings.landscape, settings.margins, notes),
        settings.unhonoured,
        (settings.scale - 1.0).abs() > f64::EPSILON || settings.fit_to_page,
    )
}

// ── the drawings ──────────────────────────────────────────────────────────────────────────────

/// One thing a sheet's drawings place, or one frame this arm cannot draw.
#[derive(Clone)]
enum Placement {
    /// Content at the anchor its drawing states.
    Anchored {
        anchor: Box<Anchor>,
        content: PlacementContent,
    },
    /// A frame this arm does not draw, at the cell its anchor names, named as what the frame holds.
    Frame {
        column: u32,
        row: u32,
        kind: UnshownKind,
    },
}

/// What one anchored placement draws or names.
#[derive(Clone)]
enum PlacementContent {
    /// A picture, with the media part it names — `None` when the drawing's own relationship list
    /// does not hold the id — and the SVG part its `svgBlip` names. The part is decoded when the
    /// page that draws it is laid out, so a page the render does not draw cannot spend the bytes a
    /// drawn page's pictures are held to; a part this arm cannot embed is named as the picture it
    /// is.
    Picture {
        part: Option<String>,
        svg_part: Option<String>,
    },
    /// A picture shape, with its own markup, enclosing groups and the drawing's relationship list.
    PictureShape {
        plan: Rc<PicturePlan>,
        rels: Rc<BTreeMap<String, String>>,
    },
    /// A shape, with its own properties, enclosing groups and the drawing's relationship list.
    Shape {
        plan: Rc<ShapePlan>,
        rels: Rc<BTreeMap<String, String>>,
    },
    /// A chart, by the part its relationship resolves to — `None` when the frame names no chart part
    /// or names an id the drawing's list does not hold.
    Chart { part: Option<String> },
    /// A diagram, by its data part — `None` when the frame names none the drawing's list holds.
    Diagram { data: Option<String> },
    /// An embedded object: the object part and its kind, its preview part and the SVG part its
    /// `svgBlip` names, the preview's own shape or picture markup when it states one, and the
    /// drawing's relationship list.
    Object {
        part: Option<String>,
        kind: Option<String>,
        preview: Option<String>,
        preview_svg: Option<String>,
        plan: Option<ChildPlan>,
        rels: Option<Rc<BTreeMap<String, String>>>,
    },
    /// A three-dimensional model, an ink drawing or an embedded media frame: the still picture it
    /// draws and the part it stands for.
    Still {
        kind: UnshownKind,
        still: Option<String>,
        still_svg: Option<String>,
        part: Option<String>,
    },
}

impl Placement {
    /// The cell the placement hangs from, which decides the page it is counted on.
    fn anchor(&self) -> (u32, u32) {
        match self {
            Self::Anchored { anchor, .. } => (anchor.first_column, anchor.first_row),
            Self::Frame { column, row, .. } => (*column, *row),
        }
    }

    /// The last cell the placement's anchor reaches, so the sheet's column and row offsets cover the
    /// frame it states even when no cell stands there.
    fn span(&self) -> (u32, u32) {
        match self {
            Self::Anchored { anchor, .. } => (
                anchor.last_column.unwrap_or(anchor.first_column),
                anchor.last_row.unwrap_or(anchor.first_row),
            ),
            Self::Frame { column, row, .. } => (*column, *row),
        }
    }
}

/// One shape a drawing part's anchor states: its properties, the groups enclosing it and whether it
/// states text.
#[derive(Clone)]
struct ShapePlan {
    properties: Option<Node>,
    style: Option<Node>,
    /// The enclosing `xdr:grpSpPr` elements, outermost first.
    groups: Vec<Rc<Node>>,
    text: bool,
    alt: Option<String>,
}

/// One picture a drawing part's anchor states: its properties, its fill, its alt text and the groups
/// enclosing it.
struct PicturePlan {
    properties: Option<Node>,
    blip_fill: Option<Node>,
    alt: Option<String>,
    /// The enclosing `xdr:grpSpPr` elements, outermost first.
    groups: Vec<Rc<Node>>,
}

/// One child of an anchor, in drawing order.
#[derive(Clone)]
enum ChildPlan {
    Shape(Rc<ShapePlan>),
    Picture(Rc<PicturePlan>),
}

/// The shapes and pictures one anchor holds, with the drawing's relationship list and the group
/// losses above them.
struct ShapeAnchor {
    anchor: Anchor,
    plans: Vec<ChildPlan>,
    rels: Rc<BTreeMap<String, String>>,
    issues: Vec<UnshownKind>,
}

/// One offset a drawing's anchor states.
fn offset(offsets: &[f64], index: u32) -> f64 {
    offsets
        .get(index as usize)
        .or_else(|| offsets.last())
        .copied()
        .unwrap_or_default()
}

/// An English Metric Unit count as points.
#[expect(
    clippy::cast_precision_loss,
    reason = "a drawing's offset is far below the range where f64 loses a whole number"
)]
fn emu(value: i64) -> f64 {
    value as f64 / EMU_PER_POINT
}

/// What every worksheet's drawings place, read once for the whole workbook before any page is laid
/// out: each sheet's placements, in drawing order.
///
/// A picture is decoded only when an alternate-content probe tests its branch or the page that
/// draws it asks for it; a probe decodes transiently, so a hidden sheet, one past the page bound,
/// one whose part will not parse and one no page draws are counted exactly as a drawn page is, and
/// content no page draws cannot spend the bytes a drawn page's pictures are held to. Geometry is
/// read only for a sheet that has a drawing, and a sheet no page draws is probed without leaving
/// refused-part notes behind.
struct Drawings<'a> {
    placements: BTreeMap<&'a str, Vec<Placement>>,
    /// The refused-part notes each sheet's probe produced, put back when a page draws the sheet.
    probed: BTreeMap<&'a str, Vec<(String, super::PartBound)>>,
    /// The workbook's theme, and the logical colour map its shapes resolve against.
    theme: paint::ThemeScheme,
    map: BTreeMap<String, String>,
}

impl<'a> Drawings<'a> {
    /// Every worksheet part the package holds that has a drawing, as its placements.
    fn read(package: &Package<'a>, faces: &Faces) -> Self {
        let theme = package
            .tree(XLSX_THEME_PART)
            .map(|root| paint::ThemeScheme::read(&root))
            .unwrap_or_default();
        let map = paint::default_map();
        let context = paint::Context::plain(&theme, &map);
        let prefix = XLSX_WORKSHEETS_PREFIX;
        let mut placements = BTreeMap::new();
        let mut probed = BTreeMap::new();
        for name in package.names() {
            if !name.starts_with(prefix) || name.contains("/_rels/") || !is_xml(name) {
                continue;
            }
            let mark = package.refused_mark();
            let has_drawing = package.relationships(name).values().any(|relationship| {
                relationship.kind.ends_with(REL_DRAWING)
                    && package.part(&relationship.target).is_some()
            });
            if has_drawing {
                let metrics = SheetMetrics::read(package, name);
                placements.insert(name, sheet_frames(package, name, &context, faces, &metrics));
            }
            let refused = package.refused_take(mark);
            if !refused.is_empty() {
                probed.insert(name, refused);
            }
        }
        Self {
            placements,
            probed,
            theme,
            map,
        }
    }

    /// Put back the refused-part notes the probe of `sheet` produced.
    fn restore_refused(&self, package: &Package<'_>, sheet: &str) {
        if let Some(entries) = self.probed.get(sheet) {
            for (part, bound) in entries {
                package.reach(part, bound.clone());
            }
        }
    }

    /// One sheet's placements, or none for a part the package does not hold.
    fn of(&self, sheet: &str) -> &[Placement] {
        self.placements.get(sheet).map_or(&[], Vec::as_slice)
    }

    /// The previews the objects the workbook embeds carry, when the object's own part is one the
    /// census counts: the image each object's frame holds, so the skip never hides more parts than
    /// the document counts.
    fn previews<'s>(&'s self, package: &'s Package<'_>) -> impl Iterator<Item = &'s str> {
        self.placements
            .values()
            .flatten()
            .flat_map(move |placement| {
                let Placement::Anchored {
                    content:
                        PlacementContent::Object {
                            part: Some(object),
                            preview,
                            preview_svg,
                            ..
                        },
                    ..
                } = placement
                else {
                    return [None, None];
                };
                if super::package::counted_by_census(package, XLSX_BASE, object) {
                    [preview.as_deref(), preview_svg.as_deref()]
                } else {
                    [None, None]
                }
            })
            .flatten()
    }
}

/// One sheet's drawing placements: what each anchor of each of its drawings holds, and the media part
/// it names.
///
/// The sheet's own part is streamed here for the objects it states and again by [`worksheet`] when
/// the sheet is drawn: the census must know every sheet's objects before the loop decides which
/// sheets to draw, and only a drawn sheet can afford its cells.
#[expect(
    clippy::too_many_lines,
    reason = "one sheet's drawings: every anchor's content, parts and holds read together"
)]
fn sheet_frames(
    package: &Package<'_>,
    target: &str,
    context: &paint::Context<'_>,
    faces: &Faces,
    metrics: &dyn AnchorFrames,
) -> Vec<Placement> {
    let objects = object_frames(package, target);
    let mut placements = Vec::new();
    for relationship in package.relationships(target).values() {
        if !relationship.kind.ends_with(REL_DRAWING) {
            continue;
        }
        let Some(xml) = package.part(&relationship.target) else {
            continue;
        };
        let drawing = package.targets(&relationship.target);
        let planned = package
            .tree(&relationship.target)
            .map(|root| planned_anchors(&root, package, &drawing, context, faces, metrics));
        let (stated, fault) = match &planned {
            Some(planned) => (
                planned
                    .iter()
                    .map(|planned| planned.anchor.clone())
                    .collect(),
                None,
            ),
            None => anchors(xml, package, &drawing, context, faces, metrics),
        };
        let mut planned = planned.unwrap_or_default().into_iter();
        // A drawing part that is present but not readable XML is named with its own name and the
        // fault the reader found, and the anchors it did state are drawn: a part the reader stops in
        // is still a part that stated something.
        if let Some(bound) = fault {
            package.reach(&relationship.target, bound);
        }
        for anchor in stated {
            let shape = planned
                .next()
                .filter(|anchor| !anchor.plans.is_empty())
                .map(|anchor| ShapeAnchor {
                    anchor: anchor.anchor,
                    plans: anchor.plans,
                    rels: Rc::clone(&drawing),
                    issues: anchor.issues,
                });
            let part = anchor
                .embed
                .as_deref()
                .and_then(|id| drawing.get(id))
                .cloned();
            let svg_part = anchor
                .svg_embed
                .as_deref()
                .and_then(|id| drawing.get(id))
                .cloned();
            let mapped = anchor.shape_id.and_then(|id| objects.get(&id));
            let object = mapped.map(|(part, _)| part.clone()).or_else(|| {
                anchor
                    .object
                    .as_deref()
                    .map(|id| drawing.get(id).cloned().unwrap_or_else(|| id.to_string()))
            });
            let object_kind = mapped
                .and_then(|(_, kind)| kind.clone())
                .or_else(|| anchor.object_kind.clone());
            let chart_part = anchor
                .chart
                .as_deref()
                .and_then(|id| drawing.get(id))
                .cloned();
            let diagram_part = anchor
                .diagram
                .as_deref()
                .and_then(|id| drawing.get(id))
                .cloned();
            let model_part = anchor
                .model_part
                .as_deref()
                .and_then(|id| drawing.get(id))
                .cloned();
            let poster = anchor
                .poster
                .as_deref()
                .and_then(|id| drawing.get(id))
                .cloned();
            let media_part = anchor
                .media_part
                .as_deref()
                .and_then(|id| drawing.get(id))
                .cloned();
            let ink_part = if anchor.ink {
                anchor
                    .ink_part
                    .as_deref()
                    .and_then(|id| drawing.get(id))
                    .cloned()
            } else {
                None
            };
            let stated = Stated {
                // The decision is the one Word and PowerPoint ask of their own markup: the workbook
                // arm streams its drawing parts, so it hands over the fields rather than a tree.
                content: super::frame::Names {
                    chart: anchor.chart.as_deref(),
                    diagram: anchor.diagram.as_deref(),
                    model: anchor.model,
                    ink: anchor.ink,
                    media_frame: anchor.media_frame,
                    linked: anchor.link(),
                    uri: anchor.uri.as_deref(),
                }
                .content(),
                media: match part.as_deref() {
                    None if anchor.embed.is_none() && svg_part.is_none() => Media::None,
                    None => Media::Unresolved,
                    Some(part) => Media::Part(part),
                },
                // A frame the document names as an object's is the object's, whichever element
                // carries the preview; one it names without a part the census counts is still the
                // page's to name.
                object: object.as_deref(),
            };
            let holds = stated.holds(package, XLSX_BASE, &drawing);
            let still = match holds {
                Holds::Model => part.clone().or(poster),
                Holds::Ink | Holds::MediaFrame => part.clone(),
                _ => None,
            };
            let shape_ref = shape.as_ref().filter(|shape| !shape.plans.is_empty());
            let anchored = |content| Placement::Anchored {
                anchor: Box::new(anchor.clone()),
                content,
            };
            match holds {
                Holds::Counted => {}
                Holds::Chart => {
                    placements.push(anchored(PlacementContent::Chart { part: chart_part }));
                }
                Holds::Diagram => {
                    placements.push(anchored(PlacementContent::Diagram { data: diagram_part }));
                }
                Holds::Object => {
                    let plan = shape_ref.and_then(|shape| shape.plans.first().cloned());
                    placements.push(anchored(PlacementContent::Object {
                        part: object,
                        kind: object_kind,
                        preview: part,
                        preview_svg: svg_part,
                        plan,
                        rels: shape_ref.map(|shape| Rc::clone(&shape.rels)),
                    }));
                }
                Holds::Model => {
                    placements.push(anchored(PlacementContent::Still {
                        kind: UnshownKind::Model,
                        still,
                        still_svg: svg_part,
                        part: model_part,
                    }));
                }
                Holds::Ink => {
                    placements.push(anchored(PlacementContent::Still {
                        kind: UnshownKind::Ink,
                        still,
                        still_svg: svg_part,
                        part: ink_part,
                    }));
                }
                Holds::MediaFrame => {
                    placements.push(anchored(PlacementContent::Still {
                        kind: UnshownKind::MediaFrame,
                        still,
                        still_svg: svg_part,
                        part: media_part,
                    }));
                }
                Holds::Picture => {
                    if let Some(shape) = shape_ref {
                        push_shapes(&mut placements, shape);
                    } else {
                        placements.push(anchored(PlacementContent::Picture { part, svg_part }));
                    }
                }
                // A video or an audio link is not played, so the sheet's page names it; the still
                // picture the same frame carries is a part of its own, drawn as the picture it is.
                Holds::Link => {
                    placements.push(Placement::Frame {
                        column: anchor.first_column,
                        row: anchor.first_row,
                        kind: UnshownKind::Link,
                    });
                    if let Some(shape) = shape_ref {
                        push_shapes(&mut placements, shape);
                    } else {
                        placements.push(anchored(PlacementContent::Picture { part, svg_part }));
                    }
                }
                Holds::Unshown(UnshownKind::Shape) if shape_ref.is_some() => {
                    if let Some(shape) = shape_ref {
                        push_shapes(&mut placements, shape);
                    }
                }
                Holds::Unshown(kind) => {
                    placements.push(Placement::Frame {
                        column: anchor.first_column,
                        row: anchor.first_row,
                        kind,
                    });
                }
            }
        }
    }
    placements
}

/// The objects a sheet states, by the `shapeId` each `<oleObject>` names, and the part each one is:
/// the document's own statement of which drawing frame holds an object, which is the only evidence
/// this arm has of it. An entry whose own part the census does not count, or whose reference
/// resolves to no part at all, is kept too: the frame is still the object's on a page that draws
/// it, while only a preview whose object part the census counts is skipped from the census. A sheet
/// stating no id names no frame, and the render does not guess one: the object is counted from its
/// part, and a preview written as a picture is a part like any other.
///
/// A chunk of the sheet that is not valid UTF-8 costs the objects it stands in and no other, and the
/// part is named with the hole — the census reads every sheet, including one no page draws.
fn object_frames(package: &Package<'_>, target: &str) -> BTreeMap<u32, (String, Option<String>)> {
    let relationships = package.relationships(target);
    let mut objects = BTreeMap::new();
    if let Some(xml) = package.part(target) {
        let mut reader = Reader::from_reader(xml);
        let mut buffer = Vec::new();
        let mut scopes = Scopes::new();
        let mut lost_chunk = false;
        loop {
            let event = match step(&mut reader, &mut buffer) {
                Step::Event(event) => event,
                Step::Cut | Step::Malformed(_) => break,
                Step::LostChunk => {
                    lost_chunk = true;
                    buffer.clear();
                    continue;
                }
            };
            if let Err(fault) = scopes.advance(&event) {
                package.faulted(target, &fault);
                break;
            }
            match event {
                Event::Start(event) | Event::Empty(event) => {
                    if stated(&scopes, event.name().as_ref(), "spreadsheetml")
                        && event.local_name().as_ref() == "oleObject"
                    {
                        object_frame(&scopes, &event, &relationships, &mut objects);
                    }
                }
                Event::Eof => break,
                _ => {}
            }
            buffer.clear();
        }
        if lost_chunk {
            package.reach(target, super::PartBound::LostChunk);
        }
    }
    objects
}

/// Note one `<oleObject>`: the `shapeId` it names, the part its relationship resolves to and the
/// kind its `progId` states.
fn object_frame(
    scopes: &Scopes,
    event: &BytesStart<'_>,
    relationships: &BTreeMap<String, ResolvedRelationship>,
    objects: &mut BTreeMap<u32, (String, Option<String>)>,
) {
    let shape = attr(scopes, event, "shapeId").and_then(|value| value.trim().parse::<u32>().ok());
    let part = rel_id(scopes, event).map(|id| {
        relationships
            .get(&id)
            .map_or(id, |held| held.target.clone())
    });
    let kind = attr(scopes, event, "progId")
        .map(|kind| kind.trim().to_string())
        .filter(|kind| !kind.is_empty());
    if let (Some(shape), Some(part)) = (shape, part) {
        objects.insert(shape, (part, kind));
    }
}

/// Push one placement for each shape or picture an anchor holds, after any group loss it names.
fn push_shapes(placements: &mut Vec<Placement>, shape: &ShapeAnchor) {
    for kind in &shape.issues {
        placements.push(Placement::Frame {
            column: shape.anchor.first_column,
            row: shape.anchor.first_row,
            kind: *kind,
        });
    }
    for plan in &shape.plans {
        match plan {
            ChildPlan::Shape(plan) => placements.push(Placement::Anchored {
                anchor: Box::new(shape.anchor.clone()),
                content: PlacementContent::Shape {
                    plan: Rc::clone(plan),
                    rels: Rc::clone(&shape.rels),
                },
            }),
            ChildPlan::Picture(plan) => placements.push(Placement::Anchored {
                anchor: Box::new(shape.anchor.clone()),
                content: PlacementContent::PictureShape {
                    plan: Rc::clone(plan),
                    rels: Rc::clone(&shape.rels),
                },
            }),
        }
    }
}

/// The chart parts a chart sheet draws: the charts its own relationships name, and the charts of the
/// drawing it names.
fn chart_sheet_charts(package: &Package<'_>, sheet: &str) -> Vec<String> {
    let mut charts = Vec::new();
    for relationship in package.relationships(sheet).values() {
        if relationship.kind.ends_with(REL_CHART) || relationship.kind.ends_with(REL_CHART_EX) {
            charts.push(relationship.target.clone());
        } else if relationship.kind.ends_with(REL_DRAWING) {
            for chart in package.relationships(&relationship.target).values() {
                if chart.kind.ends_with(REL_CHART) || chart.kind.ends_with(REL_CHART_EX) {
                    charts.push(chart.target.clone());
                }
            }
        }
    }
    charts
}

/// One picture's box in the sheet's own points: from its anchor's cell and offset, to the cell and
/// offset its end states, or by the extent it states instead.
fn box_of(anchor: &Anchor, columns: &[f64], rows: &[f64]) -> (f64, f64, f64, f64) {
    let left = offset(columns, anchor.first_column) + emu(anchor.column_off);
    // An anchor numbers its rows from zero and the sheet's row offsets from one.
    let top = offset(rows, anchor.first_row + 1) + emu(anchor.row_off);
    match (anchor.last_column, anchor.last_row) {
        (Some(last_column), Some(last_row)) => {
            let right = offset(columns, last_column) + emu(anchor.last_column_off);
            let bottom = offset(rows, last_row + 1) + emu(anchor.last_row_off);
            (left, top, (right - left).max(0.0), (bottom - top).max(0.0))
        }
        _ => (left, top, anchor.width, anchor.height),
    }
}

/// An anchor's box in one page band's content coordinates: both ends map through the band's axes,
/// so a drawing spanning an undrawn gap does not keep the gap's extent.
fn anchored_box_in(
    anchor: &Anchor,
    full_columns: &[f64],
    full_rows: &[f64],
    columns: &Axis,
    rows: &Axis,
) -> (f64, f64, f64, f64) {
    let (left, top, width, height) = box_of(anchor, full_columns, full_rows);
    let x = columns.sheet_position(full_columns, left);
    let y = rows.sheet_position(full_rows, top);
    let right = columns.sheet_position(full_columns, left + width);
    let bottom = rows.sheet_position(full_rows, top + height);
    (x, y, (right - x).max(0.0), (bottom - y).max(0.0))
}

/// One anchor a drawing part states: a frame at the sheet's first cell, holding nothing, when the
/// part states none of its fields.
#[derive(Clone, Default)]
#[expect(
    clippy::struct_excessive_bools,
    reason = "each flag is the document's own statement that one kind of content is present"
)]
struct Anchor {
    first_column: u32,
    column_off: i64,
    first_row: u32,
    row_off: i64,
    last_column: Option<u32>,
    last_column_off: i64,
    last_row: Option<u32>,
    last_row_off: i64,
    width: f64,
    height: f64,
    /// Its turn about its own centre, in degrees clockwise.
    rotation_deg: f64,
    /// The relationship the frame names a chart by, when it states one.
    chart: Option<String>,
    /// The relationship it names a diagram's data part by, when it states one.
    diagram: Option<String>,
    /// Whether it holds a three-dimensional model, an ink drawing or an embedded media frame.
    model: bool,
    ink: bool,
    media_frame: bool,
    /// The relationship the model part, its poster and the media part are named by.
    model_part: Option<String>,
    poster: Option<String>,
    media_part: Option<String>,
    /// The relationship an ink part is named by, when the markup states one.
    ink_part: Option<String>,
    /// The relationship and kind an embedded object's markup states.
    object: Option<String>,
    object_kind: Option<String>,
    /// The id it names the video or audio part it links to by, when it states one.
    linked: Option<String>,
    /// Whether it states a link at all: a link that names no id is still a link.
    links: bool,
    /// The `uri` the frame's `<a:graphicData>` states: a diagram's own, when the frame is one.
    uri: Option<String>,
    /// The first `id` the anchor's own `<cNvPr>` states: the shape a worksheet's `<oleObject>`
    /// names by the same number.
    shape_id: Option<u32>,
    embed: Option<String>,
    /// The relationship an `svgBlip` in the anchor's picture fill names.
    svg_embed: Option<String>,
}

/// The field of an anchor being read.
#[derive(Clone, Copy, PartialEq, Eq)]
enum AnchorField {
    Column,
    ColumnOff,
    Row,
    RowOff,
    Width,
    Height,
}

/// One open group in the streaming probe: its properties, when it states them.
#[derive(Default)]
struct GroupProbe {
    properties: Option<Rc<Node>>,
}

/// The root the streaming probe is building.
#[derive(Clone, Copy, PartialEq, Eq)]
enum BuildingKind {
    Shape,
    Picture,
    GroupProperties,
}

/// One element the streaming probe is building, with the nodes open inside it.
struct Building {
    kind: BuildingKind,
    stack: Vec<Node>,
    /// The root shape or picture's properties, read ahead because a nested alternate can stand
    /// before them.
    properties: Option<Node>,
}

/// The parser state one drawing part's streaming walk carries, including the anchors it has
/// completed and the anchor and field it is reading.
#[derive(Default)]
struct AnchorState {
    anchors: Vec<Anchor>,
    anchor: Option<Anchor>,
    field: Option<AnchorField>,
    in_from: bool,
    in_to: bool,
    groups: Vec<GroupProbe>,
    /// The resolved properties of the open groups that have them, outermost first.
    resolved_groups: Vec<Rc<Node>>,
    /// The fill and picture of `resolved_groups`, computed once per group change.
    group_paint: Option<(Option<Fill>, Option<paint::PictureFill>)>,
    building: Option<Building>,
}

/// Attach a group's resolved properties to the open group.
fn set_group_properties(state: &mut AnchorState, properties: Rc<Node>) {
    let Some(group) = state.groups.last_mut() else {
        return;
    };
    if group.properties.is_some() {
        state.resolved_groups.pop();
    }
    group.properties = Some(Rc::clone(&properties));
    state.resolved_groups.push(properties);
    state.group_paint = None;
}

/// Close the open group and drop its resolved properties.
fn pop_group(state: &mut AnchorState) {
    if state
        .groups
        .pop()
        .is_some_and(|group| group.properties.is_some())
    {
        state.resolved_groups.pop();
    }
    state.group_paint = None;
}

/// The enclosing groups' fill and picture, computed once per group change.
fn state_group_paint<'a>(
    state: &'a mut AnchorState,
    context: &paint::Context<'_>,
    rels: &BTreeMap<String, String>,
) -> (Option<&'a Fill>, Option<&'a paint::PictureFill>) {
    if state.group_paint.is_none() {
        state.group_paint = Some(probe_group_paint(&state.resolved_groups, context, rels));
    }
    let (fill, picture) = state
        .group_paint
        .as_ref()
        .expect("the group paint was computed above");
    (fill.as_ref(), picture.as_ref())
}

/// The root shape or picture's properties to read ahead when `event` starts one, because a nested
/// alternate can stand before `xdr:spPr` and its frame must be the complete one.
fn root_properties_at(
    xml: &[u8],
    position: u64,
    scopes: &Scopes,
    event: &BytesStart<'_>,
    state: &AnchorState,
    alts: &[Alternate],
) -> Option<Node> {
    if state.building.is_some()
        || scopes.namespace(event.name().as_ref()) != Some("xdr")
        || !matches!(event.local_name().as_ref(), "pic" | "sp" | "cxnSp")
        || !alt_active(alts)
        || in_still(alts)
    {
        return None;
    }
    let position = usize::try_from(position).ok()?.min(xml.len());
    root_properties_ahead(&xml[position..], scopes)
}

/// The root shape or picture's `xdr:spPr` read ahead from the bytes after its start tag, because a
/// nested alternate can stand before `xdr:spPr` and its frame must be the complete one.
fn root_properties_ahead(xml: &[u8], scopes: &Scopes) -> Option<Node> {
    let mut reader = Reader::from_reader(xml);
    let mut buffer = Vec::new();
    let mut scopes = scopes.clone();
    let mut depth = 1_usize;
    let mut elements = 0_usize;
    let mut skipped = 0_usize;
    loop {
        match step(&mut reader, &mut buffer) {
            Step::Event(event) => {
                let fault = scopes.advance(&event);
                match &event {
                    Event::Start(event) => {
                        if skipped > 0 {
                            skipped += 1;
                        } else {
                            match fault {
                                Ok(()) => {
                                    elements += 1;
                                    if elements > vocabulary().render.part_elements_max {
                                        return None;
                                    }
                                    let properties = depth == 1
                                        && scopes.namespace(event.name().as_ref()) == Some("xdr")
                                        && event.local_name().as_ref() == "spPr";
                                    if properties {
                                        let root = super::xml::element(&scopes, event);
                                        return collect_ahead(
                                            &mut reader,
                                            &mut buffer,
                                            &mut scopes,
                                            vec![root],
                                            &mut elements,
                                        );
                                    }
                                    depth += 1;
                                }
                                Err(Fault::TooDeep) => skipped = 1,
                                Err(Fault::Malformed(_)) => return None,
                            }
                        }
                    }
                    Event::Empty(event) => {
                        if skipped == 0 {
                            match fault {
                                Ok(()) => {
                                    elements += 1;
                                    if elements > vocabulary().render.part_elements_max {
                                        return None;
                                    }
                                    let properties = depth == 1
                                        && scopes.namespace(event.name().as_ref()) == Some("xdr")
                                        && event.local_name().as_ref() == "spPr";
                                    if properties {
                                        return Some(super::xml::element(&scopes, event));
                                    }
                                }
                                Err(Fault::TooDeep) => {}
                                Err(Fault::Malformed(_)) => return None,
                            }
                        }
                    }
                    Event::End(_) => {
                        if skipped > 0 {
                            skipped -= 1;
                        } else if depth == 1 {
                            return None;
                        } else {
                            depth -= 1;
                        }
                    }
                    Event::Eof => return None,
                    _ => {}
                }
            }
            Step::Cut | Step::LostChunk | Step::Malformed(_) => return None,
        }
        buffer.clear();
    }
}

/// Finish one subtree [`root_properties_ahead`] started, at the same element bound.
fn collect_ahead(
    reader: &mut Reader<&[u8]>,
    buffer: &mut Vec<u8>,
    scopes: &mut Scopes,
    mut stack: Vec<Node>,
    elements: &mut usize,
) -> Option<Node> {
    let mut skipped = 0_usize;
    loop {
        match step(reader, buffer) {
            Step::Event(event) => {
                let fault = scopes.advance(&event);
                match &event {
                    Event::Start(event) => {
                        if skipped > 0 {
                            skipped += 1;
                        } else {
                            match fault {
                                Ok(()) => {
                                    *elements += 1;
                                    if *elements > vocabulary().render.part_elements_max {
                                        return None;
                                    }
                                    stack.push(super::xml::element(scopes, event));
                                }
                                Err(Fault::TooDeep) => skipped = 1,
                                Err(Fault::Malformed(_)) => return None,
                            }
                        }
                    }
                    Event::Empty(event) => {
                        if skipped == 0 {
                            match fault {
                                Ok(()) => {
                                    *elements += 1;
                                    if *elements > vocabulary().render.part_elements_max {
                                        return None;
                                    }
                                    let node = super::xml::element(scopes, event);
                                    stack.last_mut()?.children.push(node);
                                }
                                Err(Fault::TooDeep) => {}
                                Err(Fault::Malformed(_)) => return None,
                            }
                        }
                    }
                    Event::Text(event) => {
                        if skipped == 0
                            && let Some(node) = stack.last_mut()
                        {
                            node.text.push_str(&event.xml11_content());
                        }
                    }
                    Event::CData(event) => {
                        if skipped == 0
                            && let Some(node) = stack.last_mut()
                        {
                            node.text.push_str(event.as_ref());
                        }
                    }
                    Event::GeneralRef(event) => {
                        if skipped == 0
                            && let (Some(node), Some(character)) =
                                (stack.last_mut(), super::xml::entity(event))
                        {
                            let mut bytes = [0_u8; 4];
                            node.text.push_str(character.encode_utf8(&mut bytes));
                        }
                    }
                    Event::End(_) => {
                        if skipped > 0 {
                            skipped -= 1;
                        } else {
                            let node = stack.pop()?;
                            if let Some(parent) = stack.last_mut() {
                                parent.children.push(node);
                            } else {
                                return Some(node);
                            }
                        }
                    }
                    Event::Eof => return None,
                    _ => {}
                }
            }
            Step::Cut | Step::LostChunk | Step::Malformed(_) => return None,
        }
        buffer.clear();
    }
}

/// Every anchor a drawing part states, and the loss its walk met: a part holding more elements than
/// the element bound is refused whole, a part cut inside a tag is a cut rather than a malformed
/// part, so it answers the anchors it read and no fault, exactly as a part that ends at an element
/// boundary does, and a part holding a chunk that is not valid UTF-8 answers the anchors around the
/// hole and names the hole.
fn anchors(
    xml: &[u8],
    package: &Package<'_>,
    rels: &BTreeMap<String, String>,
    context: &paint::Context<'_>,
    faces: &Faces,
    metrics: &dyn AnchorFrames,
) -> (Vec<Anchor>, Option<super::PartBound>) {
    anchors_within(
        xml,
        package,
        rels,
        context,
        faces,
        metrics,
        vocabulary().render.part_elements_max,
    )
}

/// [`anchors`] with its element bound stated by the caller, so a test proves it without allocating
/// what it exists to prevent.
#[expect(
    clippy::too_many_lines,
    reason = "one streaming walk over a drawing part, with a line for each event it reads"
)]
fn anchors_within(
    xml: &[u8],
    package: &Package<'_>,
    rels: &BTreeMap<String, String>,
    context: &paint::Context<'_>,
    faces: &Faces,
    metrics: &dyn AnchorFrames,
    elements_max: usize,
) -> (Vec<Anchor>, Option<super::PartBound>) {
    let context = context.over_rels(rels);
    let mut state = AnchorState::default();
    let mut bound: Option<super::PartBound> = None;
    let mut alts: Vec<Alternate> = Vec::new();
    let mut reader = Reader::from_reader(xml);
    let mut buffer = Vec::new();
    let mut scopes = Scopes::new();
    let mut elements = 0_usize;
    let mut skipped = 0_usize;
    loop {
        let event = match step(&mut reader, &mut buffer) {
            Step::Event(event) => event,
            Step::Cut => break,
            Step::LostChunk => {
                bound = bound.or(Some(super::PartBound::LostChunk));
                buffer.clear();
                continue;
            }
            Step::Malformed(reason) => {
                return (state.anchors, Some(super::PartBound::Malformed(reason)));
            }
        };
        let fault = scopes.advance(&event);
        match event {
            Event::Start(event) => {
                if skipped > 0 {
                    skipped += 1;
                } else {
                    match fault {
                        Ok(()) => {
                            elements += 1;
                            if elements > elements_max {
                                return (Vec::new(), Some(super::PartBound::Elements));
                            }
                            let properties = root_properties_at(
                                xml,
                                reader.buffer_position(),
                                &scopes,
                                &event,
                                &state,
                                &alts,
                            );
                            start_anchor_element(
                                &scopes, &event, package, rels, &context, faces, metrics,
                                properties, &mut alts, &mut state,
                            );
                        }
                        Err(Fault::TooDeep) => {
                            bound = bound.or(Some(super::PartBound::Depth));
                            skipped = 1;
                        }
                        Err(fault) => {
                            return (state.anchors, Some(super::PartBound::of(&fault)));
                        }
                    }
                }
            }
            Event::Empty(event) => {
                if skipped == 0 {
                    match fault {
                        Ok(()) => {
                            elements += 1;
                            if elements > elements_max {
                                return (Vec::new(), Some(super::PartBound::Elements));
                            }
                            if state.building.is_some() || (alt_active(&alts) && !in_still(&alts)) {
                                stream_probe_empty(&scopes, &event, &mut state);
                            }
                            alternate_element(
                                &scopes, &event, package, rels, &context, faces, metrics,
                                &mut alts, &mut state,
                            );
                        }
                        Err(Fault::TooDeep) => {
                            bound = bound.or(Some(super::PartBound::Depth));
                        }
                        Err(fault) => {
                            return (state.anchors, Some(super::PartBound::of(&fault)));
                        }
                    }
                }
            }
            Event::Text(event) => {
                if skipped == 0 {
                    stream_text(
                        &event.xml11_content(),
                        &event.xml10_content(),
                        &alts,
                        &mut state,
                    );
                }
            }
            Event::CData(event) => {
                if skipped == 0 {
                    stream_text(event.as_ref(), event.as_ref(), &alts, &mut state);
                }
            }
            Event::GeneralRef(event) => {
                if skipped == 0
                    && let Some(character) = super::xml::entity(&event)
                {
                    let mut buffer = [0_u8; 4];
                    let text = character.encode_utf8(&mut buffer);
                    stream_text(text, text, &alts, &mut state);
                }
            }
            Event::End(event) => {
                if skipped > 0 {
                    skipped -= 1;
                } else if end_anchor_element(
                    &event, &mut alts, &mut state, &scopes, package, rels, metrics,
                ) {
                    if state.building.is_some() {
                        stream_probe_close_wrapper(&mut state);
                    }
                } else {
                    for alt in &mut alts {
                        if let Some(depth) = alt.phase.depth_mut() {
                            *depth = depth.saturating_sub(1);
                        }
                    }
                    let active = alt_active(&alts) && !in_still(&alts);
                    let namespace = scopes.namespace(event.name().as_ref());
                    if state.building.is_some() || active {
                        stream_probe_end(
                            namespace,
                            event.local_name().as_ref(),
                            &mut alts,
                            &mut state,
                            package,
                            rels,
                            &context,
                            faces,
                            metrics,
                        );
                    }
                    if active {
                        end_anchor_field(&event, namespace, &mut state);
                    }
                }
            }
            Event::Eof => break,
            _ => {}
        }
        buffer.clear();
    }
    (state.anchors, bound)
}

/// Clear or complete the anchor field one closing element ends.
fn end_anchor_field(event: &BytesEnd<'_>, namespace: Option<&str>, state: &mut AnchorState) {
    let Some(namespace) = namespace else {
        return;
    };
    let in_ns = |expected: &str| namespace == expected;
    match event.local_name().as_ref() {
        "from" if in_ns("xdr") => state.in_from = false,
        "to" if in_ns("xdr") => state.in_to = false,
        "col" | "colOff" | "rowOff" | "cx" | "cy" if in_ns("xdr") => state.field = None,
        name if name == ROW && in_ns("xdr") => state.field = None,
        "twoCellAnchor" | "oneCellAnchor" | "absoluteAnchor" if in_ns("xdr") => {
            if let Some(anchor) = state.anchor.take() {
                state.anchors.push(anchor);
            }
        }
        _ => {}
    }
}

/// Read one text-like event into the subtree being built and the anchor field being read.
fn stream_text(
    building_text: &str,
    anchor_text: &str,
    alts: &[Alternate],
    state: &mut AnchorState,
) {
    if state.building.is_some() {
        stream_probe_text(building_text, state);
    }
    if alt_active(alts) && !in_still(alts) {
        stream_anchor_text(anchor_text, state);
    }
}

/// Append text to the node the streaming probe is building.
fn stream_probe_text(text: &str, state: &mut AnchorState) {
    if let Some(building) = state.building.as_mut()
        && let Some(node) = building.stack.last_mut()
    {
        node.text.push_str(text);
    }
}

/// Read text into the anchor field the streaming walk is reading.
fn stream_anchor_text(text: &str, state: &mut AnchorState) {
    if let (Some(anchor), Some(field)) = (state.anchor.as_mut(), state.field) {
        let value: i64 = text.trim().parse().unwrap_or_default();
        anchor.set(field, value, state.in_from, state.in_to);
    }
}

/// Push a nested alternate's wrapper node onto the subtree the streaming probe is building.
fn stream_probe_wrapper(scopes: &Scopes, event: &BytesStart<'_>, state: &mut AnchorState) {
    if let Some(building) = state.building.as_mut() {
        building.stack.push(super::xml::element(scopes, event));
    }
}

/// Close the nested alternate wrapper node the streaming probe is building.
fn stream_probe_close_wrapper(state: &mut AnchorState) {
    if let Some(building) = state.building.as_mut()
        && building.stack.len() > 1
    {
        let node = building
            .stack
            .pop()
            .expect("the wrapper being built is open");
        if let Some(parent) = building.stack.last_mut() {
            parent.children.push(node);
        }
    }
}

/// Begin the streaming probe of a group, a group's properties, a shape or a picture.
fn stream_probe_start(
    scopes: &Scopes,
    event: &BytesStart<'_>,
    state: &mut AnchorState,
    properties: Option<Node>,
) {
    if let Some(building) = state.building.as_mut() {
        building.stack.push(super::xml::element(scopes, event));
        return;
    }
    if scopes.namespace(event.name().as_ref()) != Some("xdr") {
        return;
    }
    let root = |kind, properties| Building {
        kind,
        stack: vec![super::xml::element(scopes, event)],
        properties,
    };
    match event.local_name().as_ref() {
        "grpSp" => {
            state.groups.push(GroupProbe::default());
            state.group_paint = None;
        }
        "grpSpPr" => state.building = Some(root(BuildingKind::GroupProperties, None)),
        "sp" | "cxnSp" => state.building = Some(root(BuildingKind::Shape, properties)),
        "pic" => state.building = Some(root(BuildingKind::Picture, properties)),
        _ => {}
    }
}

/// Attach a self-closing element to the node the streaming probe is building.
fn stream_probe_empty(scopes: &Scopes, event: &BytesStart<'_>, state: &mut AnchorState) {
    if let Some(building) = state.building.as_mut() {
        if let Some(parent) = building.stack.last_mut() {
            parent.children.push(super::xml::element(scopes, event));
        }
        return;
    }
    if scopes.namespace(event.name().as_ref()) == Some("xdr")
        && event.local_name().as_ref() == "grpSpPr"
    {
        set_group_properties(state, Rc::new(super::xml::element(scopes, event)));
    }
}

/// Close the element the streaming probe is building, or one of its groups.
#[expect(
    clippy::too_many_arguments,
    reason = "one element, its namespace, relationships, context, anchors and streaming state"
)]
fn stream_probe_end(
    namespace: Option<&str>,
    local: &str,
    alts: &mut [Alternate],
    state: &mut AnchorState,
    package: &Package<'_>,
    rels: &BTreeMap<String, String>,
    context: &paint::Context<'_>,
    faces: &Faces,
    metrics: &dyn AnchorFrames,
) {
    let was_building = state.building.is_some();
    if let Some(mut building) = state.building.take() {
        let node = building
            .stack
            .pop()
            .expect("the element being built is open");
        if let Some(parent) = building.stack.last_mut() {
            parent.children.push(node);
            state.building = Some(building);
        } else {
            finish_probe_root(
                building.kind,
                &node,
                alts,
                state,
                package,
                rels,
                context,
                faces,
                metrics,
            );
        }
    }
    if !was_building && namespace == Some("xdr") && local == "grpSp" {
        pop_group(state);
    }
}

/// Judge the completed streaming probe root at its group-resolved frame.
#[expect(
    clippy::too_many_arguments,
    reason = "one probe root, its context, anchors and the branches it decides"
)]
fn finish_probe_root(
    kind: BuildingKind,
    node: &Node,
    alts: &mut [Alternate],
    state: &mut AnchorState,
    package: &Package<'_>,
    rels: &BTreeMap<String, String>,
    context: &paint::Context<'_>,
    faces: &Faces,
    metrics: &dyn AnchorFrames,
) {
    if kind == BuildingKind::GroupProperties {
        let frame = state
            .anchor
            .as_ref()
            .and_then(|anchor| metrics.frame(anchor));
        let mut groups = state.resolved_groups.clone();
        let (group_fill, group_picture) = probe_group_paint(&groups, context, rels);
        let group_context = context.with_group_paint(group_fill.as_ref(), group_picture.as_ref());
        let mut choices = BranchChoices::default();
        resolve_branches(
            node,
            package,
            rels,
            &group_context,
            faces,
            metrics,
            frame,
            &mut groups,
            state.groups.len().saturating_sub(1),
            &mut choices,
        );
        let resolved = Rc::new(resolve_alternates(node, &choices));
        let group_frame = frame.map(|base| {
            shape_box(
                (base.x, base.y, base.width, base.height),
                &groups,
                Some(&resolved),
            )
            .frame
        });
        let picture = state.groups.len() <= vocabulary().render.shape_group_depth_max
            && node_blip_draws(&resolved, group_frame, package, rels);
        set_group_properties(state, resolved);
        if picture
            && let Some(index) = alts
                .iter()
                .rposition(|alt| matches!(alt.phase, AltPhase::Reading(..)))
        {
            alts[index].understood = true;
        }
        return;
    }
    let frame = state
        .anchor
        .as_ref()
        .and_then(|anchor| metrics.frame(anchor));
    let depth = state.groups.len();
    let (group_fill, group_picture) = probe_group_paint(&state.resolved_groups, context, rels);
    let group_context = context.with_group_paint(group_fill.as_ref(), group_picture.as_ref());
    let mut choices = BranchChoices::default();
    let draws = depth <= vocabulary().render.shape_group_depth_max
        && match kind {
            BuildingKind::Shape => shape_node_draws(
                node,
                frame,
                &state.resolved_groups,
                package,
                rels,
                &group_context,
                faces,
                metrics,
                depth,
                &mut choices,
            ),
            BuildingKind::Picture => picture_node_draws(
                node,
                frame,
                &state.resolved_groups,
                package,
                rels,
                &group_context,
                faces,
                metrics,
                depth,
                &mut choices,
            ),
            BuildingKind::GroupProperties => unreachable!("a group's properties are handled above"),
        };
    if draws
        && let Some(index) = alts
            .iter()
            .rposition(|alt| matches!(alt.phase, AltPhase::Reading(..)))
    {
        alts[index].understood = true;
    }
}

/// Handle one opening element in the streaming anchor walk.
#[expect(
    clippy::too_many_arguments,
    reason = "one element, its namespace, relationships, context and streaming state"
)]
fn start_anchor_element(
    scopes: &Scopes,
    event: &BytesStart<'_>,
    package: &Package<'_>,
    rels: &BTreeMap<String, String>,
    context: &paint::Context<'_>,
    faces: &Faces,
    metrics: &dyn AnchorFrames,
    properties: Option<Node>,
    alts: &mut Vec<Alternate>,
    state: &mut AnchorState,
) {
    let namespace = scopes.namespace(event.name().as_ref());
    let name = event.local_name();
    let local = name.as_ref();
    let is_mc = namespace == Some("mc");
    if is_mc && local == "AlternateContent" {
        for alt in alts.iter_mut() {
            if let Some(depth) = alt.phase.depth_mut() {
                *depth += 1;
            }
        }
        alts.push(Alternate::new(
            state.anchors.len(),
            state.anchor.clone(),
            state.field,
            state.in_from,
            state.in_to,
            state.building.as_ref().map(|building| building.kind),
        ));
        if state.building.is_some() {
            stream_probe_wrapper(scopes, event, state);
        }
        return;
    }
    if is_mc
        && matches!(local, "Choice" | "Fallback")
        && let Some(top) = alts.len().checked_sub(1)
        && alts[top].phase == AltPhase::Outside
    {
        for outer in &mut alts[..top] {
            if let Some(depth) = outer.phase.depth_mut() {
                *depth += 1;
            }
        }
        let branch = if local == "Choice" {
            Branch::Choice
        } else {
            Branch::Fallback
        };
        let (_, tail) = alts.split_at_mut(top);
        begin_branch(&mut tail[0], branch, state, package);
        if state.building.is_some() {
            stream_probe_wrapper(scopes, event, state);
        }
        return;
    }
    for alt in alts.iter_mut() {
        if let Some(depth) = alt.phase.depth_mut() {
            *depth += 1;
        }
    }
    if state.building.is_some() || (alt_active(alts) && !in_still(alts)) {
        stream_probe_start(scopes, event, state, properties);
    }
    alternate_element(
        scopes, event, package, rels, context, faces, metrics, alts, state,
    );
}

/// Handle one opening or empty element that is content of the current alternate branch, or of the
/// drawing part itself when no alternate is open.
#[expect(
    clippy::too_many_arguments,
    reason = "one element, its namespace, relationships, context and streaming state"
)]
fn alternate_element(
    scopes: &Scopes,
    event: &BytesStart<'_>,
    package: &Package<'_>,
    rels: &BTreeMap<String, String>,
    context: &paint::Context<'_>,
    faces: &Faces,
    metrics: &dyn AnchorFrames,
    alts: &mut [Alternate],
    state: &mut AnchorState,
) {
    if !alt_active(alts) {
        return;
    }
    let namespace = scopes.namespace(event.name().as_ref());
    let name = event.local_name();
    let local = name.as_ref();
    if let Some(index) = alts
        .iter()
        .position(|alt| matches!(alt.phase, AltPhase::Still(_)))
    {
        if index + 1 == alts.len() {
            if namespace == Some("a")
                && local == "blip"
                && let Some(id) = attr(scopes, event, "r:embed")
            {
                alts[index].fallback_blip.get_or_insert(id);
            } else if local == "svgBlip"
                && let Some(id) = attr(scopes, event, "r:embed")
            {
                alts[index].fallback_svg.get_or_insert(id);
            }
        }
        return;
    }
    let reading = alts
        .iter()
        .rposition(|alt| matches!(alt.phase, AltPhase::Reading(..)));
    if let Some(index) = reading {
        let anchor_frame = state
            .anchor
            .as_ref()
            .and_then(|anchor| metrics.frame(anchor));
        let enclosing = state.building.as_ref().map(|building| building.kind);
        let frame = match enclosing {
            Some(BuildingKind::Picture) => building_picture_frame(state, metrics),
            Some(BuildingKind::Shape) => building_shape_frame(state, metrics),
            _ => anchor_frame,
        };
        let within_depth = state.groups.len() <= vocabulary().render.shape_group_depth_max;
        let nested = alts[index].building.is_some();
        let understood_records = enclosing.is_none() || nested;
        let still_records = match enclosing {
            None | Some(BuildingKind::Picture) => true,
            Some(_) => nested,
        };
        let understood = understood_records && within_depth && {
            let (group_fill, group_picture) = state_group_paint(state, context, rels);
            let group_context = context.with_group_paint(group_fill, group_picture);
            event_understood(scopes, event, package, rels, &group_context, faces, frame)
        };
        let still_markup = still_markup_element(namespace, local);
        let picture_fill = understood
            && matches!(enclosing, Some(BuildingKind::Picture))
            && building_stack_has(state, "xdr:blipFill")
            && ((namespace == Some("a") && local == "blip")
                || (local == "svgBlip" && building_stack_has(state, "a:blip")));
        let fallback_blip = (namespace == Some("a") && local == "blip")
            .then(|| attr(scopes, event, "r:embed"))
            .flatten();
        let fallback_svg = (local == "svgBlip")
            .then(|| attr(scopes, event, "r:embed"))
            .flatten();
        let alt = &mut alts[index];
        if understood && !still_markup {
            alt.understood = true;
        }
        alt.picture_fill |= picture_fill;
        if still_records {
            alt.need_fallback_still |= still_markup;
            alt.still_markup_choice |= still_markup && within_depth;
            if let Some(id) = fallback_blip {
                if matches!(alt.phase, AltPhase::Reading(Branch::Fallback, _)) {
                    alt.fallback_blip.get_or_insert(id.clone());
                }
                alt.own_embed.get_or_insert(id);
            } else if namespace == Some("am3d")
                && local == "blip"
                && let Some(id) = attr(scopes, event, "r:embed")
            {
                alt.own_poster.get_or_insert(id);
            }
            if let Some(id) = fallback_svg {
                if matches!(alt.phase, AltPhase::Reading(Branch::Fallback, _)) {
                    alt.fallback_svg.get_or_insert(id.clone());
                }
                alt.own_svg.get_or_insert(id);
            }
        }
    }
    anchor_element(
        scopes,
        event,
        &mut state.anchor,
        &mut state.field,
        &mut state.in_from,
        &mut state.in_to,
    );
}

/// Close one `mc:Choice`, `mc:Fallback` or `mc:AlternateContent` element in the streaming walk.
/// Answers whether the element closed a branch or an alternate.
fn end_anchor_element(
    event: &BytesEnd<'_>,
    alts: &mut Vec<Alternate>,
    state: &mut AnchorState,
    scopes: &Scopes,
    package: &Package<'_>,
    rels: &BTreeMap<String, String>,
    metrics: &dyn AnchorFrames,
) -> bool {
    if scopes.namespace(event.name().as_ref()) != Some("mc") {
        return false;
    }
    let name = event.local_name();
    let local = name.as_ref();
    let Some(top) = alts.len().checked_sub(1) else {
        return false;
    };
    if local == "AlternateContent" {
        if alts[top].phase != AltPhase::Outside {
            let (_, tail) = alts.split_at_mut(top);
            finish_branch(&mut tail[0], state, package, rels, metrics);
        }
        for outer in &mut alts[..top] {
            if let Some(depth) = outer.phase.depth_mut() {
                *depth = depth.saturating_sub(1);
            }
        }
        let mut alt = alts.pop().expect("the alternate at the top is open");
        let mut nested_understood = alt.understood || alt.chosen_still;
        let mut nested_still = alt.chosen_still;
        if !alt.decided {
            let choice = alt
                .deferred_choice
                .take()
                .or_else(|| alt.last_choice.take());
            if let Some(choice) = choice {
                nested_understood = choice.understood || choice.still_markup;
                nested_still = choice.still_markup;
                alt_reapply(alt.anchors_len, choice, state);
            }
        }
        let picture = matches!(alt.building, Some(BuildingKind::Picture));
        let propagates = match alt.building {
            Some(BuildingKind::Shape | BuildingKind::GroupProperties) => false,
            Some(BuildingKind::Picture) => {
                building_picture_frame(state, metrics).is_some_and(super::page::Frame::draws)
            }
            None => true,
        };
        if propagates
            && let Some(outer) = alts.last_mut()
            && matches!(outer.phase, AltPhase::Reading(..))
        {
            if picture {
                if alt.picture_fill || nested_still {
                    outer.understood = true;
                }
                outer.picture_fill |= alt.picture_fill;
            } else if nested_understood {
                outer.understood = true;
            }
            if nested_still {
                outer.nested_still = true;
            }
        }
        return true;
    }
    let ends_branch = match alts[top].phase {
        AltPhase::Reading(branch, 1) | AltPhase::Skipping(branch, 1) => local == branch.tag(),
        AltPhase::Still(1) => local == "Fallback",
        _ => false,
    };
    if !ends_branch {
        return false;
    }
    let (head, tail) = alts.split_at_mut(top);
    finish_branch(&mut tail[0], state, package, rels, metrics);
    for outer in head {
        if let Some(depth) = outer.phase.depth_mut() {
            *depth = depth.saturating_sub(1);
        }
    }
    true
}

/// The branch of an `mc:AlternateContent` being read.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Branch {
    Choice,
    Fallback,
}

impl Branch {
    /// The local name of the branch's element.
    fn tag(self) -> &'static str {
        match self {
            Self::Choice => "Choice",
            Self::Fallback => "Fallback",
        }
    }
}

/// The branch an `mc:AlternateContent` is reading while a drawing part is streamed.
#[derive(Clone, Copy, PartialEq, Eq)]
enum AltPhase {
    /// Between the alternate's branches, or after them.
    Outside,
    /// Reading a tentative `mc:Choice` or the `mc:Fallback` because no choice was understood.
    Reading(Branch, usize),
    /// Scanning the `mc:Fallback` for the still picture of a chosen model or ink drawing.
    Still(usize),
    /// Skipping a branch this alternate does not read, until that branch's own closing tag.
    Skipping(Branch, usize),
}

impl AltPhase {
    /// The depth of an open branch, or `None` between branches.
    fn depth_mut(&mut self) -> Option<&mut usize> {
        match self {
            Self::Reading(_, depth) | Self::Still(depth) | Self::Skipping(_, depth) => Some(depth),
            Self::Outside => None,
        }
    }
}

/// The parser state produced by a rejected choice of an alternate.
#[expect(
    clippy::struct_excessive_bools,
    reason = "each flag is one independent fact about the saved choice state"
)]
struct LastChoice {
    anchors: Vec<Anchor>,
    anchor: Option<Anchor>,
    field: Option<AnchorField>,
    in_from: bool,
    in_to: bool,
    understood: bool,
    picture_fill: bool,
    still_markup: bool,
}

/// One open `mc:AlternateContent` while its branches are streamed.
#[expect(
    clippy::struct_excessive_bools,
    reason = "each flag is one independent fact about the branch being read"
)]
struct Alternate {
    anchors_len: usize,
    anchor: Option<Anchor>,
    field: Option<AnchorField>,
    in_from: bool,
    in_to: bool,
    /// The probe root being built when this alternate opened, if any.
    building: Option<BuildingKind>,
    phase: AltPhase,
    understood: bool,
    /// A decodable picture fill was read inside a picture's `xdr:blipFill`.
    picture_fill: bool,
    decided: bool,
    chosen_still: bool,
    nested_still: bool,
    need_fallback_still: bool,
    still_markup_choice: bool,
    deferred_choice: Option<LastChoice>,
    later_choice: Option<LastChoice>,
    fallback_blip: Option<String>,
    fallback_svg: Option<String>,
    own_embed: Option<String>,
    own_svg: Option<String>,
    own_poster: Option<String>,
    refused_mark: usize,
    last_choice: Option<LastChoice>,
}

impl Alternate {
    /// An alternate opened at `anchors_len`, with the parser state its branches start from.
    fn new(
        anchors_len: usize,
        anchor: Option<Anchor>,
        field: Option<AnchorField>,
        in_from: bool,
        in_to: bool,
        building: Option<BuildingKind>,
    ) -> Self {
        Self {
            anchors_len,
            anchor,
            field,
            in_from,
            in_to,
            building,
            phase: AltPhase::Outside,
            understood: false,
            picture_fill: false,
            decided: false,
            chosen_still: false,
            nested_still: false,
            need_fallback_still: false,
            still_markup_choice: false,
            deferred_choice: None,
            later_choice: None,
            fallback_blip: None,
            fallback_svg: None,
            own_embed: None,
            own_svg: None,
            own_poster: None,
            refused_mark: 0,
            last_choice: None,
        }
    }
}

/// Begin reading one branch of an alternate, or skip it when another branch was already chosen.
fn begin_branch(
    alt: &mut Alternate,
    branch: Branch,
    state: &mut AnchorState,
    package: &Package<'_>,
) {
    match branch {
        Branch::Choice => {
            if alt.decided {
                alt.phase = AltPhase::Skipping(Branch::Choice, 1);
            } else {
                alt_restore(alt, state);
                alt.phase = AltPhase::Reading(Branch::Choice, 1);
                alt.understood = false;
                alt.picture_fill = false;
                alt.need_fallback_still = false;
                alt.still_markup_choice = false;
                alt.nested_still = false;
                alt.fallback_blip = None;
                alt.fallback_svg = None;
                alt.own_embed = None;
                alt.own_svg = None;
                alt.own_poster = None;
                alt.refused_mark = package.refused_mark();
                if alt.deferred_choice.is_none() {
                    alt.last_choice = None;
                }
            }
        }
        Branch::Fallback => {
            if alt.decided {
                alt.phase = if alt.need_fallback_still && alt.fallback_blip.is_none() {
                    AltPhase::Still(1)
                } else {
                    AltPhase::Skipping(Branch::Fallback, 1)
                };
            } else {
                alt_restore(alt, state);
                alt.phase = AltPhase::Reading(Branch::Fallback, 1);
                alt.decided = alt.deferred_choice.is_none();
                alt.understood = false;
                alt.picture_fill = false;
                alt.need_fallback_still = false;
                alt.still_markup_choice = false;
                alt.nested_still = false;
                alt.fallback_blip = None;
                alt.fallback_svg = None;
                alt.own_embed = None;
                alt.own_svg = None;
                alt.own_poster = None;
                alt.refused_mark = package.refused_mark();
            }
        }
    }
}

/// Finish the branch an alternate is reading, keeping a rejected choice's state as the last one.
fn finish_branch(
    alt: &mut Alternate,
    state: &mut AnchorState,
    package: &Package<'_>,
    rels: &BTreeMap<String, String>,
    metrics: &dyn AnchorFrames,
) {
    match alt.phase {
        AltPhase::Reading(Branch::Choice, _) => {
            let has_frame = state_frame_draws(state, alt.anchors_len, metrics);
            let still = alt.still_markup_choice || alt.nested_still;
            let own_still = !alt.still_markup_choice || alt_own_still(alt, package, rels);
            let understood = alt.understood;
            let draws = has_frame && (understood || (alt.still_markup_choice && own_still));
            let choice = || LastChoice {
                anchors: state.anchors[alt.anchors_len..].to_vec(),
                anchor: state.anchor.clone(),
                field: state.field,
                in_from: state.in_from,
                in_to: state.in_to,
                understood,
                picture_fill: alt.picture_fill,
                still_markup: still,
            };
            if alt.deferred_choice.is_none() {
                if draws {
                    alt.decided = true;
                    alt.chosen_still = still;
                    alt.need_fallback_still |= still;
                } else if has_frame && alt.still_markup_choice {
                    alt.deferred_choice = Some(choice());
                    package.refused_restore(alt.refused_mark);
                    alt_restore(alt, state);
                } else {
                    alt.last_choice = Some(choice());
                    package.refused_restore(alt.refused_mark);
                    alt_restore(alt, state);
                }
            } else {
                if draws && alt.later_choice.is_none() {
                    alt.later_choice = Some(choice());
                }
                package.refused_restore(alt.refused_mark);
                alt_restore(alt, state);
            }
            alt.phase = AltPhase::Outside;
        }
        AltPhase::Reading(Branch::Fallback, _) => {
            let has_frame = state_frame_draws(state, alt.anchors_len, metrics);
            let own_still = alt.still_markup_choice && alt_own_still(alt, package, rels);
            let fallback_draws = has_frame && (alt.understood || own_still);
            let still = alt.still_markup_choice || alt.nested_still;
            if alt.deferred_choice.is_some() {
                let drawable = |id: Option<&str>| {
                    id.and_then(|id| rels.get(id))
                        .is_some_and(|part| package.picture_drawable(part))
                };
                let fallback_picture =
                    drawable(alt.fallback_blip.as_deref()) || drawable(alt.fallback_svg.as_deref());
                if fallback_picture || !fallback_draws {
                    package.refused_restore(alt.refused_mark);
                    if let Some(choice) = alt.deferred_choice.take() {
                        apply_choice(alt, state, choice, package, rels);
                    }
                } else if let Some(choice) = alt.later_choice.take() {
                    package.refused_restore(alt.refused_mark);
                    apply_choice(alt, state, choice, package, rels);
                } else {
                    alt.chosen_still = still;
                }
                alt.deferred_choice = None;
                alt.later_choice = None;
            } else {
                alt.chosen_still = still;
            }
            alt.decided = true;
            alt.phase = AltPhase::Outside;
        }
        AltPhase::Still(_) => {
            if alt.fallback_blip.is_some() || alt.fallback_svg.is_some() {
                state_set_still(
                    state,
                    alt.fallback_blip.take(),
                    alt.fallback_svg.take(),
                    package,
                    rels,
                );
            }
            alt.phase = AltPhase::Outside;
        }
        AltPhase::Skipping(..) => alt.phase = AltPhase::Outside,
        AltPhase::Outside => {}
    }
}

/// Restore a choice's parser state, naming its still markup loss when it is one.
fn apply_choice(
    alt: &mut Alternate,
    state: &mut AnchorState,
    choice: LastChoice,
    package: &Package<'_>,
    rels: &BTreeMap<String, String>,
) {
    let understood = choice.understood;
    let picture_fill = choice.picture_fill;
    let still = choice.still_markup;
    alt_reapply(alt.anchors_len, choice, state);
    alt.understood = understood;
    alt.picture_fill = picture_fill;
    alt.chosen_still = still;
    if alt.fallback_blip.is_some() || alt.fallback_svg.is_some() {
        state_set_still(
            state,
            alt.fallback_blip.take(),
            alt.fallback_svg.take(),
            package,
            rels,
        );
    }
}

/// Whether the state produced by a branch states a positive, finite anchor frame.
fn state_frame_draws(state: &AnchorState, anchors_len: usize, metrics: &dyn AnchorFrames) -> bool {
    state.anchors[anchors_len..]
        .iter()
        .any(|anchor| frame_draws(metrics.frame(anchor)))
        || state
            .anchor
            .as_ref()
            .is_some_and(|anchor| frame_draws(metrics.frame(anchor)))
}

/// Whether a still-markup branch states a decodable still picture of its own.
fn alt_own_still(alt: &Alternate, package: &Package<'_>, rels: &BTreeMap<String, String>) -> bool {
    let drawable = |id: Option<&str>| {
        id.and_then(|id| rels.get(id))
            .is_some_and(|part| package.picture_drawable(part))
    };
    drawable(alt.own_embed.as_deref())
        || drawable(alt.own_svg.as_deref())
        || drawable(alt.own_poster.as_deref())
}

/// Put a fallback still picture on the anchor when its own still cannot be decoded.
fn state_set_still(
    state: &mut AnchorState,
    embed: Option<String>,
    svg: Option<String>,
    package: &Package<'_>,
    rels: &BTreeMap<String, String>,
) {
    let drawable = |id: Option<&str>| {
        id.and_then(|id| rels.get(id))
            .is_some_and(|part| package.picture_drawable(part))
    };
    let current = state.anchor.as_ref().or_else(|| state.anchors.last());
    let current_draws = current.is_some_and(|anchor| {
        drawable(anchor.embed.as_deref()) || drawable(anchor.svg_embed.as_deref())
    });
    if current_draws {
        return;
    }
    if let Some(anchor) = state.anchor.as_mut() {
        anchor.embed = embed;
        anchor.svg_embed = svg;
    } else if let Some(last) = state.anchors.last_mut() {
        last.embed = embed;
        last.svg_embed = svg;
    }
}

/// Put the parser state back to where an alternate's `mc:Choice` began.
fn alt_restore(alt: &Alternate, state: &mut AnchorState) {
    state.anchors.truncate(alt.anchors_len);
    state.anchor.clone_from(&alt.anchor);
    state.field = alt.field;
    state.in_from = alt.in_from;
    state.in_to = alt.in_to;
}

/// Put back the parser state the last rejected choice produced when no branch was understood.
fn alt_reapply(anchors_len: usize, choice: LastChoice, state: &mut AnchorState) {
    state.anchors.truncate(anchors_len);
    state.anchors.extend(choice.anchors);
    state.anchor = choice.anchor;
    state.field = choice.field;
    state.in_from = choice.in_from;
    state.in_to = choice.in_to;
}

/// Whether every open alternate is reading a branch the engine draws.
fn alt_active(alts: &[Alternate]) -> bool {
    alts.iter()
        .all(|alt| matches!(alt.phase, AltPhase::Reading(..) | AltPhase::Still(_)))
}

/// Whether any open alternate is scanning a fallback for a still picture.
fn in_still(alts: &[Alternate]) -> bool {
    alts.iter()
        .any(|alt| matches!(alt.phase, AltPhase::Still(_)))
}

/// Whether the element `event` is content the engine understands for choosing an alternate branch.
fn event_understood(
    scopes: &Scopes,
    event: &BytesStart<'_>,
    package: &Package<'_>,
    rels: &BTreeMap<String, String>,
    context: &paint::Context<'_>,
    faces: &Faces,
    frame: Option<page::Frame>,
) -> bool {
    let name = event.local_name();
    let local = name.as_ref();
    if local == "svgBlip" {
        return frame_draws(frame)
            && attr(scopes, event, "r:embed")
                .and_then(|id| rels.get(&id))
                .is_some_and(|part| package.picture_drawable(part));
    }
    let Some(namespace) = scopes.namespace(event.name().as_ref()) else {
        return false;
    };
    if matches!(namespace, "a" | "am3d") && local == "blip" {
        return frame_draws(frame)
            && attr(scopes, event, "r:embed")
                .and_then(|id| rels.get(&id))
                .is_some_and(|part| package.picture_drawable(part));
    }
    if namespace == "a" && matches!(local, "solidFill" | "gradFill") {
        return frame_draws(frame);
    }
    if namespace == "a" && local == "grpFill" {
        return frame_draws(frame)
            && (context
                .group_fill
                .as_ref()
                .is_some_and(|fill| !matches!(fill, Fill::None))
                || context
                    .group_picture
                    .is_some_and(|picture| picture_fill_drawable(package, picture)));
    }
    if namespace == "a" && matches!(local, "fillRef" | "lnRef" | "effectRef" | "fontRef") {
        return attr(scopes, event, "idx").is_none_or(|value| value.trim() != "0");
    }
    let (chart, diagram) = match (namespace, local) {
        ("c" | "cx", "chart") => (rel_id(scopes, event), None),
        ("dgm", "relIds") => (None, attr(scopes, event, "r:dm")),
        _ => (None, None),
    };
    understood_element(
        Some(namespace),
        local,
        package,
        rels,
        context,
        faces,
        frame,
        chart.as_deref(),
        diagram.as_deref(),
    )
}

/// Whether the element `(namespace, local)` with its relationship ids is content the engine
/// understands for choosing an alternate branch, shared by the streaming and tree readers.
#[expect(
    clippy::too_many_arguments,
    reason = "one element's namespace, ids and reading context"
)]
fn understood_element(
    namespace: Option<&str>,
    local: &str,
    package: &Package<'_>,
    rels: &BTreeMap<String, String>,
    context: &paint::Context<'_>,
    faces: &Faces,
    frame: Option<page::Frame>,
    chart: Option<&str>,
    diagram: Option<&str>,
) -> bool {
    if !frame_draws(frame) {
        return false;
    }
    match (namespace, local) {
        (Some("c" | "cx"), "chart") => super::chart::drawable(
            package,
            super::graphic::resolved(rels, chart),
            context,
            frame,
            faces,
        ),
        (Some("dgm"), "relIds") => super::diagram::drawable(
            package,
            super::graphic::resolved(rels, diagram),
            context,
            frame,
            faces,
        ),
        _ => false,
    }
}

/// Note one anchor element, read in the namespace `scopes` states for it, by the rule
/// [`crate::names`] states.
#[expect(clippy::too_many_lines, reason = "one reader over the anchor elements")]
fn anchor_element(
    scopes: &Scopes,
    event: &BytesStart<'_>,
    anchor: &mut Option<Anchor>,
    field: &mut Option<AnchorField>,
    in_from: &mut bool,
    in_to: &mut bool,
) {
    if event.local_name().as_ref() == "svgBlip" {
        if let (Some(anchor), Some(embed)) = (anchor.as_mut(), attr(scopes, event, "r:embed")) {
            anchor.svg_embed = Some(embed);
        }
        return;
    }
    let Some(namespace) = scopes.namespace(event.name().as_ref()) else {
        return;
    };
    // The element is in the namespace `expected` means.
    let in_ns = |expected: &str| namespace == expected;
    match event.local_name().as_ref() {
        "twoCellAnchor" | "oneCellAnchor" | "absoluteAnchor" if in_ns("xdr") => {
            *anchor = Some(Anchor::default());
        }
        "from" if in_ns("xdr") => *in_from = true,
        "to" if in_ns("xdr") => *in_to = true,
        "col" if in_ns("xdr") => *field = Some(AnchorField::Column),
        "colOff" if in_ns("xdr") => *field = Some(AnchorField::ColumnOff),
        name if name == ROW && in_ns("xdr") => *field = Some(AnchorField::Row),
        "rowOff" if in_ns("xdr") => *field = Some(AnchorField::RowOff),
        "cx" if in_ns("xdr") => *field = Some(AnchorField::Width),
        "cy" if in_ns("xdr") => *field = Some(AnchorField::Height),
        "ext" if in_ns("xdr") => {
            if let Some(anchor) = anchor.as_mut() {
                if let Some(cx) =
                    attr(scopes, event, "cx").and_then(|value| value.trim().parse().ok())
                {
                    anchor.set(AnchorField::Width, cx, false, false);
                }
                if let Some(cy) =
                    attr(scopes, event, "cy").and_then(|value| value.trim().parse().ok())
                {
                    anchor.set(AnchorField::Height, cy, false, false);
                }
            }
        }
        "pos" if in_ns("xdr") => {
            if let Some(anchor) = anchor.as_mut() {
                if let Some(x) =
                    attr(scopes, event, "x").and_then(|value| value.trim().parse().ok())
                {
                    anchor.set(AnchorField::ColumnOff, x, true, false);
                }
                if let Some(y) =
                    attr(scopes, event, "y").and_then(|value| value.trim().parse().ok())
                {
                    anchor.set(AnchorField::RowOff, y, true, false);
                }
            }
        }
        "cNvPr" if in_ns("xdr") => {
            // The anchor's first shape id is the one a worksheet's `<oleObject>` names.
            if let Some(anchor) = anchor.as_mut()
                && anchor.shape_id.is_none()
                && let Some(id) = attr(scopes, event, "id")
            {
                anchor.shape_id = id.trim().parse().ok();
            }
        }
        "xfrm" if in_ns("a") => {
            if let (Some(anchor), Some(value)) = (anchor.as_mut(), attr(scopes, event, "rot"))
                && let Some(value) = parsed(&value)
            {
                anchor.rotation_deg = value / ROTATION_UNITS;
            }
        }
        "blip" if in_ns("a") => {
            if let (Some(anchor), Some(embed)) = (anchor.as_mut(), attr(scopes, event, "r:embed")) {
                anchor.embed = Some(embed);
            }
        }
        "blip" if in_ns("am3d") => {
            if let (Some(anchor), Some(poster)) = (anchor.as_mut(), attr(scopes, event, "r:embed"))
            {
                anchor.poster = Some(poster);
            }
        }
        "chart" if in_ns("c") => {
            if let Some(anchor) = anchor.as_mut()
                && let Some(id) = rel_id(scopes, event)
            {
                anchor.chart = Some(id);
            }
        }
        "chart" if in_ns("cx") => {
            if let Some(anchor) = anchor.as_mut()
                && anchor.chart.is_none()
                && let Some(id) = rel_id(scopes, event)
            {
                anchor.chart = Some(id);
            }
        }
        "relIds" if in_ns("dgm") => {
            if let Some(anchor) = anchor.as_mut()
                && let Some(id) = attr(scopes, event, "r:dm")
            {
                anchor.diagram = Some(id);
            }
        }
        "model3d" if in_ns("am3d") => {
            if let Some(anchor) = anchor.as_mut() {
                anchor.model = true;
                anchor.model_part = attr(scopes, event, "r:embed");
            }
        }
        "ink" if in_ns("aink") || in_ns("o") => {
            if let Some(anchor) = anchor.as_mut() {
                anchor.ink = true;
                anchor.ink_part = attr(scopes, event, "r:embed").or_else(|| rel_id(scopes, event));
            }
        }
        "contentPart" if in_ns("p") => {
            if let Some(anchor) = anchor.as_mut() {
                anchor.ink = true;
                anchor.ink_part = rel_id(scopes, event);
            }
        }
        "media" if in_ns("p14") => {
            if let Some(anchor) = anchor.as_mut() {
                anchor.media_frame = true;
                anchor.media_part = attr(scopes, event, "r:embed");
            }
        }
        "oleObj" if in_ns("p") => {
            if let Some(anchor) = anchor.as_mut() {
                anchor.object = rel_id(scopes, event);
                anchor.object_kind = attr(scopes, event, "progId")
                    .map(|kind| kind.trim().to_string())
                    .filter(|kind| !kind.is_empty());
            }
        }
        "OLEObject" if in_ns("o") => {
            if let Some(anchor) = anchor.as_mut() {
                anchor.object = rel_id(scopes, event);
                anchor.object_kind = attr(scopes, event, "ProgID")
                    .map(|kind| kind.trim().to_string())
                    .filter(|kind| !kind.is_empty());
            }
        }
        "videoFile" | "audioFile" if in_ns("a") => {
            if let Some(anchor) = anchor.as_mut() {
                anchor.links = true;
                if let Some(id) = attr(scopes, event, "r:link") {
                    anchor.linked = Some(id);
                }
            }
        }
        "graphicData" if in_ns("a") => {
            if let Some(anchor) = anchor.as_mut() {
                anchor.uri = attr(scopes, event, "uri");
            }
        }
        _ => {}
    }
}

impl Anchor {
    /// The link this anchor states, in the three states every family shares.
    fn link(&self) -> super::frame::Linked<'_> {
        match (self.links, self.linked.as_deref()) {
            (false, _) => super::frame::Linked::None,
            (true, Some(id)) => super::frame::Linked::Named(id),
            (true, None) => super::frame::Linked::Unnamed,
        }
    }

    /// One field's value, in the half of the anchor it was read in. A column is held inside the
    /// grid's columns and a row inside its rows, each by its own last one.
    fn set(&mut self, field: AnchorField, value: i64, from: bool, to: bool) {
        let number = u32::try_from(value).unwrap_or_default();
        let column = number.min(GRID_COLUMNS - 1);
        let row = number.min(GRID_ROWS - 1);
        match (field, from, to) {
            (AnchorField::Column, true, _) => self.first_column = column,
            (AnchorField::ColumnOff, true, _) => self.column_off = value,
            (AnchorField::Row, true, _) => self.first_row = row,
            (AnchorField::RowOff, true, _) => self.row_off = value,
            (AnchorField::Column, _, true) => self.last_column = Some(column),
            (AnchorField::ColumnOff, _, true) => self.last_column_off = value,
            (AnchorField::Row, _, true) => self.last_row = Some(row),
            (AnchorField::RowOff, _, true) => self.last_row_off = value,
            (AnchorField::Width, _, _) => self.width = emu(value),
            (AnchorField::Height, _, _) => self.height = emu(value),
            _ => {}
        }
    }
}

/// The frame an anchor's content is probed at: the one the page draws it at.
trait AnchorFrames {
    fn frame(&self, anchor: &Anchor) -> Option<page::Frame>;
}

/// Whether a probed frame has a positive, finite extent the page draws in.
fn frame_draws(frame: Option<page::Frame>) -> bool {
    frame.is_some_and(page::Frame::draws)
}

/// A worksheet's own column and row sizes and page scale, read just far enough to give an anchor
/// the frame the sheet will draw it in before the sheet itself is parsed.
struct SheetMetrics {
    columns: Vec<ColumnSpan>,
    rows: HashMap<u32, RowSpan>,
    default_column_width: f64,
    default_row_height: f64,
    scale: f64,
    column_offsets: std::cell::RefCell<Vec<f64>>,
    row_offsets: std::cell::RefCell<Vec<f64>>,
}

impl Default for SheetMetrics {
    fn default() -> Self {
        Self {
            columns: Vec::new(),
            rows: HashMap::new(),
            default_column_width: default_column_width(),
            default_row_height: default_row_height(),
            scale: 1.0,
            column_offsets: std::cell::RefCell::new(vec![0.0]),
            row_offsets: std::cell::RefCell::new(vec![0.0, 0.0]),
        }
    }
}

impl SheetMetrics {
    /// The sizes and page scale the worksheet part `target` states.
    fn read(package: &Package<'_>, target: &str) -> Self {
        let mut metrics = Self::default();
        let Some(xml) = package.part(target) else {
            return metrics;
        };
        let mut settings = Settings::default();
        let mut in_columns = false;
        let mut data = false;
        let mut row = 0_u32;
        let mut reader = Reader::from_reader(xml);
        let mut buffer = Vec::new();
        let mut scopes = Scopes::new();
        while let Step::Event(event) = step(&mut reader, &mut buffer) {
            if let Err(fault) = scopes.advance(&event) {
                package.faulted(target, &fault);
                break;
            }
            match event {
                Event::Start(event) | Event::Empty(event) => {
                    metrics.read_element(
                        &scopes,
                        &event,
                        &mut settings,
                        &mut in_columns,
                        &mut data,
                        &mut row,
                    );
                }
                Event::End(event) => {
                    if scopes.namespace(event.name().as_ref()) == Some("spreadsheetml")
                        && event.local_name().as_ref() == "cols"
                    {
                        in_columns = false;
                    }
                }
                Event::Eof => break,
                _ => {}
            }
            buffer.clear();
        }
        metrics.default_column_width = settings
            .default_column_width
            .unwrap_or_else(default_column_width);
        metrics.default_row_height = settings
            .default_row_height
            .unwrap_or_else(default_row_height);
        metrics.scale = settings.scale;
        metrics
    }

    /// Read one worksheet element that states column or row geometry.
    fn read_element(
        &mut self,
        scopes: &Scopes,
        event: &BytesStart<'_>,
        settings: &mut Settings,
        in_columns: &mut bool,
        data: &mut bool,
        row: &mut u32,
    ) {
        settings.read(event, scopes);
        if !stated(scopes, event.name().as_ref(), "spreadsheetml") {
            return;
        }
        match event.local_name().as_ref() {
            "cols" if !*data => *in_columns = true,
            "col" if *in_columns && !*data => {
                if let Some(span) = column_span(scopes, event) {
                    self.columns.push(span);
                }
            }
            "sheetData" => *data = true,
            "row" => {
                let (number, span) = row_span(scopes, event, *row);
                *row = number;
                self.rows.insert(number, span);
            }
            _ => {}
        }
    }

    fn column_width(&self, column: u32) -> f64 {
        let width = self
            .columns
            .iter()
            .rev()
            .find(|span| span.min <= column && column <= span.max)
            .map_or(self.default_column_width, |span| {
                if span.hidden {
                    0.0
                } else {
                    span.width_pt.unwrap_or(self.default_column_width)
                }
            });
        width.clamp(0.0, vocabulary().render.page_pt_max)
    }

    fn row_height(&self, row: u32) -> f64 {
        let height = match self.rows.get(&row) {
            Some(span) if span.hidden => 0.0,
            Some(span) => span.height_pt.unwrap_or(self.default_row_height),
            None => self.default_row_height,
        };
        height.clamp(0.0, vocabulary().render.page_pt_max)
    }

    fn column_offset(&self, column: u32) -> f64 {
        let mut offsets = self.column_offsets.borrow_mut();
        while offsets.len() <= column as usize {
            let next = u32::try_from(offsets.len() - 1).unwrap_or(u32::MAX);
            let last = *offsets.last().unwrap_or(&0.0);
            offsets.push(last + self.column_width(next));
        }
        offsets.get(column as usize).copied().unwrap_or_default()
    }

    fn row_offset(&self, index: u32) -> f64 {
        let mut offsets = self.row_offsets.borrow_mut();
        while offsets.len() <= index as usize {
            let next = u32::try_from(offsets.len()).unwrap_or(u32::MAX);
            let last = *offsets.last().unwrap_or(&0.0);
            let add = if next <= 1 {
                0.0
            } else {
                self.row_height(next - 1)
            };
            offsets.push(last + add);
        }
        offsets.get(index as usize).copied().unwrap_or_default()
    }

    /// The frame `anchor` occupies in this sheet's own points, scaled as the sheet draws it.
    fn computed_frame(&self, anchor: &Anchor) -> page::Frame {
        let left = self.column_offset(anchor.first_column) + emu(anchor.column_off);
        let top = self.row_offset(anchor.first_row + 1) + emu(anchor.row_off);
        let (width, height) = match (anchor.last_column, anchor.last_row) {
            (Some(last_column), Some(last_row)) => {
                let right = self.column_offset(last_column) + emu(anchor.last_column_off);
                let bottom = self.row_offset(last_row + 1) + emu(anchor.last_row_off);
                ((right - left).max(0.0), (bottom - top).max(0.0))
            }
            _ => (anchor.width, anchor.height),
        };
        page::Frame {
            x: held(left * self.scale),
            y: held(top * self.scale),
            width: held(width * self.scale),
            height: held(height * self.scale),
        }
    }
}

impl AnchorFrames for SheetMetrics {
    fn frame(&self, anchor: &Anchor) -> Option<page::Frame> {
        Some(self.computed_frame(anchor))
    }
}

/// The frame an anchor is drawn at on a laid-out sheet: the same band mapping, effective scale
/// and page placement the band draws with, and none for an anchor no band holds.
struct PageFrames<'a> {
    sheet: &'a Worksheet,
    columns: &'a [f64],
    rows: &'a [f64],
    areas: &'a [Area],
    title_columns: &'a [Span],
    title_rows: &'a [Span],
    column_bands: Vec<Vec<Vec<Span>>>,
    row_bands: Vec<Vec<Vec<Span>>>,
    wrap_heights: &'a [f64],
    scale: f64,
    heading_width: f64,
    heading_height: f64,
}

impl<'a> PageFrames<'a> {
    #[expect(
        clippy::too_many_arguments,
        reason = "one sheet's layout: its offsets, areas, titles, scale and bands"
    )]
    fn new(
        sheet: &'a Worksheet,
        columns: &'a [f64],
        rows: &'a [f64],
        wrap_heights: &'a [f64],
        areas: &'a [Area],
        title_columns: &'a [Span],
        title_rows: &'a [Span],
        scale: f64,
        across: f64,
        down: f64,
        honour_columns: bool,
        honour_rows: bool,
    ) -> Self {
        let column_bands = areas
            .iter()
            .map(|area| column_bands(sheet, columns, &area.columns, across, honour_columns).0)
            .collect();
        let row_bands = areas
            .iter()
            .map(|area| row_bands(sheet, rows, &area.rows, down, honour_rows).0)
            .collect();
        let (heading_width, heading_height) = heading_bands(sheet);
        Self {
            sheet,
            columns,
            rows,
            areas,
            title_columns,
            title_rows,
            column_bands,
            row_bands,
            wrap_heights,
            scale,
            heading_width,
            heading_height,
        }
    }

    /// The frame `anchor` occupies on the page drawing `content_columns` and `content_rows`, when
    /// that page holds it.
    fn band_frame(
        &self,
        anchor: &Anchor,
        content_columns: &[Span],
        content_rows: &[Span],
    ) -> Option<page::Frame> {
        let mut page_columns = self.title_columns.to_vec();
        page_columns.extend(content_columns.iter().copied());
        let mut page_rows = self.title_rows.to_vec();
        page_rows.extend(content_rows.iter().copied());
        let column_axis = Axis::new(page_columns, 0, self.sheet.max_column, |column| {
            self.sheet.column_width(column)
        });
        let row_axis = Axis::new(page_rows, 1, self.sheet.max_row, |row| {
            self.wrap_heights
                .get(row as usize)
                .copied()
                .unwrap_or_else(|| self.sheet.row_height(row))
        });
        if !column_axis.contains(anchor.first_column) || !row_axis.contains(anchor.first_row + 1) {
            return None;
        }
        let (left, top, width, height) =
            anchored_box_in(anchor, self.columns, self.rows, &column_axis, &row_axis);
        let block_width = (column_axis.end() + self.heading_width) * self.scale;
        let block_height = (row_axis.end() + self.heading_height) * self.scale;
        let block_left = self.sheet.geometry.left
            + if self.sheet.horizontal_centered {
                (self.sheet.geometry.across() - block_width).max(0.0) / 2.0
            } else {
                0.0
            };
        let block_top = self.sheet.geometry.top
            + if self.sheet.vertical_centered {
                (self.sheet.geometry.down() - block_height).max(0.0) / 2.0
            } else {
                0.0
            };
        let content_left = block_left + self.heading_width * self.scale;
        let content_top = block_top + self.heading_height * self.scale;
        Some(page::Frame {
            x: held(content_left + left * self.scale),
            y: held(content_top + top * self.scale),
            width: held(width * self.scale),
            height: held(height * self.scale),
        })
    }
}

impl AnchorFrames for PageFrames<'_> {
    fn frame(&self, anchor: &Anchor) -> Option<page::Frame> {
        for index in 0..self.areas.len() {
            let columns = &self.column_bands[index];
            let rows = &self.row_bands[index];
            let frame = match self.sheet.page_order {
                PageOrder::DownThenOver => columns.iter().find_map(|content_columns| {
                    rows.iter().find_map(|content_rows| {
                        self.band_frame(anchor, content_columns, content_rows)
                    })
                }),
                PageOrder::OverThenDown => rows.iter().find_map(|content_rows| {
                    columns.iter().find_map(|content_columns| {
                        self.band_frame(anchor, content_columns, content_rows)
                    })
                }),
            };
            if frame.is_some() {
                return frame;
            }
        }
        None
    }
}

/// One anchor read from a drawing part's tree, with the shapes and pictures it holds.
struct PlannedAnchor {
    anchor: Anchor,
    plans: Vec<ChildPlan>,
    issues: Vec<UnshownKind>,
}

/// Every anchor of a drawing part's tree, in document order, with its shape and picture children.
fn planned_anchors(
    root: &Node,
    package: &Package<'_>,
    rels: &BTreeMap<String, String>,
    context: &paint::Context<'_>,
    faces: &Faces,
    metrics: &dyn AnchorFrames,
) -> Vec<PlannedAnchor> {
    let context = context.over_rels(rels);
    let mut choices = BranchChoices::default();
    let mut groups = Vec::new();
    resolve_branches(
        root,
        package,
        rels,
        &context,
        faces,
        metrics,
        None,
        &mut groups,
        0,
        &mut choices,
    );
    let mut nodes = Vec::new();
    collect_anchor_nodes(root, &mut nodes, &choices, None);
    nodes
        .into_iter()
        .map(|(node, fallback)| {
            let mut plans = Vec::new();
            let mut issues = Vec::new();
            let mut children = Vec::new();
            selected_children(node, &choices, &mut children);
            for child in children {
                match child.name.as_str() {
                    "xdr:sp" | "xdr:cxnSp" => {
                        plans.push(ChildPlan::Shape(Rc::new(shape_plan(child, &[], &choices))));
                    }
                    "xdr:pic" => plans.push(ChildPlan::Picture(Rc::new(picture_plan(
                        child,
                        &[],
                        &choices,
                    )))),
                    "xdr:grpSp" => {
                        collect_group(child, &mut Vec::new(), 0, &mut plans, &mut issues, &choices);
                    }
                    _ => {}
                }
            }
            PlannedAnchor {
                anchor: read_anchor(node, fallback, package, rels, &choices),
                plans,
                issues,
            }
        })
        .collect()
}

/// The branch selected for each `mc:AlternateContent` reachable in the selected tree. The tree is
/// immutable for the whole pass and the map is local to it, so a node's address is its identity.
type BranchChoices<'a> = HashMap<*const Node, Option<&'a Node>>;

/// Select every reachable `mc:AlternateContent` branch once, carrying the frame its anchor occupies.
#[expect(
    clippy::too_many_arguments,
    reason = "one node, its context, frame, enclosing groups and resolved branches"
)]
fn resolve_branches<'a>(
    node: &'a Node,
    package: &Package<'_>,
    rels: &BTreeMap<String, String>,
    context: &paint::Context<'_>,
    faces: &Faces,
    metrics: &dyn AnchorFrames,
    frame: Option<page::Frame>,
    groups: &mut Vec<Rc<Node>>,
    group_depth: usize,
    choices: &mut BranchChoices<'a>,
) {
    let frame = if is_anchor_name(&node.name) {
        metrics.frame(&anchor_geometry(node))
    } else {
        frame
    };
    for child in &node.children {
        if child.name == "xdr:grpSpPr" {
            continue;
        }
        let branch_frame = match child.name.as_str() {
            "xdr:pic" => picture_frame(child, frame, groups),
            "xdr:sp" | "xdr:cxnSp" => frame.map(|anchor| {
                shape_box(
                    (anchor.x, anchor.y, anchor.width, anchor.height),
                    groups,
                    child.child("xdr:spPr"),
                )
                .frame
            }),
            _ => frame,
        };
        if child.name == "mc:AlternateContent" {
            let branch = resolve_choice(
                child,
                package,
                rels,
                context,
                faces,
                metrics,
                branch_frame,
                branch_frame,
                groups,
                group_depth,
                choices,
            );
            if let Some(branch) = branch {
                resolve_branches(
                    branch,
                    package,
                    rels,
                    context,
                    faces,
                    metrics,
                    branch_frame,
                    groups,
                    group_depth,
                    choices,
                );
            }
        } else if child.name == "xdr:grpSp" {
            resolve_group_branches(
                child,
                package,
                rels,
                context,
                faces,
                metrics,
                branch_frame,
                groups,
                group_depth,
                choices,
            );
        } else {
            resolve_branches(
                child,
                package,
                rels,
                context,
                faces,
                metrics,
                branch_frame,
                groups,
                group_depth,
                choices,
            );
        }
    }
}

/// Resolve a group's own properties and then the branches inside it, with the group's resolved
/// transform in the enclosing group list.
#[expect(
    clippy::too_many_arguments,
    reason = "one group, its context, frame, enclosing groups and resolved branches"
)]
fn resolve_group_branches<'a>(
    child: &'a Node,
    package: &Package<'_>,
    rels: &BTreeMap<String, String>,
    context: &paint::Context<'_>,
    faces: &Faces,
    metrics: &dyn AnchorFrames,
    branch_frame: Option<page::Frame>,
    groups: &mut Vec<Rc<Node>>,
    group_depth: usize,
    choices: &mut BranchChoices<'a>,
) {
    let properties = child.child("xdr:grpSpPr");
    let pushed = if let Some(properties) = properties {
        resolve_branches(
            properties,
            package,
            rels,
            context,
            faces,
            metrics,
            branch_frame,
            groups,
            group_depth,
            choices,
        );
        groups.push(Rc::new(resolve_alternates(properties, choices)));
        let (group_fill, group_picture) = probe_group_paint(groups, context, rels);
        Some((group_fill, group_picture))
    } else {
        None
    };
    if let Some((group_fill, group_picture)) = &pushed {
        let group_context = context.with_group_paint(group_fill.as_ref(), group_picture.as_ref());
        resolve_branches(
            child,
            package,
            rels,
            &group_context,
            faces,
            metrics,
            branch_frame,
            groups,
            group_depth + 1,
            choices,
        );
    } else {
        resolve_branches(
            child,
            package,
            rels,
            context,
            faces,
            metrics,
            branch_frame,
            groups,
            group_depth + 1,
            choices,
        );
    }
    if properties.is_some() {
        groups.pop();
    }
}

/// The branch selected for `node`'s alternate, when it holds one.
fn chosen<'a>(node: &'a Node, choices: &BranchChoices<'a>) -> Option<&'a Node> {
    choices.get(&std::ptr::from_ref(node)).copied().flatten()
}

/// Every anchor element below `node`, in document order, with the fallback of a choice that wraps
/// it.
fn collect_anchor_nodes<'a>(
    node: &'a Node,
    anchors: &mut Vec<(&'a Node, Option<&'a Node>)>,
    choices: &BranchChoices<'a>,
    fallback: Option<&'a Node>,
) {
    for child in &node.children {
        if child.name == "mc:AlternateContent" {
            if let Some(branch) = chosen(child, choices) {
                let branch_fallback = if branch.name == "mc:Choice" {
                    child.child("mc:Fallback").or(fallback)
                } else {
                    fallback
                };
                collect_anchor_nodes(branch, anchors, choices, branch_fallback);
            }
        } else if is_anchor_name(&child.name) {
            anchors.push((child, fallback));
        } else {
            collect_anchor_nodes(child, anchors, choices, fallback);
        }
    }
}

/// The children of `node` the engine reads, resolving each `mc:AlternateContent` to its chosen
/// branch.
fn selected_children<'a>(
    node: &'a Node,
    choices: &BranchChoices<'a>,
    children: &mut Vec<&'a Node>,
) {
    for child in &node.children {
        if child.name == "mc:AlternateContent" {
            if let Some(branch) = chosen(child, choices) {
                selected_children(branch, choices, children);
            }
        } else {
            children.push(child);
        }
    }
}

/// A copy of `node` with each `mc:AlternateContent` replaced by the children of its chosen branch.
fn resolve_alternates<'a>(node: &'a Node, choices: &BranchChoices<'a>) -> Node {
    if !node.holds("mc:AlternateContent") {
        return node.clone();
    }
    let mut children = Vec::new();
    splice_alternates(node, choices, &mut children);
    node.with_children(children)
}

/// Collect `node`'s children with each `mc:AlternateContent` spliced into its chosen branch's
/// children, recursively.
fn splice_alternates<'a>(node: &'a Node, choices: &BranchChoices<'a>, children: &mut Vec<Node>) {
    for child in &node.children {
        if child.name == "mc:AlternateContent" {
            if let Some(branch) = chosen(child, choices) {
                splice_alternates(branch, choices, children);
            }
        } else {
            children.push(resolve_alternates(child, choices));
        }
    }
}

/// Whether `name` is a drawing anchor element.
fn is_anchor_name(name: &str) -> bool {
    matches!(
        name,
        "xdr:twoCellAnchor" | "xdr:oneCellAnchor" | "xdr:absoluteAnchor"
    )
}

/// The geometry an anchor element states, without its content.
fn anchor_geometry(node: &Node) -> Anchor {
    let mut anchor = Anchor::default();
    read_geometry_children(node, &mut anchor);
    anchor
}

/// The first `a:blip` an `mc:Fallback` states directly, never one inside a nested alternate.
fn fallback_blip(fallback: Option<&Node>) -> Option<&Node> {
    fn first(node: &Node) -> Option<&Node> {
        for child in &node.children {
            if child.name == "mc:AlternateContent" {
                continue;
            }
            if child.name == "a:blip" {
                return Some(child);
            }
            if let Some(blip) = first(child) {
                return Some(blip);
            }
        }
        None
    }
    fallback.and_then(first)
}

/// Whether an `mc:Fallback` sibling names a still picture whose raster or SVG part decodes.
fn fallback_still_drawable(
    fallback: Option<&Node>,
    package: &Package<'_>,
    rels: &BTreeMap<String, String>,
) -> bool {
    fallback_blip(fallback).is_some_and(|blip| blip_decodes(blip, package, rels))
}

/// Whether an anchor's picture states a decodable raster or SVG part.
fn anchor_picture_draws(
    anchor: &Anchor,
    package: &Package<'_>,
    rels: &BTreeMap<String, String>,
) -> bool {
    let drawable = |id: Option<&str>| {
        id.and_then(|id| rels.get(id))
            .is_some_and(|part| package.picture_drawable(part))
    };
    drawable(anchor.embed.as_deref()) || drawable(anchor.svg_embed.as_deref())
}

/// Put a fallback still picture on the anchor when its own still cannot be decoded.
fn apply_fallback_still(
    anchor: &mut Anchor,
    fallback: Option<&Node>,
    package: &Package<'_>,
    rels: &BTreeMap<String, String>,
) {
    if anchor_picture_draws(anchor, package, rels) {
        return;
    }
    let Some(blip) = fallback_blip(fallback) else {
        return;
    };
    let embed = blip.attribute("r:embed").map(str::to_string);
    let svg = svg_blip_id(blip);
    if embed.is_some() || svg.is_some() {
        anchor.embed = embed;
        anchor.svg_embed = svg;
    }
}

/// The first `mc:Choice` whose content the engine understands in its frame, the `mc:Fallback`
/// beside it, or the last choice when there is neither.
#[expect(
    clippy::too_many_arguments,
    reason = "one alternate, its context, frames, groups and resolved branches"
)]
fn resolve_choice<'a>(
    node: &'a Node,
    package: &Package<'_>,
    rels: &BTreeMap<String, String>,
    context: &paint::Context<'_>,
    faces: &Faces,
    metrics: &dyn AnchorFrames,
    frame: Option<page::Frame>,
    enclosing_frame: Option<page::Frame>,
    groups: &[Rc<Node>],
    group_depth: usize,
    choices: &mut BranchChoices<'a>,
) -> Option<&'a Node> {
    let ptr = std::ptr::from_ref(node);
    if let Some(branch) = choices.get(&ptr).copied() {
        return branch;
    }
    let fallback = node.child("mc:Fallback");
    let branch = super::frame::chosen_branch(node, package, |choice| {
        understood_content(
            choice,
            fallback,
            package,
            rels,
            context,
            faces,
            metrics,
            frame,
            enclosing_frame,
            groups,
            group_depth,
            branch_own_still(choice, package, rels),
            false,
            choices,
        )
    });
    choices.insert(ptr, branch);
    branch
}

/// Whether a style reference element names a style a shape can draw.
fn reference_draws(node: &Node) -> bool {
    node.attribute("idx")
        .is_none_or(|value| value.trim() != "0")
}

/// Whether `namespace:local` names a still picture source or an embedded object.
fn still_markup_element(namespace: Option<&str>, local: &str) -> bool {
    super::frame::still_markup_named(namespace, local).is_some()
        || matches!(
            (namespace, local),
            (Some("p"), "oleObj") | (Some("o"), "OLEObject")
        )
}

/// Whether `node` names a still picture source or an embedded object.
fn still_markup_node(node: &Node) -> bool {
    super::frame::still_markup_kind(&node.name).is_some()
        || matches!(node.name.as_str(), "p:oleObj" | "o:OLEObject")
}

/// The first still markup node in the chosen branch below `node`, and whether an alternate chose it.
fn chosen_still_markup<'a>(
    node: &'a Node,
    choices: &BranchChoices<'a>,
) -> Option<(&'a Node, bool)> {
    if node.name == "mc:AlternateContent" {
        let branch = chosen(node, choices)?;
        return chosen_still_markup(branch, choices).map(|(still, _)| (still, true));
    }
    if still_markup_node(node) {
        return Some((node, false));
    }
    node.children
        .iter()
        .find_map(|child| chosen_still_markup(child, choices))
}

/// Whether a branch holds a decodable still picture of its own.
fn branch_own_still(node: &Node, package: &Package<'_>, rels: &BTreeMap<String, String>) -> bool {
    node.children.iter().any(|child| {
        if child.name == "mc:AlternateContent" {
            return false;
        }
        if matches!(child.name.as_str(), "a:blip" | "am3d:blip") {
            blip_decodes(child, package, rels)
        } else {
            branch_own_still(child, package, rels)
        }
    })
}

/// Whether an element is content the engine understands for choosing an alternate branch.
#[expect(
    clippy::too_many_arguments,
    clippy::too_many_lines,
    reason = "one node, its branch fallback, context, frames, groups and resolved branches"
)]
fn understood_content<'a>(
    node: &'a Node,
    fallback: Option<&'a Node>,
    package: &Package<'_>,
    rels: &BTreeMap<String, String>,
    context: &paint::Context<'_>,
    faces: &Faces,
    metrics: &dyn AnchorFrames,
    frame: Option<page::Frame>,
    enclosing_frame: Option<page::Frame>,
    groups: &[Rc<Node>],
    group_depth: usize,
    own_still: bool,
    drawing: bool,
    choices: &mut BranchChoices<'a>,
) -> bool {
    if group_depth > vocabulary().render.shape_group_depth_max {
        return false;
    }
    if node.name == "mc:AlternateContent" {
        return resolve_choice(
            node,
            package,
            rels,
            context,
            faces,
            metrics,
            frame,
            enclosing_frame,
            groups,
            group_depth,
            choices,
        )
        .is_some_and(|branch| {
            // The chosen branch is final: it has no sibling fallback left to fall through to,
            // so a still it names counts even when the branch is being tested for drawing.
            understood_content(
                branch,
                None,
                package,
                rels,
                context,
                faces,
                metrics,
                frame,
                enclosing_frame,
                groups,
                group_depth,
                branch_own_still(branch, package, rels),
                false,
                choices,
            )
        });
    }
    let frame = if is_anchor_name(&node.name) {
        metrics.frame(&anchor_geometry(node))
    } else {
        frame
    };
    let (namespace, local) = node
        .name
        .split_once(':')
        .map_or((None, node.name.as_str()), |(namespace, local)| {
            (Some(namespace), local)
        });
    if matches!(namespace, Some("a" | "am3d")) && local == "blip" {
        return frame_draws(frame) && blip_decodes(node, package, rels);
    }
    if local == "svgBlip" {
        return frame_draws(frame)
            && node
                .attribute("r:embed")
                .and_then(|id| rels.get(id))
                .is_some_and(|part| package.picture_drawable(part));
    }
    if namespace == Some("a") && matches!(local, "solidFill" | "gradFill") {
        return frame_draws(frame);
    }
    if namespace == Some("a") && local == "grpFill" {
        return frame_draws(frame)
            && (context
                .group_fill
                .as_ref()
                .is_some_and(|fill| !matches!(fill, Fill::None))
                || context
                    .group_picture
                    .is_some_and(|picture| picture_fill_drawable(package, picture)));
    }
    if namespace == Some("a") && matches!(local, "fillRef" | "lnRef" | "effectRef" | "fontRef") {
        return reference_draws(node);
    }
    let (chart, diagram) = match (namespace, local) {
        (Some("c" | "cx"), "chart") => (node.attribute("r:id"), None),
        (Some("dgm"), "relIds") => (None, node.attribute("r:dm")),
        _ => (None, None),
    };
    let still_markup = still_markup_element(namespace, local);
    if still_markup {
        if !frame_draws(frame) {
            return false;
        }
        let mark = package.refused_mark();
        let fallback_draws = fallback.is_some_and(|fallback| {
            understood_content(
                fallback,
                None,
                package,
                rels,
                context,
                faces,
                metrics,
                enclosing_frame,
                enclosing_frame,
                groups,
                group_depth,
                branch_own_still(fallback, package, rels),
                true,
                choices,
            )
        });
        package.refused_restore(mark);
        let fallback_picture = fallback_still_drawable(fallback, package, rels);
        if own_still || fallback_picture {
            return true;
        }
        return !drawing && !fallback_draws;
    }
    if namespace == Some("xdr") && matches!(local, "sp" | "cxnSp") {
        return shape_node_draws(
            node,
            frame,
            groups,
            package,
            rels,
            context,
            faces,
            metrics,
            group_depth,
            choices,
        );
    }
    if namespace == Some("xdr") && local == "pic" {
        let Some((boxed, blip_fill)) = resolved_picture_parts(
            node,
            frame,
            groups,
            package,
            rels,
            context,
            faces,
            metrics,
            group_depth,
            choices,
        ) else {
            return false;
        };
        if blip_fill
            .as_ref()
            .and_then(|fill| fill.find("a:blip"))
            .is_some_and(|blip| blip_draws(blip, Some(boxed), package, rels))
        {
            return true;
        }
        return node.children.iter().any(|child| {
            chosen_still_markup(child, choices).is_some_and(|(still, nested)| {
                understood_content(
                    still,
                    if nested { None } else { fallback },
                    package,
                    rels,
                    context,
                    faces,
                    metrics,
                    Some(boxed),
                    enclosing_frame,
                    groups,
                    group_depth,
                    own_still,
                    drawing && !nested,
                    choices,
                )
            })
        });
    }
    if namespace == Some("xdr") && local == "grpSp" {
        if group_depth >= vocabulary().render.shape_group_depth_max {
            return false;
        }
        let mut nested = groups.to_vec();
        let properties = node.child("xdr:grpSpPr").map(|properties| {
            resolve_node_branches(
                properties,
                frame,
                groups,
                package,
                rels,
                context,
                faces,
                metrics,
                group_depth,
                choices,
            );
            Rc::new(resolve_alternates(properties, choices))
        });
        let group_frame = frame.map(|base| {
            shape_box(
                (base.x, base.y, base.width, base.height),
                groups,
                properties.as_deref(),
            )
            .frame
        });
        if properties
            .as_ref()
            .is_some_and(|properties| node_blip_draws(properties, group_frame, package, rels))
        {
            return true;
        }
        if let Some(properties) = properties {
            nested.push(properties);
        }
        let (group_fill, group_picture) = probe_group_paint(&nested, context, rels);
        let group_context = context.with_group_paint(group_fill.as_ref(), group_picture.as_ref());
        return node.children.iter().any(|child| {
            if child.name == "xdr:grpSpPr" {
                return false;
            }
            understood_content(
                child,
                fallback,
                package,
                rels,
                &group_context,
                faces,
                metrics,
                frame,
                enclosing_frame,
                &nested,
                group_depth + 1,
                own_still,
                drawing,
                choices,
            )
        });
    }
    if understood_element(
        namespace, local, package, rels, context, faces, frame, chart, diagram,
    ) {
        return true;
    }
    node.children.iter().any(|child| {
        understood_content(
            child,
            fallback,
            package,
            rels,
            context,
            faces,
            metrics,
            frame,
            enclosing_frame,
            groups,
            group_depth,
            own_still,
            drawing,
            choices,
        )
    })
}

/// Resolve every nested alternate below `node` with its frame, groups and branch choices.
#[expect(
    clippy::too_many_arguments,
    reason = "one node, its context, frame, enclosing groups and resolved branches"
)]
fn resolve_node_branches<'a>(
    node: &'a Node,
    frame: Option<page::Frame>,
    groups: &[Rc<Node>],
    package: &Package<'_>,
    rels: &BTreeMap<String, String>,
    context: &paint::Context<'_>,
    faces: &Faces,
    metrics: &dyn AnchorFrames,
    group_depth: usize,
    choices: &mut BranchChoices<'a>,
) {
    let mut groups = groups.to_vec();
    resolve_branches(
        node,
        package,
        rels,
        context,
        faces,
        metrics,
        frame,
        &mut groups,
        group_depth,
        choices,
    );
}

/// A picture's group-resolved frame and its resolved `xdr:blipFill`, when the frame draws.
#[expect(
    clippy::too_many_arguments,
    reason = "one picture, its context, frame, enclosing groups and resolved branches"
)]
fn resolved_picture_parts<'a>(
    node: &'a Node,
    frame: Option<page::Frame>,
    groups: &[Rc<Node>],
    package: &Package<'_>,
    rels: &BTreeMap<String, String>,
    context: &paint::Context<'_>,
    faces: &Faces,
    metrics: &dyn AnchorFrames,
    group_depth: usize,
    choices: &mut BranchChoices<'a>,
) -> Option<(page::Frame, Option<Node>)> {
    let raw_properties = node.child("xdr:spPr");
    let provisional = picture_frame_of(raw_properties, frame, groups);
    resolve_node_branches(
        node,
        provisional,
        groups,
        package,
        rels,
        context,
        faces,
        metrics,
        group_depth,
        choices,
    );
    let properties = raw_properties.map(|properties| resolve_alternates(properties, choices));
    let blip_fill = node
        .child("xdr:blipFill")
        .map(|fill| resolve_alternates(fill, choices));
    let boxed = picture_frame_of(properties.as_ref(), frame, groups)?;
    boxed.draws().then_some((boxed, blip_fill))
}

/// Whether a spreadsheet shape draws at its group-resolved frame with paint, text or a picture.
#[expect(
    clippy::too_many_arguments,
    reason = "one shape, its context, frame, enclosing groups and resolved branches"
)]
fn shape_node_draws<'a>(
    node: &'a Node,
    frame: Option<page::Frame>,
    groups: &[Rc<Node>],
    package: &Package<'_>,
    rels: &BTreeMap<String, String>,
    context: &paint::Context<'_>,
    faces: &Faces,
    metrics: &dyn AnchorFrames,
    group_depth: usize,
    choices: &mut BranchChoices<'a>,
) -> bool {
    let Some(anchor) = frame else {
        return false;
    };
    let raw_properties = node.child("xdr:spPr");
    let provisional = shape_box(
        (anchor.x, anchor.y, anchor.width, anchor.height),
        groups,
        raw_properties,
    )
    .frame;
    resolve_node_branches(
        node,
        Some(provisional),
        groups,
        package,
        rels,
        context,
        faces,
        metrics,
        group_depth,
        choices,
    );
    let properties = raw_properties.map(|properties| resolve_alternates(properties, choices));
    let style = node
        .child("xdr:style")
        .map(|style| resolve_alternates(style, choices));
    let ShapeBox { frame, .. } = shape_box(
        (anchor.x, anchor.y, anchor.width, anchor.height),
        groups,
        properties.as_ref(),
    );
    if !frame.draws() {
        return false;
    }
    let mut painted = paint::read(properties.as_ref(), style.as_ref(), frame, context);
    if painted.paint.draws_path() {
        return true;
    }
    if node.child("xdr:txBody").is_some_and(has_text) {
        return true;
    }
    let picture = painted.picture.take();
    picture.is_some_and(|picture| picture_fill_drawable(package, &picture))
}

/// Whether a picture fill's raster or SVG part decodes.
fn picture_fill_drawable(package: &Package<'_>, picture: &paint::PictureFill) -> bool {
    [picture.part.as_deref(), picture.svg_part.as_deref()]
        .into_iter()
        .flatten()
        .any(|part| package.picture_drawable(part))
}

/// The frame a spreadsheet picture occupies in its enclosing groups.
fn picture_frame(
    node: &Node,
    frame: Option<page::Frame>,
    groups: &[Rc<Node>],
) -> Option<page::Frame> {
    picture_frame_of(node.child("xdr:spPr"), frame, groups)
}

/// The frame a picture with `properties` occupies in its enclosing groups.
fn picture_frame_of(
    properties: Option<&Node>,
    frame: Option<page::Frame>,
    groups: &[Rc<Node>],
) -> Option<page::Frame> {
    let anchor = frame?;
    if groups.is_empty() {
        return Some(anchor);
    }
    Some(
        shape_box(
            (anchor.x, anchor.y, anchor.width, anchor.height),
            groups,
            properties,
        )
        .frame,
    )
}

/// Whether the building stack holds an open element with `name`.
fn building_stack_has(state: &AnchorState, name: &str) -> bool {
    state
        .building
        .as_ref()
        .is_some_and(|building| building.stack.iter().any(|node| node.name == name))
}

/// The frame the streaming picture root being built occupies in its groups.
fn building_picture_frame(state: &AnchorState, metrics: &dyn AnchorFrames) -> Option<page::Frame> {
    let frame = state
        .anchor
        .as_ref()
        .and_then(|anchor| metrics.frame(anchor));
    let picture = state.building.as_ref()?;
    let properties = picture.properties.as_ref().or_else(|| {
        picture
            .stack
            .first()
            .and_then(|node| node.child("xdr:spPr"))
    });
    picture_frame_of(properties, frame, &state.resolved_groups)
}

/// The frame the streaming shape root being built occupies in its groups.
fn building_shape_frame(state: &AnchorState, metrics: &dyn AnchorFrames) -> Option<page::Frame> {
    let anchor = state
        .anchor
        .as_ref()
        .and_then(|anchor| metrics.frame(anchor))?;
    let shape = state.building.as_ref()?;
    let properties = shape
        .properties
        .as_ref()
        .or_else(|| shape.stack.first().and_then(|node| node.child("xdr:spPr")));
    Some(
        shape_box(
            (anchor.x, anchor.y, anchor.width, anchor.height),
            &state.resolved_groups,
            properties,
        )
        .frame,
    )
}

/// Whether a spreadsheet picture draws at its group-resolved frame with a decodable picture.
#[expect(
    clippy::too_many_arguments,
    reason = "one picture, its context, frame, enclosing groups and resolved branches"
)]
fn picture_node_draws<'a>(
    node: &'a Node,
    frame: Option<page::Frame>,
    groups: &[Rc<Node>],
    package: &Package<'_>,
    rels: &BTreeMap<String, String>,
    context: &paint::Context<'_>,
    faces: &Faces,
    metrics: &dyn AnchorFrames,
    group_depth: usize,
    choices: &mut BranchChoices<'a>,
) -> bool {
    let Some((frame, blip_fill)) = resolved_picture_parts(
        node,
        frame,
        groups,
        package,
        rels,
        context,
        faces,
        metrics,
        group_depth,
        choices,
    ) else {
        return false;
    };
    blip_fill
        .as_ref()
        .and_then(|fill| fill.find("a:blip"))
        .is_some_and(|blip| blip_draws(blip, Some(frame), package, rels))
}

/// Whether a blip's raster or SVG part decodes.
fn blip_decodes(blip: &Node, package: &Package<'_>, rels: &BTreeMap<String, String>) -> bool {
    let drawable = |part: &str| package.picture_drawable(part);
    blip.attribute("r:embed")
        .and_then(|id| rels.get(id))
        .is_some_and(|part| drawable(part))
        || paint::svg_part_of(blip, rels).is_some_and(|part| drawable(&part))
}

/// Whether a blip's raster or SVG part decodes at a frame the page draws.
fn blip_draws(
    blip: &Node,
    frame: Option<page::Frame>,
    package: &Package<'_>,
    rels: &BTreeMap<String, String>,
) -> bool {
    frame_draws(frame) && blip_decodes(blip, package, rels)
}

/// Whether any blip below `node` decodes at a frame the page draws.
fn node_blip_draws(
    node: &Node,
    frame: Option<page::Frame>,
    package: &Package<'_>,
    rels: &BTreeMap<String, String>,
) -> bool {
    if matches!(node.name.as_str(), "a:blip" | "am3d:blip") {
        return blip_draws(node, frame, package, rels);
    }
    node.children
        .iter()
        .any(|child| node_blip_draws(child, frame, package, rels))
}

/// The fill and picture a shape inherits from its enclosing groups, outermost first.
fn group_paint(
    groups: &[Rc<Node>],
    context: &paint::Context<'_>,
) -> (Option<Fill>, Option<paint::PictureFill>) {
    let mut group_fill = None;
    let mut group_picture = None;
    for group in groups {
        let group = group.as_ref();
        let mut own_picture = None;
        let fill = super::shape::fill_child(group).map(|element| {
            let read_context =
                context.with_group_paint(group_fill.as_ref(), group_picture.as_ref());
            let mut issues = Vec::new();
            let read = paint::fill_element(element, &read_context, &mut issues);
            own_picture = read.picture;
            read.fill
        });
        if let Some(fill) = fill {
            group_picture = own_picture;
            group_fill = Some(fill);
        }
    }
    (group_fill, group_picture)
}

/// The fill and picture a probe inherits from its enclosing groups.
fn probe_group_paint(
    groups: &[Rc<Node>],
    context: &paint::Context<'_>,
    rels: &BTreeMap<String, String>,
) -> (Option<Fill>, Option<paint::PictureFill>) {
    let base = context.over_rels(rels);
    group_paint(groups, &base)
}

/// Read the geometry fields directly below `node` into `anchor`.
fn read_geometry_children(node: &Node, anchor: &mut Anchor) {
    let children: Vec<&Node> = node.children.iter().collect();
    read_geometry_nodes(&children, anchor);
}

/// Read the geometry fields of `children` into `anchor`.
fn read_geometry_nodes(children: &[&Node], anchor: &mut Anchor) {
    let value = |child: &Node, name: &str| {
        child
            .attribute(name)
            .and_then(|value| value.trim().parse::<i64>().ok())
    };
    for child in children {
        match child.name.as_str() {
            "xdr:from" => read_anchor_part(anchor, child, true),
            "xdr:to" => read_anchor_part(anchor, child, false),
            "xdr:pos" => {
                if let Some(x) = value(child, "x") {
                    anchor.set(AnchorField::ColumnOff, x, true, false);
                }
                if let Some(y) = value(child, "y") {
                    anchor.set(AnchorField::RowOff, y, true, false);
                }
            }
            "xdr:ext" => {
                if let Some(cx) = value(child, "cx") {
                    anchor.set(AnchorField::Width, cx, false, false);
                }
                if let Some(cy) = value(child, "cy") {
                    anchor.set(AnchorField::Height, cy, false, false);
                }
            }
            _ => {}
        }
    }
}

/// One anchor's cell range, extent and content, read from its tree, including a part inside an
/// understood `mc:AlternateContent` branch.
fn read_anchor<'a>(
    node: &'a Node,
    fallback: Option<&'a Node>,
    package: &Package<'_>,
    rels: &BTreeMap<String, String>,
    choices: &BranchChoices<'a>,
) -> Anchor {
    let mut children = Vec::new();
    selected_children(node, choices, &mut children);
    let mut anchor = Anchor::default();
    read_geometry_nodes(&children, &mut anchor);
    for child in &node.children {
        read_anchor_content(child, package, rels, &mut anchor, choices);
    }
    if let Some(fallback) = fallback
        && fallback_still_markup(node, choices)
    {
        apply_fallback_still(&mut anchor, Some(fallback), package, rels);
    }
    anchor
}

/// The relationship id an `svgBlip` below `node` names.
fn svg_blip_id(node: &Node) -> Option<String> {
    for child in &node.children {
        if local_name(&child.name) == "svgBlip" {
            return child.attribute("r:embed").map(str::to_string);
        }
        if let Some(found) = svg_blip_id(child) {
            return Some(found);
        }
    }
    None
}

/// Read the content one anchor element or its descendants state.
#[expect(
    clippy::too_many_lines,
    reason = "one reader over the anchor content elements"
)]
fn read_anchor_content<'a>(
    node: &'a Node,
    package: &Package<'_>,
    rels: &BTreeMap<String, String>,
    anchor: &mut Anchor,
    choices: &BranchChoices<'a>,
) {
    if node.name == "mc:AlternateContent" {
        let Some(branch) = chosen(node, choices) else {
            return;
        };
        read_anchor_content(branch, package, rels, anchor, choices);
        if branch.name == "mc:Choice" && fallback_still_markup(branch, choices) {
            apply_fallback_still(anchor, node.child("mc:Fallback"), package, rels);
        }
        return;
    }
    match node.name.as_str() {
        "xdr:cNvPr" => {
            if anchor.shape_id.is_none()
                && let Some(id) = node.attribute("id")
            {
                anchor.shape_id = id.trim().parse().ok();
            }
        }
        "a:xfrm" => {
            if let Some(value) = node.attribute("rot").and_then(parsed) {
                anchor.rotation_deg = value / ROTATION_UNITS;
            }
        }
        "a:blip" => {
            if let Some(embed) = node.attribute("r:embed") {
                anchor.embed = Some(embed.to_string());
            }
            if let Some(svg) = svg_blip_id(node) {
                anchor.svg_embed = Some(svg);
            }
        }
        "am3d:blip" => {
            if let Some(poster) = node.attribute("r:embed") {
                anchor.poster = Some(poster.to_string());
            }
            if let Some(svg) = svg_blip_id(node) {
                anchor.svg_embed = Some(svg);
            }
        }
        "c:chart" => {
            if let Some(id) = node.attribute("r:id") {
                anchor.chart = Some(id.to_string());
            }
        }
        "cx:chart" => {
            if anchor.chart.is_none()
                && let Some(id) = node.attribute("r:id")
            {
                anchor.chart = Some(id.to_string());
            }
        }
        "dgm:relIds" => {
            if let Some(id) = node.attribute("r:dm") {
                anchor.diagram = Some(id.to_string());
            }
        }
        "am3d:model3d" => {
            anchor.model = true;
            anchor.model_part = node.attribute("r:embed").map(str::to_string);
        }
        "aink:ink" | "o:ink" => {
            anchor.ink = true;
            anchor.ink_part = node
                .attribute("r:embed")
                .or_else(|| node.attribute("r:id"))
                .map(str::to_string);
        }
        "p:contentPart" => {
            anchor.ink = true;
            anchor.ink_part = node.attribute("r:id").map(str::to_string);
        }
        "p14:media" => {
            anchor.media_frame = true;
            anchor.media_part = node.attribute("r:embed").map(str::to_string);
        }
        "p:oleObj" => {
            anchor.object = node.attribute("r:id").map(str::to_string);
            anchor.object_kind = node
                .attribute("progId")
                .map(|kind| kind.trim().to_string())
                .filter(|kind| !kind.is_empty());
        }
        "o:OLEObject" => {
            anchor.object = node.attribute("r:id").map(str::to_string);
            anchor.object_kind = node
                .attribute("ProgID")
                .map(|kind| kind.trim().to_string())
                .filter(|kind| !kind.is_empty());
        }
        "a:videoFile" | "a:audioFile" => {
            anchor.links = true;
            if let Some(id) = node.attribute("r:link") {
                anchor.linked = Some(id.to_string());
            }
        }
        "a:graphicData" => anchor.uri = node.attribute("uri").map(str::to_string),
        _ => {}
    }
    for child in &node.children {
        read_anchor_content(child, package, rels, anchor, choices);
    }
}

/// Whether a branch holds a model, ink or media markup or an embedded object whose fallback still
/// the anchor reads, following only each nested alternate's chosen branch.
fn fallback_still_markup(node: &Node, choices: &BranchChoices<'_>) -> bool {
    if still_markup_node(node) {
        return true;
    }
    node.children.iter().any(|child| {
        if child.name == "mc:AlternateContent" {
            chosen(child, choices).is_some_and(|branch| fallback_still_markup(branch, choices))
        } else {
            fallback_still_markup(child, choices)
        }
    })
}

/// One end of an anchor's cell range.
fn read_anchor_part(anchor: &mut Anchor, part: &Node, from: bool) {
    let value = |name: &str| {
        part.child(name)
            .and_then(|node| node.text.trim().parse().ok())
            .unwrap_or_default()
    };
    anchor.set(AnchorField::Column, value("xdr:col"), from, !from);
    anchor.set(AnchorField::ColumnOff, value("xdr:colOff"), from, !from);
    anchor.set(AnchorField::Row, value("xdr:row"), from, !from);
    anchor.set(AnchorField::RowOff, value("xdr:rowOff"), from, !from);
}

/// One shape of a group, with the groups enclosing it.
fn shape_plan<'a>(node: &'a Node, groups: &[Rc<Node>], choices: &BranchChoices<'a>) -> ShapePlan {
    ShapePlan {
        properties: node
            .child("xdr:spPr")
            .map(|node| resolve_alternates(node, choices)),
        style: node
            .child("xdr:style")
            .map(|node| resolve_alternates(node, choices)),
        groups: groups.to_vec(),
        text: node.child("xdr:txBody").is_some_and(has_text),
        alt: node
            .child("xdr:nvSpPr")
            .and_then(|nv| nv.child("xdr:cNvPr"))
            .and_then(|pr| pr.attribute("descr"))
            .map(str::to_string),
    }
}

/// One picture of an anchor or group, with the groups enclosing it.
fn picture_plan<'a>(
    node: &'a Node,
    groups: &[Rc<Node>],
    choices: &BranchChoices<'a>,
) -> PicturePlan {
    PicturePlan {
        properties: node
            .child("xdr:spPr")
            .map(|node| resolve_alternates(node, choices)),
        blip_fill: node
            .child("xdr:blipFill")
            .map(|node| resolve_alternates(node, choices)),
        alt: node
            .child("xdr:nvPicPr")
            .and_then(|nv| nv.child("xdr:cNvPr"))
            .and_then(|pr| pr.attribute("descr"))
            .map(str::to_string),
        groups: groups.to_vec(),
    }
}

/// Collect the shapes and pictures a group holds, stopping at the vocabulary's group nesting bound.
fn collect_group<'a>(
    node: &'a Node,
    groups: &mut Vec<Rc<Node>>,
    depth: usize,
    plans: &mut Vec<ChildPlan>,
    issues: &mut Vec<UnshownKind>,
    choices: &BranchChoices<'a>,
) {
    if depth >= vocabulary().render.shape_group_depth_max {
        issues.push(UnshownKind::Shape);
        return;
    }
    let properties = node
        .child("xdr:grpSpPr")
        .map(|node| Rc::new(resolve_alternates(node, choices)));
    if let Some(properties) = &properties {
        groups.push(Rc::clone(properties));
    }
    let mut children = Vec::new();
    selected_children(node, choices, &mut children);
    for child in children {
        match child.name.as_str() {
            "xdr:sp" | "xdr:cxnSp" => {
                plans.push(ChildPlan::Shape(Rc::new(shape_plan(
                    child, groups, choices,
                ))));
            }
            "xdr:pic" => plans.push(ChildPlan::Picture(Rc::new(picture_plan(
                child, groups, choices,
            )))),
            "xdr:grpSp" => {
                collect_group(child, groups, depth + 1, plans, issues, choices);
            }
            _ => {}
        }
    }
    if properties.is_some() {
        groups.pop();
    }
}

/// Whether a text body holds a word.
fn has_text(node: &Node) -> bool {
    if node.name == "a:t"
        && node
            .text
            .chars()
            .any(|character| !character.is_whitespace())
    {
        return true;
    }
    node.children.iter().any(has_text)
}

// ── the pages ─────────────────────────────────────────────────────────────────────────────────

/// Lay a xlsx document out as its pages.
///
/// # Errors
///
/// The package holds no readable `xl/workbook.xml`: one that is absent or carries no workbook
/// element is refused with the vocabulary's own sentence, and one whose bytes are not readable XML
/// is named with its part and the fault the reader found.
#[expect(
    clippy::too_many_lines,
    reason = "one workbook's whole layout: the formula pass, every sheet's pages and the census of \
              the parts no page draws"
)]
pub(crate) fn render(
    parts: &[(String, Vec<u8>)],
    file_name: &str,
    faces: &Faces,
    formula: &crate::FormulaInput,
) -> Result<Laid, Failure> {
    let faces = faces.document();
    let faces = &faces;
    let package = Package::new(parts);
    // A workbook part that is not readable XML is named with its part and the fault the reader
    // found; one the package does not hold, or one that carries no workbook element, is refused as
    // a file that could not be read.
    let workbook = book(&package).ok_or_else(|| match package.refused_for(WORKBOOK_PART) {
        Some(bound) => bound.failure(WORKBOOK_PART),
        None => match package.refused() {
            Some((part, bound)) => bound.failure(&part),
            None => super::refusal("render_unreadable"),
        },
    })?;
    let relationships = package.relationships(WORKBOOK_PART);
    let mut laid = Laid::default();
    // A styles or shared-string part that is present but not readable XML is named with its part and
    // the fault the reader found, and the page is drawn with the defaults, exactly as the reading of
    // the same workbook answers: the cells' text and formats are what the part would have stated, so
    // the loss is the part's, not the sheet's.
    let styles_relationship = relationships
        .values()
        .filter(|relationship| relationship.kind.ends_with(REL_STYLES))
        .min_by_key(|relationship| relationship.order);
    let styles_declared = styles_relationship.is_some();
    let styles_part = styles_relationship.map_or_else(
        || STYLES_PART.to_string(),
        |relationship| relationship.target.clone(),
    );
    let lost_styles = || Styles {
        lost: true,
        ..Styles::default()
    };
    let styles = match package.part(&styles_part) {
        Some(xml) => match StyleWalk::read(xml) {
            Ok((styles, cut, lost_chunk)) => {
                note_ending(&mut laid.unshown, &styles_part, cut, lost_chunk);
                styles
            }
            Err(bound) => {
                laid.unshown.push(bound.line(&styles_part));
                lost_styles()
            }
        },
        None if styles_declared => lost_styles(),
        None => Styles::default(),
    };
    let shared = match package.part(SHARED_STRINGS_PART) {
        Some(xml) => match shared_strings(xml) {
            Ok((strings, cut, lost_chunk)) => {
                note_ending(&mut laid.unshown, SHARED_STRINGS_PART, cut, lost_chunk);
                strings
            }
            Err(bound) => {
                laid.unshown.push(bound.line(SHARED_STRINGS_PART));
                Vec::new()
            }
        },
        None => Vec::new(),
    };
    // The workbook's formulas are computed once, over the parts this arm already holds: a formula
    // cell draws the value the engine computed for it, and the file's own value only where the
    // engine has none.
    let computed = formula::compute(&mut formula::MemoryPackage::new(parts), formula);
    laid.notes.extend(computed.notes());
    for note in computed.part_notes() {
        if !laid.unshown.contains(note) && !laid.notes.contains(note) {
            laid.unshown.push(note.clone());
        }
    }
    let mut complete = true;
    let mut cached = 0_usize;
    let mut printed_next = 1_usize;
    let mut prints: Vec<PagePrint> = Vec::new();
    let bound = vocabulary().render.pages_max;
    // Every sheet's drawings, read before any page is laid out: an embedded object's own preview is
    // the object where the census counts the object's own part, so the part its frame holds is
    // skipped from the census whether or not a page draws the sheet that states it — a hidden sheet,
    // a sheet past the bound and one no page reaches are counted as a drawn page is. A sheet part
    // that will not parse states no object, so no frame of it is the object's and its preview is the
    // drawing or picture it is; and a sheet whose drawing part the package does not hold states no
    // frame at all, so the object it names is counted from its own part while the preview it places
    // is a part no anchor names — two parts, two losses.
    // A chart sheet draws its chart on its page, which marks the chart part placed; only a chart a
    // hidden or truncated chart sheet never draws is left to the census, as the chart part it is.
    let drawings = Drawings::read(&package, faces);
    let accounted: BTreeSet<String> = drawings.previews(&package).map(str::to_string).collect();
    for (index, entry) in workbook.sheets.iter().enumerate() {
        // The sheets past the bound are not laid out at all: a workbook naming a hundred thousand of
        // them would draw a page for each. The package's parts are still read for the objects they
        // embed, which the document report needs whether or not a page is drawn for the sheet and
        // which is bounded by the package's own bytes.
        if index >= bound {
            // The mark names the first sheets that were not drawn and counts the rest, so a workbook
            // naming a hundred thousand sheets cannot print them all.
            let sheets = names(
                workbook.sheets[index..]
                    .iter()
                    .map(|sheet| sheet.name.clone()),
                workbook.sheets.len() - index,
            );
            laid.unshown.push(vocabulary().marks.format(
                "render_sheets_truncated",
                &[("max", &bound.to_string()), ("sheets", &sheets)],
            ));
            break;
        }
        let target = sheet_part(&relationships, entry, index);
        if sheet_hidden(entry) {
            laid.unshown.push(vocabulary().marks.format(
                "render_sheet_hidden",
                &[("name", &sentence_value(entry.name.clone()))],
            ));
            continue;
        }
        let chart_sheet = relationships.get(&entry.id).is_some_and(|relationship| {
            relationship.kind.ends_with(REL_CHARTSHEET)
                || relationship.target.starts_with(XLSX_CHARTSHEETS_PREFIX)
        });
        if chart_sheet {
            if laid.pages.len() >= bound {
                complete = false;
                break;
            }
            let root = package.tree(&target);
            let (canvas, unhonoured, scaling) =
                chart_sheet_geometry(root.as_deref(), &mut laid.notes);
            let mut page = Page::new(canvas.size.width, canvas.size.height);
            if unhonoured > 0 {
                page.add_unshown(UnshownKind::PrintOption, unhonoured);
            }
            if scaling {
                page.note(vocabulary().marks.format(
                    "render_chart_feature",
                    &[(
                        "feature",
                        &vocabulary().render.chart_features.chart_sheet_scale,
                    )],
                ));
            }
            page.identity.source = Some(vocabulary().marks.format(
                "render_sheet_source",
                &[("name", &sentence_value(entry.name.clone())), ("n", "1")],
            ));
            let frame = page::Frame {
                x: canvas.left,
                y: canvas.top,
                width: (canvas.size.width - canvas.left - canvas.right).max(0.0),
                height: (canvas.size.height - canvas.top - canvas.bottom).max(0.0),
            };
            let context = paint::Context::plain(&drawings.theme, &drawings.map);
            let charts = chart_sheet_charts(&package, &target);
            if charts.is_empty() {
                chart::draw(&package, &mut page, faces, frame, None, &context);
            } else {
                for chart in &charts {
                    chart::draw(
                        &package,
                        &mut page,
                        faces,
                        frame,
                        Some(chart.as_str()),
                        &context,
                    );
                }
            }
            prints.push(PagePrint {
                sheet_name: Rc::from(entry.name.as_str()),
                canvas,
                scale: 1.0,
                header_footer: Rc::new(HeaderFooter::default()),
                printed: printed_next,
                first_sheet_page: true,
            });
            printed_next += 1;
            laid.pages.push(page);
            continue;
        }
        let (print_areas, print_titles) =
            print_names(&workbook.defined_names, &workbook.sheets, index);
        let sheet = worksheet(
            &package,
            &target,
            &entry.name,
            print_areas,
            print_titles,
            &shared,
            &styles,
            workbook.date1904,
            drawings.of(&target),
            computed.sheet(&entry.name),
            &mut laid.notes,
        );
        let Some(mut sheet) = sheet else {
            // A part cut short before its worksheet element is already named with the part, so the
            // sheet is not named twice.
            if matches!(
                package.refused_for(&target),
                Some(super::PartBound::CutShort)
            ) {
                continue;
            }
            // A sheet whose part the package does not hold, and one whose part cannot be read as a
            // worksheet, cost the sheet its pages; the line says which sheet, and that no readable
            // part stands for it.
            laid.unshown.push(vocabulary().marks.format(
                "render_sheet_missing",
                &[("name", &sentence_value(entry.name.clone()))],
            ));
            continue;
        };
        sheet.comments = sheet_comments(&package, &target);
        let refused_mark = package.refused_mark();
        drawings.restore_refused(&package, &target);
        let pages = laid.pages.len();
        let every_page = draw(
            &mut laid,
            &mut sheet,
            &styles,
            &package,
            &entry.name,
            &target,
            faces,
            &drawings,
            &mut printed_next,
            &mut prints,
        );
        if laid.pages.len() == pages {
            package.refused_restore(refused_mark);
        }
        cached = cached.saturating_add(sheet.cached);
        if !every_page {
            complete = false;
            break;
        }
        if sheet.merges_truncated.get() {
            laid.unshown.push(
                vocabulary()
                    .marks
                    .get("render_merges_truncated")
                    .to_string(),
            );
        }
        if sheet.conditional_truncated.get() {
            laid.unshown.push(
                vocabulary()
                    .marks
                    .get("render_conditional_truncated")
                    .to_string(),
            );
        }
    }
    let total_pages = laid.pages.len();
    for (page, print) in laid.pages.iter_mut().zip(prints.iter()) {
        draw_header_footer(page, faces, print, total_pages, file_name, formula);
    }
    // A workbook that drew a formula's value from the file's cache says so once, with the document's
    // other notes: the page drew what the file stated, and the count is what the document drew that
    // way. One line for the document, because a note is a statement about the document and two
    // sheets drawing one value each are two values, not two identical sentences.
    if cached > 0 {
        laid.notes.push(vocabulary().marks.format(
            "render_formula_cached",
            &[("count", &cached.to_string()), ("s", plural(cached))],
        ));
    }
    if !complete {
        laid.unshown.push(super::finish::truncated_mark());
    }
    // The media, diagram, chart and embedded-object parts the package holds and no page draws are
    // counted from the parts themselves, as a reading of the same package counts them; an embedded
    // object's own preview is the object where the census counts the object's own part, so the parts
    // its frames name are skipped here.
    for line in super::package::unopened(&package, XLSX_BASE, &accounted).drawn() {
        laid.unshown.push(line);
    }
    // An auxiliary part refused for reaching one of its bounds is named, not passed off as absent —
    // each one, as the reading half names each.
    let named: BTreeSet<String> = laid.unshown.iter().cloned().collect();
    laid.unshown.extend(
        package
            .refused_lines()
            .into_iter()
            .filter(|line| !named.contains(line)),
    );
    laid.faces = Some(faces.clone());
    Ok(laid)
}

/// One resolved print area of a sheet: its columns and rows clipped to the sheet's grid, without
/// the repeated title bands.
struct Area {
    columns: Vec<Span>,
    rows: Vec<Span>,
}

/// The exclusive column and row limits of a sheet's used grid.
fn grid_limits(sheet: &Worksheet) -> (u32, u32) {
    (
        sheet.max_column.saturating_add(1),
        sheet.max_row.saturating_add(1),
    )
}

/// One stated span clipped to `[min, limit]`, and whether the grid limit clipped it.
fn clip_span(span: Span, min: u32, limit: u32) -> (Span, bool) {
    let first = span.0.max(min).min(limit);
    let last = span.1.min(limit).max(first);
    ((first, last), span.1 > limit)
}

/// One page's printed-page metadata, kept until every sheet's pages are laid out so the printed
/// fields can read the document's total page count.
struct PagePrint {
    sheet_name: Rc<str>,
    canvas: Canvas,
    scale: f64,
    header_footer: Rc<HeaderFooter>,
    printed: usize,
    first_sheet_page: bool,
}

/// The print areas a sheet draws: its stated areas clipped to its grid and without its repeated
/// titles, or one area over the whole grid when it states none.
fn resolved_areas(sheet: &Worksheet, title_columns: &[Span], title_rows: &[Span]) -> Vec<Area> {
    let (column_limit, row_limit) = grid_limits(sheet);
    let areas = if sheet.print_areas.is_empty() {
        vec![((0, column_limit), (1, row_limit))]
    } else {
        sheet
            .print_areas
            .iter()
            .map(|range| {
                (
                    clip_span(range.columns.unwrap_or((0, column_limit)), 0, column_limit).0,
                    clip_span(range.rows.unwrap_or((1, row_limit)), 1, row_limit).0,
                )
            })
            .collect()
    };
    areas
        .into_iter()
        .map(|(columns, rows)| Area {
            columns: subtract_spans(columns, title_columns),
            rows: subtract_spans(rows, title_rows),
        })
        .collect()
}

/// How many stated print areas or print titles reach past the sheet's used grid and are clipped to
/// it.
fn clipped_print_setup(sheet: &Worksheet) -> usize {
    let (column_limit, row_limit) = grid_limits(sheet);
    let area = sheet.print_areas.iter().any(|range| {
        range
            .columns
            .is_some_and(|span| clip_span(span, 0, column_limit).1)
            || range
                .rows
                .is_some_and(|span| clip_span(span, 1, row_limit).1)
    });
    let titles = sheet
        .print_titles
        .columns
        .iter()
        .any(|&span| clip_span(span, 0, column_limit).1)
        || sheet
            .print_titles
            .rows
            .iter()
            .any(|&span| clip_span(span, 1, row_limit).1);
    usize::from(area) + usize::from(titles)
}

/// The row-number band's width and the column-letter band's height, in points: zero when the sheet
/// does not print its headings.
fn heading_bands(sheet: &Worksheet) -> (f64, f64) {
    if sheet.print_headings {
        (HEADING_COLUMN_PT, HEADING_ROW_PT)
    } else {
        (0.0, 0.0)
    }
}

/// The effective print scale: a fit-to-page request's uniform scale, capped at 1.0, else the
/// stated pageSetup scale. Repeated titles and headings count on every fitted page, so they are
/// repeated in the width and height the fit must hold.
fn effective_scale(
    sheet: &Worksheet,
    areas: &[Area],
    title_width: f64,
    title_height: f64,
    columns: &[f64],
    rows: &[f64],
    headings: (f64, f64),
) -> f64 {
    if !sheet.fit_to_page {
        return sheet.scale;
    }
    let mut max_width = 0.0_f64;
    let mut max_height = 0.0_f64;
    for area in areas {
        max_width = max_width.max(spans_width(&area.columns, columns));
        max_height = max_height.max(spans_height(&area.rows, rows));
    }
    let mut scale = 1.0_f64;
    let width_pages = sheet.fit.0.unwrap_or(1);
    if width_pages > 0 {
        let pages = f64::from(width_pages);
        let needed = max_width + pages * (title_width + headings.0);
        if needed > 0.0 {
            scale = scale.min(sheet.geometry.across() * pages / needed);
        }
    }
    let height_pages = sheet.fit.1.unwrap_or(1);
    if height_pages > 0 {
        let pages = f64::from(height_pages);
        let needed = max_height + pages * (title_height + headings.1);
        if needed > 0.0 {
            scale = scale.min(sheet.geometry.down() * pages / needed);
        }
    }
    if !(scale.is_finite() && scale > 0.0) {
        return 1.0;
    }
    let scale = scale.min(1.0);
    let width_limit = usize::try_from(width_pages).unwrap_or(usize::MAX);
    let height_limit = usize::try_from(height_pages).unwrap_or(usize::MAX);
    // Whole columns and rows cannot be split across a page, so the continuous scale above may still
    // leave a column or row past a fitted page; reduce it until the bands themselves fit.
    let fits = |scale: f64| -> bool {
        if !(scale.is_finite() && scale > 0.0) {
            return false;
        }
        let across = sheet.geometry.across() / scale - headings.0 - title_width;
        let down = sheet.geometry.down() / scale - headings.1 - title_height;
        if (width_pages > 0 && across < 0.0) || (height_pages > 0 && down < 0.0) {
            return false;
        }
        areas.iter().all(|area| {
            let columns_fit =
                width_pages == 0 || column_bands_fit(columns, &area.columns, across, width_limit);
            let rows_fit = height_pages == 0 || row_bands_fit(rows, &area.rows, down, height_limit);
            columns_fit && rows_fit
        })
    };
    if fits(scale) {
        return scale;
    }
    let (mut low, mut high) = (0.0_f64, scale);
    for _ in 0..32 {
        let mid = f64::midpoint(low, high);
        if fits(mid) {
            low = mid;
        } else {
            high = mid;
        }
    }
    if low > 0.0 { low } else { scale }
}

/// One sheet's pages, and whether every page it states was drawn.
#[expect(
    clippy::too_many_lines,
    clippy::too_many_arguments,
    reason = "one sheet's whole layout: print areas, fit scaling, page ordering and the bands, with \
              the page metadata they feed"
)]
fn draw(
    laid: &mut Laid,
    sheet: &mut Worksheet,
    styles: &Styles,
    package: &Package<'_>,
    name: &str,
    target: &str,
    faces: &Faces,
    drawings: &Drawings<'_>,
    printed_next: &mut usize,
    prints: &mut Vec<PagePrint>,
) -> bool {
    let bound = vocabulary().render.pages_max;
    // The bound is checked before the grid's offsets are built: a sheet whose rows or columns reach
    // a million allocates them only to draw no page, and the caller's truncation is the answer.
    if laid.pages.len() >= bound {
        return false;
    }
    let columns = column_offsets(sheet);
    let conditional = sheet.conditional_data(styles, &drawings.theme);
    let wrap = wrap_plan(sheet, styles, faces, &columns);
    let rows = row_offsets(sheet, &wrap.heights);
    let (column_limit, row_limit) = grid_limits(sheet);
    let title_columns = clipped_spans(sheet.print_titles.columns.clone(), 0, column_limit);
    let title_rows = clipped_spans(sheet.print_titles.rows.clone(), 1, row_limit);
    let areas = resolved_areas(sheet, &title_columns, &title_rows);
    let headings = heading_bands(sheet);
    let title_width = spans_width(&title_columns, &columns);
    let title_height = spans_height(&title_rows, &rows);
    let scale = effective_scale(
        sheet,
        &areas,
        title_width,
        title_height,
        &columns,
        &rows,
        headings,
    );
    sheet.scale = scale;
    let (heading_width, heading_height) = headings;
    let clipped_print_options = clipped_print_setup(sheet);
    let across = (sheet.geometry.across() / scale - heading_width - title_width).max(0.0);
    let down = (sheet.geometry.down() / scale - heading_height - title_height).max(0.0);
    let sheet_name: Rc<str> = Rc::from(name);
    let header_footer = Rc::new(std::mem::take(&mut sheet.header_footer));
    let honour_columns = !(sheet.fit_to_page && sheet.fit.0.unwrap_or(1) > 0);
    let honour_rows = !(sheet.fit_to_page && sheet.fit.1.unwrap_or(1) > 0);
    let frames = PageFrames::new(
        sheet,
        &columns,
        &rows,
        &wrap.heights,
        &areas,
        &title_columns,
        &title_rows,
        scale,
        across,
        down,
        honour_columns,
        honour_rows,
    );
    let context = paint::Context::plain(&drawings.theme, &drawings.map);
    let placements = sheet_frames(package, target, &context, faces, &frames);
    drop(frames);
    let mut complete = true;
    let mut sheet_page = 0_usize;
    let mut printed = if sheet.use_first_page_number {
        usize::try_from(sheet.first_page_number.unwrap_or(1)).unwrap_or(1)
    } else {
        *printed_next
    };
    'areas: for area in &areas {
        let (column_bands, columns_complete) =
            column_bands(sheet, &columns, &area.columns, across, honour_columns);
        let (row_bands, rows_complete) = row_bands(sheet, &rows, &area.rows, down, honour_rows);
        complete &= columns_complete && rows_complete;
        let combinations: Vec<(&Vec<Span>, &Vec<Span>)> = match sheet.page_order {
            PageOrder::DownThenOver => column_bands
                .iter()
                .flat_map(|column| row_bands.iter().map(move |row| (column, row)))
                .collect(),
            PageOrder::OverThenDown => row_bands
                .iter()
                .flat_map(|row| column_bands.iter().map(move |column| (column, row)))
                .collect(),
        };
        for (content_columns, content_rows) in combinations {
            if laid.pages.len() >= bound {
                complete = false;
                break 'areas;
            }
            sheet_page += 1;
            let mut page = Page::new(sheet.geometry.size.width, sheet.geometry.size.height);
            // What the picture is a picture of: a sheet's pages are numbered within the sheet, so a
            // page of a workbook says which sheet it belongs to.
            page.identity.source = Some(vocabulary().marks.format(
                "render_sheet_source",
                &[
                    ("name", &sentence_value(name.to_string())),
                    ("n", &sheet_page.to_string()),
                ],
            ));
            let opening = sheet_page == 1;
            if opening {
                for line in &sheet.stated {
                    page.state(line.clone());
                }
                if sheet.formulas > 0 {
                    page.add_unshown(UnshownKind::Formula, sheet.formulas);
                }
                let options = sheet.unhonoured_print_options
                    + clipped_print_options
                    + usize::from(sheet.draft);
                if options > 0 {
                    page.add_unshown(UnshownKind::PrintOption, options);
                }
            }
            let mut page_columns = title_columns.clone();
            page_columns.extend(content_columns.iter().copied());
            let mut page_rows = title_rows.clone();
            page_rows.extend(content_rows.iter().copied());
            let column_axis = Axis::new(page_columns, 0, sheet.max_column, |column| {
                sheet.column_width(column)
            });
            let row_axis = Axis::new(page_rows, 1, sheet.max_row, |row| {
                wrap.heights
                    .get(row as usize)
                    .copied()
                    .unwrap_or_else(|| sheet.row_height(row))
            });
            let block_width = (column_axis.end() + heading_width) * scale;
            let block_height = (row_axis.end() + heading_height) * scale;
            let block_left = sheet.geometry.left
                + if sheet.horizontal_centered {
                    (sheet.geometry.across() - block_width).max(0.0) / 2.0
                } else {
                    0.0
                };
            let block_top = sheet.geometry.top
                + if sheet.vertical_centered {
                    (sheet.geometry.down() - block_height).max(0.0) / 2.0
                } else {
                    0.0
                };
            let content_left = block_left + heading_width * scale;
            let content_top = block_top + heading_height * scale;
            let band = Band {
                sheet,
                styles,
                faces,
                package,
                columns: &column_axis,
                rows: &row_axis,
                full_columns: &columns,
                full_rows: &rows,
                areas: &areas,
                title_columns: &title_columns,
                title_rows: &title_rows,
                left_pt: content_left,
                top_pt: content_top,
                wrapped: &wrap.lines,
                wrapped_resolved: &wrap.resolved,
                cf_plans: &conditional.plans,
                cf_membership: &conditional.membership,
                unsupported_conditional: &conditional.unsupported,
                merges: band_merges(sheet, &column_axis, &row_axis),
                opening,
                boxes: std::cell::RefCell::new(HashMap::new()),
                occupied: std::cell::RefCell::new(HashMap::new()),
                theme: &drawings.theme,
                map: &drawings.map,
            };
            band.draw(&mut page, &placements);
            if sheet.print_headings {
                draw_headings(
                    &mut page,
                    faces,
                    sheet,
                    &column_axis,
                    &row_axis,
                    content_left,
                    content_top,
                    block_left,
                    block_top,
                );
            }
            // A column wider than the printable area cannot be banded any narrower, so the values in
            // it are drawn past the page's edge. The page names them, once per page they fall on,
            // rather than leaving the loss to be read as content that is not there.
            let outside = page.named_outside();
            if outside > 0 {
                page.state(vocabulary().marks.format(
                    "render_wide_column",
                    &[("count", &outside.to_string()), ("s", plural(outside))],
                ));
            }
            if sheet.black_and_white {
                greyscale_page(&mut page);
            }
            prints.push(PagePrint {
                sheet_name: Rc::clone(&sheet_name),
                canvas: sheet.geometry,
                scale,
                header_footer: Rc::clone(&header_footer),
                printed,
                first_sheet_page: sheet_page == 1,
            });
            laid.pages.push(page);
            printed += 1;
        }
    }
    *printed_next = printed;
    complete
}

/// Draw the column letters and row numbers along the page's top and left when the sheet prints
/// headings.
#[expect(
    clippy::too_many_arguments,
    reason = "a heading band's axes, its page position and the block it stands in"
)]
fn draw_headings(
    page: &mut Page,
    faces: &Faces,
    sheet: &Worksheet,
    columns: &Axis,
    rows: &Axis,
    content_left: f64,
    content_top: f64,
    block_left: f64,
    block_top: f64,
) {
    let scale = sheet.scale;
    let size = CELL_SIZE_PT * scale;
    let named = Named {
        latin: Some(DEFAULT_FACE.to_string()),
        ..Named::default()
    };
    let metrics = faces.metrics(&named, "A", false, false, size);
    let push = |page: &mut Page, text: String, x: f64, baseline: f64| {
        page.push_text(
            faces,
            Text {
                text,
                geometry: page::TextGeometry {
                    x_pt: x,
                    baseline_pt: baseline,
                    size_pt: size,
                    transform: None,
                },
                style: page::TextStyle {
                    bold: false,
                    italic: false,
                    colour: page::BLACK,
                    spaced: false,
                    named: named.clone(),
                    direction: Direction::Ltr,
                    kerning: false,
                    ligatures: false,
                    letter_spacing_pt: 0.0,
                },
                shape: None,
                reported: None,
                clip_x: None,
                word: None,
                symbols: Vec::new(),
                quiet: false,
                missing: false,
                events: Vec::new(),
            },
        );
    };
    let column_baseline = block_top
        + ((content_top - block_top) - metrics.text_height_pt).max(0.0) / 2.0
        + metrics.ascent_pt;
    for column in columns.indices() {
        if sheet.hidden_column(column) {
            continue;
        }
        let width = columns.cell_end(column) - columns.cell_start(column);
        if width <= 0.0 {
            continue;
        }
        let label = column_letters(usize::try_from(column).unwrap_or_default());
        let run = Run {
            text: &label,
            named: &named,
            bold: false,
            italic: false,
            direction: Direction::Ltr,
            kerning: false,
            ligatures: false,
            letter_spacing_pt: 0.0,
            missing: false,
        };
        let advance = page.measure(faces, &run, size);
        let x = content_left
            + columns.cell_start(column) * scale
            + (width * scale - advance).max(0.0) / 2.0;
        push(page, label, x, column_baseline);
    }
    let row_baseline_base = metrics.ascent_pt;
    for row in rows.indices() {
        if sheet.hidden_row(row) {
            continue;
        }
        let height = rows.cell_end(row) - rows.cell_start(row);
        if height <= 0.0 {
            continue;
        }
        let label = row.to_string();
        let run = Run {
            text: &label,
            named: &named,
            bold: false,
            italic: false,
            direction: Direction::Ltr,
            kerning: false,
            ligatures: false,
            letter_spacing_pt: 0.0,
            missing: false,
        };
        let advance = page.measure(faces, &run, size);
        let x = block_left + ((content_left - block_left) - advance).max(0.0) / 2.0;
        let top = content_top + rows.cell_start(row) * scale;
        let baseline =
            top + ((height * scale) - metrics.text_height_pt).max(0.0) / 2.0 + row_baseline_base;
        push(page, label, x, baseline);
    }
}

/// One colour as its luminance greyscale, for a black-and-white print.
fn grey(colour: Colour) -> Colour {
    let luminance = 0.2126 * colour[0] + 0.7152 * colour[1] + 0.0722 * colour[2];
    [luminance, luminance, luminance]
}

/// Convert every colour drawn on a page to greyscale.
fn greyscale_page(page: &mut Page) {
    for item in &mut page.items {
        match item {
            Item::Text(text) => text.style.colour = grey(text.style.colour),
            Item::Rule(rule) => rule.colour = grey(rule.colour),
            Item::Path(path) => path.colour = grey(path.colour),
            Item::Shape(shape) => {
                for path in &mut shape.paths {
                    match &mut path.fill {
                        page::Fill::Solid(ink) => ink.colour = grey(ink.colour),
                        page::Fill::Gradient(gradient) => {
                            for (_, ink) in &mut gradient.stops {
                                ink.colour = grey(ink.colour);
                            }
                        }
                        page::Fill::Picture { treatment, .. } => treatment.greyscale = true,
                        page::Fill::None => {}
                    }
                    if let Some(stroke) = &mut path.stroke {
                        stroke.ink.colour = grey(stroke.ink.colour);
                    }
                }
                for effect in &mut shape.effects {
                    if let page::Effect::Shadow { ink, .. } = effect {
                        ink.colour = grey(ink.colour);
                    }
                }
            }
        }
    }
}

/// One printed header or footer's formatting state.
#[derive(Clone, Default)]
struct PrintState {
    bold: bool,
    italic: bool,
    underline: bool,
    font: Option<String>,
    size: Option<f64>,
}

/// Which of a printed line's three sections a run stands in.
#[derive(Clone, Copy, PartialEq, Eq)]
enum PrintAlign {
    Left,
    Center,
    Right,
}

/// A printed header or footer's resolved runs, in its three sections.
#[derive(Default)]
struct PrintSections {
    left: Vec<(PrintState, String)>,
    center: Vec<(PrintState, String)>,
    right: Vec<(PrintState, String)>,
}

impl PrintSections {
    /// Append one run to the section `align` names.
    fn push(&mut self, align: PrintAlign, state: PrintState, text: String) {
        let section = match align {
            PrintAlign::Left => &mut self.left,
            PrintAlign::Center => &mut self.center,
            PrintAlign::Right => &mut self.right,
        };
        section.push((state, text));
    }
}

/// Parse a printed header or footer's codes into its three sections, naming codes the page cannot
/// draw, does not know, or needs a moment for.
#[expect(
    clippy::too_many_lines,
    reason = "one parser over the format's header and footer code table"
)]
fn parse_print_codes(
    page: &mut Page,
    text: &str,
    print: &PagePrint,
    total: usize,
    file_name: &str,
    formula: &crate::FormulaInput,
) -> PrintSections {
    let mut sections = PrintSections::default();
    let mut state = PrintState::default();
    let mut align = PrintAlign::Center;
    let mut buffer = String::new();
    let moment = formula.moment.map(super::moment_date_time);
    let mut chars = text.chars().peekable();
    let flush = |sections: &mut PrintSections,
                 align: PrintAlign,
                 state: &PrintState,
                 buffer: &mut String| {
        if !buffer.is_empty() {
            sections.push(align, state.clone(), std::mem::take(buffer));
        }
    };
    while let Some(character) = chars.next() {
        if character != '&' {
            buffer.push(character);
            continue;
        }
        let Some(code) = chars.next() else {
            buffer.push('&');
            break;
        };
        match code {
            '&' => buffer.push('&'),
            'L' | 'C' | 'R' => {
                flush(&mut sections, align, &state, &mut buffer);
                align = match code {
                    'L' => PrintAlign::Left,
                    'C' => PrintAlign::Center,
                    _ => PrintAlign::Right,
                };
            }
            'B' => {
                flush(&mut sections, align, &state, &mut buffer);
                state.bold = !state.bold;
            }
            'I' => {
                flush(&mut sections, align, &state, &mut buffer);
                state.italic = !state.italic;
            }
            'U' => {
                flush(&mut sections, align, &state, &mut buffer);
                state.underline = !state.underline;
            }
            '"' => {
                let mut font = String::new();
                for next in chars.by_ref() {
                    if next == '"' {
                        break;
                    }
                    font.push(next);
                }
                flush(&mut sections, align, &state, &mut buffer);
                let (name, style) = match font.split_once(',') {
                    Some((name, style)) => (name.trim(), Some(style.trim())),
                    None => (font.trim(), None),
                };
                if !name.is_empty() {
                    state.font = Some(name.to_string());
                }
                match style.map(str::to_ascii_lowercase).as_deref() {
                    None => {}
                    Some("regular") => {
                        state.bold = false;
                        state.italic = false;
                    }
                    Some("bold") => {
                        state.bold = true;
                        state.italic = false;
                    }
                    Some("italic") => {
                        state.bold = false;
                        state.italic = true;
                    }
                    Some("bold italic" | "bolditalic") => {
                        state.bold = true;
                        state.italic = true;
                    }
                    Some(_) => {
                        let code = sentence_value(format!("&\"{font}\""));
                        page.state(
                            vocabulary()
                                .marks
                                .format("render_print_code_unhonoured", &[("code", &code)]),
                        );
                    }
                }
            }
            digit if digit.is_ascii_digit() => {
                let mut size = String::from(digit);
                while let Some(next) = chars.peek().copied() {
                    if next.is_ascii_digit() || next == '.' {
                        size.push(next);
                        chars.next();
                    } else {
                        break;
                    }
                }
                flush(&mut sections, align, &state, &mut buffer);
                if let Ok(value) = size.parse::<f64>()
                    && value > 0.0
                {
                    state.size = Some(value);
                }
            }
            'P' => buffer.push_str(&print.printed.to_string()),
            'N' => buffer.push_str(&total.to_string()),
            'D' => {
                if let Some((date, _)) = &moment {
                    buffer.push_str(date);
                } else {
                    page.state(
                        vocabulary()
                            .marks
                            .format("render_print_moment_missing", &[]),
                    );
                }
            }
            'T' => {
                if let Some((_, time)) = &moment {
                    buffer.push_str(time);
                } else {
                    page.state(
                        vocabulary()
                            .marks
                            .format("render_print_moment_missing", &[]),
                    );
                }
            }
            'F' => buffer.push_str(file_name),
            'A' => buffer.push_str(print.sheet_name.as_ref()),
            'G' => {
                flush(&mut sections, align, &state, &mut buffer);
                page.state(vocabulary().marks.format("render_print_picture", &[]));
            }
            'K' => {
                flush(&mut sections, align, &state, &mut buffer);
                consume_print_colour(&mut chars);
                page.state(
                    vocabulary()
                        .marks
                        .format("render_print_code_unhonoured", &[("code", "&K")]),
                );
            }
            'E' | 'S' | 'X' | 'Y' => {
                flush(&mut sections, align, &state, &mut buffer);
                let code = sentence_value(format!("&{code}"));
                page.state(
                    vocabulary()
                        .marks
                        .format("render_print_code_unhonoured", &[("code", &code)]),
                );
            }
            other => {
                flush(&mut sections, align, &state, &mut buffer);
                let code = sentence_value(format!("&{other}"));
                page.state(
                    vocabulary()
                        .marks
                        .format("render_print_field_unknown", &[("code", &code)]),
                );
            }
        }
    }
    flush(&mut sections, align, &state, &mut buffer);
    sections
}

/// Consume the colour argument a `&K` code states: six hex digits, or a theme index, sign and
/// tint such as `01+000`. Leaves the characters in place when no such argument stands there.
fn consume_print_colour(chars: &mut std::iter::Peekable<std::str::Chars<'_>>) {
    let mut lookahead = chars.clone();
    let mut argument = String::new();
    for _ in 0..6 {
        let Some(next) = lookahead.next() else {
            return;
        };
        argument.push(next);
    }
    let hex = |text: &str| text.chars().all(|character| character.is_ascii_hexdigit());
    let rgb = hex(&argument);
    let theme = argument.chars().enumerate().all(|(index, character)| {
        if index == 2 {
            character == '+' || character == '-'
        } else {
            character.is_ascii_hexdigit()
        }
    });
    if rgb || theme {
        for _ in 0..6 {
            chars.next();
        }
    }
}

/// Draw one printed header or footer line in the page's header or footer band.
#[expect(
    clippy::too_many_arguments,
    reason = "one printed line's page, faces, text, page metadata and moment"
)]
fn draw_print_line(
    page: &mut Page,
    faces: &Faces,
    text: &str,
    print: &PagePrint,
    total: usize,
    file_name: &str,
    formula: &crate::FormulaInput,
    header: bool,
) {
    let sections = parse_print_codes(page, text, print, total, file_name, formula);
    let canvas = print.canvas;
    let scale = if print.header_footer.scale_with_doc {
        print.scale
    } else {
        1.0
    };
    let (left, across) = if print.header_footer.align_with_margins {
        (canvas.left, canvas.across())
    } else {
        (0.0, page.geometry.width_pt)
    };
    let footer_bottom = page.geometry.height_pt - canvas.footer;
    for (runs, align) in [
        (sections.left, PrintAlign::Left),
        (sections.center, PrintAlign::Center),
        (sections.right, PrintAlign::Right),
    ] {
        if runs.is_empty() {
            continue;
        }
        let (laid, total_width, ascent, descent) = measure_print_runs(page, faces, runs, scale);
        let mut cursor = match align {
            PrintAlign::Left => left,
            PrintAlign::Center => left + (across - total_width) / 2.0,
            PrintAlign::Right => left + across - total_width,
        };
        let baseline = if header {
            canvas.header + ascent
        } else {
            footer_bottom - descent
        };
        for run in laid {
            let bold = run.state.bold;
            let italic = run.state.italic;
            let underline = run.state.underline;
            let named = Named {
                latin: Some(run.state.font.unwrap_or_else(|| DEFAULT_FACE.to_string())),
                ..Named::default()
            };
            page.push_text(
                faces,
                Text {
                    text: run.text,
                    geometry: page::TextGeometry {
                        x_pt: cursor,
                        baseline_pt: baseline,
                        size_pt: run.size,
                        transform: None,
                    },
                    style: page::TextStyle {
                        bold,
                        italic,
                        colour: page::BLACK,
                        spaced: false,
                        named,
                        direction: Direction::Ltr,
                        kerning: false,
                        ligatures: false,
                        letter_spacing_pt: 0.0,
                    },
                    shape: None,
                    reported: None,
                    clip_x: None,
                    word: None,
                    symbols: Vec::new(),
                    quiet: false,
                    missing: false,
                    events: Vec::new(),
                },
            );
            if underline {
                page::underline(
                    page,
                    cursor,
                    run.advance,
                    baseline,
                    run.size,
                    page::BLACK,
                    page::UnderlineStyle::Single,
                    None,
                    false,
                );
            }
            cursor += run.advance;
        }
    }
}

/// One measured run of a printed header or footer line.
struct PrintRun {
    state: PrintState,
    text: String,
    size: f64,
    advance: f64,
}

/// Measure a printed line's runs, answering them with the line's width and its tallest ascent and
/// deepest descent.
fn measure_print_runs(
    page: &Page,
    faces: &Faces,
    runs: Vec<(PrintState, String)>,
    scale: f64,
) -> (Vec<PrintRun>, f64, f64, f64) {
    let mut laid = Vec::with_capacity(runs.len());
    let mut width = 0.0;
    let mut ascent = 0.0_f64;
    let mut descent = 0.0_f64;
    for (state, text) in runs {
        let size = state.size.unwrap_or(CELL_SIZE_PT) * scale;
        let named = Named {
            latin: Some(
                state
                    .font
                    .clone()
                    .unwrap_or_else(|| DEFAULT_FACE.to_string()),
            ),
            ..Named::default()
        };
        let run = Run {
            text: &text,
            named: &named,
            bold: state.bold,
            italic: state.italic,
            direction: Direction::Ltr,
            kerning: false,
            ligatures: false,
            letter_spacing_pt: 0.0,
            missing: false,
        };
        let advance = page.measure(faces, &run, size);
        let metrics = faces.metrics(&named, &text, state.bold, state.italic, size);
        width += advance;
        ascent = ascent.max(metrics.ascent_pt);
        descent = descent.max(metrics.descent_pt);
        laid.push(PrintRun {
            state,
            text,
            size,
            advance,
        });
    }
    (laid, width, ascent, descent)
}

/// Draw a page's selected header and footer variant.
fn draw_header_footer(
    page: &mut Page,
    faces: &Faces,
    print: &PagePrint,
    total: usize,
    file_name: &str,
    formula: &crate::FormulaInput,
) {
    let header_footer = &print.header_footer;
    let (header, footer) = if header_footer.different_first && print.first_sheet_page {
        (
            header_footer.first_header.as_deref(),
            header_footer.first_footer.as_deref(),
        )
    } else if header_footer.different_odd_even && print.printed.is_multiple_of(2) {
        (
            header_footer.even_header.as_deref(),
            header_footer.even_footer.as_deref(),
        )
    } else {
        (
            header_footer.odd_header.as_deref(),
            header_footer.odd_footer.as_deref(),
        )
    };
    if let Some(text) = header {
        draw_print_line(page, faces, text, print, total, file_name, formula, true);
    }
    if let Some(text) = footer {
        draw_print_line(page, faces, text, print, total, file_name, formula, false);
    }
}

/// A list of names for one report line: the first the vocabulary lets one line hold, and how many the
/// line left out, so a workbook naming a hundred thousand sheets cannot print them all. Only the names
/// the line holds are built — the count is the caller's — so a list of positions does not format every
/// one of them. Names are what it caps: a sheet, a range of hidden positions. A line carrying the words
/// of content that was not drawn has no such cap, because a word neither drawn nor named is the failure
/// the report exists to prevent.
fn names(names: impl Iterator<Item = String>, total: usize) -> String {
    let max = vocabulary().render.report_names_max;
    let listed: Vec<String> = names.take(max).collect();
    let rest = total.saturating_sub(listed.len());
    let line = sentence_value(listed.join(", "));
    if rest == 0 {
        return line;
    }
    format!(
        "{line}{}",
        vocabulary()
            .marks
            .format("render_names_more", &[("count", &rest.to_string())])
    )
}

/// The left edge of each column, in the sheet's own points: one entry per column and one past the
/// last, so a column's right edge is the next entry.
fn column_offsets(sheet: &Worksheet) -> Vec<f64> {
    let mut offsets = Vec::with_capacity(sheet.max_column as usize + 2);
    let mut at = 0.0;
    for column in 0..=sheet.max_column {
        offsets.push(at);
        at += sheet.column_width(column);
    }
    offsets.push(at);
    offsets
}

/// The top edge of each row, in the sheet's own points, indexed by the row's own number: the first
/// entry stands for no row at all.
fn row_offsets(sheet: &Worksheet, heights: &[f64]) -> Vec<f64> {
    let mut offsets = Vec::with_capacity(sheet.max_row as usize + 2);
    let mut at = 0.0;
    offsets.push(at);
    for row in 1..=sheet.max_row {
        offsets.push(at);
        at += heights
            .get(row as usize)
            .copied()
            .unwrap_or_else(|| sheet.row_height(row));
    }
    offsets.push(at);
    offsets
}

/// One line a cell draws: plain text in the cell's face, or the resolved symbol pieces that carry
/// their own faces.
#[derive(Clone)]
enum WrappedLine {
    Plain(String),
    Symbol(Vec<symbol::DrawPiece>),
}

impl WrappedLine {
    fn draw(&self) -> String {
        match self {
            Self::Plain(text) => text.clone(),
            Self::Symbol(pieces) => symbol::draw_pieces(pieces),
        }
    }

    fn reported(&self) -> String {
        match self {
            Self::Plain(text) => text.clone(),
            Self::Symbol(pieces) => pieces
                .iter()
                .map(|piece| piece.reported.as_deref().unwrap_or(piece.draw.as_str()))
                .collect(),
        }
    }

    fn pieces(&self) -> &[symbol::DrawPiece] {
        match self {
            Self::Plain(_) => &[],
            Self::Symbol(pieces) => pieces,
        }
    }
}

/// The pieces that draw each of the sorted character ranges `ranges` of `pieces`, scanning the
/// piece list once.
fn pieces_in_ranges(
    pieces: &[symbol::DrawPiece],
    ranges: &[(usize, usize)],
) -> Vec<Vec<symbol::DrawPiece>> {
    let lengths: Vec<usize> = pieces
        .iter()
        .map(|piece| piece.draw.chars().count())
        .collect();
    let mut out = Vec::with_capacity(ranges.len());
    let mut first = 0usize;
    let mut first_start = 0usize;
    for &(start, end) in ranges {
        while first < pieces.len() && first_start + lengths[first] <= start {
            first_start += lengths[first];
            first += 1;
        }
        let mut line = Vec::new();
        let mut index = first;
        let mut piece_start = first_start;
        while index < pieces.len() && piece_start < end {
            let length = lengths[index];
            let from = start.saturating_sub(piece_start);
            let to = end.min(piece_start + length).saturating_sub(piece_start);
            if from < to {
                line.push(pieces[index].slice_chars(from, to));
            }
            piece_start += length;
            index += 1;
        }
        out.push(line);
    }
    out
}

/// The wrapped lines each cell draws and the row heights they need.
struct WrapPlan {
    lines: HashMap<(u32, u32), Vec<WrappedLine>>,
    resolved: HashMap<(u32, u32), symbol::CellSymbol>,
    heights: Vec<f64>,
}

/// Break every wrapped cell's text into lines and size each unstated row to the tallest wrapped cell
/// it holds.
#[expect(
    clippy::cast_precision_loss,
    clippy::too_many_lines,
    reason = "a wrapped line count is far below 2^53, and one cell's symbol resolution and line breaking sit beside the row-height pass it feeds"
)]
fn wrap_plan(sheet: &Worksheet, styles: &Styles, faces: &Faces, columns: &[f64]) -> WrapPlan {
    let measure_page = Page::measurement(sheet.geometry.size.width, sheet.geometry.size.height);
    let mut lines_map = HashMap::new();
    let mut resolved_map = HashMap::new();
    let mut needed: HashMap<u32, f64> = HashMap::new();
    for (&row, row_cells) in &sheet.cells {
        if sheet.hidden_row(row) {
            continue;
        }
        for cell in row_cells {
            if sheet.hidden_column(cell.column) || sheet.covered(row, cell.column) {
                continue;
            }
            let format = styles.format(cell.style);
            if (!format.wrap && !format.stacked) || cell.text.is_empty() {
                continue;
            }
            let face = styles.face(format.font);
            let resolved =
                symbol::resolve_cell(faces, &face.name, &cell.text, face.bold, face.italic);
            if let Some(resolved) = &resolved {
                resolved_map.insert((row, cell.column), resolved.clone());
            }
            let named = Named {
                latin: Some(face.name.clone()),
                ..Named::default()
            };
            let stated = format
                .right_to_left
                .map(|rtl| if rtl { Direction::Rtl } else { Direction::Ltr });
            let characters: Vec<char> = cell.text.chars().collect();
            let direction = order::base(&characters, stated);
            let last_column = sheet
                .merged
                .get(&(cell.column, row))
                .map_or(cell.column, |(last_column, _)| *last_column);
            let left = offset(columns, cell.column);
            let right = offset(columns, last_column + 1);
            let inner_width = ((right - left) - 2.0 * CELL_INSET_X_PT).max(0.0);
            let lines = if let Some(resolved) = &resolved {
                if format.stacked {
                    resolved
                        .pieces
                        .iter()
                        .flat_map(symbol::DrawPiece::split_chars)
                        .map(|piece| WrappedLine::Symbol(vec![piece]))
                        .collect()
                } else {
                    wrap_symbol_text(
                        &measure_page,
                        faces,
                        resolved,
                        &face,
                        direction,
                        inner_width,
                    )
                }
            } else if format.stacked {
                cell.text
                    .chars()
                    .map(|character| WrappedLine::Plain(character.to_string()))
                    .collect()
            } else {
                wrap_text(
                    &measure_page,
                    faces,
                    &cell.text,
                    &named,
                    &face,
                    direction,
                    inner_width,
                )
                .into_iter()
                .map(WrappedLine::Plain)
                .collect()
            };
            let metrics = cell_metrics(faces, resolved.as_ref(), &named, &cell.text, &face);
            let height = lines.len() as f64 * metrics.text_height_pt + 2.0 * CELL_INSET_Y_PT;
            let entry = needed.entry(row).or_insert(0.0);
            *entry = entry.max(height);
            lines_map.insert((row, cell.column), lines);
        }
    }
    let mut heights = vec![0.0; sheet.max_row as usize + 2];
    for row in 1..=sheet.max_row {
        let base = sheet.row_height(row);
        let height = if sheet.hidden_row(row) {
            0.0
        } else if sheet
            .rows
            .get(&row)
            .is_some_and(|span| span.height_pt.is_some())
        {
            base
        } else {
            base.max(needed.get(&row).copied().unwrap_or(0.0))
        };
        heights[row as usize] = height.clamp(0.0, vocabulary().render.page_pt_max);
    }
    WrapPlan {
        lines: lines_map,
        resolved: resolved_map,
        heights,
    }
}

/// Break `text` into the lines it wraps into in `room` points, at the font's own break opportunities
/// and at whitespace, falling back to one character where a word has nowhere else to break.
fn wrap_text(
    page: &Page,
    faces: &Faces,
    text: &str,
    named: &Named,
    face: &Face,
    direction: Direction,
    room: f64,
) -> Vec<String> {
    let breaks = page::WordBreaks::new(text, true);
    let characters = &breaks.characters;
    if characters.is_empty() {
        return Vec::new();
    }
    let run = Run {
        text,
        named,
        bold: face.bold,
        italic: face.italic,
        direction,
        kerning: false,
        ligatures: false,
        letter_spacing_pt: 0.0,
        missing: false,
    };
    let widths = page.measure_prefixes(faces, &run, face.size_pt);
    let width_of = |from: usize, to: usize| -> f64 {
        widths.get(to).copied().unwrap_or(0.0) - widths.get(from).copied().unwrap_or(0.0)
    };
    wrap_ranges(characters, &breaks, room, width_of)
        .into_iter()
        .map(|(start, end)| characters[start..end].iter().collect())
        .collect()
}

/// The line ranges a cell's characters wrap into, with leading and trailing whitespace trimmed.
fn wrap_ranges(
    characters: &[char],
    breaks: &page::WordBreaks,
    room: f64,
    width_of: impl Fn(usize, usize) -> f64,
) -> Vec<(usize, usize)> {
    let mut opportunities = breaks.opportunities().clone();
    for index in 1..characters.len() {
        if characters[index - 1].is_whitespace() {
            opportunities.insert(index);
        }
    }
    opportunities.insert(characters.len());
    let mut lines = Vec::new();
    let mut start = 0_usize;
    while start < characters.len() {
        while start < characters.len() && characters[start].is_whitespace() {
            start += 1;
        }
        if start >= characters.len() {
            break;
        }
        let mut best = None;
        for &at in opportunities.range(start + 1..=characters.len()) {
            if width_of(start, at) <= room + FIT {
                best = Some(at);
            } else {
                break;
            }
        }
        let cut = best.unwrap_or_else(|| {
            let mut fit = start + 1;
            for at in start + 2..=characters.len() {
                if width_of(start, at) <= room + FIT {
                    fit = at;
                } else {
                    break;
                }
            }
            fit
        });
        let mut end = cut;
        while end > start && characters[end - 1].is_whitespace() {
            end -= 1;
        }
        lines.push((start, end));
        start = cut;
    }
    lines
}

/// Break a symbol cell's drawn text into lines, carrying each line's reported text and pieces.
fn wrap_symbol_text(
    page: &Page,
    faces: &Faces,
    resolved: &symbol::CellSymbol,
    face: &Face,
    direction: Direction,
    room: f64,
) -> Vec<WrappedLine> {
    let draw = resolved.draw();
    let breaks = page::WordBreaks::new(&draw, true);
    let characters = &breaks.characters;
    if characters.is_empty() {
        return Vec::new();
    }
    let default_named = Named::default();
    let widths = symbol::prefix_widths_of(&resolved.pieces, |piece| {
        symbol::measure_piece_prefixes(
            page,
            faces,
            piece,
            &default_named,
            face.bold,
            face.italic,
            direction,
            face.size_pt,
        )
    });
    let width_of = |from: usize, to: usize| -> f64 {
        widths.get(to).copied().unwrap_or(0.0) - widths.get(from).copied().unwrap_or(0.0)
    };
    let ranges = wrap_ranges(characters, &breaks, room, width_of);
    pieces_in_ranges(&resolved.pieces, &ranges)
        .into_iter()
        .map(WrappedLine::Symbol)
        .collect()
}

/// The tallest metrics among a symbol cell's resolved pieces, or the cell face's own for ordinary
/// text.
fn cell_metrics(
    faces: &Faces,
    resolved: Option<&symbol::CellSymbol>,
    fallback: &Named,
    text: &str,
    face: &Face,
) -> Metrics {
    let Some(resolved) = resolved else {
        return faces.metrics(fallback, text, face.bold, face.italic, face.size_pt);
    };
    symbol::tallest_metrics(
        faces,
        &resolved.pieces,
        fallback,
        text,
        face.bold,
        face.italic,
        face.size_pt,
    )
}

/// Which sheet axis a band walk runs along.
#[derive(Clone, Copy)]
enum BandDirection {
    Columns,
    Rows,
}

impl BandDirection {
    /// The break id that falls after `index`.
    fn break_key(self, index: u32) -> u32 {
        match self {
            Self::Columns => index + 1,
            Self::Rows => index,
        }
    }

    /// The span an empty axis emits.
    fn empty(self) -> Span {
        match self {
            Self::Columns => (0, 0),
            Self::Rows => (1, 1),
        }
    }
}

/// One axis's band walk: its offsets and spans, the page limit and stated breaks.
struct BandAxis<'a> {
    full: &'a [f64],
    spans: &'a [Span],
    limit: f64,
    breaks: &'a [u32],
    direction: BandDirection,
    bound: usize,
    last_index: u32,
    band: Vec<Span>,
    run: Option<Span>,
    extent: f64,
    count: usize,
}

impl<'a> BandAxis<'a> {
    fn new(
        full: &'a [f64],
        spans: &'a [Span],
        limit: f64,
        breaks: &'a [u32],
        direction: BandDirection,
    ) -> Self {
        Self {
            full,
            spans,
            limit,
            breaks,
            direction,
            bound: vocabulary().render.pages_max,
            last_index: spans.last().map_or(0, |span| span.1.saturating_sub(1)),
            band: Vec::new(),
            run: None,
            extent: 0.0,
            count: 0,
        }
    }

    /// Close the band being built, if it holds any span, and pass it to `emit`.
    fn close(&mut self, emit: &mut impl FnMut(&mut Vec<Span>) -> bool) -> bool {
        if let Some((first, last)) = self.run.take() {
            self.band.push((first, last));
        }
        if self.band.is_empty() {
            return true;
        }
        self.extent = 0.0;
        self.count += 1;
        let keep = emit(&mut self.band);
        self.band.clear();
        keep
    }

    /// Walk the bands, calling `emit` with each band's spans; stops and returns false when `emit`
    /// returns false or the page bound is reached.
    fn walk(mut self, mut emit: impl FnMut(&mut Vec<Span>) -> bool) -> bool {
        for &(span_first, span_last) in self.spans {
            for index in span_first..span_last {
                let (start, end) = (offset(self.full, index), offset(self.full, index + 1));
                let cell = end - start;
                if cell <= 0.0 {
                    continue;
                }
                // A break's `id` is a boundary — the number of rows or columns above it — so a
                // column's own index, counted from zero, is one below the id a break after it
                // states.
                let broken = self
                    .breaks
                    .binary_search(&self.direction.break_key(index))
                    .is_ok();
                if !broken
                    && self.extent > 0.0
                    && self.extent + cell > self.limit + FIT
                    && !self.close(&mut emit)
                {
                    return false;
                }
                if let Some((run_start, run_end)) = self.run
                    && run_end != index
                {
                    self.band.push((run_start, run_end));
                    self.run = None;
                }
                self.run = Some(match self.run {
                    Some((run_start, _)) => (run_start, index + 1),
                    None => (index, index + 1),
                });
                self.extent += cell;
                if broken && !self.close(&mut emit) {
                    return false;
                }
                // The bound stops the walk, not a band the sheet's own last row closes.
                if self.count >= self.bound && index < self.last_index {
                    return false;
                }
            }
        }
        if !self.close(&mut emit) {
            return false;
        }
        if self.count == 0 {
            self.band.push(self.direction.empty());
            return emit(&mut self.band);
        }
        true
    }

    /// The bands this axis holds, and whether all of its indices were banded.
    fn bands(self) -> (Vec<Vec<Span>>, bool) {
        let mut bands = Vec::new();
        let complete = self.walk(|band| {
            bands.push(std::mem::take(band));
            true
        });
        (bands, complete)
    }

    /// Whether the axis bands into at most `pages` bands without truncation.
    fn fits(self, pages: usize) -> bool {
        let mut count = 0_usize;
        self.walk(|_| {
            count += 1;
            count <= pages
        })
    }
}

/// The row bands a sheet's pages hold, each as the spans of rows it draws, and whether the sheet's
/// rows were all banded.
fn row_bands(
    sheet: &Worksheet,
    rows: &[f64],
    spans: &[Span],
    down: f64,
    honour_breaks: bool,
) -> (Vec<Vec<Span>>, bool) {
    let breaks = if honour_breaks {
        sheet.row_breaks.as_slice()
    } else {
        &[]
    };
    BandAxis::new(rows, spans, down, breaks, BandDirection::Rows).bands()
}

/// The column bands a sheet's pages hold, each as the spans of columns it draws, and whether the
/// sheet's columns were all banded.
fn column_bands(
    sheet: &Worksheet,
    columns: &[f64],
    spans: &[Span],
    across: f64,
    honour_breaks: bool,
) -> (Vec<Vec<Span>>, bool) {
    let breaks = if honour_breaks {
        sheet.col_breaks.as_slice()
    } else {
        &[]
    };
    BandAxis::new(columns, spans, across, breaks, BandDirection::Columns).bands()
}

/// Whether `spans` band into at most `limit` column bands at width `across`.
fn column_bands_fit(columns: &[f64], spans: &[Span], across: f64, limit: usize) -> bool {
    BandAxis::new(columns, spans, across, &[], BandDirection::Columns).fits(limit)
}

/// Whether `spans` band into at most `limit` row bands at height `down`.
fn row_bands_fit(rows: &[f64], spans: &[Span], down: f64, limit: usize) -> bool {
    BandAxis::new(rows, spans, down, &[], BandDirection::Rows).fits(limit)
}

/// The edge one border style states in `ink`: its width, dash and compound form.
fn border_edge(style: &str, ink: page::Ink) -> Edge {
    let solid = |width: f64, form: BorderForm| {
        table::stroke(ink, width, None, page::Compound::Single, None, form)
    };
    let dash = |width: f64, pattern: &[f64], form: BorderForm| {
        table::stroke(
            ink,
            width,
            table::scaled_dash(pattern, width),
            page::Compound::Single,
            None,
            form,
        )
    };
    match style {
        "hair" => solid(0.5, BorderForm::Single),
        "thin" => solid(0.75, BorderForm::Single),
        "medium" => solid(1.5, BorderForm::Single),
        "thick" => solid(2.25, BorderForm::Single),
        "double" => table::stroke(
            ink,
            0.75,
            None,
            page::Compound::Double,
            None,
            BorderForm::Double,
        ),
        "dotted" => dash(0.75, &[1.0, 1.0], BorderForm::Dotted),
        "dashed" => dash(0.75, &[4.0, 2.0], BorderForm::Dashed),
        "dashDot" => dash(0.75, &[4.0, 2.0, 1.0, 2.0], BorderForm::DotDash),
        "dashDotDot" => dash(
            0.75,
            &[4.0, 2.0, 1.0, 2.0, 1.0, 2.0],
            BorderForm::DotDotDash,
        ),
        "mediumDashed" => dash(1.5, &[4.0, 2.0], BorderForm::Dashed),
        "mediumDashDot" => dash(1.5, &[4.0, 2.0, 1.0, 2.0], BorderForm::DotDash),
        "mediumDashDotDot" => dash(1.5, &[4.0, 2.0, 1.0, 2.0, 1.0, 2.0], BorderForm::DotDotDash),
        "slantDashDot" => table::stroke(
            ink,
            1.5,
            table::scaled_dash(&[4.0, 2.0, 1.0, 2.0], 1.5),
            page::Compound::Single,
            Some(table::FallbackForm::SlantDashDot),
            BorderForm::DotDash,
        ),
        _ => Edge::none(),
    }
}

/// How a conditional rule paints a cell.
enum CfVisual {
    Bar {
        fraction: f64,
        colour: Colour,
    },
    Scale(Colour),
    Icon {
        set: String,
        rank: usize,
        colour: Colour,
    },
}

/// Whether `range` contains the zero-based column and one-based row.
fn range_contains(range: &Merge, row: u32, column: u32) -> bool {
    range.first.0 <= column && column <= range.last.0 && range.first.1 <= row && row <= range.last.1
}

/// Whether a `cfvo` names a threshold this renderer can evaluate.
fn cfvo_evaluable(cfvo: &Cfvo) -> bool {
    match cfvo.kind.as_str() {
        "min" | "max" => true,
        "num" | "percent" | "percentile" => cfvo.val.is_some(),
        _ => false,
    }
}

/// One conditional format's precomputed thresholds, by rule and threshold.
struct CfPlan {
    thresholds: Vec<Vec<Option<f64>>>,
}

/// A sheet's conditional formats, computed once per sheet.
struct ConditionalData {
    /// Each format's thresholds, by format index.
    plans: Vec<CfPlan>,
    /// The format indices whose ranges cover each stored cell, in format order.
    membership: HashMap<(u32, u32), Vec<usize>>,
    /// The rules the sheet states that this renderer does not draw.
    unsupported: Vec<UnsupportedConditional>,
}

/// One conditional format with rules the renderer cannot draw.
struct UnsupportedConditional {
    /// The format's ranges, for the page intersection test.
    ranges: Vec<Merge>,
    /// The format's range text, as its mark prints it.
    sqref: String,
    /// The kind of the rule the page does not draw.
    kind: String,
}

/// One conditional format's thresholds from the numeric values its ranges hold.
fn cf_plan(format: &ConditionalFormat, values: Vec<f64>) -> CfPlan {
    let min = values.iter().copied().reduce(f64::min).unwrap_or(0.0);
    let max = values.iter().copied().reduce(f64::max).unwrap_or(0.0);
    let sorted = if format
        .rules
        .iter()
        .any(|rule| rule.cfvos.iter().any(|cfvo| cfvo.kind == "percentile"))
    {
        let mut sorted = values;
        sorted.sort_by(f64::total_cmp);
        sorted
    } else {
        Vec::new()
    };
    let thresholds = format
        .rules
        .iter()
        .map(|rule| {
            rule.cfvos
                .iter()
                .map(|cfvo| cf_threshold(cfvo, min, max, &sorted))
                .collect()
        })
        .collect();
    CfPlan { thresholds }
}

/// The numeric threshold a `cfvo` states against a rule range's minimum, maximum and sorted values.
fn cf_threshold(cfvo: &Cfvo, min: f64, max: f64, sorted: &[f64]) -> Option<f64> {
    let threshold = match cfvo.kind.as_str() {
        "min" => min,
        "max" => max,
        "num" => cfvo.val?,
        "percent" => min + (max - min) * cfvo.val? / 100.0,
        "percentile" => percentile(sorted, cfvo.val?),
        _ => return None,
    };
    threshold.is_finite().then_some(threshold)
}

/// The percentile `percent` (0..100) of already-sorted `values`, interpolating between the two
/// nearest values.
#[expect(
    clippy::cast_precision_loss,
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    reason = "a rule's value list is far below 2^53 and its position is clamped to the list"
)]
fn percentile(sorted: &[f64], percent: f64) -> f64 {
    if sorted.is_empty() {
        return 0.0;
    }
    let last = sorted.len() - 1;
    let position = (percent.clamp(0.0, 100.0) / 100.0 * last as f64).clamp(0.0, last as f64);
    let lower = position.floor() as usize;
    let upper = position.ceil() as usize;
    let fraction = position - lower as f64;
    let spread = sorted[upper] - sorted[lower];
    let value = if spread.is_finite() {
        sorted[lower] + spread * fraction
    } else {
        sorted[lower] * (1.0 - fraction) + sorted[upper] * fraction
    };
    if value.is_finite() {
        value
    } else {
        sorted[lower]
    }
}

/// A colour interpolated between two colours at `t` (0..1).
fn mix_colour(from: Colour, to: Colour, t: f64) -> Colour {
    let t = if t.is_finite() {
        t.clamp(0.0, 1.0)
    } else {
        0.0
    };
    std::array::from_fn(|index| {
        let spread = to[index] - from[index];
        let value = if spread.is_finite() {
            from[index] + spread * t
        } else {
            from[index] * (1.0 - t) + to[index] * t
        };
        if value.is_finite() {
            value
        } else {
            from[index]
        }
    })
}

/// The colour a colour scale gives `value` between its thresholds and stop colours.
fn scale_colour(thresholds: &[f64], colours: &[Colour], value: f64) -> Option<Colour> {
    if thresholds.len() < 2 || colours.len() < 2 {
        return None;
    }
    let last = thresholds.len().min(colours.len()) - 1;
    let mut segment = last - 1;
    for index in 0..last {
        if value <= thresholds[index + 1] {
            segment = index;
            break;
        }
    }
    let low = thresholds[segment];
    let high = thresholds[segment + 1];
    let span = high - low;
    let t = if !span.is_finite() || span.abs() <= FIT {
        0.0
    } else {
        let t = (value - low) / span;
        if t.is_finite() { t } else { 0.0 }
    };
    Some(mix_colour(colours[segment], colours[segment + 1], t))
}

/// The glyph an icon set's rank draws, or `None` for a set this renderer does not know.
fn icon_glyph(set: &str, rank: usize) -> Option<String> {
    let glyphs: &[&str] = match set {
        "3Arrows" | "3ArrowsGray" => &["↓", "→", "↑"],
        "4Arrows" | "4ArrowsGray" => &["↓", "→", "↗", "↑"],
        "5Arrows" | "5ArrowsGray" => &["↓", "↘", "→", "↗", "↑"],
        "3Triangles" => &["▼", "▶", "▲"],
        "3TrafficLights" | "3TrafficLights1" | "3TrafficLights2" | "4TrafficLights" => {
            &["●", "●", "●", "●"]
        }
        "3Symbols" => &["✗", "–", "✓"],
        "3Symbols2" => &["✗", "!", "✓"],
        "3Flags" => &["⚐", "⚐", "⚑"],
        "3Stars" => &["★☆☆", "★★☆", "★★★"],
        "4Rating" => &["★☆☆☆", "★★☆☆", "★★★☆", "★★★★"],
        "5Rating" | "5Ratings" => &["★☆☆☆☆", "★★☆☆☆", "★★★☆☆", "★★★★☆", "★★★★★"],
        "5Quarters" => &["◔", "◑", "◕", "●", "●"],
        "4RedToBlack" => &["●", "●", "●", "●"],
        "5Boxes" => &["⬜", "⬛", "⬛", "⬛", "⬛"],
        _ => return None,
    };
    let index = rank.min(glyphs.len() - 1);
    Some(glyphs[index].to_string())
}

/// A covered box's bounds: its first column, first row, last column and last row.
type BoxBounds = (u32, u32, u32, u32);

/// Each cell's covering box on a band, by cell coordinate.
type BoxCache = std::cell::RefCell<HashMap<(u32, u32), Option<BoxBounds>>>;

/// A row's occupied column intervals, shared across a band's overflow tests.
type Intervals = Rc<Vec<(u32, u32)>>;

/// One page's compacted column or row axis: the page coordinate of each sheet index's start and
/// the spans of sheet indices it draws. Only the drawn spans are stored, so a sheet reaching a far
/// row costs the span it draws rather than the grid it sits in.
struct Axis {
    offsets: Vec<f64>,
    spans: Vec<Span>,
}

impl Axis {
    /// Build an axis over `spans` of sheet indices from `min` to `max`, with `size` giving each
    /// index's extent. Indices outside the spans take no room and no storage; the spans keep the
    /// order given, so repeated title spans stand ahead of the content they precede.
    fn new(spans: Vec<Span>, min: u32, max: u32, size: impl Fn(u32) -> f64) -> Self {
        let spans: Vec<Span> = spans
            .into_iter()
            .map(|(first, last)| (first.max(min), last.min(max.saturating_add(1))))
            .filter(|(first, last)| first < last)
            .collect();
        let mut offsets = Vec::new();
        let mut at = 0.0;
        for &(first, last) in &spans {
            offsets.push(at);
            for index in first..last {
                at += size(index);
                offsets.push(at);
            }
        }
        Self { offsets, spans }
    }

    /// The page-content start and end of cell `index`. A cell no span draws clamps directionally:
    /// its start to the next drawn span in sheet order and its end to the previous one, so a range
    /// clipped into a gap keeps its drawn extent; the pair is inverted when page order reorders
    /// the spans around the gap.
    fn cell_bounds(&self, index: u32) -> (f64, f64) {
        if self.spans.is_empty() {
            return (0.0, 0.0);
        }
        let (first_drawn, last_drawn) = (self.first(), self.last());
        if index < first_drawn {
            return (0.0, 0.0);
        }
        if index >= last_drawn {
            let end = self.end();
            return (end, end);
        }
        let mut base = 0_usize;
        for &(first, last) in &self.spans {
            if index >= first && index < last {
                let offset = base + (index - first) as usize;
                return (self.offsets[offset], self.offsets[offset + 1]);
            }
            base += (last - first) as usize + 1;
        }
        let mut base = 0_usize;
        let mut previous_last = 0_u32;
        let mut next_first = u32::MAX;
        let mut start = self.end();
        let mut end = 0.0;
        for &(first, last) in &self.spans {
            let span_start = self.offsets[base];
            let span_end = self.offsets[base + (last - first) as usize];
            if last <= index && last > previous_last {
                previous_last = last;
                end = span_end;
            }
            if first >= index && first < next_first {
                next_first = first;
                start = span_start;
            }
            base += (last - first) as usize + 1;
        }
        (start, end)
    }

    /// The page-content coordinate of cell `index`'s start.
    fn cell_start(&self, index: u32) -> f64 {
        self.cell_bounds(index).0
    }

    /// The page-content coordinate of cell `index`'s end.
    fn cell_end(&self, index: u32) -> f64 {
        self.cell_bounds(index).1
    }

    /// The page-content start of cell `index`, extended by the sheet offset when `index` lies
    /// outside every drawn span.
    fn full_start(&self, full: &[f64], index: u32) -> f64 {
        let start = self.cell_start(index);
        if self.spans.is_empty() {
            return start;
        }
        let (first, last) = (self.first(), self.last());
        if index < first {
            start + offset(full, index) - offset(full, first)
        } else if index >= last {
            start + offset(full, index) - offset(full, last)
        } else {
            start
        }
    }

    /// The page-content end of cell `index`, extended by the sheet offset when `index` lies
    /// outside every drawn span.
    fn full_end(&self, full: &[f64], index: u32) -> f64 {
        let end = self.cell_end(index);
        if self.spans.is_empty() {
            return end;
        }
        let (first, last) = (self.first(), self.last());
        let after = index.saturating_add(1);
        if index < first {
            end + offset(full, after) - offset(full, first)
        } else if index >= last {
            end + offset(full, after) - offset(full, last)
        } else {
            end
        }
    }

    /// The page-content coordinate of a sheet coordinate, by the span that draws it. A coordinate
    /// shared by spans in page order takes the largest page position; one in an undrawn gap
    /// collapses to the previous drawn span's end; one outside the drawn spans keeps its sheet
    /// offset from the axis's own start or end.
    fn sheet_position(&self, full: &[f64], sheet: f64) -> f64 {
        if self.spans.is_empty() {
            return 0.0;
        }
        let (min_start, max_end) = (offset(full, self.first()), offset(full, self.last()));
        let mut base = 0_usize;
        let mut inside = None;
        let mut boundary: Option<f64> = None;
        let mut previous: Option<(f64, f64)> = None;
        for &(first, last) in &self.spans {
            let start = offset(full, first);
            let end = offset(full, last);
            let page_start = self.offsets[base];
            let page_end = self.offsets[base + (last - first) as usize];
            if sheet > start && sheet < end {
                inside = Some(page_start + (sheet - start));
            } else if (sheet - end).abs() <= FIT || (sheet - start).abs() <= FIT {
                let position = if (sheet - end).abs() <= FIT {
                    page_end
                } else {
                    page_start
                };
                boundary = Some(boundary.map_or(position, |current: f64| current.max(position)));
            }
            if end <= sheet && previous.is_none_or(|(previous_end, _)| end > previous_end) {
                previous = Some((end, page_end));
            }
            base += (last - first) as usize + 1;
        }
        if let Some(position) = inside.or(boundary) {
            return position;
        }
        if sheet <= min_start {
            return sheet - min_start;
        }
        if sheet >= max_end {
            return self.end() + (sheet - max_end);
        }
        previous.map_or_else(|| self.end(), |(_, position)| position)
    }

    /// The page-content extent of the axis.
    fn end(&self) -> f64 {
        self.offsets.last().copied().unwrap_or(0.0)
    }

    /// Whether the page draws sheet index `index`.
    fn contains(&self, index: u32) -> bool {
        contains_index(&self.spans, index)
    }

    /// The spans of sheet indices the page draws.
    fn spans(&self) -> &[Span] {
        &self.spans
    }

    /// The first sheet index the page draws.
    fn first(&self) -> u32 {
        self.spans.iter().map(|span| span.0).min().unwrap_or(0)
    }

    /// One past the last sheet index the page draws.
    fn last(&self) -> u32 {
        self.spans.iter().map(|span| span.1).max().unwrap_or(0)
    }

    /// Every sheet index the page draws, in page order.
    fn indices(&self) -> impl Iterator<Item = u32> + '_ {
        self.spans.iter().flat_map(|&(first, last)| first..last)
    }
}

/// Whether any span holds `index`.
fn contains_index(spans: &[Span], index: u32) -> bool {
    spans
        .iter()
        .any(|&(first, last)| index >= first && index < last)
}

/// `spans` clipped to `[min, max_exclusive)`, sorted and with overlapping or touching spans merged.
fn clipped_spans(spans: Vec<Span>, min: u32, max_exclusive: u32) -> Vec<Span> {
    let mut clipped: Vec<Span> = spans
        .into_iter()
        .map(|(first, last)| (first.max(min), last.min(max_exclusive)))
        .filter(|(first, last)| first < last)
        .collect();
    clipped.sort_unstable();
    let mut merged: Vec<Span> = Vec::with_capacity(clipped.len());
    for (first, last) in clipped {
        match merged.last_mut() {
            Some((_, end)) if first <= *end => *end = (*end).max(last),
            _ => merged.push((first, last)),
        }
    }
    merged
}

/// The parts of `base` that `remove` does not cover.
fn subtract_spans(base: Span, remove: &[Span]) -> Vec<Span> {
    let mut remaining = vec![base];
    for &(remove_first, remove_last) in remove {
        let mut next = Vec::new();
        for (first, last) in remaining {
            if remove_last <= first || remove_first >= last {
                next.push((first, last));
                continue;
            }
            if first < remove_first {
                next.push((first, remove_first.min(last)));
            }
            if remove_last < last {
                next.push((remove_last.max(first), last));
            }
        }
        remaining = next;
    }
    remaining
}

/// The width of a set of column spans, using the sheet's full column offsets.
fn spans_width(spans: &[Span], columns: &[f64]) -> f64 {
    spans
        .iter()
        .map(|&(first, last)| offset(columns, last) - offset(columns, first))
        .sum()
}

/// The height of a set of row spans, using the sheet's full row offsets.
fn spans_height(spans: &[Span], rows: &[f64]) -> f64 {
    spans
        .iter()
        .map(|&(first, last)| offset(rows, last) - offset(rows, first))
        .sum()
}

/// The merged ranges intersecting a band, and each band row's merged column intervals.
struct BandMerges {
    /// The merged ranges observable on the band.
    ranges: Vec<Merge>,
    /// Each band row's merged column intervals, clipped for hidden columns and merged.
    columns: HashMap<u32, Intervals>,
}

/// The merged ranges intersecting a page and each page row's merged column intervals, built in one
/// sweep over the sheet's merges.
fn band_merges(sheet: &Worksheet, columns: &Axis, rows: &Axis) -> BandMerges {
    let mut ranges = Vec::new();
    let mut events: Vec<(u32, (u32, u32), bool)> = Vec::new();
    for range in &sheet.merges {
        let row_hit = rows
            .spans()
            .iter()
            .any(|&(first, last)| range.first.1 < last && range.last.1 >= first);
        let column_hit = columns
            .spans()
            .iter()
            .any(|&(first, last)| range.first.0 < last && range.last.0 >= first);
        if !row_hit {
            continue;
        }
        if column_hit {
            ranges.push(*range);
        }
        let start = range.first.1;
        let end = range.last.1.saturating_add(1);
        let mut first = range.first.0;
        let mut last = range.last.0;
        while first <= last && sheet.hidden_column(first) {
            first += 1;
        }
        while last >= first && sheet.hidden_column(last) {
            last -= 1;
        }
        if first <= last {
            events.push((start, (first, last), true));
            events.push((end, (first, last), false));
        }
    }
    events.sort_by_key(|(row, _, _)| *row);
    let mut columns: HashMap<u32, Intervals> = HashMap::new();
    let mut active: BTreeMap<(u32, u32), usize> = BTreeMap::new();
    let mut index = 0;
    let mut dirty = true;
    let mut current: Option<Intervals> = None;
    let mut page_rows: Vec<u32> = rows.indices().collect();
    page_rows.sort_unstable();
    for row in page_rows {
        while index < events.len() && events[index].0 <= row {
            let (_, interval, add) = events[index];
            if add {
                *active.entry(interval).or_default() += 1;
            } else if let Some(count) = active.get_mut(&interval) {
                *count = count.saturating_sub(1);
                if *count == 0 {
                    active.remove(&interval);
                }
            }
            index += 1;
            dirty = true;
        }
        if active.is_empty() {
            current = None;
            dirty = true;
            continue;
        }
        if dirty || current.is_none() {
            let mut intervals: Vec<(u32, u32)> = Vec::new();
            for &(first, last) in active.keys() {
                if let Some(previous) = intervals.last_mut()
                    && first <= previous.1.saturating_add(1)
                {
                    previous.1 = previous.1.max(last);
                } else {
                    intervals.push((first, last));
                }
            }
            current = Some(Rc::new(intervals));
            dirty = false;
        }
        if let Some(snapshot) = &current {
            columns.insert(row, Rc::clone(snapshot));
        }
    }
    BandMerges { ranges, columns }
}

/// One page's band of the sheet, and everything it needs to draw it.
struct Band<'a> {
    sheet: &'a Worksheet,
    styles: &'a Styles,
    /// The faces the page's text is measured and drawn with.
    faces: &'a Faces,
    /// The package, so the page that draws a picture decodes the part it names and no other.
    package: &'a Package<'a>,
    columns: &'a Axis,
    rows: &'a Axis,
    /// The sheet's full column offsets, for a conditional bar spanning beyond this page and a
    /// drawing anchored to the sheet's own columns.
    full_columns: &'a [f64],
    /// The sheet's full row offsets, for a drawing anchored to the sheet's own rows.
    full_rows: &'a [f64],
    /// The sheet's print areas, and the title spans each page repeats, so a cell outside every
    /// printed page is named even where no band draws it.
    areas: &'a [Area],
    title_columns: &'a [Span],
    title_rows: &'a [Span],
    /// The page's x where the content block starts.
    left_pt: f64,
    /// The page's y where the content block starts.
    top_pt: f64,
    /// The wrapped lines each wrapped cell draws.
    wrapped: &'a HashMap<(u32, u32), Vec<WrappedLine>>,
    /// The resolved symbol cell text the wrapping pass already computed.
    wrapped_resolved: &'a HashMap<(u32, u32), symbol::CellSymbol>,
    /// Each conditional format's precomputed thresholds, by format index.
    cf_plans: &'a [CfPlan],
    /// The conditional formats covering each stored cell, by cell coordinate.
    cf_membership: &'a HashMap<(u32, u32), Vec<usize>>,
    /// Conditional rules the sheet states and this renderer does not draw.
    unsupported_conditional: &'a [UnsupportedConditional],
    /// The merged ranges intersecting this band and each row's merged column intervals.
    merges: BandMerges,
    /// Whether this is the sheet's opening band, where a sheet-wide loss is named once.
    opening: bool,
    /// Each cell's covering merged box on this band, cached across the band's draws.
    boxes: BoxCache,
    /// Each row's occupied column intervals on this band, cached across overflow tests.
    occupied: std::cell::RefCell<HashMap<u32, Intervals>>,
    theme: &'a paint::ThemeScheme,
    map: &'a BTreeMap<String, String>,
}

/// One picture's markup, as the drawing part's tree states it or the streaming anchor falls back
/// to it.
#[derive(Clone, Copy)]
struct PictureSource<'a> {
    properties: Option<&'a Node>,
    blip_fill: Option<&'a Node>,
    alt: Option<&'a str>,
    fallback: Option<&'a str>,
    fallback_svg: Option<&'a str>,
    rotation_deg: Option<f64>,
    rels: Option<&'a BTreeMap<String, String>>,
    /// Issues already read for the picture; `None` reads them from the shape, its fill and `lost`.
    issues: Option<&'a [super::shape::Issue]>,
}

/// One cell's box on a band, in content coordinates.
struct CellBox {
    last_column: u32,
    left: f64,
    top: f64,
    right: f64,
    bottom: f64,
}

impl Band<'_> {
    /// The page's own x for a content x, the scale applied.
    fn x(&self, content: f64) -> f64 {
        self.left_pt + content * self.sheet.scale
    }

    /// The page's own y for a content y.
    fn y(&self, content: f64) -> f64 {
        self.top_pt + content * self.sheet.scale
    }

    /// An anchor's box in this page's content coordinates.
    fn anchored_box(&self, anchor: &Anchor) -> (f64, f64, f64, f64) {
        anchored_box_in(
            anchor,
            self.full_columns,
            self.full_rows,
            self.columns,
            self.rows,
        )
    }

    /// An anchor's box as a page frame, the same way the picture-shape path maps it.
    fn anchor_frame(&self, anchor: &Anchor) -> page::Frame {
        let scale = self.sheet.scale;
        let (left, top, width, height) = self.anchored_box(anchor);
        page::Frame {
            x: held(self.x(left)),
            y: held(self.y(top)),
            width: held(width * scale),
            height: held(height * scale),
        }
    }

    /// A shape plan's page frame, group placement and lost-property flag.
    fn shape_plan_frame(
        &self,
        anchor: &Anchor,
        plan: &ShapePlan,
    ) -> (page::Frame, GroupPlacement, bool) {
        let scale = self.sheet.scale;
        let (left, top, width, height) = self.anchored_box(anchor);
        let ShapeBox {
            frame: boxed,
            placement,
            lost,
        } = shape_box(
            (left, top, width, height),
            &plan.groups,
            plan.properties.as_ref(),
        );
        let frame = page::Frame {
            x: held(self.x(boxed.x)),
            y: held(self.y(boxed.y)),
            width: held(boxed.width * scale),
            height: held(boxed.height * scale),
        };
        (frame, placement, lost)
    }

    /// A picture plan's page frame, group placement and lost-property flag.
    fn picture_plan_frame(
        &self,
        anchor: &Anchor,
        plan: &PicturePlan,
    ) -> (page::Frame, GroupPlacement, bool) {
        let scale = self.sheet.scale;
        let (left, top, width, height) = self.anchored_box(anchor);
        let (boxed, placement, lost) = if plan.groups.is_empty() {
            (
                page::Frame {
                    x: held(left),
                    y: held(top),
                    width: held(width),
                    height: held(height),
                },
                GroupPlacement::identity(),
                false,
            )
        } else {
            let ShapeBox {
                frame,
                placement,
                lost,
            } = shape_box(
                (left, top, width, height),
                &plan.groups,
                plan.properties.as_ref(),
            );
            (frame, placement, lost)
        };
        let frame = page::Frame {
            x: held(self.x(boxed.x)),
            y: held(self.y(boxed.y)),
            width: held(boxed.width * scale),
            height: held(boxed.height * scale),
        };
        (frame, placement, lost)
    }

    /// The fill and picture a shape plan inherits from its enclosing groups, with their issues.
    fn shape_group_paint(
        &self,
        plan: &ShapePlan,
        rels: &BTreeMap<String, String>,
    ) -> (
        Option<Fill>,
        Option<paint::PictureFill>,
        Vec<super::shape::Issue>,
    ) {
        let base = paint::Context::with_rels(self.theme, self.map, rels);
        let mut group_fill: Option<Fill> = None;
        let mut group_picture: Option<paint::PictureFill> = None;
        let mut group_issues = Vec::new();
        for group in &plan.groups {
            let mut own_picture = None;
            let fill = super::shape::fill_child(group).map(|element| {
                let context = base.with_group_paint(group_fill.as_ref(), group_picture.as_ref());
                let read = paint::fill_element(element, &context, &mut group_issues);
                own_picture = read.picture;
                read.fill
            });
            if let Some(fill) = fill {
                group_picture = own_picture;
                group_fill = Some(fill);
            }
        }
        (group_fill, group_picture, group_issues)
    }

    /// Read a shape plan at its group-resolved frame, with the issues its groups raised.
    fn read_shape(
        &self,
        anchor: &Anchor,
        plan: &ShapePlan,
        rels: &BTreeMap<String, String>,
    ) -> Option<ShapeRead> {
        let (frame, placement, lost) = self.shape_plan_frame(anchor, plan);
        if !frame.draws() {
            return None;
        }
        let (group_fill, group_picture, group_issues) = self.shape_group_paint(plan, rels);
        let base = paint::Context::with_rels(self.theme, self.map, rels);
        let context = base.with_group_paint(group_fill.as_ref(), group_picture.as_ref());
        let mut painted = paint::read(
            plan.properties.as_ref(),
            plan.style.as_ref(),
            frame,
            &context,
        );
        if lost && !painted.issues.contains(&super::shape::Issue::Property) {
            painted.issues.push(super::shape::Issue::Property);
        }
        Some(ShapeRead {
            frame,
            placement,
            group_issues,
            painted,
        })
    }

    /// Draw a shape already read, naming the issues its paint and groups raised.
    fn draw_shape_read(&self, page: &mut Page, plan: &ShapePlan, reading: ShapeRead) -> bool {
        let ShapeRead {
            frame,
            placement,
            group_issues,
            mut painted,
        } = reading;
        super::shape::note_issues(page, group_issues);
        let mut named = !painted.issues.is_empty();
        let paints = painted.paint.paints();
        apply_placement(&mut painted.paint, placement);
        let (item, ..) = if let Some(fill) = painted.picture.take() {
            named = true;
            super::picture::place(
                page,
                self.package,
                &fill,
                plan.alt.as_deref(),
                painted.paint,
                painted.issues,
                |paint| paint::to_item(&paint, frame),
            )
        } else {
            super::shape::note_issues(page, painted.issues);
            let (item, text_rect, transform) = paint::to_item(&painted.paint, frame);
            (super::shape::non_empty(item), text_rect, transform)
        };
        let mut handled = false;
        if let Some(item) = item {
            page.push(item);
            handled = true;
        }
        if plan.text {
            page.add_unshown(UnshownKind::ShapeText, 1);
        } else if !handled && !named && paints {
            page.add_unshown(UnshownKind::Shape, 1);
        }
        handled
    }

    /// Draw the band onto `page`.
    fn draw(&self, page: &mut Page, placements: &[Placement]) {
        let right = self.columns.end();
        let bottom = self.rows.end();
        if self.sheet.gridlines {
            self.gridlines(page, right, bottom);
        }
        self.name_unsupported_conditional(page);
        self.name_split_merges(page);
        // Fills and the fill-shaped conditional formats stand behind every visible cell's text; a
        // merged range's anchor covers the whole box, and its covered cells paint nothing.
        for row in self.rows.indices() {
            let Some(cells) = self.sheet.cells.get(&row) else {
                continue;
            };
            for cell in cells {
                if !self.columns.contains(cell.column)
                    || self.sheet.hidden_row(cell.row)
                    || self.sheet.hidden_column(cell.column)
                    || self.sheet.covered(cell.row, cell.column)
                {
                    continue;
                }
                let cell_box = self.cell_box(cell.row, cell.column, right, bottom);
                let format = self.styles.format(cell.style);
                let fill = self.styles.fill(format.fill);
                self.paint_fill(page, &cell_box, &fill);
                self.draw_conditional_fill(page, cell, &cell_box, cell_box.last_column);
            }
        }
        // A merged range whose anchor states another band continues its fill here.
        for range in &self.merges.ranges {
            if self.columns.contains(range.first.0) && self.rows.contains(range.first.1) {
                continue;
            }
            if self.sheet.hidden_row(range.first.1) || self.sheet.hidden_column(range.first.0) {
                continue;
            }
            let Some(anchor) = self.cell_at(range.first.1, range.first.0) else {
                continue;
            };
            let cell_box = self.merge_box(*range, right, bottom);
            let format = self.styles.format(anchor.style);
            let fill = self.styles.fill(format.fill);
            self.paint_fill(page, &cell_box, &fill);
            self.draw_conditional_fill(page, anchor, &cell_box, range.last.0);
        }
        for row in self.rows.indices() {
            let Some(cells) = self.sheet.cells.get(&row) else {
                continue;
            };
            for cell in cells {
                if !self.columns.contains(cell.column) {
                    continue;
                }
                if cell.text.is_empty()
                    || self.sheet.hidden_row(cell.row)
                    || self.sheet.hidden_column(cell.column)
                    || self.sheet.covered(cell.row, cell.column)
                {
                    continue;
                }
                self.draw_content(page, cell, right, bottom);
            }
        }
        self.draw_comment_indicators(page, right, bottom);
        for sparkline in &self.sheet.sparklines {
            self.draw_sparkline(page, sparkline, right, bottom);
        }
        self.draw_borders(page, right, bottom);
        for placement in placements {
            self.anchored(page, placement);
        }
    }

    /// A cell's box on the band, content coordinates: a merged range's anchor expands to the whole
    /// range, clipped to the band.
    fn cell_box(&self, row: u32, column: u32, right: f64, bottom: f64) -> CellBox {
        let left = self.columns.cell_start(column);
        let top = self.rows.cell_start(row);
        let (last_column, last_row) = self
            .sheet
            .merged
            .get(&(column, row))
            .copied()
            .unwrap_or((column, row));
        let box_right = self.columns.cell_end(last_column).min(right);
        let box_bottom = self.rows.cell_end(last_row).min(bottom);
        CellBox {
            last_column,
            left,
            top,
            right: box_right,
            bottom: box_bottom,
        }
    }

    /// The visible part of a merged range on this band, in content coordinates.
    fn merge_box(&self, range: Merge, right: f64, bottom: f64) -> CellBox {
        let first_column = range.first.0.max(self.columns.first());
        let last_column = range.last.0.min(self.columns.last().saturating_sub(1));
        let first_row = range.first.1.max(self.rows.first());
        let last_row = range.last.1.min(self.rows.last().saturating_sub(1));
        CellBox {
            last_column,
            left: self.columns.cell_start(first_column),
            top: self.rows.cell_start(first_row),
            right: self.columns.cell_end(last_column).min(right),
            bottom: self.rows.cell_end(last_row).min(bottom),
        }
    }

    /// Name a merged range a band's page break splits.
    fn name_split_merges(&self, page: &mut Page) {
        if self.merges.ranges.iter().any(|range| {
            !self.columns.contains(range.first.0)
                || !self.columns.contains(range.last.0)
                || !self.rows.contains(range.first.1)
                || !self.rows.contains(range.last.1)
        }) {
            page.note(
                vocabulary()
                    .marks
                    .get("render_table_merge_split")
                    .to_string(),
            );
        }
    }

    /// The cell stored at `(row, column)`, if the sheet states one.
    fn cell_at(&self, row: u32, column: u32) -> Option<&Cell> {
        let cells = self.sheet.cells.get(&row)?;
        cells
            .binary_search_by_key(&column, |cell| cell.column)
            .ok()
            .map(|index| &cells[index])
    }

    /// The visible box covering `(row, column)`: a merged range's anchor box, or the cell itself.
    fn box_at(&self, row: u32, column: u32) -> Option<(u32, u32, u32, u32, &Cell)> {
        let bounds = {
            let mut boxes = self.boxes.borrow_mut();
            *boxes
                .entry((row, column))
                .or_insert_with(|| self.box_bounds(row, column))
        };
        let (first_column, first_row, last_column, last_row) = bounds?;
        let cell = self.cell_at(first_row, first_column)?;
        Some((first_column, first_row, last_column, last_row, cell))
    }

    /// The box bounds covering `(row, column)`, before its cell is looked up.
    fn box_bounds(&self, row: u32, column: u32) -> Option<BoxBounds> {
        if row == 0
            || !self.rows.contains(row)
            || !self.columns.contains(column)
            || self.sheet.hidden_row(row)
            || self.sheet.hidden_column(column)
        {
            return None;
        }
        match self.sheet.merge_at(row, column) {
            Some(range) => Some((range.first.0, range.first.1, range.last.0, range.last.1)),
            None => Some((column, row, column, row)),
        }
    }

    /// The occupied column intervals of `row`: non-empty text or a merge, cached per band.
    fn occupied_intervals(&self, row: u32) -> Intervals {
        if let Some(found) = self.occupied.borrow().get(&row) {
            return Rc::clone(found);
        }
        let mut intervals: Vec<(u32, u32)> = Vec::new();
        if let Some(cells) = self.sheet.cells.get(&row) {
            for cell in cells {
                if self.sheet.hidden_column(cell.column) || !self.columns.contains(cell.column) {
                    continue;
                }
                if !cell.text.is_empty() {
                    intervals.push((cell.column, cell.column));
                }
            }
        }
        if let Some(merged) = self.merges.columns.get(&row) {
            intervals.extend(merged.iter().copied());
        }
        intervals.sort_unstable();
        let mut merged: Vec<(u32, u32)> = Vec::new();
        for (first, last) in intervals {
            if let Some(previous) = merged.last_mut()
                && first <= previous.1.saturating_add(1)
            {
                previous.1 = previous.1.max(last);
            } else {
                merged.push((first, last));
            }
        }
        let merged = Rc::new(merged);
        self.occupied.borrow_mut().insert(row, Rc::clone(&merged));
        merged
    }

    /// The content x where the nearest occupied cell to the right begins, or `None` when no occupied
    /// cell lies to the right of the cell's box.
    fn clip_right(&self, cell: &Cell, cell_box: &CellBox) -> Option<f64> {
        let intervals = self.occupied_intervals(cell.row);
        let index = intervals.partition_point(|interval| interval.1 <= cell_box.last_column);
        let interval = intervals.get(index)?;
        let first = interval.0.max(cell_box.last_column + 1);
        Some(self.columns.cell_start(first))
    }

    /// The content x where the nearest occupied cell to the left ends, or `None` when no occupied
    /// cell lies to the left of the cell.
    fn clip_left(&self, cell: &Cell) -> Option<f64> {
        let intervals = self.occupied_intervals(cell.row);
        let index = intervals.partition_point(|interval| interval.0 < cell.column);
        let interval = intervals.get(index.checked_sub(1)?)?;
        let last = interval.1.min(cell.column.saturating_sub(1));
        Some(self.columns.cell_end(last))
    }

    /// The printed grid: a hairline along every row's top and every column's left, and along the
    /// band's own last row and column.
    fn gridlines(&self, page: &mut Page, right: f64, bottom: f64) {
        let scale = self.sheet.scale;
        for row in self.rows.indices() {
            if self.sheet.hidden_row(row) {
                continue;
            }
            let y = self.rows.cell_start(row);
            page.push(Item::Rule(Rule {
                x_pt: self.x(0.0),
                y_pt: self.y(y),
                width_pt: right * scale,
                height_pt: GRIDLINE_PT * scale,
                colour: GRIDLINE_COLOUR,
                transform: None,
                restate: None,
            }));
        }
        if !self.rows.spans().is_empty() {
            page.push(Item::Rule(Rule {
                x_pt: self.x(0.0),
                y_pt: self.y(self.rows.end()),
                width_pt: right * scale,
                height_pt: GRIDLINE_PT * scale,
                colour: GRIDLINE_COLOUR,
                transform: None,
                restate: None,
            }));
        }
        for column in self.columns.indices() {
            if self.sheet.hidden_column(column) {
                continue;
            }
            let x = self.columns.cell_start(column);
            page.push(Item::Rule(Rule {
                x_pt: self.x(x),
                y_pt: self.y(0.0),
                width_pt: GRIDLINE_PT * scale,
                height_pt: bottom * scale,
                colour: GRIDLINE_COLOUR,
                transform: None,
                restate: None,
            }));
        }
        if !self.columns.spans().is_empty() {
            page.push(Item::Rule(Rule {
                x_pt: self.x(self.columns.end()),
                y_pt: self.y(0.0),
                width_pt: GRIDLINE_PT * scale,
                height_pt: bottom * scale,
                colour: GRIDLINE_COLOUR,
                transform: None,
                restate: None,
            }));
        }
    }

    /// Paint one cell fill behind the cell's text.
    fn paint_fill(&self, page: &mut Page, cell_box: &CellBox, fill: &CellFill) {
        let scale = self.sheet.scale;
        let width = (cell_box.right - cell_box.left).max(0.0);
        let height = (cell_box.bottom - cell_box.top).max(0.0);
        match fill {
            CellFill::None => {}
            CellFill::Solid(colour) => {
                let Some(ink) = self.styles.ink(*colour, self.theme, None) else {
                    return;
                };
                page.push(Item::Rule(Rule {
                    x_pt: self.x(cell_box.left),
                    y_pt: self.y(cell_box.top),
                    width_pt: width * scale,
                    height_pt: height * scale,
                    colour: ink.colour,
                    transform: None,
                    restate: None,
                }));
            }
            CellFill::Pattern { pattern, .. } => {
                let form = sentence_value(pattern.clone());
                page.state(
                    vocabulary()
                        .marks
                        .format("render_table_fill_form", &[("form", &form)]),
                );
            }
            CellFill::Gradient { kind, stops } => {
                let stops: Vec<(f64, page::Ink)> = stops
                    .iter()
                    .filter_map(|(position, colour)| {
                        self.styles
                            .ink(*colour, self.theme, None)
                            .map(|ink| (*position, ink))
                    })
                    .collect();
                if stops.is_empty() {
                    return;
                }
                let x = self.x(cell_box.left);
                let y = self.y(cell_box.top);
                let w = width * scale;
                let h = height * scale;
                page.push(Item::Shape(page::Shape {
                    paths: vec![page::ShapePath {
                        segments: vec![
                            page::PathSegment::Move(x, y),
                            page::PathSegment::Line(x + w, y),
                            page::PathSegment::Line(x + w, y + h),
                            page::PathSegment::Line(x, y + h),
                            page::PathSegment::Line(x, y),
                        ],
                        fill: Fill::Gradient(page::Gradient { kind: *kind, stops }),
                        stroke: None,
                        space: page::FillSpace {
                            frame: page::Frame {
                                x,
                                y,
                                width: w,
                                height: h,
                            },
                            transform: page::Transform::default(),
                        },
                    }],
                    effects: Vec::new(),
                }));
            }
        }
    }

    /// The visual a cell's conditional rules give it, by rule priority (lower first).
    #[expect(
        clippy::too_many_lines,
        reason = "one conditional rule's threshold, colour and rank resolved together"
    )]
    fn cf_visual(&self, cell: &Cell) -> Option<CfVisual> {
        let mut rules: Vec<(&CfRule, &[Option<f64>])> = Vec::new();
        let formats = self.cf_membership.get(&(cell.row, cell.column))?;
        for &index in formats {
            let format = &self.sheet.conditional[index];
            let thresholds = self.cf_plans[index].thresholds.as_slice();
            for (rule_index, rule) in format.rules.iter().enumerate() {
                if let Some(thresholds) = thresholds.get(rule_index) {
                    rules.push((rule, thresholds.as_slice()));
                }
            }
        }
        rules.sort_by_key(|(rule, _)| rule.priority);
        for (rule, thresholds) in rules {
            match rule.kind.as_str() {
                "dataBar" => {
                    let Some(value) = cell.number else {
                        continue;
                    };
                    if rule.cfvos.len() < 2 {
                        continue;
                    }
                    let (Some(min), Some(max)) = (
                        thresholds.first().copied().flatten(),
                        thresholds.get(1).copied().flatten(),
                    ) else {
                        continue;
                    };
                    let span = max - min;
                    let fraction = if max > min && span.is_finite() && span > 0.0 {
                        let ratio = (value - min) / span;
                        if ratio.is_finite() {
                            ratio.clamp(0.0, 1.0)
                        } else {
                            0.0
                        }
                    } else {
                        0.0
                    };
                    let colour = rule
                        .colours
                        .first()
                        .and_then(|colour| self.styles.ink(*colour, self.theme, None))
                        .map_or_else(data_bar_blue, |ink| ink.colour);
                    return Some(CfVisual::Bar { fraction, colour });
                }
                "colorScale" => {
                    let Some(value) = cell.number else {
                        continue;
                    };
                    if rule.cfvos.len() < 2 || rule.colours.len() < 2 {
                        continue;
                    }
                    let Some(thresholds) = thresholds.iter().copied().collect::<Option<Vec<f64>>>()
                    else {
                        continue;
                    };
                    let colours: Vec<Colour> = rule
                        .colours
                        .iter()
                        .filter_map(|colour| self.styles.ink(*colour, self.theme, None))
                        .map(|ink| ink.colour)
                        .collect();
                    let Some(colour) = scale_colour(&thresholds, &colours, value) else {
                        continue;
                    };
                    return Some(CfVisual::Scale(colour));
                }
                "iconSet" => {
                    let Some(value) = cell.number else {
                        continue;
                    };
                    if rule.cfvos.is_empty() {
                        continue;
                    }
                    let Some(thresholds) = thresholds.iter().copied().collect::<Option<Vec<f64>>>()
                    else {
                        continue;
                    };
                    let satisfied = thresholds
                        .iter()
                        .filter(|threshold| value >= **threshold - FIT)
                        .count();
                    let rank = satisfied.saturating_sub(1);
                    let set = rule
                        .icon_set
                        .clone()
                        .unwrap_or_else(|| "3TrafficLights1".to_string());
                    let colour = rule
                        .colours
                        .first()
                        .map(|colour| self.styles.solid_colour(*colour, self.theme, page::BLACK))
                        .or_else(|| {
                            rule.dxf
                                .and_then(|index| self.styles.dxf(index))
                                .and_then(|dxf| self.dxf_colour(&dxf))
                        })
                        .unwrap_or(page::BLACK);
                    return Some(CfVisual::Icon { set, rank, colour });
                }
                _ => {}
            }
        }
        None
    }

    /// Whether `range` intersects a column and a row this page draws.
    fn page_intersects_conditional(&self, range: &Merge) -> bool {
        self.columns
            .spans()
            .iter()
            .any(|&(first, last)| range.first.0 < last && range.last.0 >= first)
            && self
                .rows
                .spans()
                .iter()
                .any(|&(first, last)| range.first.1 < last && range.last.1 >= first)
    }

    /// Whether `range` overlaps the sheet's used grid at all.
    fn conditional_in_grid(&self, range: &Merge) -> bool {
        range.first.0 <= self.sheet.max_column && range.first.1 <= self.sheet.max_row
    }

    /// Name every conditional rule the page does not draw, once per page it intersects; a rule
    /// whose range lies wholly beyond the sheet's used grid is named on the opening page.
    fn name_unsupported_conditional(&self, page: &mut Page) {
        for format in self.unsupported_conditional {
            let intersects = format
                .ranges
                .iter()
                .any(|range| self.page_intersects_conditional(range));
            let outside = !format
                .ranges
                .iter()
                .any(|range| self.conditional_in_grid(range));
            if !(intersects || (self.opening && outside)) {
                continue;
            }
            let kind = sentence_value(format.kind.clone());
            let range = sentence_value(format.sqref.clone());
            page.state(vocabulary().marks.format(
                "render_conditional_format",
                &[("kind", &kind), ("range", &range)],
            ));
        }
    }

    /// The full content span of a cell range, before a page band clips it.
    fn conditional_span(&self, first_column: u32, last_column: u32) -> (f64, f64) {
        (
            self.columns.full_start(self.full_columns, first_column),
            self.columns.full_end(self.full_columns, last_column),
        )
    }

    /// Draw a cell's conditional data bar or colour-scale fill behind its text. `span_last_column`
    /// is the cell or merged range's last column, so a data bar keeps its fraction across a page
    /// split.
    fn draw_conditional_fill(
        &self,
        page: &mut Page,
        cell: &Cell,
        cell_box: &CellBox,
        span_last_column: u32,
    ) {
        let scale = self.sheet.scale;
        let width = (cell_box.right - cell_box.left).max(0.0);
        let height = (cell_box.bottom - cell_box.top).max(0.0);
        match self.cf_visual(cell) {
            Some(CfVisual::Bar { fraction, colour }) => {
                let (full_left, full_right) = self.conditional_span(cell.column, span_last_column);
                let inner = (full_right - full_left - 2.0 * CELL_INSET_X_PT).max(0.0);
                let bar_right = full_left + inner * fraction;
                let left = cell_box.left.max(full_left);
                let right = cell_box.right.min(bar_right);
                if right > left + FIT {
                    page.push(Item::Rule(Rule {
                        x_pt: self.x(left),
                        y_pt: self.y(cell_box.top),
                        width_pt: (right - left) * scale,
                        height_pt: height * scale,
                        colour,
                        transform: None,
                        restate: None,
                    }));
                }
            }
            Some(CfVisual::Scale(colour)) => {
                page.push(Item::Rule(Rule {
                    x_pt: self.x(cell_box.left),
                    y_pt: self.y(cell_box.top),
                    width_pt: width * scale,
                    height_pt: height * scale,
                    colour,
                    transform: None,
                    restate: None,
                }));
            }
            Some(CfVisual::Icon { .. }) | None => {}
        }
    }

    /// The colour a differential format states through its font or fill.
    fn dxf_colour(&self, dxf: &Dxf) -> Option<Colour> {
        if let Some(font) = &dxf.font {
            return Some(
                self.styles
                    .solid_colour(font.colour, self.theme, page::BLACK),
            );
        }
        match &dxf.fill {
            Some(CellFill::Solid(colour)) => self
                .styles
                .ink(*colour, self.theme, None)
                .map(|ink| ink.colour),
            Some(CellFill::Gradient { stops, .. }) => stops.first().and_then(|(_, colour)| {
                self.styles
                    .ink(*colour, self.theme, None)
                    .map(|ink| ink.colour)
            }),
            _ => None,
        }
    }

    /// Resolve one border side to its edge.
    fn edge_of(&self, side: Option<&BorderSide>) -> Edge {
        let Some(side) = side else {
            return Edge::none();
        };
        let ink = self
            .styles
            .ink(side.colour, self.theme, Some(page::BLACK))
            .unwrap_or(page::Ink::opaque(page::BLACK));
        border_edge(&side.style, ink)
    }

    /// Draw one edge from `from` to `to`, both in page points, naming a fallback form.
    fn draw_edge(&self, page: &mut Page, edge: &Edge, from: (f64, f64), to: (f64, f64)) {
        if edge.is_none() {
            return;
        }
        edge.note_fallback(page);
        edge.scaled(self.sheet.scale).draw(page, from, to);
    }

    /// Whether the carried DejaVu Sans face places every character of `glyph`.
    fn glyph_supported(&self, glyph: &str) -> bool {
        let Some(index) = self.faces.carried_index("DejaVu Sans") else {
            return false;
        };
        let Ok(face) = self.faces.face(index) else {
            return false;
        };
        glyph.chars().all(|character| places(&face, character))
    }

    /// Draw the corner indicator of every visible cell that carries a comment, and name each
    /// comment's text as not drawn.
    fn draw_comment_indicators(&self, page: &mut Page, right: f64, bottom: f64) {
        if self.sheet.comments.is_empty() {
            return;
        }
        let scale = self.sheet.scale;
        let leg = vocabulary().render.comment_indicator_size_pt * scale;
        let colour = super::rgb(vocabulary().render.comment_indicator_colour);
        let mut cells: Vec<_> = self.sheet.comments.iter().collect();
        cells.sort_unstable_by_key(|((column, row), _)| (*column, *row));
        for ((column, row), texts) in cells {
            let (column, row) = (*column, *row);
            let in_grid = column <= self.sheet.max_column && row <= self.sheet.max_row;
            let hidden = self.sheet.hidden_row(row) || self.sheet.hidden_column(column);
            let covered = self.sheet.covered(row, column);
            let on_band = self.columns.contains(column) && self.rows.contains(row);
            let in_print = self.areas.iter().any(|area| {
                (contains_index(self.title_columns, column)
                    || contains_index(&area.columns, column))
                    && (contains_index(self.title_rows, row) || contains_index(&area.rows, row))
            });
            let visible = in_grid && on_band && !hidden && !covered;
            if visible {
                let cell_box = self.cell_box(row, column, right, bottom);
                let x = self.x(cell_box.right);
                let y = self.y(cell_box.top);
                page.push(Item::Shape(page::Shape {
                    paths: vec![page::ShapePath {
                        segments: vec![
                            page::PathSegment::Move(x, y),
                            page::PathSegment::Line(x - leg, y),
                            page::PathSegment::Line(x, y + leg),
                            page::PathSegment::Line(x, y),
                        ],
                        fill: page::Fill::Solid(page::Ink::opaque(colour)),
                        stroke: None,
                        space: page::FillSpace {
                            frame: page::Frame {
                                x: x - leg,
                                y,
                                width: leg,
                                height: leg,
                            },
                            transform: page::Transform::default(),
                        },
                    }],
                    effects: Vec::new(),
                }));
            }
            // A cell the sheet does not draw — hidden, covered by a merge, outside the used range
            // or outside every print area — names its comments once on the sheet's opening page; a
            // cell another band draws names them there.
            let named_here =
                visible || (self.opening && (!in_grid || !in_print || hidden || covered));
            if named_here {
                for text in texts {
                    let words = fault_text(text);
                    page.note(
                        vocabulary()
                            .marks
                            .format("render_comment_text", &[("words", &words)]),
                    );
                }
            }
        }
    }

    /// Draw one cell's icon, wrapped or single text, hashes and rotation.
    #[expect(
        clippy::too_many_lines,
        clippy::cast_precision_loss,
        clippy::cast_possible_truncation,
        clippy::cast_sign_loss,
        reason = "one cell: its text block, wrapping, clipping, alignment, rotation and icon, \
                  with glyph counts far below 2^53 and hash counts clamped non-negative"
    )]
    fn draw_content(&self, page: &mut Page, cell: &Cell, right: f64, bottom: f64) {
        let scale = self.sheet.scale;
        let cell_box = self.cell_box(cell.row, cell.column, right, bottom);
        let left = cell_box.left;
        let top = cell_box.top;
        let format = self.styles.format(cell.style);
        let face = self.styles.face(format.font);
        let owned = if self.wrapped_resolved.contains_key(&(cell.row, cell.column)) {
            None
        } else {
            symbol::resolve_cell(self.faces, &face.name, &cell.text, face.bold, face.italic)
        };
        let resolved = self
            .wrapped_resolved
            .get(&(cell.row, cell.column))
            .or(owned.as_ref());
        let default_named = Named::default();
        let named = if resolved.is_some() {
            default_named.clone()
        } else {
            Named {
                latin: Some(face.name.clone()),
                ..default_named.clone()
            }
        };
        let text_colour = self
            .styles
            .solid_colour(face.colour, self.theme, page::BLACK);
        let stated = format
            .right_to_left
            .map(|rtl| if rtl { Direction::Rtl } else { Direction::Ltr });
        let characters: Vec<char> = cell.text.chars().collect();
        let direction = order::base(&characters, stated);
        let metrics = cell_metrics(self.faces, resolved, &named, &cell.text, &face);
        let line_height = metrics.text_height_pt;
        let ascent = metrics.ascent_pt;
        let inner_left = left + CELL_INSET_X_PT;
        let inner_right = cell_box.right - CELL_INSET_X_PT;
        let inner_top = top + CELL_INSET_Y_PT;
        let inner_bottom = cell_box.bottom - CELL_INSET_Y_PT;
        let inner_width = (inner_right - inner_left).max(0.0);
        let inner_height = (inner_bottom - inner_top).max(0.0);
        let alignment = format.horizontal.unwrap_or(if cell.numeric {
            Horizontal::Right
        } else {
            Horizontal::Left
        });
        let overwide = self.columns.cell_end(cell.column) - self.columns.cell_start(cell.column)
            > self.sheet.geometry.across() / scale;

        let mut lines: Vec<WrappedLine>;
        let mut clip: Option<(Option<f64>, Option<f64>)> = None;
        let mut hashed = false;
        let text_run = Run {
            text: &cell.text,
            named: &named,
            bold: face.bold,
            italic: face.italic,
            direction,
            kerning: false,
            ligatures: false,
            letter_spacing_pt: 0.0,
            missing: false,
        };
        let resolved_advances = if format.stacked {
            None
        } else {
            resolved.map(|resolved| {
                symbol::measure_pieces(
                    page,
                    self.faces,
                    &resolved.pieces,
                    &default_named,
                    face.bold,
                    face.italic,
                    direction,
                    face.size_pt,
                )
            })
        };
        let advance = if format.stacked {
            0.0
        } else if let Some(advances) = &resolved_advances {
            advances.iter().sum()
        } else {
            page.measure(self.faces, &text_run, face.size_pt)
        };
        if cell.numeric && !format.stacked && advance > inner_width + FIT {
            let hash_run = Run {
                text: "#",
                named: &named,
                bold: face.bold,
                italic: face.italic,
                direction,
                kerning: false,
                ligatures: false,
                letter_spacing_pt: 0.0,
                missing: false,
            };
            let hash_advance = page.measure(self.faces, &hash_run, face.size_pt);
            let count = if hash_advance > 0.0 && inner_width > 0.0 {
                ((inner_width + FIT) / hash_advance)
                    .floor()
                    .clamp(1.0, vocabulary().render.hash_chars_max as f64) as usize
            } else {
                0
            };
            let hash_text = "#".repeat(count);
            lines = vec![WrappedLine::Plain(hash_text)];
            hashed = true;
        } else if format.stacked || format.wrap {
            lines = self
                .wrapped
                .get(&(cell.row, cell.column))
                .cloned()
                .unwrap_or_default();
        } else {
            if !cell.numeric && advance > inner_width + FIT {
                let (left, right) = match alignment {
                    Horizontal::Left => (None, self.clip_right(cell, &cell_box)),
                    Horizontal::Right => (self.clip_left(cell), None),
                    Horizontal::Center => (self.clip_left(cell), self.clip_right(cell, &cell_box)),
                };
                if left.is_some() || right.is_some() {
                    clip = Some((left, right));
                }
            }
            lines = vec![if let Some(resolved) = resolved {
                WrappedLine::Symbol(resolved.pieces.clone())
            } else {
                WrappedLine::Plain(cell.text.clone())
            }];
        }
        let fit = if line_height > 0.0 {
            ((inner_height + FIT) / line_height).floor().max(0.0) as usize
        } else {
            lines.len()
        };
        if (format.wrap || format.stacked) && lines.len() > fit {
            let hidden = lines.len() - fit;
            let hidden_lines = sentence_value(
                lines[fit..]
                    .iter()
                    .map(WrappedLine::reported)
                    .collect::<Vec<_>>()
                    .join("; "),
            );
            page.state(vocabulary().marks.format(
                "render_table_clipped",
                &[
                    ("count", &hidden.to_string()),
                    ("s", plural(hidden)),
                    ("lines", &hidden_lines),
                ],
            ));
            lines.truncate(fit);
        }
        let block_height = lines.len() as f64 * line_height;
        let rotated = format.rotation.filter(|degrees| degrees.abs() > FIT);
        let vertical = format.vertical.unwrap_or(VerticalAlign::Bottom);
        let block_offset = if rotated.is_some() {
            ((inner_height - block_height) / 2.0).max(0.0)
        } else {
            vertical.offset(block_height, inner_height)
        };
        let line_gap = if rotated.is_none() {
            vertical.line_gap(block_height, inner_height, lines.len())
        } else {
            0.0
        };
        let transform = rotated.map(|degrees| page::Transform {
            rotation_deg: -degrees,
            centre_x: self.x(f64::midpoint(left, cell_box.right)),
            centre_y: self.y(f64::midpoint(top, cell_box.bottom)),
            ..page::Transform::default()
        });

        let mut icon: Option<(String, Colour, f64)> = None;
        if let Some(CfVisual::Icon { set, rank, colour }) = self.cf_visual(cell) {
            match icon_glyph(&set, rank) {
                Some(glyph) if self.glyph_supported(&glyph) => {
                    let icon_named = Named {
                        latin: Some("DejaVu Sans".to_string()),
                        ..Named::default()
                    };
                    let run = Run {
                        text: &glyph,
                        named: &icon_named,
                        bold: false,
                        italic: false,
                        direction: Direction::Ltr,
                        kerning: false,
                        ligatures: false,
                        letter_spacing_pt: 0.0,
                        missing: false,
                    };
                    let advance = page.measure(self.faces, &run, face.size_pt);
                    icon = Some((glyph, colour, advance));
                }
                _ => {
                    let icon = sentence_value(set);
                    page.state(
                        vocabulary()
                            .marks
                            .format("render_icon_missing", &[("icon", &icon)]),
                    );
                }
            }
        }
        let first_baseline = inner_top + block_offset + ascent;
        if let Some((glyph, colour, _)) = &icon {
            let icon_named = Named {
                latin: Some("DejaVu Sans".to_string()),
                ..Named::default()
            };
            page.push_text(
                self.faces,
                Text {
                    text: glyph.clone(),
                    geometry: page::TextGeometry {
                        x_pt: self.x(inner_left),
                        baseline_pt: self.y(first_baseline),
                        size_pt: face.size_pt * scale,
                        transform: None,
                    },
                    style: page::TextStyle {
                        bold: false,
                        italic: false,
                        colour: *colour,
                        spaced: false,
                        named: icon_named,
                        direction: Direction::Ltr,
                        kerning: false,
                        ligatures: false,
                        letter_spacing_pt: 0.0,
                    },
                    shape: None,
                    reported: None,
                    clip_x: None,
                    word: None,
                    symbols: Vec::new(),
                    quiet: false,
                    missing: false,
                    events: Vec::new(),
                },
            );
        }
        let icon_shift = icon.as_ref().map_or(0.0, |(_, _, advance)| advance + 2.0);
        let indent = f64::from(format.indent) * COLUMN_CHARACTER_PX * POINTS_PER_PIXEL;
        for (index, line) in lines.iter().enumerate() {
            let pieces = line.pieces();
            let plain = pieces.is_empty().then(|| line.draw());
            let measured;
            let (advance, piece_advances): (f64, &[f64]) = if let Some(draw) = &plain {
                let run = Run {
                    text: draw,
                    named: &named,
                    bold: face.bold,
                    italic: face.italic,
                    direction,
                    kerning: false,
                    ligatures: false,
                    letter_spacing_pt: 0.0,
                    missing: false,
                };
                (page.measure(self.faces, &run, face.size_pt), &[])
            } else {
                let advances = if !format.wrap && !format.stacked {
                    resolved_advances.as_deref().unwrap_or(&[])
                } else {
                    measured = symbol::measure_pieces(
                        page,
                        self.faces,
                        pieces,
                        &default_named,
                        face.bold,
                        face.italic,
                        direction,
                        face.size_pt,
                    );
                    &measured
                };
                (advances.iter().sum(), advances)
            };
            let align = if rotated.is_some() || format.stacked {
                Horizontal::Center
            } else {
                alignment
            };
            let x = match align {
                Horizontal::Left => inner_left + icon_shift + indent,
                Horizontal::Right => inner_right - indent - advance,
                Horizontal::Center => inner_left + (inner_width - advance) / 2.0,
            };
            let baseline =
                inner_top + block_offset + index as f64 * (line_height + line_gap) + ascent;
            let line_clip = if let Some((left, right)) = clip {
                Some((left.unwrap_or(x), right.unwrap_or(x + advance)))
            } else if format.wrap && advance > inner_width + FIT {
                Some((inner_left, inner_right))
            } else {
                None
            };
            let make_text = |text: String, x: f64, named: Named, spaced: bool| Text {
                text,
                geometry: page::TextGeometry {
                    x_pt: self.x(x),
                    baseline_pt: self.y(baseline),
                    size_pt: face.size_pt * scale,
                    transform,
                },
                style: page::TextStyle {
                    bold: face.bold,
                    italic: face.italic,
                    colour: text_colour,
                    spaced,
                    named,
                    direction,
                    kerning: false,
                    ligatures: false,
                    letter_spacing_pt: 0.0,
                },
                shape: None,
                reported: None,
                clip_x: line_clip.map(|(from, to)| (self.x(from), self.x(to))),
                word: None,
                symbols: Vec::new(),
                quiet: false,
                missing: false,
                events: Vec::new(),
            };
            let held = page.items.len();
            if let Some(draw) = plain {
                page.push_text(self.faces, make_text(draw, x, named.clone(), true));
            } else {
                let mut cursor = x;
                for (index, (piece, piece_advance)) in pieces
                    .iter()
                    .zip(piece_advances.iter().copied())
                    .enumerate()
                {
                    let piece_named = piece.named.clone().unwrap_or_else(|| default_named.clone());
                    let mut item = make_text(piece.draw.clone(), cursor, piece_named, index == 0);
                    item.reported.clone_from(&piece.reported);
                    item.symbols.clone_from(&piece.unresolved);
                    item.quiet = piece.quiet;
                    item.missing = piece.missing;
                    item.events.clone_from(&piece.events);
                    page.push_text(self.faces, item);
                    cursor += piece_advance;
                }
            }
            // A column the sheet states wider than the printable area cannot be banded any
            // narrower, so a value in it is drawn past the page's side and the page's own line
            // names it; if the run was hashed or clipped it is not the number that crossed.
            if overwide && !hashed && line_clip.is_none() {
                let outside = page.items[held..].iter().any(|item| {
                    matches!(
                        item,
                        Item::Text(text)
                            if Page::drawable(text)
                                && Page::past_side(text, page.geometry.width_pt)
                    )
                });
                if outside {
                    page.name_outside();
                }
            }
        }
    }

    /// Draw one sparkline over its anchor range.
    #[expect(
        clippy::cast_precision_loss,
        reason = "a sparkline holds a handful of values, far below 2^53"
    )]
    fn draw_sparkline(&self, page: &mut Page, sparkline: &Sparkline, right: f64, bottom: f64) {
        let Some(location) = sparkline.location_range else {
            if self.opening {
                page.state(
                    vocabulary()
                        .marks
                        .get("render_sparkline_unreadable")
                        .to_string(),
                );
            }
            return;
        };
        if !self.columns.contains(location.first.0) || !self.rows.contains(location.first.1) {
            return;
        }
        let Some(values) = &sparkline.values else {
            page.state(
                vocabulary()
                    .marks
                    .get("render_sparkline_unreadable")
                    .to_string(),
            );
            return;
        };
        if values.is_empty() {
            page.state(
                vocabulary()
                    .marks
                    .get("render_sparkline_unreadable")
                    .to_string(),
            );
            return;
        }
        let left = self.columns.cell_start(location.first.0);
        let top = self.rows.cell_start(location.first.1);
        let box_right = self.columns.cell_end(location.last.0).min(right);
        let box_bottom = self.rows.cell_end(location.last.1).min(bottom);
        if box_right <= left || box_bottom <= top {
            return;
        }
        let colour = sparkline
            .colour
            .and_then(|colour| self.styles.ink(colour, self.theme, None))
            .map_or(SPARKLINE_BLUE, |ink| ink.colour);
        let min = values.iter().copied().reduce(f64::min).unwrap_or(0.0);
        let max = values.iter().copied().reduce(f64::max).unwrap_or(0.0);
        let mut segments = Vec::new();
        for (index, value) in values.iter().enumerate() {
            let t = if values.len() == 1 {
                0.5
            } else {
                index as f64 / (values.len() - 1) as f64
            };
            let x = left + (box_right - left) * t;
            let y = sparkline_y(top, box_bottom, min, max, *value);
            let point = (self.x(x), self.y(y));
            if index == 0 {
                segments.push(page::PathSegment::Move(point.0, point.1));
            } else {
                segments.push(page::PathSegment::Line(point.0, point.1));
            }
        }
        if values.len() == 1 {
            let point = (
                self.x(f64::midpoint(left, box_right)),
                self.y(f64::midpoint(top, box_bottom)),
            );
            segments = vec![
                page::PathSegment::Move(point.0, point.1),
                page::PathSegment::Line(point.0, point.1),
            ];
        }
        let scale = self.sheet.scale;
        page.push(Item::Shape(page::Shape {
            paths: vec![page::ShapePath {
                segments,
                fill: Fill::None,
                stroke: Some(page::Stroke::solid(page::Ink::opaque(colour), 0.75 * scale)),
                space: page::FillSpace {
                    frame: page::Frame {
                        x: self.x(left),
                        y: self.y(top),
                        width: (box_right - left) * scale,
                        height: (box_bottom - top) * scale,
                    },
                    transform: page::Transform::default(),
                },
            }],
            effects: Vec::new(),
        }));
    }

    /// Draw every cell border in the band, resolving each shared edge once, heavier wins, with a
    /// left-over-above tie.
    fn draw_borders(&self, page: &mut Page, right: f64, bottom: f64) {
        let mut segments = Vec::new();
        for row in self.rows.indices() {
            let Some(cells) = self.sheet.cells.get(&row) else {
                continue;
            };
            for cell in cells {
                if !self.columns.contains(cell.column) {
                    continue;
                }
                if self.sheet.hidden_row(row)
                    || self.sheet.hidden_column(cell.column)
                    || self.sheet.covered(row, cell.column)
                {
                    continue;
                }
                let Some((first_column, first_row, last_column, last_row, own)) =
                    self.box_at(row, cell.column)
                else {
                    continue;
                };
                self.box_segments(
                    page,
                    &mut segments,
                    Merge {
                        first: (first_column, first_row),
                        last: (last_column, last_row),
                    },
                    own,
                    right,
                    bottom,
                );
            }
        }
        for range in &self.merges.ranges {
            if self.columns.contains(range.first.0) && self.rows.contains(range.first.1) {
                continue;
            }
            if self.sheet.hidden_row(range.first.1) || self.sheet.hidden_column(range.first.0) {
                continue;
            }
            let Some(own) = self.cell_at(range.first.1, range.first.0) else {
                continue;
            };
            self.box_segments(page, &mut segments, *range, own, right, bottom);
        }
        for segment in table::merge_segments(segments) {
            if segment.edge.is_none() {
                continue;
            }
            segment.edge.note_fallback(page);
            segment
                .edge
                .scaled(self.sheet.scale)
                .draw(page, segment.from, segment.to);
        }
    }

    /// Push a box's visible border segments, resolving each side against the neighbour of its own
    /// row or column segment.
    #[expect(
        clippy::too_many_lines,
        reason = "one box's four sides resolved per adjacent segment"
    )]
    fn box_segments(
        &self,
        page: &mut Page,
        segments: &mut Vec<table::Segment>,
        range: Merge,
        own: &Cell,
        right: f64,
        bottom: f64,
    ) {
        let (first_column, first_row, last_column, last_row) =
            (range.first.0, range.first.1, range.last.0, range.last.1);
        let first_visible_column = first_column.max(self.columns.first());
        let last_visible_column = last_column.min(self.columns.last().saturating_sub(1));
        let first_visible_row = first_row.max(self.rows.first());
        let last_visible_row = last_row.min(self.rows.last().saturating_sub(1));
        if first_visible_column > last_visible_column || first_visible_row > last_visible_row {
            return;
        }
        let border = self.styles.border(self.styles.format(own.style).border);
        let own_left = self.edge_of(border.left.as_ref());
        let own_right = self.edge_of(border.right.as_ref());
        let own_top = self.edge_of(border.top.as_ref());
        let own_bottom = self.edge_of(border.bottom.as_ref());
        let left = self.columns.cell_start(first_visible_column);
        let top = self.rows.cell_start(first_visible_row);
        let right_edge = self.columns.cell_end(last_visible_column).min(right);
        let bottom_edge = self.rows.cell_end(last_visible_row).min(bottom);

        if self.columns.contains(first_column) {
            let x = self.x(left);
            for row in self.rows.indices() {
                if row < first_visible_row || row > last_visible_row || self.sheet.hidden_row(row) {
                    continue;
                }
                let edge = if first_column > 0
                    && let Some((_, _, _, _, neighbour)) = self.box_at(row, first_column - 1)
                {
                    let other = self.edge_of(
                        self.styles
                            .border(self.styles.format(neighbour.style).border)
                            .right
                            .as_ref(),
                    );
                    Edge::heavier(&other, &own_left)
                } else {
                    own_left.clone()
                };
                segments.push(table::Segment {
                    edge,
                    from: (x, self.y(self.rows.cell_start(row))),
                    to: (x, self.y(self.rows.cell_end(row))),
                });
            }
        }
        if self.columns.contains(last_column) {
            let x = self.x(right_edge);
            for row in self.rows.indices() {
                if row < first_visible_row || row > last_visible_row || self.sheet.hidden_row(row) {
                    continue;
                }
                if self.box_at(row, last_column + 1).is_none() {
                    segments.push(table::Segment {
                        edge: own_right.clone(),
                        from: (x, self.y(self.rows.cell_start(row))),
                        to: (x, self.y(self.rows.cell_end(row))),
                    });
                }
            }
        }
        if self.rows.contains(first_row) {
            let y = self.y(top);
            for column in self.columns.indices() {
                if column < first_visible_column
                    || column > last_visible_column
                    || self.sheet.hidden_column(column)
                {
                    continue;
                }
                let edge = if first_row > 1
                    && let Some((_, _, _, _, neighbour)) = self.box_at(first_row - 1, column)
                {
                    let other = self.edge_of(
                        self.styles
                            .border(self.styles.format(neighbour.style).border)
                            .bottom
                            .as_ref(),
                    );
                    Edge::heavier(&other, &own_top)
                } else {
                    own_top.clone()
                };
                segments.push(table::Segment {
                    edge,
                    from: (self.x(self.columns.cell_start(column)), y),
                    to: (self.x(self.columns.cell_end(column)), y),
                });
            }
        }
        if self.rows.contains(last_row) {
            let y = self.y(bottom_edge);
            for column in self.columns.indices() {
                if column < first_visible_column
                    || column > last_visible_column
                    || self.sheet.hidden_column(column)
                {
                    continue;
                }
                if self.box_at(last_row + 1, column).is_none() {
                    segments.push(table::Segment {
                        edge: own_bottom.clone(),
                        from: (self.x(self.columns.cell_start(column)), y),
                        to: (self.x(self.columns.cell_end(column)), y),
                    });
                }
            }
        }
        if self.columns.contains(first_column) && self.rows.contains(first_row) {
            let diagonal = self.edge_of(border.diagonal.as_ref());
            if !diagonal.is_none() {
                if border.diagonal_up {
                    self.draw_edge(
                        page,
                        &diagonal,
                        (self.x(left), self.y(bottom_edge)),
                        (self.x(right_edge), self.y(top)),
                    );
                }
                if border.diagonal_down {
                    self.draw_edge(
                        page,
                        &diagonal,
                        (self.x(left), self.y(top)),
                        (self.x(right_edge), self.y(bottom_edge)),
                    );
                }
            }
        }
    }

    /// Draw one anchor in drawing order — a picture, a frame named, or a shape — decoding a picture
    /// only where the page that holds it is being laid out.
    fn anchored(&self, page: &mut Page, placement: &Placement) {
        match placement {
            Placement::Frame { column, row, kind } => {
                if self.holds(*column, *row) {
                    page.add_unshown(*kind, 1);
                }
            }
            Placement::Anchored { anchor, content } => {
                self.anchored_content(page, anchor, content);
            }
        }
    }

    /// Draw or name one anchored placement's content.
    #[expect(
        clippy::too_many_lines,
        reason = "one dispatch over the kinds of content an anchor places"
    )]
    fn anchored_content(&self, page: &mut Page, anchor: &Anchor, placed: &PlacementContent) {
        let scale = self.sheet.scale;
        match placed {
            PlacementContent::Picture { part, svg_part } => {
                if !self.holds(anchor.first_column, anchor.first_row) {
                    return;
                }
                let (left, top, width, height) = self.anchored_box(anchor);
                let frame = page::Frame {
                    x: held(self.x(left)),
                    y: held(self.y(top)),
                    width: held(width * scale),
                    height: held(height * scale),
                };
                self.picture(
                    page,
                    frame,
                    GroupPlacement::identity(),
                    false,
                    &PictureSource {
                        properties: None,
                        blip_fill: None,
                        alt: None,
                        fallback: part.as_deref(),
                        fallback_svg: svg_part.as_deref(),
                        rotation_deg: Some(anchor.rotation_deg),
                        rels: None,
                        issues: None,
                    },
                );
            }
            PlacementContent::PictureShape { plan, rels } => {
                if !self.holds(anchor.first_column, anchor.first_row) {
                    return;
                }
                let (frame, placement, lost) = self.picture_plan_frame(anchor, plan);
                self.picture(
                    page,
                    frame,
                    placement,
                    lost,
                    &PictureSource {
                        properties: plan.properties.as_ref(),
                        blip_fill: plan.blip_fill.as_ref(),
                        alt: plan.alt.as_deref(),
                        fallback: None,
                        fallback_svg: None,
                        rotation_deg: None,
                        rels: Some(rels.as_ref()),
                        issues: None,
                    },
                );
            }
            PlacementContent::Shape { plan, rels } => {
                if self.holds(anchor.first_column, anchor.first_row) {
                    self.shape(page, anchor, plan, rels);
                }
            }
            PlacementContent::Chart { part } => {
                if !self.holds(anchor.first_column, anchor.first_row) {
                    return;
                }
                let frame = self.anchor_frame(anchor);
                let context = paint::Context::plain(self.theme, self.map);
                chart::draw(
                    self.package,
                    page,
                    self.faces,
                    frame,
                    part.as_deref(),
                    &context,
                );
            }
            PlacementContent::Diagram { data } => {
                if !self.holds(anchor.first_column, anchor.first_row) {
                    return;
                }
                let frame = self.anchor_frame(anchor);
                let context = paint::Context::plain(self.theme, self.map);
                diagram::draw(
                    self.package,
                    page,
                    self.faces,
                    frame,
                    data.as_deref(),
                    &context,
                );
            }
            PlacementContent::Object {
                part,
                kind,
                preview,
                preview_svg,
                plan,
                rels,
            } => {
                if !self.holds(anchor.first_column, anchor.first_row) {
                    return;
                }
                let empty = BTreeMap::new();
                let rels = rels.as_deref().unwrap_or(&empty);
                let preview_present = preview.is_some() || preview_svg.is_some();
                let (frame, placement, lost) = match plan.as_ref() {
                    Some(ChildPlan::Shape(plan)) => self.shape_plan_frame(anchor, plan),
                    Some(ChildPlan::Picture(plan)) => self.picture_plan_frame(anchor, plan),
                    None => (self.anchor_frame(anchor), GroupPlacement::identity(), false),
                };
                let undecodable = || {
                    preview_present
                        && !preview
                            .as_deref()
                            .is_some_and(|part| self.package.picture_drawable(part))
                        && !preview_svg
                            .as_deref()
                            .is_some_and(|part| self.package.picture_drawable(part))
                };
                let mark_parts = || {
                    if let Some(part) = part.as_deref() {
                        self.package.mark_placed(part);
                    }
                    if let Some(preview) = preview.as_deref() {
                        self.package.mark_placed(preview);
                    }
                    if let Some(svg) = preview_svg.as_deref() {
                        self.package.mark_placed(svg);
                    }
                };
                if !frame.draws() {
                    graphic::name_object(page, part.as_deref(), kind.as_deref(), undecodable());
                    mark_parts();
                    return;
                }
                let drawable = |part: Option<&str>| {
                    part.is_some_and(|part| self.package.picture(part).is_some())
                };
                if drawable(preview.as_deref()) || drawable(preview_svg.as_deref()) {
                    let (drawn, issues) = match plan.as_ref() {
                        Some(ChildPlan::Shape(plan)) => match self.read_shape(anchor, plan, rels) {
                            Some(reading) => {
                                let undrawable =
                                    reading.painted.picture.as_ref().is_some_and(|picture| {
                                        !picture_fill_drawable(self.package, picture)
                                    });
                                if undrawable {
                                    super::shape::note_issues(page, reading.group_issues);
                                    (false, Some(reading.painted.issues))
                                } else {
                                    let drawn = self.draw_shape_read(page, plan, reading);
                                    (drawn, Some(Vec::new()))
                                }
                            }
                            None => (false, None),
                        },
                        Some(ChildPlan::Picture(_)) | None => (false, None),
                    };
                    if !drawn {
                        let (properties, alt, rotation_deg, picture_rels) = match plan.as_ref() {
                            Some(ChildPlan::Shape(plan)) => (
                                plan.properties.as_ref(),
                                plan.alt.as_deref(),
                                None,
                                Some(rels),
                            ),
                            Some(ChildPlan::Picture(plan)) => (
                                plan.properties.as_ref(),
                                plan.alt.as_deref(),
                                None,
                                Some(rels),
                            ),
                            None => (None, None, Some(anchor.rotation_deg), None),
                        };
                        self.picture(
                            page,
                            frame,
                            placement,
                            lost,
                            &PictureSource {
                                properties,
                                blip_fill: None,
                                alt,
                                fallback: preview.as_deref(),
                                fallback_svg: preview_svg.as_deref(),
                                rotation_deg,
                                rels: picture_rels,
                                issues: issues.as_deref(),
                            },
                        );
                    }
                    mark_parts();
                } else {
                    graphic::name_object(page, part.as_deref(), kind.as_deref(), undecodable());
                    mark_parts();
                }
            }
            PlacementContent::Still {
                kind,
                still,
                still_svg,
                part,
            } => {
                if !self.holds(anchor.first_column, anchor.first_row) {
                    return;
                }
                let still_part = still.as_deref();
                let svg_part = still_svg.as_deref();
                let frame = self.anchor_frame(anchor);
                let drawable = still_part.is_some_and(|part| self.package.picture(part).is_some())
                    || svg_part.is_some_and(|part| self.package.picture(part).is_some());
                if drawable && frame.draws() {
                    self.picture(
                        page,
                        frame,
                        GroupPlacement::identity(),
                        false,
                        &PictureSource {
                            properties: None,
                            blip_fill: None,
                            alt: None,
                            fallback: still_part,
                            fallback_svg: svg_part,
                            rotation_deg: Some(anchor.rotation_deg),
                            rels: None,
                            issues: None,
                        },
                    );
                }
                if let Some(still_part) = still_part {
                    self.package.mark_placed(still_part);
                }
                if let Some(svg_part) = svg_part {
                    self.package.mark_placed(svg_part);
                }
                if let Some(part) = part.as_deref() {
                    self.package.mark_placed(part);
                    page.add_part_unshown(*kind, part);
                } else {
                    page.add_unshown(*kind, 1);
                }
            }
        }
    }

    /// Draw one picture as a shape whose fill is the picture, from its own markup when the drawing
    /// part's tree stated it and from the streaming anchor otherwise.
    fn picture(
        &self,
        page: &mut Page,
        frame: page::Frame,
        placement: GroupPlacement,
        lost: bool,
        source: &PictureSource<'_>,
    ) {
        let PictureSource {
            properties,
            blip_fill,
            alt,
            fallback,
            fallback_svg,
            rotation_deg,
            rels,
            issues: source_issues,
        } = *source;
        let context = match rels {
            Some(rels) => paint::Context::with_rels(self.theme, self.map, rels),
            None => paint::Context::plain(self.theme, self.map),
        };
        let mut data_issues = Vec::new();
        let data = match blip_fill {
            Some(node) => Some(paint::picture_fill_data(node, &context, &mut data_issues)),
            None => (fallback.is_some() || fallback_svg.is_some()).then(|| paint::PictureFill {
                part: fallback.map(str::to_string),
                svg_part: fallback_svg.map(str::to_string),
                ..paint::PictureFill::default()
            }),
        };
        if !frame.draws() {
            if let Some(data) = data {
                if let Some(svg) = data.svg_part.as_deref() {
                    self.package.mark_placed(svg);
                }
                if let Some(part) = data.part.as_deref() {
                    self.package.mark_placed(part);
                    page.add_picture_unshown(part);
                } else if let Some(svg) = data.svg_part.as_deref() {
                    page.add_picture_unshown(svg);
                } else {
                    page.add_unshown(UnshownKind::Picture, 1);
                }
            } else {
                page.add_unshown(UnshownKind::Picture, 1);
            }
            return;
        }
        let mut painted = paint::picture_shape(properties, frame, &context);
        if let Some(rotation_deg) = rotation_deg {
            painted.paint.transform.rotation_deg = rotation_deg;
        }
        let Some(data) = data else {
            page.add_unshown(UnshownKind::Picture, 1);
            return;
        };
        let issues = source_issues.map_or_else(
            || {
                let mut issues = std::mem::take(&mut painted.issues);
                issues.extend(data_issues);
                if lost && !issues.contains(&super::shape::Issue::Property) {
                    issues.push(super::shape::Issue::Property);
                }
                issues
            },
            <[super::shape::Issue]>::to_vec,
        );
        let (item, ..) = super::picture::place(
            page,
            self.package,
            &data,
            alt,
            painted.paint,
            issues,
            |mut paint| {
                apply_placement(&mut paint, placement);
                paint::to_item(&paint, frame)
            },
        );
        if let Some(item) = item {
            page.push(item);
        }
    }

    /// Draw one shape anchor, resolving its groups' placement and naming what it does not draw.
    fn shape(
        &self,
        page: &mut Page,
        anchor: &Anchor,
        plan: &ShapePlan,
        rels: &BTreeMap<String, String>,
    ) -> bool {
        let Some(reading) = self.read_shape(anchor, plan, rels) else {
            page.add_unshown(UnshownKind::Shape, 1);
            return false;
        };
        self.draw_shape_read(page, plan, reading)
    }

    /// Whether a cell stands in this band. An anchor numbers its rows from zero and a band's rows
    /// from one.
    fn holds(&self, column: u32, row: u32) -> bool {
        self.columns.contains(column) && self.rows.contains(row + 1)
    }
}

/// One shape's frame, its enclosing group placement and whether a stated transform could not be
/// parsed or composed.
struct ShapeBox {
    frame: page::Frame,
    placement: GroupPlacement,
    lost: bool,
}

/// One shape plan read at its frame, with its group issues and painted properties.
struct ShapeRead {
    frame: page::Frame,
    placement: GroupPlacement,
    group_issues: Vec<super::shape::Issue>,
    painted: paint::Painted,
}

/// The shape's box in content points and the placement its enclosing groups give it.
fn shape_box(
    base: (f64, f64, f64, f64),
    groups: &[Rc<Node>],
    properties: Option<&Node>,
) -> ShapeBox {
    shape_box_of(base, groups.iter().map(Rc::as_ref), properties)
}

/// [`shape_box`] over group elements borrowed directly.
fn shape_box_of<'n>(
    base: (f64, f64, f64, f64),
    groups: impl IntoIterator<Item = &'n Node>,
    properties: Option<&Node>,
) -> ShapeBox {
    let (base_x, base_y, base_width, base_height) = base;
    let anchor = page::Frame {
        x: held(base_x),
        y: held(base_y),
        width: held(base_width),
        height: held(base_height),
    };
    let mut placement = GroupPlacement::identity();
    let mut fallback = anchor;
    let mut lost = false;
    let mut empty = true;
    for (index, group) in groups.into_iter().enumerate() {
        empty = false;
        let xfrm = group.child("a:xfrm");
        let (combined, group_lost) =
            super::shape::compose_group_placement(placement, xfrm, (index == 0).then_some(anchor));
        if group_lost {
            lost = true;
            continue;
        }
        if index > 0 {
            let boxed = xfrm.and_then(super::shape::group_box).unwrap_or(anchor);
            fallback = placement.frame(boxed);
        }
        placement = combined;
    }
    let own_frame = match properties
        .and_then(|node| node.child("a:xfrm"))
        .map(super::shape::shape_frame)
    {
        Some(Ok(frame)) => frame,
        Some(Err(())) => {
            lost = true;
            None
        }
        None => None,
    };
    let mapped = if let Some(frame) = own_frame {
        if empty {
            GroupPlacement::scale_translate(1.0, 1.0, anchor.x, anchor.y).frame(frame)
        } else {
            placement.frame(frame)
        }
    } else {
        fallback
    };
    ShapeBox {
        frame: page::Frame {
            x: held(mapped.x),
            y: held(mapped.y),
            width: held(mapped.width),
            height: held(mapped.height),
        },
        placement,
        lost,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::render::Rendered;
    use crate::render::finish::{self, Drawn, PagePicture, Unsupported};
    use crate::render::{lines_of, pictures_of};
    use crate::vocabulary::Family;
    use std::fmt::Write as _;

    /// [`super::render`] with the default formula input: no moment and no seed, so a volatile
    /// function is uncomputed and a random one uses a seed the engine derives.
    fn laid_out(parts: &[(String, Vec<u8>)], faces: &Faces) -> Result<Laid, Failure> {
        super::render(parts, "book.xlsx", faces, &crate::FormulaInput::default())
    }

    /// The spreadsheet namespace a test workbook states.
    const MAIN_NS: &str = "http://schemas.openxmlformats.org/spreadsheetml/2006/main";
    /// The drawing namespaces a test drawing part states: its own as the default, and the three its
    /// shapes, charts and diagrams are written in.
    const DRAWING_NS: &str = "http://schemas.openxmlformats.org/drawingml/2006/spreadsheetDrawing";
    const SHAPE_NS: &str = "http://schemas.openxmlformats.org/drawingml/2006/main";
    const CHART_NS: &str = "http://schemas.openxmlformats.org/drawingml/2006/chart";
    const DIAGRAM_NS: &str = "http://schemas.openxmlformats.org/drawingml/2006/diagram";

    /// The relationship namespace a test workbook states.
    const REL_NS: &str = "http://schemas.openxmlformats.org/officeDocument/2006/relationships";

    /// The relationship kind naming a worksheet's part.
    const WORKSHEET_REL: &str =
        "http://schemas.openxmlformats.org/officeDocument/2006/relationships/worksheet";

    /// The relationship kind naming a chart's part.
    const CHART_REL: &str =
        "http://schemas.openxmlformats.org/officeDocument/2006/relationships/chart";

    /// A package of one sheet per `(name, sheet part, state)` a test names, in workbook order.
    fn book(sheets: &[(&str, &str, Option<&str>)]) -> Vec<(String, Vec<u8>)> {
        let mut entries = String::new();
        let mut relationships = String::new();
        for (index, (name, _, state)) in sheets.iter().enumerate() {
            let id = index + 1;
            let state = state.map_or_else(String::new, |state| format!(" state=\"{state}\""));
            write!(
                entries,
                "<sheet name=\"{name}\" sheetId=\"{id}\"{state} r:id=\"rId{id}\"/>"
            )
            .expect("writing to a string cannot fail");
            write!(
                relationships,
                "<Relationship Id=\"rId{id}\" Type=\"{WORKSHEET_REL}\" \
                 Target=\"worksheets/sheet{id}.xml\"/>"
            )
            .expect("writing to a string cannot fail");
        }
        let mut parts = vec![
            (
                WORKBOOK_PART.to_string(),
                format!(
                    "<workbook xmlns=\"{MAIN_NS}\" xmlns:r=\"{REL_NS}\"><sheets>{entries}</sheets>\
                     </workbook>"
                )
                .into_bytes(),
            ),
            (
                "xl/_rels/workbook.xml.rels".to_string(),
                format!("<Relationships xmlns=\"http://schemas.openxmlformats.org/package/2006/relationships\">{relationships}</Relationships>").into_bytes(),
            ),
        ];
        for (index, (_, sheet, _)) in sheets.iter().enumerate() {
            parts.push((
                format!("xl/worksheets/sheet{}.xml", index + 1),
                sheet.as_bytes().to_vec(),
            ));
        }
        parts
    }

    /// A worksheet part holding `rows`.
    fn sheet(rows: &str) -> String {
        format!(
            "<worksheet xmlns=\"{MAIN_NS}\" xmlns:r=\"{REL_NS}\"><sheetData>{rows}</sheetData></worksheet>"
        )
    }

    /// An inline string cell.
    fn cell(reference: &str, text: &str) -> String {
        format!("<c r=\"{reference}\" t=\"inlineStr\"><is><t>{text}</t></is></c>")
    }

    /// A formula cell: its text and, when the file states one, the value it caches.
    fn formula(reference: &str, text: &str, cached: Option<&str>) -> String {
        let value = cached.map_or_else(String::new, |value| format!("<v>{value}</v>"));
        format!("<c r=\"{reference}\"><f>{text}</f>{value}</c>")
    }

    /// A sheet's relationship to a drawing part, the relationships that drawing part states, and —
    /// when the sheet states an object — its relationship to the object's own part.
    fn drawing(package: &mut Vec<(String, Vec<u8>)>, relationships: &str, object: bool) {
        let object = if object {
            format!(
                "<Relationship Id=\"{OBJECT_REL}\" Type=\"{REL_NS}/oleObject\" \
                 Target=\"../embeddings/oleObject1.bin\"/>"
            )
        } else {
            String::new()
        };
        package.push((
            "xl/worksheets/_rels/sheet1.xml.rels".to_string(),
            format!(
                "<Relationships xmlns=\"http://schemas.openxmlformats.org/package/2006/relationships\"><Relationship Id=\"rId1\" Type=\"{REL_NS}/drawing\" \
                 Target=\"../drawings/drawing1.xml\"/>{object}</Relationships>"
            )
            .into_bytes(),
        ));
        package.push((
            "xl/drawings/_rels/drawing1.xml.rels".to_string(),
            format!("<Relationships xmlns=\"http://schemas.openxmlformats.org/package/2006/relationships\">{relationships}</Relationships>").into_bytes(),
        ));
    }

    /// A drawing part around `anchors`, written in the namespaces a drawing states.
    fn drawing_part(anchors: &str) -> String {
        format!(
            "<wsDr xmlns=\"{DRAWING_NS}\" xmlns:a=\"{SHAPE_NS}\" xmlns:c=\"{CHART_NS}\" \
             xmlns:dgm=\"{DIAGRAM_NS}\" xmlns:r=\"{REL_NS}\" \
             xmlns:mc=\"http://schemas.openxmlformats.org/markup-compatibility/2006\" \
             xmlns:am3d=\"http://schemas.microsoft.com/office/drawing/2017/model3d\" \
             xmlns:aink=\"http://schemas.microsoft.com/office/drawing/2016/ink\" \
             xmlns:p=\"http://schemas.openxmlformats.org/presentationml/2006/main\" \
             xmlns:p14=\"http://schemas.microsoft.com/office/powerpoint/2010/main\" \
             xmlns:o=\"urn:schemas-microsoft-com:office:office\">{anchors}</wsDr>"
        )
    }

    /// One drawing part holding `anchor`.
    fn anchored(anchor: &str) -> Vec<u8> {
        drawing_part(&format!("<twoCellAnchor>{anchor}</twoCellAnchor>")).into_bytes()
    }

    /// A chart part drawing one column bar, with `sp_pr` inside its chart space.
    fn chart_xml(sp_pr: &str) -> Vec<u8> {
        format!(
            "<c:chartSpace xmlns:c=\"{CHART_NS}\" xmlns:a=\"{SHAPE_NS}\"><c:spPr>{sp_pr}</c:spPr>\
             <c:chart><c:plotArea><c:barChart><c:barDir val=\"col\"/><c:ser>\
             <c:tx><c:strRef><c:strCache><c:pt idx=\"0\"><c:v>Cost</c:v></c:pt></c:strCache>\
             </c:strRef></c:tx><c:cat><c:strCache><c:pt idx=\"0\"><c:v>Jan</c:v></c:pt>\
             </c:strCache></c:cat><c:val><c:numCache><c:pt idx=\"0\"><c:v>7</c:v></c:pt>\
             </c:numCache></c:val></c:ser></c:barChart></c:plotArea></c:chart></c:chartSpace>"
        )
        .into_bytes()
    }

    /// Give the media part `name` a real PNG program.
    fn real_png(parts: &mut [(String, Vec<u8>)], name: &str) {
        for (part, bytes) in parts.iter_mut() {
            if part == name {
                *bytes = crate::test_support::build::png();
            }
        }
    }

    /// A workbook of one chart sheet named `Chart`, its part `chartsheet`, the chart sheet's own
    /// relationships `rels` and the chart part `chart`.
    fn chart_sheet_book(
        chartsheet: &str,
        rels: &[(&str, &str, &str)],
        chart: &[u8],
    ) -> Vec<(String, Vec<u8>)> {
        let workbook = format!(
            "<workbook xmlns=\"{MAIN_NS}\" xmlns:r=\"{REL_NS}\"><sheets>\
             <sheet name=\"Chart\" sheetId=\"1\" r:id=\"rId1\"/></sheets></workbook>"
        );
        let workbook_rels = format!(
            "<Relationships xmlns=\"http://schemas.openxmlformats.org/package/2006/relationships\">\
             <Relationship Id=\"rId1\" Type=\"{REL_NS}/chartsheet\" \
             Target=\"chartsheets/sheet1.xml\"/></Relationships>"
        );
        let mut relationships = String::new();
        for (id, kind, target) in rels {
            write!(
                relationships,
                "<Relationship Id=\"{id}\" Type=\"{REL_NS}/{kind}\" Target=\"{target}\"/>"
            )
            .expect("writing to a string cannot fail");
        }
        vec![
            (WORKBOOK_PART.to_string(), workbook.into_bytes()),
            (
                "xl/_rels/workbook.xml.rels".to_string(),
                workbook_rels.into_bytes(),
            ),
            (
                "xl/chartsheets/sheet1.xml".to_string(),
                chartsheet.as_bytes().to_vec(),
            ),
            (
                "xl/chartsheets/_rels/sheet1.xml.rels".to_string(),
                format!(
                    "<Relationships xmlns=\"http://schemas.openxmlformats.org/package/2006/relationships\">{relationships}</Relationships>"
                )
                .into_bytes(),
            ),
            ("xl/charts/chart1.xml".to_string(), chart.to_vec()),
        ]
    }

    /// The box one anchor states: columns 0 to 2, rows 1 to 2.
    const ANCHOR_BOX: &str = "<from><col>0</col><colOff>0</colOff><row>1</row><rowOff>0</rowOff></from>\
                              <to><col>2</col><colOff>0</colOff><row>2</row><rowOff>0</rowOff></to>";

    /// A workbook whose one sheet draws `anchors` — each an [`ANCHOR_BOX`] and the shape inside it —
    /// names the images `images` by id and target, and states `objects` as the objects it embeds.
    /// `media` are the media parts the package holds under `xl/media/`; the object part is held
    /// whenever the sheet states one.
    fn drawing_book(
        objects: &str,
        anchors: &[String],
        images: &[(&str, &str)],
        media: &[&str],
    ) -> Vec<(String, Vec<u8>)> {
        let data = format!(
            "<worksheet xmlns=\"{MAIN_NS}\" xmlns:r=\"{REL_NS}\"><sheetData><row r=\"1\">{}</row></sheetData>{objects}</worksheet>",
            cell("A1", "Hello")
        );
        let mut parts = book(&[("Data", &data, None)]);
        let mut relationships = String::new();
        for (id, target) in images {
            write!(
                relationships,
                "<Relationship Id=\"{id}\" Type=\"{REL_NS}/image\" Target=\"../media/{target}\"/>"
            )
            .expect("writing to a string cannot fail");
        }
        drawing(&mut parts, &relationships, !objects.is_empty());
        let mut drawn = String::new();
        for anchor in anchors {
            write!(drawn, "<twoCellAnchor>{anchor}</twoCellAnchor>")
                .expect("writing to a string cannot fail");
        }
        parts.push((
            "xl/drawings/drawing1.xml".to_string(),
            drawing_part(&drawn).into_bytes(),
        ));
        if !objects.is_empty() {
            parts.push(("xl/embeddings/oleObject1.bin".to_string(), b"x".to_vec()));
        }
        for name in media {
            parts.push((format!("xl/media/{name}"), b"x".to_vec()));
        }
        parts
    }

    /// A workbook whose one sheet holds `rows`, names `defined` print setup, and anchors `body`
    /// with `anchor`; `image` gives the drawing an image relationship and media part.
    fn print_setup_book(
        rows: &str,
        defined: &str,
        anchor: &str,
        body: &str,
        image: bool,
    ) -> Vec<(String, Vec<u8>)> {
        let data = sheet(rows);
        let mut parts = book(&[("Data", &data, None)]);
        parts[0].1 = format!(
            "<workbook xmlns=\"{MAIN_NS}\" xmlns:r=\"{REL_NS}\"><sheets>\
             <sheet name=\"Data\" sheetId=\"1\" r:id=\"rId1\"/></sheets>\
             <definedNames>{defined}</definedNames></workbook>"
        )
        .into_bytes();
        let relationships = if image {
            format!(
                "<Relationship Id=\"rId1\" Type=\"{REL_NS}/image\" \
                 Target=\"../media/image1.png\"/>"
            )
        } else {
            String::new()
        };
        drawing(&mut parts, &relationships, false);
        if image {
            parts.push((
                "xl/media/image1.png".to_string(),
                crate::test_support::build::png(),
            ));
        }
        parts.push((
            "xl/drawings/drawing1.xml".to_string(),
            drawing_part(&format!("<twoCellAnchor>{anchor}{body}</twoCellAnchor>")).into_bytes(),
        ));
        parts
    }

    /// The objects a sheet states for one object whose frame carries the shape `shape`.
    fn object_stating(shape: &str) -> String {
        format!(
            "<oleObjects><oleObject progId=\"Package\" {shape} r:id=\"{OBJECT_REL}\"/></oleObjects>"
        )
    }

    /// The relationship id a sheet's `<oleObjects>` names its object by, and the one [`drawing`]
    /// states in the sheet's own list: one name, so the two fixtures cannot drift apart.
    const OBJECT_REL: &str = "rId2";

    /// The metrics of the face a workbook's cell text is drawn in when the workbook names the
    /// default one: what a test measures a cell's placement with.
    fn cell_metrics() -> Metrics {
        Faces::carried().metrics(&cell_named(), "Alpha", false, false, CELL_SIZE_PT)
    }

    /// The faces a cell's run states: the workbook's font record names one family and no slot.
    fn cell_named() -> Named {
        Named {
            latin: Some(DEFAULT_FACE.to_string()),
            ..Named::default()
        }
    }

    /// The width the face a cell is drawn in gives `text`, at the cell's own size.
    fn cell_width(text: &str) -> f64 {
        let named = cell_named();
        Faces::carried().measure(
            &Run {
                text,
                named: &named,
                bold: false,
                italic: false,
                direction: Direction::Ltr,
                kerning: false,
                ligatures: false,
                letter_spacing_pt: 0.0,
                missing: false,
            },
            CELL_SIZE_PT,
        )
    }

    /// The baseline a row of `height` puts a default-aligned cell's text on: its descent reaches
    /// the inner bottom.
    fn bottom_baseline(height: f64) -> f64 {
        let margin = sheet_canvas().top;
        margin + height - CELL_INSET_Y_PT - cell_metrics().descent_pt
    }

    #[test]
    fn a_one_sheet_workbook_is_one_page_of_the_default_page() {
        let data = sheet(&format!("<row r=\"1\">{}</row>", cell("A1", "Hello")));
        let laid = laid_out(&book(&[("Data", &data, None)]), Faces::carried()).expect("it renders");
        assert_eq!(laid.pages.len(), 1);
        let size = sheet_canvas().size;
        let (width, height) = (size.width, size.height);
        assert!(
            (laid.pages[0].geometry.width_pt - width).abs() < 0.01,
            "{}",
            laid.pages[0].geometry.width_pt
        );
        assert!(
            (laid.pages[0].geometry.height_pt - height).abs() < 0.01,
            "{}",
            laid.pages[0].geometry.height_pt
        );
        assert_eq!(lines_of(&laid.pages[0].items)[0].text, "Hello");
    }

    #[test]
    fn two_cells_on_one_row_are_one_line_at_the_row_s_baseline() {
        let data = sheet(&format!(
            "<row r=\"1\">{}{}</row>",
            cell("A1", "Kind"),
            cell("B1", "Value")
        ));
        let laid = laid_out(&book(&[("Data", &data, None)]), Faces::carried()).expect("it renders");
        let lines = lines_of(&laid.pages[0].items);
        assert_eq!(lines.len(), 1, "{lines:?}");
        assert_eq!(lines[0].text, "Kind Value");
        let expected = bottom_baseline(default_row_height());
        assert!(
            (lines[0].y_pt - expected).abs() < 0.01,
            "{} is not {expected}",
            lines[0].y_pt
        );
    }

    /// A value the format's escape decodes to a line break is one line on the page, as the reading
    /// folds it: every break a text stack takes becomes a space here, not a raw glyph, and a CRLF is
    /// one break rather than two.
    #[test]
    fn a_value_that_spells_a_line_break_is_one_line_on_the_page() {
        let data = sheet(&format!(
            "<row r=\"1\">{}</row><row r=\"2\">{}</row>",
            cell("A1", "a_x2028_b_x000B_c"),
            cell("A2", "d_x000D__x000A_e")
        ));
        let laid = laid_out(&book(&[("Data", &data, None)]), Faces::carried()).expect("it renders");
        let lines = lines_of(&laid.pages[0].items);
        assert_eq!(lines[0].text, "a b c", "{lines:?}");
        assert_eq!(lines[1].text, "d e", "{lines:?}");
    }

    #[test]
    fn a_cell_address_keeps_its_markers_and_holds_inside_the_grid() {
        assert_eq!(cell_address("B12"), Some((1, 12)));
        assert_eq!(cell_address("b12"), Some((1, 12)), "lowercase is a column");
        assert_eq!(
            cell_address("B$12"),
            Some((1, 12)),
            "a row marker is allowed"
        );
        assert_eq!(cell_address("$B12"), None, "a column marker is refused");
        assert_eq!(
            cell_address("B+12"),
            Some((1, 12)),
            "a leading plus is a row"
        );
        assert_eq!(
            cell_address("B$$12"),
            Some((1, 12)),
            "repeated row markers are tolerated"
        );
        assert_eq!(
            cell_address("ZZZZZZ1"),
            Some((GRID_COLUMNS - 1, 1)),
            "a column past the grid is clamped"
        );
        assert_eq!(
            cell_address("B0"),
            Some((1, 1)),
            "a row before the grid is clamped"
        );
        assert_eq!(
            cell_address("B1048577"),
            Some((1, GRID_ROWS)),
            "a row past the grid is clamped"
        );
        assert_eq!(cell_address("B"), None, "a column is not a cell");
        assert_eq!(cell_address("12"), None, "a row is not a cell");
    }

    #[test]
    fn a_merged_range_draws_its_value_once() {
        let data = format!(
            "<worksheet xmlns=\"{MAIN_NS}\" xmlns:r=\"{REL_NS}\"><sheetData><row r=\"1\">{}{}</row></sheetData>\
             <mergeCells count=\"1\"><mergeCell ref=\"A1:C1\"/></mergeCells></worksheet>",
            cell("A1", "Wide"),
            cell("B1", "covered")
        );
        let laid = laid_out(&book(&[("Data", &data, None)]), Faces::carried()).expect("it renders");
        let lines = lines_of(&laid.pages[0].items);
        assert_eq!(lines.len(), 1, "{lines:?}");
        assert_eq!(lines[0].text, "Wide");
    }

    #[test]
    fn a_merged_cell_is_placed_across_the_whole_box_it_spans() {
        // A centred heading over three columns is centred across the three, not across the first:
        // its box reaches as far as the range does, so its alignment and its borders are the box's.
        let data = format!(
            "<worksheet xmlns=\"{MAIN_NS}\" xmlns:r=\"{REL_NS}\"><sheetData><row r=\"1\">\
             <c r=\"A1\" s=\"1\" t=\"inlineStr\"><is><t>Wide</t></is></c>\
             </row></sheetData>\
             <mergeCells count=\"1\"><mergeCell ref=\"A1:C1\"/></mergeCells></worksheet>",
        );
        let mut parts = book(&[("Data", &data, None)]);
        parts.push((
            STYLES_PART.to_string(),
            format!(
            "<styleSheet xmlns=\"{MAIN_NS}\"><cellXfs count=\"2\"><xf numFmtId=\"0\" fontId=\"0\"/>\
             <xf numFmtId=\"0\" fontId=\"0\"><alignment horizontal=\"center\"/></xf>\
             </cellXfs></styleSheet>")
                .into_bytes(),
        ));
        let laid = laid_out(&parts, Faces::carried()).expect("it renders");
        let line = lines_of(&laid.pages[0].items).remove(0);
        let margin = sheet_canvas().left;
        let box_width = 3.0 * default_column_width();
        let expected = margin + (box_width - cell_width("Wide")) / 2.0;
        assert!(
            (line.x_pt - expected).abs() < 0.01,
            "{} is not centred at {expected}",
            line.x_pt
        );
    }

    /// A text a part states as `_xHHHH_` draws the character itself: the escape is how a spreadsheet
    /// states a character XML cannot hold, so the page shows what the file means.
    #[test]
    fn a_text_stating_an_escaped_character_draws_the_character() {
        let data = sheet(&format!("<row r=\"1\">{}</row>", cell("A1", "_x0041_")));
        let laid = laid_out(&book(&[("Data", &data, None)]), Faces::carried()).expect("it renders");
        assert_eq!(lines_of(&laid.pages[0].items)[0].text, "A");
    }

    #[test]
    fn a_column_wider_than_the_page_is_named() {
        // A column the sheet states wider than its printable area cannot be banded any narrower, so
        // its text is drawn past the page's edge and the report says so.
        let data = format!(
            "<worksheet xmlns=\"{MAIN_NS}\" xmlns:r=\"{REL_NS}\"><cols><col min=\"1\" max=\"1\" width=\"255\" customWidth=\"1\"/>\
             </cols><sheetData><row r=\"1\"><c r=\"A1\"><v>42</v></c></row></sheetData>\
             </worksheet>",
        );
        let laid = laid_out(&book(&[("Data", &data, None)]), Faces::carried()).expect("it renders");
        assert!(
            laid.pages[0]
                .report
                .stated
                .iter()
                .any(|line| line.contains("wider than the printable area")),
            "{:?}",
            laid.pages[0].report.stated
        );
    }

    #[test]
    fn a_wide_column_whose_text_fits_does_not_swallow_another_column_s_loss() {
        // The sheet asks for one page across with fit-to-page on, so its scaled first column
        // shares a page with the second: the first column's own text is short and left-aligned,
        // drawn inside the page and no loss at all, and the second column's long value crosses the
        // page's edge and is named by the finishing pass. A count of the runs in the wide column,
        // rather than of the runs it puts outside, would take the second value's loss for one
        // already named.
        let long = "x".repeat(200);
        let data = format!(
            "<worksheet xmlns=\"{MAIN_NS}\" xmlns:r=\"{REL_NS}\">\
             <sheetPr><pageSetUpPr fitToPage=\"1\"/></sheetPr>\
             <pageSetup fitToWidth=\"1\"/>\
             <cols><col min=\"1\" max=\"1\" width=\"255\" customWidth=\"1\"/></cols>\
             <sheetData><row r=\"1\">{}{}</row></sheetData></worksheet>",
            cell("A1", "Hi"),
            cell("B1", &long)
        );
        let laid = laid_out(&book(&[("Data", &data, None)]), Faces::carried()).expect("it renders");
        assert_eq!(laid.pages.len(), 1, "one page across");
        assert!(
            !laid.pages[0]
                .report
                .stated
                .iter()
                .any(|line| line.contains("wider than the printable area")),
            "the wide column's own text fits: {:?}",
            laid.pages[0].report.stated
        );
        let rendered = finish::finish(Family::Xlsx, laid, |pages, _| {
            Ok(Drawn {
                pictures: pages.iter().map(|_| PagePicture::OverBudget).collect(),
                unsupported: Unsupported {
                    listed: Vec::new(),
                    beyond: 0,
                },
                notes: Vec::new(),
            })
        });
        let Rendered::Pages { pages, .. } = rendered else {
            panic!("the workbook renders");
        };
        assert!(
            pages[0]
                .unshown
                .iter()
                .any(|line| line == "1 run placed past the page's edge"),
            "{:?}",
            pages[0].unshown
        );
    }

    #[test]
    fn a_stated_column_width_and_row_height_move_the_text() {
        let plain = sheet("<row r=\"1\"><c r=\"A1\"><v>42</v></c></row>");
        let stated = format!(
            "<worksheet xmlns=\"{MAIN_NS}\" xmlns:r=\"{REL_NS}\"><cols><col min=\"1\" max=\"1\" width=\"20\" customWidth=\"1\"/></cols>\
             <sheetData><row r=\"1\" ht=\"30\" customHeight=\"1\"><c r=\"A1\"><v>42</v></c></row>\
             </sheetData></worksheet>",
        );
        let plain =
            laid_out(&book(&[("Data", &plain, None)]), Faces::carried()).expect("it renders");
        let stated =
            laid_out(&book(&[("Data", &stated, None)]), Faces::carried()).expect("it renders");
        let plain = lines_of(&plain.pages[0].items).remove(0);
        let stated = lines_of(&stated.pages[0].items).remove(0);
        let margin = sheet_canvas().left;
        let column = column_width_pt(20.0);
        let expected_x = margin + column - CELL_INSET_X_PT - cell_width("42");
        assert!(
            (stated.x_pt - expected_x).abs() < 0.01,
            "{} is not {expected_x}",
            stated.x_pt
        );
        assert!(
            stated.x_pt > plain.x_pt + 1.0,
            "{}",
            stated.x_pt - plain.x_pt
        );
        let expected_y = bottom_baseline(30.0);
        assert!(
            (stated.y_pt - expected_y).abs() < 0.01,
            "{} is not {expected_y}",
            stated.y_pt
        );
    }

    #[test]
    fn a_stated_row_break_starts_a_second_page() {
        let data = format!(
            "<worksheet xmlns=\"{MAIN_NS}\" xmlns:r=\"{REL_NS}\"><sheetData><row r=\"1\">{}</row><row r=\"2\">{}</row></sheetData>\
             <rowBreaks count=\"1\" manualBreakCount=\"1\"><brk id=\"1\" max=\"16383\" man=\"1\"/>\
             </rowBreaks></worksheet>",
            cell("A1", "First"),
            cell("A2", "Second")
        );
        let laid = laid_out(&book(&[("Data", &data, None)]), Faces::carried()).expect("it renders");
        assert_eq!(laid.pages.len(), 2);
        assert_eq!(lines_of(&laid.pages[0].items)[0].text, "First");
        assert_eq!(lines_of(&laid.pages[1].items)[0].text, "Second");
    }

    #[test]
    fn a_formatted_number_and_percentage_are_drawn_as_their_format_shows_them() {
        let data = format!(
            "<worksheet xmlns=\"{MAIN_NS}\" xmlns:r=\"{REL_NS}\"><sheetData><row r=\"1\"><c r=\"A1\" s=\"1\"><v>1234.5</v></c>\
                    <c r=\"B1\" s=\"2\"><v>0.185</v></c>\
                    <c r=\"C1\" s=\"3\"><v>1</v></c></row></sheetData></worksheet>"
        );
        let mut parts = book(&[("Data", &data, None)]);
        parts.push((
            STYLES_PART.to_string(),
            format!(
            "<styleSheet xmlns=\"{MAIN_NS}\"><numFmts count=\"3\"><numFmt numFmtId=\"164\" formatCode=\"#,##0.00\"/>\
             <numFmt numFmtId=\"165\" formatCode=\"0.0%\"/>\
             <numFmt numFmtId=\"166\" formatCode=\"0&quot; _x20AC_&quot;\"/></numFmts>\
             <fonts count=\"1\"><font><sz val=\"11\"/><name val=\"Calibri\"/></font></fonts>\
             <cellXfs count=\"4\"><xf numFmtId=\"0\" fontId=\"0\" borderId=\"0\"/>\
             <xf numFmtId=\"164\" fontId=\"0\" borderId=\"0\"/>\
             <xf numFmtId=\"165\" fontId=\"0\" borderId=\"0\"/>\
             <xf numFmtId=\"166\" fontId=\"0\" borderId=\"0\"/></cellXfs></styleSheet>"
            )
            .into_bytes(),
        ));
        let laid = laid_out(&parts, Faces::carried()).expect("it renders");
        let lines = lines_of(&laid.pages[0].items);
        assert_eq!(lines.len(), 1, "{lines:?}");
        // A format code is text the styles part carries, so the escape it states is undone: the
        // currency sign is the euro both as an entity and as `_x20AC_`.
        assert_eq!(lines[0].text, "1,234.50 18.5% 1 €");
    }

    /// A stored text is drawn as the text it states, its escapes undone — the same rule the
    /// reading's line follows, so the page and the reading show one cell alike — and a `<v>` that is
    /// a number only once decoded is the number it states.
    #[test]
    fn a_stored_text_is_drawn_as_the_text_it_states() {
        assert_eq!(format_number("a_x0001_b", 0, None, false), "a\u{1}b");
        assert_eq!(format_number("_x0031_", 0, None, false), "1");
    }

    /// A phonetic run is a reading of the cell drawn above it, not part of its text: neither a
    /// shared string nor an inline string carries it onto the page.
    #[test]
    fn a_phonetic_run_is_not_drawn_as_part_of_the_cell_s_text() {
        let table = format!(
            r#"<sst xmlns="{MAIN_NS}"><si><t>&#26481;&#20140;</t><rPh sb="0" eb="2"><t>&#12392;&#12358;&#12365;&#12359;&#12358;</t></rPh></si></sst>"#
        );
        let (strings, cut, lost_chunk) =
            shared_strings(table.as_bytes()).expect("a readable table");
        assert!(!cut && !lost_chunk);
        assert_eq!(strings, ["東京"]);
        let data = sheet(
            r#"<row r="1"><c r="A1" t="inlineStr"><is><t>&#26481;&#20140;</t><rPh sb="0" eb="2"><t>&#12392;&#12358;&#12365;&#12359;&#12358;</t></rPh></is></c></row>"#,
        );
        let parts = book(&[("Data", &data, None)]);
        let laid = laid_out(&parts, Faces::carried()).expect("it renders");
        assert_eq!(lines_of(&laid.pages[0].items)[0].text, "東京");
    }

    /// A sheet part cut before its own worksheet element is named with the cut, and not also as a
    /// sheet the package does not hold: one part is one line.
    #[test]
    fn a_sheet_cut_before_its_worksheet_element_is_named_once() {
        let parts = book(&[("Data", "<worksheet", None)]);
        let laid = laid_out(&parts, Faces::carried()).expect("the workbook still renders");
        assert_eq!(
            laid.unshown,
            [vocabulary()
                .marks
                .format("part_cut", &[("name", "xl/worksheets/sheet1.xml")])]
        );
    }

    /// A sheet's name is read with the format's escape undone, so the sheet the workbook names is
    /// the sheet the computation holds: a stale cache is not drawn in place of the computed value.
    /// The name a page states is a printed sentence, so its control character is folded.
    #[test]
    fn a_sheet_name_stating_an_escape_is_found_by_its_computed_cells() {
        let data = sheet(r#"<row r="1"><c r="A1"><f>1+1</f><v>99</v></c></row>"#);
        let parts = book(&[("a_x0001_b", &data, None)]);
        let laid = laid_out(&parts, Faces::carried()).expect("it renders");
        assert_eq!(lines_of(&laid.pages[0].items)[0].text, "2");
        assert_eq!(
            laid.pages[0].identity.source.as_deref(),
            Some("sheet \"a_b\", page 1")
        );
    }

    /// A decoded sheet name holding a line break is still the key the computation is found under,
    /// and the page's source prints that name folded to one line.
    #[test]
    fn a_sheet_name_whose_decoded_spelling_holds_a_line_break_is_found_and_printed_folded() {
        let data = sheet(r#"<row r="1"><c r="A1"><f>1+1</f><v>99</v></c></row>"#);
        let parts = book(&[("Data_x000A_Sheet", &data, None)]);
        let laid = laid_out(&parts, Faces::carried()).expect("it renders");
        assert_eq!(lines_of(&laid.pages[0].items)[0].text, "2");
        assert_eq!(
            laid.pages[0].identity.source.as_deref(),
            Some("sheet \"Data\\nSheet\", page 1")
        );
    }

    /// A workbook whose values, sheet names, defined names and table names spell the format's own
    /// escape draws what the engine computed: the page, the reading and the computation read the
    /// escape as the character it spells.
    #[test]
    fn a_workbook_whose_values_spell_the_escape_draws_what_the_engine_computed() {
        let parts = crate::writing::read_package(&crate::test_support::build::xlsx_escapes())
            .expect("the escape workbook is a package");
        let laid = laid_out(&parts, Faces::carried()).expect("it renders");
        let drawn: Vec<String> = laid
            .pages
            .iter()
            .flat_map(|page| lines_of(&page.items))
            .map(|line| line.text.clone())
            .collect();
        // The number the escape spells, the text holding the character it spells, the value the
        // engine computed where the file states `_x0033_`, the text the formula computed, and the
        // text that spells the escape as itself.
        assert_eq!(drawn[0], "1 a\u{1}b 2 a\u{1}b! _x0001_");
        // The table's own name and column, and the total a structured reference computes.
        assert_eq!(drawn[1], "Name Value 3");
        assert!(
            laid.pages
                .iter()
                .any(|page| page.identity.source.as_deref() == Some("sheet \"Data\", page 1")),
            "{:?}",
            laid.pages
                .iter()
                .map(|page| &page.identity.source)
                .collect::<Vec<_>>()
        );
    }

    #[test]
    fn a_chart_part_is_counted_as_not_drawn() {
        // The chart part is the loss, counted once at document level from the part: the sheet's own
        // relationship to it and the frame that places it are not second losses.
        let data = sheet(&format!("<row r=\"1\">{}</row>", cell("A1", "Hello")));
        let mut parts = book(&[("Data", &data, None)]);
        parts.push((
            "xl/worksheets/_rels/sheet1.xml.rels".to_string(),
            format!(
                "<Relationships xmlns=\"http://schemas.openxmlformats.org/package/2006/relationships\"><Relationship Id=\"rId1\" Type=\"{CHART_REL}\" \
                 Target=\"../charts/chart1.xml\"/></Relationships>"
            )
            .into_bytes(),
        ));
        parts.push((
            "xl/charts/chart1.xml".to_string(),
            b"<chartSpace/>".to_vec(),
        ));
        let laid = laid_out(&parts, Faces::carried()).expect("it renders");
        assert!(
            laid.unshown
                .iter()
                .any(|line| line.contains("1 chart not drawn")),
            "{:?}",
            laid.unshown
        );
        assert!(
            laid.pages
                .iter()
                .all(|page| page.report.unshown.count(UnshownKind::Chart) == 0),
            "a chart is never a page's own loss"
        );
    }

    #[test]
    fn a_chart_sheet_is_a_page_with_its_chart_in_the_printable_area() {
        let parts = crate::writing::read_package(&crate::test_support::build::xlsx_rich())
            .expect("the rich workbook is a package");
        let laid = laid_out(&parts, Faces::carried()).expect("it renders");
        let page = laid
            .pages
            .iter()
            .find(|page| page.identity.source.as_deref() == Some("sheet \"Chart1\", page 1"))
            .expect("the chart sheet is a page");
        let canvas = sheet_canvas();
        assert!((page.geometry.width_pt - canvas.size.width).abs() < 0.01);
        assert!((page.geometry.height_pt - canvas.size.height).abs() < 0.01);
        assert_eq!(page.report.unshown.count(UnshownKind::Chart), 0);
        let (left, top, right, bottom) = bounds_of(page);
        assert!((left - canvas.left).abs() < 0.01, "{left}");
        assert!((top - canvas.top).abs() < 0.01, "{top}");
        assert!(
            (right - (canvas.size.width - canvas.right)).abs() < 0.01,
            "{right}"
        );
        assert!(
            (bottom - (canvas.size.height - canvas.bottom)).abs() < 0.01,
            "{bottom}"
        );
        let lines: Vec<&str> = laid.unshown.iter().map(String::as_str).collect();
        assert!(
            !lines.iter().any(|line| line.contains("chart sheet")),
            "{lines:?}"
        );
        assert!(
            !lines.iter().any(|line| line.contains("2 charts not drawn")),
            "the chart sheet's chart is not a second loss: {lines:?}"
        );
    }

    #[test]
    fn a_chart_sheet_page_reads_its_page_setup_and_margins() {
        let chartsheet = format!(
            "<chartsheet xmlns=\"{MAIN_NS}\" xmlns:r=\"{REL_NS}\">\
             <pageSetup paperSize=\"9\" orientation=\"landscape\"/>\
             <pageMargins left=\"0.5\" right=\"0.5\" top=\"1\" bottom=\"1\" header=\"0.25\" footer=\"0.25\"/>\
             </chartsheet>"
        );
        let parts = chart_sheet_book(
            &chartsheet,
            &[("rId1", "chart", "../charts/chart1.xml")],
            &chart_xml(""),
        );
        let laid = laid_out(&parts, Faces::carried()).expect("it renders");
        let page = &laid.pages[0];
        let size = paper_size(9).expect("A4");
        assert!((page.geometry.width_pt - size.height).abs() < 0.01);
        assert!((page.geometry.height_pt - size.width).abs() < 0.01);
        let (left, top, right, bottom) = bounds_of(page);
        let half = 0.5 * POINTS_PER_INCH;
        assert!((left - half).abs() < 0.01, "{left}");
        assert!((top - POINTS_PER_INCH).abs() < 0.01, "{top}");
        assert!((right - (size.height - half)).abs() < 0.01, "{right}");
        assert!(
            (bottom - (size.width - POINTS_PER_INCH)).abs() < 0.01,
            "{bottom}"
        );
    }

    #[test]
    fn a_chart_sheet_scale_it_does_not_apply_is_named_on_its_page() {
        for sheet_pr in [
            r#"<pageSetup paperSize="9" orientation="landscape" scale="50"/>"#,
            r#"<sheetPr><pageSetUpPr fitToPage="1"/></sheetPr><pageSetup paperSize="9" orientation="landscape"/>"#,
        ] {
            let chartsheet = format!(
                "<chartsheet xmlns=\"{MAIN_NS}\" xmlns:r=\"{REL_NS}\">{sheet_pr}</chartsheet>"
            );
            let parts = chart_sheet_book(
                &chartsheet,
                &[("rId1", "chart", "../charts/chart1.xml")],
                &chart_xml(""),
            );
            let laid = laid_out(&parts, Faces::carried()).expect("it renders");
            let expected = vocabulary().marks.format(
                "render_chart_feature",
                &[(
                    "feature",
                    &vocabulary().render.chart_features.chart_sheet_scale,
                )],
            );
            assert!(
                laid.pages[0].report.notes.contains(&expected),
                "{:?}",
                laid.pages[0].report.notes
            );
        }
    }

    #[test]
    fn a_chart_sheet_with_no_readable_chart_is_still_a_page_that_names_it() {
        let chartsheet = format!("<chartsheet xmlns=\"{MAIN_NS}\" xmlns:r=\"{REL_NS}\"/>");
        let parts = chart_sheet_book(
            &chartsheet,
            &[("rId1", "chart", "../charts/chart1.xml")],
            b"<chartSpace/>",
        );
        let laid = laid_out(&parts, Faces::carried()).expect("it renders");
        assert_eq!(laid.pages.len(), 1);
        assert_eq!(laid.pages[0].report.unshown.count(UnshownKind::Chart), 1);
        assert!(laid.unshown.is_empty(), "{:?}", laid.unshown);

        let missing: Vec<(String, Vec<u8>)> = chart_sheet_book(
            &chartsheet,
            &[("rId1", "chart", "../charts/chart1.xml")],
            b"<chartSpace/>",
        )
        .into_iter()
        .filter(|(name, _)| name != "xl/chartsheets/sheet1.xml")
        .collect();
        let laid = laid_out(&missing, Faces::carried()).expect("it renders");
        assert_eq!(laid.pages.len(), 1);
        assert_eq!(laid.pages[0].report.unshown.count(UnshownKind::Chart), 1);
        let canvas = sheet_canvas();
        assert!((laid.pages[0].geometry.width_pt - canvas.size.width).abs() < 0.01);

        let absent: Vec<(String, Vec<u8>)> = chart_sheet_book(
            &chartsheet,
            &[("rId1", "chart", "../charts/chart1.xml")],
            b"<chartSpace/>",
        )
        .into_iter()
        .filter(|(name, _)| name != "xl/charts/chart1.xml")
        .collect();
        let laid = laid_out(&absent, Faces::carried()).expect("it renders");
        assert_eq!(laid.pages.len(), 1);
        assert_eq!(laid.pages[0].report.unshown.count(UnshownKind::Chart), 1);
    }

    #[test]
    fn an_anchored_chart_draws_into_its_frame_and_its_area_fill_covers_cells() {
        let draw = |sp_pr: &str| {
            let data = sheet(&format!(
                "<row r=\"1\">{}</row><row r=\"2\">{}</row>",
                cell("A1", "Top"),
                cell("A2", "Under")
            ));
            let mut parts = book(&[("Data", &data, None)]);
            drawing(
                &mut parts,
                &format!(
                    "<Relationship Id=\"rId1\" Type=\"{CHART_REL}\" \
                     Target=\"../charts/chart1.xml\"/>"
                ),
                false,
            );
            parts.push((
                "xl/drawings/drawing1.xml".to_string(),
                anchored(&format!(
                    "{ANCHOR_BOX}<graphicFrame><a:graphic><a:graphicData \
                     uri=\"http://schemas.openxmlformats.org/drawingml/2006/chart\">\
                     <c:chart r:id=\"rId1\"/></a:graphicData></a:graphic></graphicFrame>"
                )),
            ));
            parts.push(("xl/charts/chart1.xml".to_string(), chart_xml(sp_pr)));
            laid_out(&parts, Faces::carried()).expect("it renders")
        };
        let filled = draw("");
        let page = &filled.pages[0];
        assert_eq!(page.report.unshown.count(UnshownKind::Chart), 0);
        let under = lines_of(&page.items)
            .into_iter()
            .find(|line| line.text == "Under")
            .expect("the cell under the anchor is drawn");
        let (left, top, right, bottom) = bounds_of(page);
        assert!(left <= under.x_pt && under.x_pt <= right, "{left}..{right}");
        assert!(top <= under.y_pt && under.y_pt <= bottom, "{top}..{bottom}");
        let shape_at = page
            .items
            .iter()
            .position(|item| matches!(item, Item::Shape(_)))
            .expect("the chart area is drawn");
        let text_at = page
            .items
            .iter()
            .position(|item| matches!(item, Item::Text(text) if text.text == "Under"))
            .expect("the cell text is drawn");
        assert!(shape_at > text_at, "the chart covers the cells under it");
        assert!(filled.unshown.is_empty(), "{:?}", filled.unshown);

        let unfilled = draw("<a:noFill/>");
        let page = &unfilled.pages[0];
        let (nl, nt, nr, nb) = bounds_of(page);
        assert!(
            (nl - left).abs() > 0.01
                || (nt - top).abs() > 0.01
                || (nr - right).abs() > 0.01
                || (nb - bottom).abs() > 0.01,
            "a:noFill leaves no covering fill"
        );
        assert_eq!(page.report.unshown.count(UnshownKind::Chart), 0);
    }

    #[test]
    fn a_colourless_chart_pattern_fill_covers_cells_with_the_default_background() {
        let data = sheet(&format!(
            "<row r=\"1\">{}</row><row r=\"2\">{}</row>",
            cell("A1", "Top"),
            cell("A2", "Under")
        ));
        let mut parts = book(&[("Data", &data, None)]);
        drawing(
            &mut parts,
            &format!(
                "<Relationship Id=\"rId1\" Type=\"{CHART_REL}\" Target=\"../charts/chart1.xml\"/>"
            ),
            false,
        );
        parts.push((
            "xl/drawings/drawing1.xml".to_string(),
            anchored(&format!(
                "{ANCHOR_BOX}<graphicFrame><a:graphic><a:graphicData \
                 uri=\"http://schemas.openxmlformats.org/drawingml/2006/chart\">\
                 <c:chart r:id=\"rId1\"/></a:graphicData></a:graphic></graphicFrame>"
            )),
        ));
        parts.push((
            "xl/charts/chart1.xml".to_string(),
            chart_xml(
                "<a:pattFill prst=\"pct5\"><a:fgClr><a:srgbClr val=\"FF0000\"/></a:fgClr></a:pattFill>",
            ),
        ));
        let laid = laid_out(&parts, Faces::carried()).expect("it renders");
        let page = &laid.pages[0];
        let note = vocabulary().marks.format(
            "render_chart_feature",
            &[("feature", &vocabulary().render.chart_features.pattern_fill)],
        );
        assert!(page.report.notes.contains(&note), "{:?}", page.report.notes);
        let under_at = page
            .items
            .iter()
            .position(|item| matches!(item, Item::Text(text) if text.text == "Under"))
            .expect("the cell under the anchor is drawn");
        let fill_at = page
            .items
            .iter()
            .position(|item| {
                matches!(
                    item,
                    Item::Shape(shape)
                        if shape.paths.first().is_some_and(|path| matches!(
                            &path.fill,
                            page::Fill::Solid(ink) if near(ink.colour, [1.0, 1.0, 1.0])
                        ))
                )
            })
            .expect("the pattern fill draws its opaque default background");
        assert!(
            fill_at > under_at,
            "the chart's fill covers the cells under it"
        );
    }

    #[test]
    fn an_anchored_diagram_draws_its_cache_or_names_diagram_on_the_page() {
        let draw = |cached: bool| {
            let data = sheet(&format!("<row r=\"1\">{}</row>", cell("A1", "Hello")));
            let mut parts = book(&[("Data", &data, None)]);
            drawing(
                &mut parts,
                &format!(
                    "<Relationship Id=\"rId1\" Type=\"{REL_NS}/diagramData\" \
                     Target=\"../diagrams/data1.xml\"/>"
                ),
                false,
            );
            parts.push((
                "xl/drawings/drawing1.xml".to_string(),
                anchored(
                    "<from><col>0</col><colOff>0</colOff><row>1</row><rowOff>0</rowOff></from>\
                     <to><col>2</col><colOff>0</colOff><row>2</row><rowOff>0</rowOff></to>\
                     <graphicFrame><a:graphic><a:graphicData uri=\"http://schemas.openxmlformats.org/\
                     drawingml/2006/diagram\"><dgm:relIds r:dm=\"rId1\"/></a:graphicData>\
                     </a:graphic></graphicFrame>",
                ),
            ));
            parts.push((
                "xl/diagrams/data1.xml".to_string(),
                b"<dgm:dataModel xmlns:dgm=\"http://schemas.openxmlformats.org/drawingml/2006/diagram\"/>"
                    .to_vec(),
            ));
            if cached {
                parts.push((
                    "xl/diagrams/_rels/data1.xml.rels".to_string(),
                    format!(
                        "<Relationships xmlns=\"http://schemas.openxmlformats.org/package/2006/relationships\">\
                         <Relationship Id=\"rId1\" Type=\"{REL_NS}/diagramDrawing\" \
                         Target=\"../diagrams/drawing1.xml\"/></Relationships>"
                    )
                    .into_bytes(),
                ));
                parts.push((
                    "xl/diagrams/drawing1.xml".to_string(),
                    br#"<dsp:drawing xmlns:dsp="http://schemas.microsoft.com/office/drawing/2008/diagram" xmlns:a="http://schemas.openxmlformats.org/drawingml/2006/main"><dsp:spTree><dsp:sp><dsp:spPr><a:xfrm><a:off x="127000" y="254000"/><a:ext cx="1270000" cy="635000"/></a:xfrm><a:prstGeom prst="rect"><a:avLst/></a:prstGeom><a:solidFill><a:srgbClr val="FF0000"/></a:solidFill></dsp:spPr><dsp:txBody><a:p><a:r><a:rPr sz="1200"/><a:t>Alpha</a:t></a:r></a:p></dsp:txBody></dsp:sp></dsp:spTree></dsp:drawing>"#.to_vec(),
                ));
            }
            laid_out(&parts, Faces::carried()).expect("it renders")
        };
        let cached = draw(true);
        let page = &cached.pages[0];
        assert_eq!(page.report.unshown.count(UnshownKind::Diagram), 0);
        assert!(
            lines_of(&page.items)
                .iter()
                .any(|line| line.text == "Alpha"),
            "{:?}",
            lines_of(&page.items)
        );
        assert!(cached.unshown.is_empty(), "{:?}", cached.unshown);

        let uncached = draw(false);
        let page = &uncached.pages[0];
        assert_eq!(page.report.unshown.count(UnshownKind::Diagram), 1);
        assert!(
            page.report
                .notes
                .iter()
                .any(|line| line.contains("no cached drawing")),
            "{:?}",
            page.report.notes
        );
        assert!(uncached.unshown.is_empty(), "{:?}", uncached.unshown);
    }

    #[test]
    fn an_object_with_a_decodable_preview_draws_it_and_names_nothing() {
        let mut parts = drawing_book(
            &object_stating("shapeId=\"1025\""),
            &[format!(
                "{ANCHOR_BOX}<sp><nvSpPr><cNvPr id=\"1025\" name=\"Object 1\"/></nvSpPr>\
                 <spPr><a:blipFill><a:blip r:embed=\"rId1\"/></a:blipFill></spPr></sp>"
            )],
            &[("rId1", "image1.png")],
            &["image1.png"],
        );
        real_png(&mut parts, "xl/media/image1.png");
        let laid = laid_out(&parts, Faces::carried()).expect("it renders");
        assert!(laid.unshown.is_empty(), "{:?}", laid.unshown);
        let page = &laid.pages[0];
        assert_eq!(page.report.unshown.count(UnshownKind::Object), 0);
        assert_eq!(pictures_of(&page.items).len(), 1);
        assert!(page.report.notes.is_empty(), "{:?}", page.report.notes);
    }

    #[test]
    fn an_object_preview_whose_raster_fails_draws_its_svg_part() {
        let svg = "<a:blip r:embed=\"rIdMissing\"><a:extLst><a:ext \
             uri=\"{96DAC541-7B7A-43D3-8B79-37D633B846F1}\">\
             <asvg:svgBlip xmlns:asvg=\"http://schemas.microsoft.com/office/drawing/2016/SVG/main\" \
             r:embed=\"rIdSvg\"/></a:ext></a:extLst></a:blip>";
        let anchors = [
            format!(
                "{ANCHOR_BOX}<sp><nvSpPr><cNvPr id=\"1025\" name=\"Object 1\"/></nvSpPr>\
                 <spPr><a:blipFill>{svg}</a:blipFill></spPr></sp>"
            ),
            format!(
                "{ANCHOR_BOX}<pic><nvPicPr><cNvPr id=\"1025\" name=\"Object 1\"/></nvPicPr>\
                 <blipFill>{svg}</blipFill></pic>"
            ),
            format!(
                "{ANCHOR_BOX}<sp><nvSpPr><cNvPr id=\"1025\" name=\"Object 1\"/><nvPr>\
                 <p:oleObj r:id=\"rIdObject\"><p:pic><p:blipFill>{svg}</p:blipFill></p:pic>\
                 </p:oleObj></nvPr></nvSpPr><spPr/></sp>"
            ),
        ];
        for anchor in anchors {
            let mut parts = drawing_book(
                &object_stating("shapeId=\"1025\""),
                &[anchor],
                &[("rIdMissing", "missing.png"), ("rIdSvg", "image.svg")],
                &["missing.png", "image.svg"],
            );
            real_png(&mut parts, "xl/media/image.svg");
            let laid = laid_out(&parts, Faces::carried()).expect("it renders");
            assert!(laid.unshown.is_empty(), "{:?}", laid.unshown);
            let page = &laid.pages[0];
            assert_eq!(page.report.unshown.count(UnshownKind::Object), 0);
            assert_eq!(pictures_of(&page.items).len(), 1);
        }
    }

    #[test]
    fn an_object_preview_falls_back_at_the_shape_plan_s_frame_in_its_groups() {
        let group = "<a:xfrm><a:off x=\"127000\" y=\"254000\"/>\
             <a:ext cx=\"2540000\" cy=\"1270000\"/><a:chOff x=\"0\" y=\"0\"/>\
             <a:chExt cx=\"1270000\" cy=\"635000\"/></a:xfrm>";
        let own = "<a:xfrm><a:off x=\"127000\" y=\"63500\"/>\
             <a:ext cx=\"635000\" cy=\"317500\"/></a:xfrm>";
        let object = format!(
            "{ANCHOR_BOX}<grpSp><grpSpPr>{group}</grpSpPr><sp>\
             <nvSpPr><cNvPr id=\"1025\" name=\"Object 1\"/><nvPr>\
             <p:oleObj r:id=\"rId2\"><p:pic><p:blipFill><a:blip r:embed=\"rId1\"/>\
             </p:blipFill></p:pic></p:oleObj></nvPr></nvSpPr>\
             <spPr>{own}</spPr></sp></grpSp>"
        );
        let direct = format!(
            "{ANCHOR_BOX}<grpSp><grpSpPr>{group}</grpSpPr><pic>\
             <nvPicPr><cNvPr id=\"2\" name=\"Picture\"/></nvPicPr>\
             <blipFill><a:blip r:embed=\"rId1\"/></blipFill>\
             <spPr>{own}</spPr></pic></grpSp>"
        );
        let mut parts = drawing_book(
            &object_stating("shapeId=\"1025\""),
            &[object, direct],
            &[("rId1", "image1.png")],
            &["image1.png"],
        );
        real_png(&mut parts, "xl/media/image1.png");
        let laid = laid_out(&parts, Faces::carried()).expect("it renders");
        let pictures = pictures_of(&laid.pages[0].items);
        assert_eq!(pictures.len(), 2);
        let (fallback, direct) = (&pictures[0], &pictures[1]);
        for (one, other) in [
            (fallback.x_pt, direct.x_pt),
            (fallback.y_pt, direct.y_pt),
            (fallback.width_pt, direct.width_pt),
            (fallback.height_pt, direct.height_pt),
        ] {
            assert!((one - other).abs() < 0.01, "{fallback:?} vs {direct:?}");
        }
        assert!((fallback.width_pt - 48.0).abs() < 0.01, "{fallback:?}");
        assert!((fallback.height_pt - 7.5).abs() < 0.01, "{fallback:?}");
    }

    #[test]
    fn a_shape_preview_object_with_a_failed_raster_draws_its_svg_without_a_picture_loss() {
        let svg = "<a:blip r:embed=\"rIdMissing\"><a:extLst><a:ext \
             uri=\"{96DAC541-7B7A-43D3-8B79-37D633B846F1}\">\
             <asvg:svgBlip xmlns:asvg=\"http://schemas.microsoft.com/office/drawing/2016/SVG/main\" \
             r:embed=\"rIdSvg\"/></a:ext></a:extLst></a:blip>";
        let anchor = format!(
            "{ANCHOR_BOX}<sp><nvSpPr><cNvPr id=\"1025\" name=\"Object 1\"/><nvPr>\
             <p:oleObj r:id=\"rId2\"><p:pic><p:blipFill>{svg}</p:blipFill></p:pic>\
             </p:oleObj></nvPr></nvSpPr><spPr>\
             <a:xfrm><a:off x=\"0\" y=\"0\"/><a:ext cx=\"1270000\" cy=\"635000\"/></a:xfrm>\
             <a:blipFill><a:blip r:embed=\"rIdMissing\"/></a:blipFill></spPr></sp>"
        );
        let mut parts = drawing_book(
            &object_stating("shapeId=\"1025\""),
            &[anchor],
            &[("rIdMissing", "missing.png"), ("rIdSvg", "image.svg")],
            &["missing.png", "image.svg"],
        );
        real_png(&mut parts, "xl/media/image.svg");
        let laid = laid_out(&parts, Faces::carried()).expect("it renders");
        let page = &laid.pages[0];
        assert_eq!(pictures_of(&page.items).len(), 1);
        assert_eq!(page.report.unshown.count(UnshownKind::Picture), 0);
        assert_eq!(page.report.unshown.count(UnshownKind::Object), 0);
        assert!(laid.unshown.is_empty(), "{:?}", laid.unshown);
    }

    #[test]
    fn nested_alternates_in_picture_and_shape_markup_draw_the_chosen_branch() {
        let picture = format!(
            "{ANCHOR_BOX}<pic><nvPicPr><cNvPr id=\"1\"/></nvPicPr><spPr>\
             <a:xfrm><a:off x=\"0\" y=\"0\"/><a:ext cx=\"1270000\" cy=\"635000\"/></a:xfrm>\
             </spPr><blipFill><mc:AlternateContent><mc:Choice Requires=\"a14\">\
             <a:blip r:embed=\"rIdMissing\"/></mc:Choice><mc:Fallback>\
             <a:blip r:embed=\"rId1\"/></mc:Fallback></mc:AlternateContent>\
             </blipFill></pic>"
        );
        let mut parts = drawing_book(
            "",
            &[picture],
            &[("rIdMissing", "missing.png"), ("rId1", "image1.png")],
            &["image1.png"],
        );
        real_png(&mut parts, "xl/media/image1.png");
        let laid = laid_out(&parts, Faces::carried()).expect("it renders");
        let page = &laid.pages[0];
        assert_eq!(pictures_of(&page.items).len(), 1);
        assert_eq!(page.report.unshown.count(UnshownKind::Picture), 0);
        assert!(laid.unshown.is_empty(), "{:?}", laid.unshown);

        let shape = format!(
            "{ANCHOR_BOX}<sp><nvSpPr><cNvPr id=\"1\"/></nvSpPr><spPr>\
             <a:xfrm><a:off x=\"0\" y=\"0\"/><a:ext cx=\"1270000\" cy=\"635000\"/></a:xfrm>\
             <mc:AlternateContent><mc:Choice Requires=\"a14\">\
             <a:solidFill><a:srgbClr val=\"FF0000\"/></a:solidFill></mc:Choice>\
             <mc:Fallback><a:solidFill><a:srgbClr val=\"00FF00\"/></a:solidFill>\
             </mc:Fallback></mc:AlternateContent></spPr></sp>"
        );
        let parts = drawing_book("", &[shape], &[], &[]);
        let laid = laid_out(&parts, Faces::carried()).expect("it renders");
        let colour = laid.pages[0]
            .items
            .iter()
            .find_map(|item| match item {
                Item::Shape(shape) => shape.paths.first().and_then(|path| match &path.fill {
                    Fill::Solid(ink) => Some(ink.colour),
                    _ => None,
                }),
                _ => None,
            })
            .expect("the shape draws a fill");
        assert!(
            colour[0] > 0.99 && colour[1] < 0.01 && colour[2] < 0.01,
            "{colour:?}"
        );
    }

    #[test]
    fn an_object_preview_takes_its_fallback_sibling_svg_still() {
        let choice = "<pic><nvPicPr><cNvPr id=\"1025\" name=\"Object 1\"/><nvPr>\
             <p:oleObj r:id=\"rIdObject\"><p:pic><p:blipFill>\
             <a:blip r:embed=\"rIdChoiceMissing\"/></p:blipFill></p:pic></p:oleObj>\
             </nvPr></nvPicPr><blipFill><a:blip r:embed=\"rIdShapeMissing\"/></blipFill></pic>";
        let fallback = "<pic><blipFill><a:blip r:embed=\"rIdFallbackMissing\"><a:extLst><a:ext \
             uri=\"{96DAC541-7B7A-43D3-8B79-37D633B846F1}\">\
             <asvg:svgBlip xmlns:asvg=\"http://schemas.microsoft.com/office/drawing/2016/SVG/main\" \
             r:embed=\"rIdSvg\"/></a:ext></a:extLst></a:blip></blipFill></pic>";
        let anchor = format!(
            "{ANCHOR_BOX}<mc:AlternateContent><mc:Choice Requires=\"a14\">{choice}</mc:Choice>\
             <mc:Fallback>{fallback}</mc:Fallback></mc:AlternateContent>"
        );
        let mut parts = drawing_book(
            &object_stating("shapeId=\"1025\""),
            &[anchor],
            &[
                ("rIdChoiceMissing", "choice.png"),
                ("rIdShapeMissing", "shape.png"),
                ("rIdFallbackMissing", "fallback.png"),
                ("rIdSvg", "image.svg"),
            ],
            &["fallback.png", "image.svg"],
        );
        real_png(&mut parts, "xl/media/image.svg");
        let laid = laid_out(&parts, Faces::carried()).expect("it renders");
        assert!(laid.unshown.is_empty(), "{:?}", laid.unshown);
        let page = &laid.pages[0];
        assert_eq!(page.report.unshown.count(UnshownKind::Object), 0);
        assert_eq!(pictures_of(&page.items).len(), 1);
    }

    #[test]
    fn an_object_without_a_drawable_preview_is_named_by_kind_on_the_page() {
        let parts = drawing_book(
            &object_stating("shapeId=\"1025\""),
            &[format!(
                "{ANCHOR_BOX}<sp><nvSpPr><cNvPr id=\"1025\" name=\"Object 1\"/></nvSpPr>\
                 <spPr><blipFill><a:blip r:embed=\"rId1\"/></blipFill></spPr></sp>"
            )],
            &[("rId1", "image1.emf")],
            &["image1.emf"],
        );
        let laid = laid_out(&parts, Faces::carried()).expect("it renders");
        assert!(laid.unshown.is_empty(), "{:?}", laid.unshown);
        let page = &laid.pages[0];
        assert_eq!(page.report.unshown.count(UnshownKind::Object), 1);
        assert_eq!(page.report.unshown.count(UnshownKind::Drawing), 0);
        assert_eq!(page.report.unshown.count(UnshownKind::Picture), 0);
        assert!(
            page.report
                .notes
                .iter()
                .any(|line| line.contains("Package")),
            "{:?}",
            page.report.notes
        );
        assert!(
            page.report
                .notes
                .iter()
                .any(|line| line.contains("cannot be decoded")),
            "{:?}",
            page.report.notes
        );

        let plain = drawing_book(
            &object_stating("shapeId=\"1025\""),
            &[format!(
                "{ANCHOR_BOX}<sp><nvSpPr><cNvPr id=\"1025\" name=\"Object 1\"/></nvSpPr></sp>"
            )],
            &[],
            &[],
        );
        let laid = laid_out(&plain, Faces::carried()).expect("it renders");
        assert!(laid.unshown.is_empty(), "{:?}", laid.unshown);
        let page = &laid.pages[0];
        assert_eq!(page.report.unshown.count(UnshownKind::Object), 1);
        assert!(
            page.report
                .notes
                .iter()
                .any(|line| line.contains("Package")),
            "{:?}",
            page.report.notes
        );
        assert!(
            !page
                .report
                .notes
                .iter()
                .any(|line| line.contains("cannot be decoded")),
            "{:?}",
            page.report.notes
        );
    }

    #[test]
    fn a_model_ink_or_media_frame_draws_its_still_and_is_named_once() {
        let cases = [
            (
                UnshownKind::Model,
                "model3d",
                format!(
                    "{ANCHOR_BOX}<graphicFrame><a:graphic><a:graphicData \
                     uri=\"http://schemas.microsoft.com/office/drawing/2017/model3d\">\
                     <am3d:model3d r:embed=\"rId1\"><am3d:raster>\
                     <am3d:blip r:embed=\"rId2\"/></am3d:raster></am3d:model3d>\
                     </a:graphicData></a:graphic></graphicFrame>"
                ),
                ("../media/model.glb", "xl/media/model.glb"),
            ),
            (
                UnshownKind::Ink,
                "ink",
                format!(
                    "{ANCHOR_BOX}<pic><nvPicPr><cNvPr id=\"1\"/><nvPr>\
                     <aink:ink r:embed=\"rId1\"/></nvPr></nvPicPr>\
                     <blipFill><a:blip r:embed=\"rId2\"/></blipFill></pic>"
                ),
                ("../ink/ink1.xml", "xl/ink/ink1.xml"),
            ),
            (
                UnshownKind::MediaFrame,
                "media",
                format!(
                    "{ANCHOR_BOX}<pic><nvPicPr><cNvPr id=\"1\"/><nvPr>\
                     <p14:media r:embed=\"rId1\"/></nvPr></nvPicPr>\
                     <blipFill><a:blip r:embed=\"rId2\"/></blipFill></pic>"
                ),
                ("../media/clip.mp4", "xl/media/clip.mp4"),
            ),
        ];
        for (kind, rel_kind, anchor, (target, part)) in cases {
            let data = sheet(&format!("<row r=\"1\">{}</row>", cell("A1", "Hello")));
            let mut parts = book(&[("Data", &data, None)]);
            drawing(
                &mut parts,
                &format!(
                    "<Relationship Id=\"rId1\" Type=\"{REL_NS}/{rel_kind}\" Target=\"{target}\"/>\
                     <Relationship Id=\"rId2\" Type=\"{REL_NS}/image\" Target=\"../media/image1.png\"/>"
                ),
                false,
            );
            parts.push(("xl/drawings/drawing1.xml".to_string(), anchored(&anchor)));
            parts.push((part.to_string(), b"x".to_vec()));
            parts.push((
                "xl/media/image1.png".to_string(),
                crate::test_support::build::png(),
            ));
            let laid = laid_out(&parts, Faces::carried()).expect("it renders");
            let page = &laid.pages[0];
            assert_eq!(page.report.unshown.count(kind), 1, "{kind:?}");
            assert_eq!(pictures_of(&page.items).len(), 1, "{kind:?}");
            assert!(laid.unshown.is_empty(), "{kind:?}: {:?}", laid.unshown);
        }
    }

    #[test]
    fn a_zero_extent_picture_or_still_draws_nothing_and_is_named_once() {
        let zero = "<from><col>0</col><colOff>0</colOff><row>1</row><rowOff>0</rowOff></from>\
                    <to><col>0</col><colOff>0</colOff><row>1</row><rowOff>0</rowOff></to>";
        let mut parts = drawing_book(
            "",
            &[format!(
                "{zero}<pic><nvPicPr><cNvPr id=\"1\"/></nvPicPr>\
                 <blipFill><a:blip r:embed=\"rId1\"/></blipFill></pic>"
            )],
            &[("rId1", "image1.png")],
            &["image1.png"],
        );
        real_png(&mut parts, "xl/media/image1.png");
        let laid = laid_out(&parts, Faces::carried()).expect("it renders");
        let page = &laid.pages[0];
        assert_eq!(pictures_of(&page.items).len(), 0);
        assert_eq!(page.report.unshown.count(UnshownKind::Picture), 1);
        assert!(laid.unshown.is_empty(), "{:?}", laid.unshown);

        let cases = [
            (
                UnshownKind::Model,
                "model3d",
                format!(
                    "{zero}<graphicFrame><a:graphic><a:graphicData \
                     uri=\"http://schemas.microsoft.com/office/drawing/2017/model3d\">\
                     <am3d:model3d r:embed=\"rId1\"><am3d:raster>\
                     <am3d:blip r:embed=\"rId2\"/></am3d:raster></am3d:model3d>\
                     </a:graphicData></a:graphic></graphicFrame>"
                ),
                ("../media/model.glb", "xl/media/model.glb"),
            ),
            (
                UnshownKind::Ink,
                "ink",
                format!(
                    "{zero}<pic><nvPicPr><cNvPr id=\"1\"/><nvPr>\
                     <aink:ink r:embed=\"rId1\"/></nvPr></nvPicPr>\
                     <blipFill><a:blip r:embed=\"rId2\"/></blipFill></pic>"
                ),
                ("../ink/ink1.xml", "xl/ink/ink1.xml"),
            ),
            (
                UnshownKind::MediaFrame,
                "media",
                format!(
                    "{zero}<pic><nvPicPr><cNvPr id=\"1\"/><nvPr>\
                     <p14:media r:embed=\"rId1\"/></nvPr></nvPicPr>\
                     <blipFill><a:blip r:embed=\"rId2\"/></blipFill></pic>"
                ),
                ("../media/clip.mp4", "xl/media/clip.mp4"),
            ),
        ];
        for (kind, rel_kind, anchor, (target, part)) in cases {
            let data = sheet(&format!("<row r=\"1\">{}</row>", cell("A1", "Hello")));
            let mut parts = book(&[("Data", &data, None)]);
            drawing(
                &mut parts,
                &format!(
                    "<Relationship Id=\"rId1\" Type=\"{REL_NS}/{rel_kind}\" Target=\"{target}\"/>\
                     <Relationship Id=\"rId2\" Type=\"{REL_NS}/image\" Target=\"../media/image1.png\"/>"
                ),
                false,
            );
            parts.push(("xl/drawings/drawing1.xml".to_string(), anchored(&anchor)));
            parts.push((part.to_string(), b"x".to_vec()));
            parts.push((
                "xl/media/image1.png".to_string(),
                crate::test_support::build::png(),
            ));
            let laid = laid_out(&parts, Faces::carried()).expect("it renders");
            let page = &laid.pages[0];
            assert_eq!(pictures_of(&page.items).len(), 0, "{kind:?}");
            assert_eq!(page.report.unshown.count(kind), 1, "{kind:?}");
            assert_eq!(
                page.report.unshown.count(UnshownKind::Picture),
                0,
                "{kind:?}"
            );
            assert!(laid.unshown.is_empty(), "{kind:?}: {:?}", laid.unshown);
        }
    }

    #[test]
    fn an_ink_still_whose_raster_fails_draws_its_svg_part() {
        let data = sheet(&format!("<row r=\"1\">{}</row>", cell("A1", "Hello")));
        let mut parts = book(&[("Data", &data, None)]);
        drawing(
            &mut parts,
            &format!(
                "<Relationship Id=\"rId1\" Type=\"{REL_NS}/ink\" Target=\"../ink/ink1.xml\"/>\
                 <Relationship Id=\"rId2\" Type=\"{REL_NS}/image\" Target=\"../media/image1.png\"/>\
                 <Relationship Id=\"rId3\" Type=\"{REL_NS}/image\" Target=\"../media/image.svg\"/>"
            ),
            false,
        );
        parts.push((
            "xl/drawings/drawing1.xml".to_string(),
            anchored(&format!(
                "{ANCHOR_BOX}<pic><nvPicPr><cNvPr id=\"1\"/><nvPr>\
                 <aink:ink r:embed=\"rId1\"/></nvPr></nvPicPr><blipFill>\
                 <a:blip r:embed=\"rId2\"><a:extLst><a:ext \
                 uri=\"{{96DAC541-7B7A-43D3-8B79-37D633B846F1}}\">\
                 <asvg:svgBlip xmlns:asvg=\"http://schemas.microsoft.com/office/drawing/2016/SVG/main\" \
                 r:embed=\"rId3\"/></a:ext></a:extLst></a:blip></blipFill></pic>"
            )),
        ));
        parts.push(("xl/ink/ink1.xml".to_string(), b"<ink/>".to_vec()));
        parts.push(("xl/media/image1.png".to_string(), b"not a picture".to_vec()));
        parts.push((
            "xl/media/image.svg".to_string(),
            crate::test_support::build::png(),
        ));
        let laid = laid_out(&parts, Faces::carried()).expect("it renders");
        let page = &laid.pages[0];
        assert_eq!(pictures_of(&page.items).len(), 1);
        assert_eq!(page.report.unshown.count(UnshownKind::Ink), 1);
        assert_eq!(page.report.unshown.count(UnshownKind::Picture), 0);
    }

    #[test]
    fn a_model_takes_its_still_from_the_fallback_branch() {
        let data = sheet(&format!("<row r=\"1\">{}</row>", cell("A1", "Hello")));
        let mut parts = book(&[("Data", &data, None)]);
        drawing(
            &mut parts,
            &format!(
                "<Relationship Id=\"rId1\" Type=\"{REL_NS}/model3d\" \
                 Target=\"../media/model.glb\"/>\
                 <Relationship Id=\"rId2\" Type=\"{REL_NS}/image\" \
                 Target=\"../media/image1.png\"/>\
                 <Relationship Id=\"rId3\" Type=\"{REL_NS}/image\" \
                 Target=\"../media/image2.emf\"/>"
            ),
            false,
        );
        parts.push((
            "xl/drawings/drawing1.xml".to_string(),
            anchored(&format!(
                "{ANCHOR_BOX}<mc:AlternateContent><mc:Choice Requires=\"am3d\">\
                 <graphicFrame><a:graphic><a:graphicData \
                 uri=\"http://schemas.microsoft.com/office/drawing/2017/model3d\">\
                 <am3d:model3d r:embed=\"rId1\"><am3d:raster>\
                 <am3d:blip r:embed=\"rId3\"/></am3d:raster></am3d:model3d>\
                 </a:graphicData></a:graphic></graphicFrame></mc:Choice>\
                 <mc:Fallback><pic><blipFill><a:blip r:embed=\"rId2\"/></blipFill></pic>\
                 </mc:Fallback></mc:AlternateContent>"
            )),
        ));
        parts.push(("xl/media/model.glb".to_string(), b"glb".to_vec()));
        parts.push((
            "xl/media/image1.png".to_string(),
            crate::test_support::build::png(),
        ));
        parts.push(("xl/media/image2.emf".to_string(), b"x".to_vec()));
        let laid = laid_out(&parts, Faces::carried()).expect("it renders");
        let page = &laid.pages[0];
        assert_eq!(page.report.unshown.count(UnshownKind::Model), 1);
        assert_eq!(pictures_of(&page.items).len(), 1);
        assert_eq!(page.report.unshown.count(UnshownKind::Picture), 0);
        assert!(
            laid.unshown
                .iter()
                .any(|line| line.contains("1 embedded drawing not drawn")),
            "the poster no page draws is a document loss: {:?}",
            laid.unshown
        );
    }

    #[test]
    fn an_alternate_content_with_a_picture_in_each_branch_draws_one_picture() {
        let mut parts = drawing_book(
            "",
            &[format!(
                "{ANCHOR_BOX}<mc:AlternateContent><mc:Choice Requires=\"a14\">\
                 <pic><blipFill><a:blip r:embed=\"rId1\"/></blipFill></pic></mc:Choice>\
                 <mc:Fallback><pic><blipFill><a:blip r:embed=\"rId2\"/></blipFill></pic>\
                 </mc:Fallback></mc:AlternateContent>"
            )],
            &[("rId1", "image1.png"), ("rId2", "image2.png")],
            &["image1.png", "image2.png"],
        );
        real_png(&mut parts, "xl/media/image1.png");
        real_png(&mut parts, "xl/media/image2.png");
        let laid = laid_out(&parts, Faces::carried()).expect("it renders");
        assert_eq!(pictures_of(&laid.pages[0].items).len(), 1);
        assert!(laid.unshown.is_empty(), "{:?}", laid.unshown);
        assert_eq!(laid.pages[0].report.unshown.count(UnshownKind::Picture), 0);
    }

    #[test]
    fn an_embedded_object_the_package_holds_is_counted_once() {
        // The sheet relates the object and the package holds the part it is embedded in: one part is
        // one loss, so the sheet's relationship is not counted as well.
        let data = sheet(&format!("<row r=\"1\">{}</row>", cell("A1", "Hello")));
        let mut parts = book(&[("Data", &data, None)]);
        parts.push((
            "xl/worksheets/_rels/sheet1.xml.rels".to_string(),
            format!(
                "<Relationships xmlns=\"http://schemas.openxmlformats.org/package/2006/relationships\"><Relationship Id=\"rId1\" Type=\"{REL_NS}/oleObject\" \
                 Target=\"../embeddings/oleObject1.bin\"/></Relationships>"
            )
            .into_bytes(),
        ));
        parts.push(("xl/embeddings/oleObject1.bin".to_string(), b"x".to_vec()));
        let laid = laid_out(&parts, Faces::carried()).expect("it renders");
        let lines: Vec<&str> = laid.unshown.iter().map(String::as_str).collect();
        assert_eq!(
            lines
                .iter()
                .filter(|line| line.contains("embedded object part"))
                .count(),
            1,
            "{lines:?}"
        );
        assert!(
            laid.pages
                .iter()
                .all(|page| page.report.unshown.count(UnshownKind::Object) == 0),
            "the object is the document's loss, not a page's"
        );
    }

    #[test]
    fn an_empty_worksheet_is_one_page() {
        // The sheet's one row states a formula the engine cannot compute and no value, so no cell
        // holds text and the sheet has no row to band: without the fallback the sheet would have no
        // page at all, and its stated line and its formula count would be dropped with it.
        let data = format!(
            "<worksheet xmlns=\"{MAIN_NS}\" xmlns:r=\"{REL_NS}\"><pageSetup paperSize=\"99\"/><sheetData>\
                    <row r=\"1\"><c r=\"A1\"><f>TODAY()</f></c></row></sheetData></worksheet>"
        );
        let laid = laid_out(&book(&[("Data", &data, None)]), Faces::carried()).expect("it renders");
        assert_eq!(laid.pages.len(), 1);
        assert!(
            laid.notes.iter().any(|line| line.contains("paper size 99")),
            "{:?}",
            laid.notes
        );
        assert_eq!(laid.pages[0].report.unshown.count(UnshownKind::Formula), 1);
    }

    #[test]
    fn a_formula_cell_draws_the_value_the_engine_computed() {
        let data = sheet(&format!(
            "<row r=\"1\">{}</row>",
            formula("A1", "1+1", None)
        ));
        let laid = laid_out(&book(&[("Data", &data, None)]), Faces::carried()).expect("it renders");
        assert_eq!(lines_of(&laid.pages[0].items)[0].text, "2");
        assert_eq!(laid.pages[0].report.unshown.count(UnshownKind::Formula), 0);
        assert!(laid.notes.is_empty(), "{:?}", laid.notes);
    }

    #[test]
    fn a_formula_the_engine_cannot_compute_draws_the_file_s_value_and_the_document_says_so() {
        // `TODAY()` reads a moment the caller states none of, so the engine computes nothing and the
        // page draws the value the file caches. What the page did is a note of the document's — the
        // page drew what the file stated — and never a loss.
        let data = sheet(&format!(
            "<row r=\"1\">{}</row>",
            formula("A1", "TODAY()", Some("46000"))
        ));
        let laid = laid_out(&book(&[("Data", &data, None)]), Faces::carried()).expect("it renders");
        assert_eq!(lines_of(&laid.pages[0].items)[0].text, "46000");
        assert_eq!(laid.pages[0].report.unshown.count(UnshownKind::Formula), 0);
        assert!(
            laid.notes
                .iter()
                .any(|line| line.contains("1 formula value drawn from the file's stored value")),
            "{:?}",
            laid.notes
        );
    }

    #[test]
    fn a_formula_with_neither_a_computed_nor_a_stored_value_is_named() {
        let data = sheet(&format!(
            "<row r=\"1\">{}</row>",
            formula("A1", "TODAY()", None)
        ));
        let laid = laid_out(&book(&[("Data", &data, None)]), Faces::carried()).expect("it renders");
        assert_eq!(lines_of(&laid.pages[0].items), []);
        assert_eq!(laid.pages[0].report.unshown.count(UnshownKind::Formula), 1);
        assert!(
            laid.pages[0]
                .report
                .unshown
                .drawn()
                .iter()
                .any(|line| line.contains("1 formula value not drawn")),
            "{:?}",
            laid.pages[0].report.unshown.drawn()
        );
    }

    #[test]
    fn a_formula_computing_to_the_empty_string_draws_nothing_and_is_no_loss() {
        let data = sheet(&format!(
            "<row r=\"1\">{}</row>",
            formula("A1", "\"\"", None)
        ));
        let laid = laid_out(&book(&[("Data", &data, None)]), Faces::carried()).expect("it renders");
        assert_eq!(lines_of(&laid.pages[0].items), []);
        assert_eq!(laid.pages[0].report.unshown.count(UnshownKind::Formula), 0);
    }

    #[test]
    fn a_formula_computing_an_error_draws_the_literal() {
        let data = sheet(&format!(
            "<row r=\"1\">{}</row>",
            formula("A1", "1/0", None)
        ));
        let laid = laid_out(&book(&[("Data", &data, None)]), Faces::carried()).expect("it renders");
        assert_eq!(lines_of(&laid.pages[0].items)[0].text, "#DIV/0!");
        assert_eq!(laid.pages[0].report.unshown.count(UnshownKind::Formula), 0);
    }

    #[test]
    fn a_spilled_array_draws_every_value_it_covers() {
        // The part states the anchor alone; the two cells the array spills into are the page's too,
        // so the range appears as the three values a person would see.
        let data = sheet(&format!(
            "<row r=\"1\">{}</row>",
            formula("A1", "SEQUENCE(3)", None)
        ));
        let laid = laid_out(&book(&[("Data", &data, None)]), Faces::carried()).expect("it renders");
        let texts: Vec<String> = lines_of(&laid.pages[0].items)
            .into_iter()
            .map(|line| line.text)
            .collect();
        assert_eq!(texts, ["1", "2", "3"]);
        assert_eq!(laid.pages[0].report.unshown.count(UnshownKind::Formula), 0);
    }

    #[test]
    fn a_spilled_array_draws_its_values_in_the_anchor_s_number_format() {
        // The anchor carries a date format and spills three dates into cells the part does not
        // state. Drawn in the sheet's default format they would be raw serials; drawn in the
        // anchor's they are the dates a person sees.
        let data =
            sheet("<row r=\"1\"><c r=\"A1\" s=\"1\"><f>SEQUENCE(3,1,DATE(2024,1,1))</f></c></row>");
        let mut parts = book(&[("Data", &data, None)]);
        parts.push((
            STYLES_PART.to_string(),
            format!(
            "<styleSheet xmlns=\"{MAIN_NS}\"><cellXfs count=\"2\"><xf numFmtId=\"0\"/><xf numFmtId=\"14\"/>\
             </cellXfs></styleSheet>")
                .into_bytes(),
        ));
        let laid = laid_out(&parts, Faces::carried()).expect("it renders");
        let texts: Vec<String> = lines_of(&laid.pages[0].items)
            .into_iter()
            .map(|line| line.text)
            .collect();
        assert_eq!(texts, ["01-01-24", "01-02-24", "01-03-24"]);
    }

    #[test]
    fn a_general_number_is_drawn_with_fifteen_digits() {
        // Every number the engine prints follows General, so the double's own digits are never what
        // the page shows.
        let data = sheet(&format!(
            "<row r=\"1\">{}</row>",
            formula("A1", "0.1+0.2", None)
        ));
        let laid = laid_out(&book(&[("Data", &data, None)]), Faces::carried()).expect("it renders");
        assert_eq!(lines_of(&laid.pages[0].items)[0].text, "0.3");
    }

    #[test]
    fn an_object_the_sheet_names_no_frame_for_is_not_guessed() {
        // The schema makes `shapeId` optional. A sheet that states an object and names no frame for
        // it leaves the render no evidence of which frame is the object's, so it claims none: the
        // object is one document-level loss and the frame is what it states it holds — a vector part
        // counted as the drawing it is, a raster named as the picture the page could not embed. Two
        // parts, two losses, and never a frame that is neither drawn nor named.
        let emf = drawing_book(
            &object_stating("progId=\"Package\""),
            &[format!(
                "{ANCHOR_BOX}<sp><nvSpPr><cNvPr name=\"Object 1\"/></nvSpPr>\
                 <spPr><blipFill><a:blip r:embed=\"rId1\"/></blipFill></spPr></sp>"
            )],
            &[("rId1", "image1.emf")],
            &["image1.emf"],
        );
        let laid = laid_out(&emf, Faces::carried()).expect("it renders");
        let lines: Vec<&str> = laid.unshown.iter().map(String::as_str).collect();
        assert!(
            lines
                .iter()
                .any(|line| line.contains("1 embedded object part not drawn")),
            "{lines:?}"
        );
        assert!(
            lines
                .iter()
                .any(|line| line.contains("1 embedded drawing not drawn")),
            "the preview is a part of its own: {lines:?}"
        );
        assert_eq!(laid.pages[0].report.unshown.count(UnshownKind::Picture), 0);
        assert_eq!(laid.pages[0].report.unshown.count(UnshownKind::Drawing), 0);

        let png = drawing_book(
            &object_stating("progId=\"Package\""),
            &[format!(
                "{ANCHOR_BOX}<pic><nvPicPr><cNvPr name=\"Object 1\"/></nvPicPr>\
                 <blipFill><a:blip r:embed=\"rId1\"/></blipFill></pic>"
            )],
            &[("rId1", "image1.png")],
            &["image1.png"],
        );
        let laid = laid_out(&png, Faces::carried()).expect("it renders");
        let lines: Vec<&str> = laid.unshown.iter().map(String::as_str).collect();
        assert!(
            lines
                .iter()
                .any(|line| line.contains("1 embedded object part not drawn")),
            "{lines:?}"
        );
        assert!(
            !lines.iter().any(|line| line.contains("embedded drawing")),
            "a raster preview is a picture, not a drawing: {lines:?}"
        );
        assert_eq!(
            laid.pages[0].report.unshown.count(UnshownKind::Picture),
            1,
            "the page names the picture it could not embed"
        );
    }

    #[test]
    fn a_shape_that_states_no_paint_is_not_named() {
        let parts = drawing_book(
            "",
            &[format!(
                "{ANCHOR_BOX}<sp><nvSpPr><cNvPr id=\"2\" name=\"TextBox 1\"/></nvSpPr><spPr/></sp>"
            )],
            &[],
            &[],
        );
        let laid = laid_out(&parts, Faces::carried()).expect("it renders");
        assert_eq!(laid.pages[0].report.unshown.count(UnshownKind::Shape), 0);
        assert!(laid.unshown.is_empty(), "{:?}", laid.unshown);
    }

    /// The first shape drawn on `page`.
    fn shape_of(page: &Page) -> &page::Shape {
        page.items
            .iter()
            .find_map(|item| match item {
                Item::Shape(shape) => Some(shape),
                _ => None,
            })
            .expect("a shape is drawn")
    }

    /// The bounds of the first shape drawn on `page`.
    fn bounds_of(page: &Page) -> (f64, f64, f64, f64) {
        let mut left = f64::INFINITY;
        let mut top = f64::INFINITY;
        let mut right = f64::NEG_INFINITY;
        let mut bottom = f64::NEG_INFINITY;
        for segment in &shape_of(page).paths[0].segments {
            let mut visit = |x: f64, y: f64| {
                left = left.min(x);
                top = top.min(y);
                right = right.max(x);
                bottom = bottom.max(y);
            };
            match *segment {
                page::PathSegment::Move(x, y) | page::PathSegment::Line(x, y) => visit(x, y),
                page::PathSegment::Curve(x1, y1, x2, y2, x, y) => {
                    visit(x1, y1);
                    visit(x2, y2);
                    visit(x, y);
                }
            }
        }
        (left, top, right, bottom)
    }

    #[test]
    fn an_ellipse_shape_is_drawn_with_its_fill_and_outline() {
        let parts = drawing_book(
            "",
            &[format!(
                "{ANCHOR_BOX}<sp><nvSpPr><cNvPr id=\"2\" name=\"Ellipse\"/></nvSpPr>\
                 <spPr><a:prstGeom prst=\"ellipse\"><a:avLst/></a:prstGeom>\
                 <a:solidFill><a:srgbClr val=\"FF0000\"/></a:solidFill>\
                 <a:ln w=\"12700\"><a:solidFill><a:srgbClr val=\"0000FF\"/></a:solidFill></a:ln>\
                 </spPr></sp>"
            )],
            &[],
            &[],
        );
        let laid = laid_out(&parts, Faces::carried()).expect("it renders");
        let shape = shape_of(&laid.pages[0]);
        let path = &shape.paths[0];
        assert!(
            path.segments
                .iter()
                .any(|segment| matches!(segment, page::PathSegment::Curve(..))),
            "an ellipse is drawn with curves"
        );
        let Fill::Solid(ink) = &path.fill else {
            panic!("the shape carries a solid fill");
        };
        let red = page::colour(Some("FF0000")).expect("red");
        assert!(
            ink.colour
                .iter()
                .zip(red)
                .all(|(one, other)| (one - other).abs() < 0.01),
            "the shape carries its solid fill"
        );
        let stroke = path.stroke.as_ref().expect("the shape carries its outline");
        let blue = page::colour(Some("0000FF")).expect("blue");
        assert!(
            stroke
                .ink
                .colour
                .iter()
                .zip(blue)
                .all(|(one, other)| (one - other).abs() < 0.01),
            "the outline keeps its colour"
        );
        assert_eq!(laid.pages[0].report.unshown.count(UnshownKind::Shape), 0);
    }

    #[test]
    fn a_gradient_filled_shape_keeps_its_stops() {
        let parts = drawing_book(
            "",
            &[format!(
                "{ANCHOR_BOX}<sp><nvSpPr><cNvPr id=\"2\" name=\"Gradient\"/></nvSpPr>\
                 <spPr><a:prstGeom prst=\"rect\"><a:avLst/></a:prstGeom>\
                 <a:gradFill><a:gsLst>\
                 <a:gs pos=\"0\"><a:srgbClr val=\"FF0000\"/></a:gs>\
                 <a:gs pos=\"100000\"><a:srgbClr val=\"0000FF\"/></a:gs>\
                 </a:gsLst><a:lin ang=\"5400000\"/></a:gradFill></spPr></sp>"
            )],
            &[],
            &[],
        );
        let laid = laid_out(&parts, Faces::carried()).expect("it renders");
        let shape = shape_of(&laid.pages[0]);
        let Fill::Gradient(gradient) = &shape.paths[0].fill else {
            panic!("the fill is a gradient");
        };
        assert_eq!(gradient.stops.len(), 2, "both stops are kept");
        assert_eq!(laid.pages[0].report.unshown.count(UnshownKind::Shape), 0);
    }

    #[test]
    fn a_picture_filled_shape_embeds_its_picture() {
        let mut parts = drawing_book(
            "",
            &[format!(
                "{ANCHOR_BOX}<sp><nvSpPr><cNvPr id=\"2\" name=\"Picture\"/></nvSpPr>\
                 <spPr><a:prstGeom prst=\"rect\"><a:avLst/></a:prstGeom>\
                 <a:blipFill><a:blip r:embed=\"rId1\"/></a:blipFill></spPr></sp>"
            )],
            &[("rId1", "image1.png")],
            &[],
        );
        parts.push((
            "xl/media/image1.png".to_string(),
            crate::test_support::build::png(),
        ));
        let laid = laid_out(&parts, Faces::carried()).expect("it renders");
        let shape = shape_of(&laid.pages[0]);
        assert!(
            matches!(shape.paths[0].fill, Fill::Picture { .. }),
            "the shape is filled with the referenced picture"
        );
        assert_eq!(laid.pages[0].report.unshown.count(UnshownKind::Picture), 0);
    }

    #[test]
    fn black_and_white_greyscales_a_picture_fill() {
        let mut parts = drawing_book(
            "<pageSetup blackAndWhite=\"1\"/>",
            &[format!(
                "{ANCHOR_BOX}<sp><nvSpPr><cNvPr id=\"2\" name=\"Picture\"/></nvSpPr>\
                 <spPr><a:prstGeom prst=\"rect\"><a:avLst/></a:prstGeom>\
                 <a:blipFill><a:blip r:embed=\"rId1\"/></a:blipFill></spPr></sp>"
            )],
            &[("rId1", "image1.png")],
            &[],
        );
        parts.push((
            "xl/media/image1.png".to_string(),
            crate::test_support::build::png(),
        ));
        let laid = laid_out(&parts, Faces::carried()).expect("it renders");
        let shape = shape_of(&laid.pages[0]);
        assert!(
            matches!(
                &shape.paths[0].fill,
                Fill::Picture { treatment, .. } if treatment.greyscale
            ),
            "the picture is drawn without colour"
        );
    }

    #[test]
    fn an_xlsx_picture_with_crop_and_alpha_draws_as_a_shape() {
        let anchor = format!(
            "{ANCHOR_BOX}<pic><nvPicPr><cNvPr id=\"2\" name=\"Picture\" descr=\"Cropped picture\"/>\
             </nvPicPr><blipFill><a:blip r:embed=\"rId1\"><a:alphaModFix amt=\"50000\"/></a:blip>\
             <a:srcRect l=\"10000\"/></blipFill></pic>"
        );
        let mut parts = drawing_book("", &[anchor], &[("rId1", "image1.png")], &[]);
        parts.push((
            "xl/media/image1.png".to_string(),
            crate::test_support::build::png(),
        ));
        let laid = laid_out(&parts, Faces::carried()).expect("it renders");
        let shape = shape_of(&laid.pages[0]);
        let Fill::Picture {
            picture,
            crop,
            alpha,
            ..
        } = &shape.paths[0].fill
        else {
            panic!("the picture is drawn as a shape");
        };
        assert_eq!(*crop, Some([0.1, 0.0, 0.0, 0.0]));
        assert!((*alpha - 0.5).abs() < 1e-9, "{alpha}");
        assert_eq!(picture.format(), crate::picture::Format::Png);
        assert_eq!(pictures_of(&laid.pages[0].items).len(), 1);
        assert_eq!(laid.pages[0].report.unshown.count(UnshownKind::Picture), 0);
        assert!(
            laid.pages[0]
                .report
                .notes
                .iter()
                .any(|note| note.contains("Cropped picture")),
            "{:?}",
            laid.pages[0].report.notes
        );
    }

    #[test]
    fn a_picture_in_a_group_draws_under_the_group_transform() {
        let group = |rot: &str| {
            format!(
                "<grpSp><grpSpPr><a:xfrm{rot}><a:off x=\"0\" y=\"0\"/>\
                 <a:ext cx=\"1270000\" cy=\"635000\"/><a:chOff x=\"0\" y=\"0\"/>\
                 <a:chExt cx=\"1270000\" cy=\"635000\"/></a:xfrm></grpSpPr>\
                 <pic><nvPicPr><cNvPr id=\"2\" name=\"Picture\"/></nvPicPr>\
                 <blipFill><a:blip r:embed=\"rId1\"/></blipFill>\
                 <spPr><a:xfrm><a:off x=\"127000\" y=\"127000\"/>\
                 <a:ext cx=\"254000\" cy=\"127000\"/></a:xfrm></spPr></pic></grpSp>"
            )
        };
        let bounds = |rot: &str| {
            let mut parts = drawing_book(
                "",
                &[format!("{ANCHOR_BOX}{}", group(rot))],
                &[("rId1", "image1.png")],
                &[],
            );
            parts.push((
                "xl/media/image1.png".to_string(),
                crate::test_support::build::png(),
            ));
            let laid = laid_out(&parts, Faces::carried()).expect("it renders");
            assert_eq!(laid.pages[0].report.unshown.count(UnshownKind::Picture), 0);
            let (left, top, right, bottom) = bounds_of(&laid.pages[0]);
            (right - left, bottom - top)
        };
        let (plain_width, plain_height) = bounds("");
        let (turned_width, turned_height) = bounds(" rot=\"5400000\"");
        assert!((turned_width - plain_height).abs() < 0.01);
        assert!((turned_height - plain_width).abs() < 0.01);
    }

    #[test]
    fn a_rotated_group_turns_its_child() {
        let shape = |rot: &str| {
            format!(
                "<grpSp><grpSpPr><a:xfrm{rot}><a:off x=\"0\" y=\"0\"/>\
                 <a:ext cx=\"1270000\" cy=\"635000\"/><a:chOff x=\"0\" y=\"0\"/>\
                 <a:chExt cx=\"1270000\" cy=\"635000\"/></a:xfrm></grpSpPr>\
                 <sp><nvSpPr><cNvPr id=\"2\" name=\"Child\"/></nvSpPr>\
                 <spPr><a:xfrm><a:off x=\"127000\" y=\"127000\"/>\
                 <a:ext cx=\"254000\" cy=\"127000\"/></a:xfrm>\
                 <a:prstGeom prst=\"rect\"><a:avLst/></a:prstGeom>\
                 <a:solidFill><a:srgbClr val=\"FF0000\"/></a:solidFill></spPr></sp></grpSp>"
            )
        };
        let bounds = |rot: &str| {
            let parts = drawing_book("", &[format!("{ANCHOR_BOX}{}", shape(rot))], &[], &[]);
            let laid = laid_out(&parts, Faces::carried()).expect("it renders");
            assert_eq!(
                laid.pages[0]
                    .report
                    .unshown
                    .count(UnshownKind::ShapeProperty),
                0
            );
            let (left, top, right, bottom) = bounds_of(&laid.pages[0]);
            (right - left, bottom - top)
        };
        let (plain_width, plain_height) = bounds("");
        let (turned_width, turned_height) = bounds(" rot=\"5400000\"");
        assert!((turned_width - plain_height).abs() < 0.01);
        assert!((turned_height - plain_width).abs() < 0.01);
    }

    #[test]
    fn a_rotated_outer_group_turns_a_nested_group_s_child() {
        let shape = |rot: &str| {
            format!(
                "<grpSp><grpSpPr><a:xfrm{rot}><a:off x=\"0\" y=\"0\"/>\
                 <a:ext cx=\"1270000\" cy=\"635000\"/><a:chOff x=\"0\" y=\"0\"/>\
                 <a:chExt cx=\"1270000\" cy=\"635000\"/></a:xfrm></grpSpPr>\
                 <grpSp><grpSpPr><a:xfrm><a:off x=\"0\" y=\"0\"/>\
                 <a:ext cx=\"1270000\" cy=\"635000\"/><a:chOff x=\"0\" y=\"0\"/>\
                 <a:chExt cx=\"1270000\" cy=\"635000\"/></a:xfrm></grpSpPr>\
                 <sp><nvSpPr><cNvPr id=\"2\" name=\"Child\"/></nvSpPr>\
                 <spPr><a:xfrm><a:off x=\"127000\" y=\"127000\"/>\
                 <a:ext cx=\"254000\" cy=\"127000\"/></a:xfrm>\
                 <a:prstGeom prst=\"rect\"><a:avLst/></a:prstGeom>\
                 <a:solidFill><a:srgbClr val=\"FF0000\"/></a:solidFill></spPr></sp></grpSp></grpSp>"
            )
        };
        let bounds = |rot: &str| {
            let parts = drawing_book("", &[format!("{ANCHOR_BOX}{}", shape(rot))], &[], &[]);
            let laid = laid_out(&parts, Faces::carried()).expect("it renders");
            assert_eq!(
                laid.pages[0]
                    .report
                    .unshown
                    .count(UnshownKind::ShapeProperty),
                0
            );
            let (left, top, right, bottom) = bounds_of(&laid.pages[0]);
            (right - left, bottom - top)
        };
        let (plain_width, plain_height) = bounds("");
        let (turned_width, turned_height) = bounds(" rot=\"5400000\"");
        assert!((turned_width - plain_height).abs() < 0.01);
        assert!((turned_height - plain_width).abs() < 0.01);
    }

    #[test]
    fn a_malformed_group_or_shape_transform_is_named() {
        let group = "<grpSp><grpSpPr><a:xfrm rot=\"bad\"><a:off x=\"0\" y=\"0\"/>\
             <a:ext cx=\"1270000\" cy=\"635000\"/><a:chOff x=\"0\" y=\"0\"/>\
             <a:chExt cx=\"1270000\" cy=\"635000\"/></a:xfrm></grpSpPr>\
             <sp><nvSpPr><cNvPr id=\"2\" name=\"Child\"/></nvSpPr>\
             <spPr><a:prstGeom prst=\"rect\"><a:avLst/></a:prstGeom>\
             <a:solidFill><a:srgbClr val=\"FF0000\"/></a:solidFill></spPr></sp></grpSp>";
        let parts = drawing_book("", &[format!("{ANCHOR_BOX}{group}")], &[], &[]);
        let laid = laid_out(&parts, Faces::carried()).expect("it renders");
        assert_eq!(
            laid.pages[0]
                .report
                .unshown
                .count(UnshownKind::ShapeProperty),
            1
        );
        let shape = "<sp><nvSpPr><cNvPr id=\"2\" name=\"Child\"/></nvSpPr>\
             <spPr><a:xfrm rot=\"bad\"><a:off x=\"0\" y=\"0\"/>\
             <a:ext cx=\"1270000\" cy=\"635000\"/></a:xfrm>\
             <a:prstGeom prst=\"rect\"><a:avLst/></a:prstGeom>\
             <a:solidFill><a:srgbClr val=\"FF0000\"/></a:solidFill></spPr></sp>";
        let parts = drawing_book("", &[format!("{ANCHOR_BOX}{shape}")], &[], &[]);
        let laid = laid_out(&parts, Faces::carried()).expect("it renders");
        assert_eq!(
            laid.pages[0]
                .report
                .unshown
                .count(UnshownKind::ShapeProperty),
            1
        );
    }

    #[test]
    fn a_shape_xfrm_may_state_only_rotation_and_a_bad_rotation_is_named_once() {
        let shape = |rot: &str| {
            format!(
                "<sp><nvSpPr><cNvPr id=\"2\" name=\"Child\"/></nvSpPr>\
                 <spPr><a:xfrm rot=\"{rot}\"/>\
                 <a:prstGeom prst=\"rect\"><a:avLst/></a:prstGeom>\
                 <a:solidFill><a:srgbClr val=\"FF0000\"/></a:solidFill></spPr></sp>"
            )
        };
        let parts = drawing_book("", &[format!("{ANCHOR_BOX}{}", shape("5400000"))], &[], &[]);
        let laid = laid_out(&parts, Faces::carried()).expect("it renders");
        assert_eq!(
            laid.pages[0]
                .report
                .unshown
                .count(UnshownKind::ShapeProperty),
            0
        );
        let parts = drawing_book("", &[format!("{ANCHOR_BOX}{}", shape("bad"))], &[], &[]);
        let laid = laid_out(&parts, Faces::carried()).expect("it renders");
        assert_eq!(
            laid.pages[0]
                .report
                .unshown
                .count(UnshownKind::ShapeProperty),
            1
        );
    }

    #[test]
    fn a_nested_group_without_a_frame_uses_its_child_space_and_enclosing_placement() {
        let bounds = |shape: String| {
            let parts = drawing_book("", &[format!("{ANCHOR_BOX}{shape}")], &[], &[]);
            let laid = laid_out(&parts, Faces::carried()).expect("it renders");
            assert_eq!(
                laid.pages[0]
                    .report
                    .unshown
                    .count(UnshownKind::ShapeProperty),
                0
            );
            let (left, top, right, bottom) = bounds_of(&laid.pages[0]);
            (right - left, bottom - top)
        };
        let shape = |groups: &str| {
            format!(
                "{groups}<sp><nvSpPr><cNvPr id=\"2\" name=\"Child\"/></nvSpPr>\
                 <spPr><a:prstGeom prst=\"rect\"><a:avLst/></a:prstGeom>\
                 <a:solidFill><a:srgbClr val=\"FF0000\"/></a:solidFill></spPr></sp>"
            )
        };
        let outer = "<grpSp><grpSpPr><a:xfrm><a:off x=\"0\" y=\"0\"/>\
             <a:ext cx=\"1270000\" cy=\"635000\"/><a:chOff x=\"0\" y=\"0\"/>\
             <a:chExt cx=\"1270000\" cy=\"635000\"/></a:xfrm></grpSpPr>";
        let nested = "<grpSp><grpSpPr><a:xfrm><a:off x=\"0\" y=\"0\"/>\
             <a:ext cx=\"1270000\" cy=\"635000\"/><a:chOff x=\"0\" y=\"0\"/>\
             <a:chExt cx=\"1270000\" cy=\"635000\"/></a:xfrm></grpSpPr>";
        let child_frame = "<grpSp><grpSpPr><a:xfrm><a:chOff x=\"0\" y=\"0\"/>\
             <a:chExt cx=\"635000\" cy=\"317500\"/></a:xfrm></grpSpPr>";
        let (plain_width, plain_height) = bounds(shape(""));
        let grouped = format!(
            "{outer}{nested}{child_frame}{}</grpSp></grpSp></grpSp>",
            shape("")
        );
        let (nested_width, nested_height) = bounds(grouped);
        assert!(
            (nested_width - plain_width / 2.0).abs() < 0.05,
            "{nested_width} vs {plain_width}"
        );
        assert!(
            (nested_height - plain_height / 2.0).abs() < 0.05,
            "{nested_height} vs {plain_height}"
        );
    }

    #[test]
    fn a_nested_group_s_shape_without_a_frame_is_placed_in_page_points() {
        let shape = "<grpSp><grpSpPr><a:xfrm><a:off x=\"0\" y=\"0\"/>\
             <a:ext cx=\"1270000\" cy=\"635000\"/><a:chOff x=\"0\" y=\"0\"/>\
             <a:chExt cx=\"1270000\" cy=\"635000\"/></a:xfrm></grpSpPr>\
             <grpSp><grpSpPr><a:xfrm><a:off x=\"0\" y=\"0\"/>\
             <a:ext cx=\"1270000\" cy=\"635000\"/><a:chOff x=\"0\" y=\"0\"/>\
             <a:chExt cx=\"1270000\" cy=\"635000\"/></a:xfrm></grpSpPr>\
             <sp><nvSpPr><cNvPr id=\"2\" name=\"Child\"/></nvSpPr>\
             <spPr><a:prstGeom prst=\"rect\"><a:avLst/></a:prstGeom>\
             <a:solidFill><a:srgbClr val=\"FF0000\"/></a:solidFill></spPr></sp></grpSp></grpSp>";
        let parts = drawing_book("", &[format!("{ANCHOR_BOX}{shape}")], &[], &[]);
        let laid = laid_out(&parts, Faces::carried()).expect("it renders");
        assert_eq!(
            laid.pages[0]
                .report
                .unshown
                .count(UnshownKind::ShapeProperty),
            0
        );
        let page = &laid.pages[0];
        for segment in &shape_of(page).paths[0].segments {
            match *segment {
                page::PathSegment::Move(x, y) | page::PathSegment::Line(x, y) => {
                    assert!(x.is_finite() && y.is_finite());
                    assert!(x.abs() < page.geometry.width_pt && y.abs() < page.geometry.height_pt);
                }
                page::PathSegment::Curve(x1, y1, x2, y2, x, y) => {
                    assert!([x1, y1, x2, y2, x, y].iter().all(|value| value.is_finite()));
                    assert!(x.abs() < page.geometry.width_pt && y.abs() < page.geometry.height_pt);
                }
            }
        }
    }

    #[test]
    fn an_unknown_preset_geometry_is_named_and_drawn_as_its_frame() {
        let parts = drawing_book(
            "",
            &[format!(
                "{ANCHOR_BOX}<sp><nvSpPr><cNvPr id=\"2\" name=\"Unknown\"/></nvSpPr>\
                 <spPr><a:prstGeom prst=\"not-a-preset\"><a:avLst/></a:prstGeom>\
                 <a:solidFill><a:srgbClr val=\"00FF00\"/></a:solidFill></spPr></sp>"
            )],
            &[],
            &[],
        );
        let laid = laid_out(&parts, Faces::carried()).expect("it renders");
        assert_eq!(
            laid.pages[0]
                .report
                .unshown
                .count(UnshownKind::ShapeGeometry),
            1
        );
        assert!(
            matches!(shape_of(&laid.pages[0]).paths[0].fill, Fill::Solid(_)),
            "the fallback rectangle is filled"
        );
    }

    #[test]
    fn a_pattern_fill_is_named_as_unshown() {
        let parts = drawing_book(
            "",
            &[format!(
                "{ANCHOR_BOX}<sp><nvSpPr><cNvPr id=\"2\" name=\"Pattern\"/></nvSpPr>\
                 <spPr><a:prstGeom prst=\"rect\"><a:avLst/></a:prstGeom>\
                 <a:pattFill prst=\"pct5\"><a:fgClr><a:srgbClr val=\"FF0000\"/></a:fgClr>\
                 <a:bgClr><a:srgbClr val=\"FFFFFF\"/></a:bgClr></a:pattFill>\
                 <a:ln><a:solidFill><a:srgbClr val=\"000000\"/></a:solidFill></a:ln>\
                 </spPr></sp>"
            )],
            &[],
            &[],
        );
        let laid = laid_out(&parts, Faces::carried()).expect("it renders");
        assert_eq!(
            laid.pages[0].report.unshown.count(UnshownKind::ShapeFill),
            1
        );
        assert!(shape_of(&laid.pages[0]).paths[0].stroke.is_some());
    }

    #[test]
    fn a_diagram_frame_naming_no_data_part_names_diagram_on_the_page() {
        // The frame names a diagram but no data part, so the page names it; the orphan data part
        // the package holds is counted once at document level.
        let data = sheet(&format!("<row r=\"1\">{}</row>", cell("A1", "Hello")));
        let mut parts = book(&[("Data", &data, None)]);
        drawing(&mut parts, "", false);
        parts.push((
            "xl/drawings/drawing1.xml".to_string(),
            anchored(
                "<from><col>0</col><colOff>0</colOff><row>1</row><rowOff>0</rowOff></from>\
                 <to><col>2</col><colOff>0</colOff><row>2</row><rowOff>0</rowOff></to>\
                 <graphicFrame><a:graphic><a:graphicData uri=\"http://schemas.openxmlformats.org/\
                 drawingml/2006/diagram\"><dgm:relIds/></a:graphicData></a:graphic></graphicFrame>",
            ),
        ));
        parts.push(("xl/diagrams/data1.xml".to_string(), b"<dgm/>".to_vec()));
        let laid = laid_out(&parts, Faces::carried()).expect("it renders");
        assert_eq!(laid.pages[0].report.unshown.count(UnshownKind::Diagram), 1);
        assert!(
            laid.unshown
                .iter()
                .any(|line| line.contains("1 diagram not drawn")),
            "{:?}",
            laid.unshown
        );
        assert_eq!(laid.pages[0].report.unshown.count(UnshownKind::Drawing), 0);
        assert_eq!(laid.pages[0].report.unshown.count(UnshownKind::Shape), 0);
    }

    #[test]
    fn a_hidden_sheet_s_embedded_object_is_not_counted_as_a_drawing() {
        // A sheet the workbook hides is not drawn, but the object it embeds is still one part of the
        // package and its preview is that object: the census must not count the preview as a drawing
        // because no page was drawn for the sheet that states it.
        let data = sheet(&format!("<row r=\"1\">{}</row>", cell("A1", "Visible")));
        let notes = format!(
            "<worksheet xmlns=\"{MAIN_NS}\" xmlns:r=\"{REL_NS}\"><sheetData/><oleObjects>\
                     <oleObject progId=\"Package\" shapeId=\"7\" r:id=\"rId2\"/>\
                     </oleObjects></worksheet>"
        );
        let mut parts = book(&[("Data", &data, None), ("Notes", &notes, Some("hidden"))]);
        parts.push((
            "xl/worksheets/_rels/sheet2.xml.rels".to_string(),
            format!(
                "<Relationships xmlns=\"http://schemas.openxmlformats.org/package/2006/relationships\">\
                 <Relationship Id=\"rId1\" Type=\"{REL_NS}/drawing\" \
                 Target=\"../drawings/drawing2.xml\"/>\
                 <Relationship Id=\"rId2\" Type=\"{REL_NS}/oleObject\" \
                 Target=\"../embeddings/oleObject1.bin\"/></Relationships>"
            )
            .into_bytes(),
        ));
        parts.push((
            "xl/drawings/drawing2.xml".to_string(),
            anchored(
                "<from><col>0</col><colOff>0</colOff><row>1</row><rowOff>0</rowOff></from>\
                 <to><col>2</col><colOff>0</colOff><row>2</row><rowOff>0</rowOff></to>\
                 <sp><nvSpPr><cNvPr id=\"7\" name=\"Object 1\"/></nvSpPr>\
                 <spPr><blipFill><a:blip r:embed=\"rId1\"/></blipFill></spPr></sp>",
            ),
        ));
        parts.push((
            "xl/drawings/_rels/drawing2.xml.rels".to_string(),
            format!(
                "<Relationships xmlns=\"http://schemas.openxmlformats.org/package/2006/relationships\"><Relationship Id=\"rId1\" Type=\"{REL_NS}/image\" \
                 Target=\"../media/image1.emf\"/></Relationships>"
            )
            .into_bytes(),
        ));
        parts.push(("xl/embeddings/oleObject1.bin".to_string(), b"x".to_vec()));
        parts.push(("xl/media/image1.emf".to_string(), b"x".to_vec()));
        let laid = laid_out(&parts, Faces::carried()).expect("it renders");
        assert_eq!(laid.pages.len(), 1, "only the visible sheet is a page");
        let lines: Vec<&str> = laid.unshown.iter().map(String::as_str).collect();
        assert!(
            lines
                .iter()
                .any(|line| line.contains("1 embedded object part not drawn")),
            "{lines:?}"
        );
        assert!(
            !lines.iter().any(|line| line.contains("embedded drawing")),
            "the hidden sheet's preview is the object, not a drawing: {lines:?}"
        );
    }

    #[test]
    fn an_object_frame_with_a_vector_preview_names_the_object_on_its_page() {
        // Excel names an embedded object twice: the sheet states an `<oleObject>` with a `shapeId`,
        // and the drawing's anchor carries the same id on its shape, with the object's preview as a
        // fill. The object is named once on the page that holds it, and its preview is not a
        // drawing of its own.
        let parts = drawing_book(
            &object_stating("shapeId=\"1025\""),
            &[format!(
                "{ANCHOR_BOX}<sp><nvSpPr><cNvPr id=\"1025\" name=\"Object 1\"/></nvSpPr>\
                 <spPr><blipFill><a:blip r:embed=\"rId1\"/></blipFill></spPr></sp>"
            )],
            &[("rId1", "image1.emf")],
            &["image1.emf"],
        );
        let laid = laid_out(&parts, Faces::carried()).expect("it renders");
        assert!(laid.unshown.is_empty(), "{:?}", laid.unshown);
        let page = &laid.pages[0];
        assert_eq!(page.report.unshown.count(UnshownKind::Object), 1);
        assert_eq!(page.report.unshown.count(UnshownKind::Drawing), 0);
        assert_eq!(page.report.unshown.count(UnshownKind::Picture), 0);
        assert!(
            page.report
                .notes
                .iter()
                .any(|line| line.contains("Package")),
            "{:?}",
            page.report.notes
        );
        assert!(
            page.report
                .notes
                .iter()
                .any(|line| line.contains("cannot be decoded")),
            "{:?}",
            page.report.notes
        );
    }

    #[test]
    fn a_vector_drawing_part_named_by_an_anchor_is_a_page_picture_loss() {
        // The package holds the EMF the anchor names, so the page places it; with no embedded bitmap
        // preview it cannot be drawn, and the page names it as the picture it is.
        let parts = drawing_book(
            "",
            &[format!(
                "{ANCHOR_BOX}<pic><blipFill><a:blip r:embed=\"rId1\"/></blipFill></pic>"
            )],
            &[("rId1", "image1.emf")],
            &["image1.emf"],
        );
        let laid = laid_out(&parts, Faces::carried()).expect("it renders");
        assert!(laid.unshown.is_empty(), "{:?}", laid.unshown);
        assert_eq!(laid.pages[0].report.unshown.count(UnshownKind::Drawing), 0);
        assert_eq!(laid.pages[0].report.unshown.count(UnshownKind::Picture), 1);
    }

    #[test]
    fn a_missing_raster_part_is_a_page_picture_loss() {
        // The anchor names a raster part the package does not hold: the page names the frame as the
        // picture it could not draw, and the document report has no part to count.
        let parts = drawing_book(
            "",
            &[format!(
                "{ANCHOR_BOX}<pic><blipFill><a:blip r:embed=\"rId1\"/></blipFill></pic>"
            )],
            &[("rId1", "image1.png")],
            &[],
        );
        let laid = laid_out(&parts, Faces::carried()).expect("it renders");
        assert_eq!(laid.pages[0].report.unshown.count(UnshownKind::Picture), 1);
        assert_eq!(laid.pages[0].report.unshown.count(UnshownKind::Drawing), 0);
        assert!(laid.unshown.is_empty(), "{:?}", laid.unshown);
    }

    #[test]
    fn a_picture_naming_a_relationship_the_drawing_lacks_is_a_page_picture_loss() {
        // The anchor names an id its drawing's own relationship list does not hold: there is no part
        // to look for, so the page names the frame as the picture it could not place.
        let parts = drawing_book(
            "",
            &[format!(
                "{ANCHOR_BOX}<pic><blipFill><a:blip r:embed=\"rId9\"/></blipFill></pic>"
            )],
            &[],
            &[],
        );
        let laid = laid_out(&parts, Faces::carried()).expect("it renders");
        assert_eq!(laid.pages[0].report.unshown.count(UnshownKind::Picture), 1);
        assert!(laid.unshown.is_empty(), "{:?}", laid.unshown);
    }

    #[test]
    fn a_missing_vector_part_is_a_page_drawing_loss() {
        // The anchor names a vector part the package does not hold: there is no part for the document
        // report to count, so the page names the frame as the drawing it could not draw.
        let parts = drawing_book(
            "",
            &[format!(
                "{ANCHOR_BOX}<pic><blipFill><a:blip r:embed=\"rId1\"/></blipFill></pic>"
            )],
            &[("rId1", "image1.emf")],
            &[],
        );
        let laid = laid_out(&parts, Faces::carried()).expect("it renders");
        assert_eq!(
            laid.pages[0].report.unshown.count(UnshownKind::MissingPart),
            1
        );
        assert_eq!(laid.pages[0].report.unshown.count(UnshownKind::Drawing), 0);
        assert_eq!(laid.pages[0].report.unshown.count(UnshownKind::Picture), 0);
        assert!(laid.unshown.is_empty(), "{:?}", laid.unshown);
    }

    #[test]
    fn an_object_reference_that_resolves_nowhere_names_the_object_on_the_page() {
        // The sheet names the frame as an embedded object's and the reference it names resolves to no
        // part at all: the frame is still the object's, named by its kind on the page.
        let data = format!(
            "<worksheet xmlns=\"{MAIN_NS}\" xmlns:r=\"{REL_NS}\"><sheetData><row r=\"1\">{}</row></sheetData>\
             <oleObjects><oleObject progId=\"Package\" shapeId=\"1025\" r:id=\"rId9\"/></oleObjects>\
             </worksheet>",
            cell("A1", "Hello")
        );
        let mut parts = book(&[("Data", &data, None)]);
        drawing(&mut parts, "", false);
        parts.push((
            "xl/drawings/drawing1.xml".to_string(),
            anchored(&format!(
                "{ANCHOR_BOX}<sp><nvSpPr><cNvPr id=\"1025\" name=\"Object 1\"/></nvSpPr></sp>"
            )),
        ));
        let laid = laid_out(&parts, Faces::carried()).expect("it renders");
        assert_eq!(laid.pages[0].report.unshown.count(UnshownKind::Object), 1);
        assert_eq!(
            laid.pages[0].report.unshown.count(UnshownKind::MissingPart),
            0
        );
        assert_eq!(laid.pages[0].report.unshown.count(UnshownKind::Shape), 0);
        assert!(
            laid.pages[0]
                .report
                .notes
                .iter()
                .any(|line| line.contains("Package")),
            "{:?}",
            laid.pages[0].report.notes
        );
        assert!(laid.unshown.is_empty(), "{:?}", laid.unshown);
    }

    #[test]
    fn a_value_wider_than_the_page_is_named_by_the_finish_pass() {
        // A value wider than the page reaches past its edge: the finishing pass every family shares
        // names it, and the page still draws it. A number cannot state such a width — General shows
        // it in eleven characters — so the value is the text a cell holds.
        let text = "9".repeat(200);
        let data = format!(
            "<worksheet xmlns=\"{MAIN_NS}\" xmlns:r=\"{REL_NS}\"><sheetData><row r=\"1\">{}</row>\
             </sheetData></worksheet>",
            cell("A1", &text)
        );
        let laid = laid_out(&book(&[("Data", &data, None)]), Faces::carried()).expect("it renders");
        let rendered = finish::finish(Family::Xlsx, laid, |pages, _| {
            Ok(Drawn {
                pictures: pages.iter().map(|_| PagePicture::OverBudget).collect(),
                unsupported: Unsupported {
                    listed: Vec::new(),
                    beyond: 0,
                },
                notes: Vec::new(),
            })
        });
        let Rendered::Pages { pages, .. } = rendered else {
            panic!("the workbook renders");
        };
        assert!(
            pages[0]
                .unshown
                .iter()
                .any(|line| line.contains("past the page's edge")),
            "{:?}",
            pages[0].unshown
        );
    }

    #[test]
    fn a_picture_no_page_draws_cannot_cost_a_drawn_page_its_picture() {
        // A sheet's pages stop at the bound, so the anchor past the last band is never laid out and
        // its part is never decoded: a page that is drawn cannot lose its picture to a picture the
        // sheet carries past the page bound, even one that would fill the whole decoded-sample
        // budget by itself.
        let bound = vocabulary().render.pages_max;
        let far = "<twoCellAnchor>\
                   <from><col>0</col><colOff>0</colOff><row>90000</row><rowOff>0</rowOff></from>\
                   <to><col>2</col><colOff>0</colOff><row>90001</row><rowOff>0</rowOff></to>\
                   <pic><blipFill><a:blip r:embed=\"rId1\"/></blipFill></pic></twoCellAnchor>";
        let anchors = format!(
            "{far}<twoCellAnchor>{ANCHOR_BOX}\
             <pic><blipFill><a:blip r:embed=\"rId2\"/></blipFill></pic></twoCellAnchor>"
        );
        let data = sheet(&format!("<row r=\"1\">{}</row>", cell("A1", "Hello")));
        let mut parts = book(&[("Data", &data, None)]);
        drawing(
            &mut parts,
            &format!(
                "<Relationship Id=\"rId1\" Type=\"{REL_NS}/image\" Target=\"../media/big.png\"/>\
                 <Relationship Id=\"rId2\" Type=\"{REL_NS}/image\" Target=\"../media/image1.png\"/>"
            ),
            false,
        );
        parts.push((
            "xl/drawings/drawing1.xml".to_string(),
            drawing_part(&anchors).into_bytes(),
        ));
        parts.push((
            "xl/media/big.png".to_string(),
            crate::test_support::build::budget_png(),
        ));
        parts.push((
            "xl/media/image1.png".to_string(),
            crate::test_support::build::png(),
        ));
        let laid = laid_out(&parts, Faces::carried()).expect("it renders");
        assert_eq!(laid.pages.len(), bound, "the sheet stops at the page bound");
        assert_eq!(
            pictures_of(&laid.pages[0].items).len(),
            1,
            "the page the render draws keeps its picture"
        );
        assert_eq!(laid.pages[0].report.unshown.count(UnshownKind::Picture), 0);
    }

    #[test]
    fn a_pict_part_the_package_holds_is_a_page_picture_loss() {
        // PICT is one of the reading's own vector formats, so a frame naming a PICT the package holds
        // places it; with no embedded bitmap preview the page names it as the picture it is.
        let parts = drawing_book(
            "",
            &[format!(
                "{ANCHOR_BOX}<pic><blipFill><a:blip r:embed=\"rId1\"/></blipFill></pic>"
            )],
            &[("rId1", "image1.pict")],
            &["image1.pict"],
        );
        let laid = laid_out(&parts, Faces::carried()).expect("it renders");
        assert!(laid.unshown.is_empty(), "{:?}", laid.unshown);
        assert_eq!(laid.pages[0].report.unshown.count(UnshownKind::Picture), 1);
    }

    #[test]
    fn an_object_whose_own_part_is_absent_is_still_named_on_the_page() {
        // The sheet names a frame as an object's, but the object's own part is not in the package:
        // the frame is still the object's, named by its kind on the page, and its preview is not a
        // drawing of its own.
        let parts: Vec<(String, Vec<u8>)> = drawing_book(
            &object_stating("shapeId=\"1025\""),
            &[format!(
                "{ANCHOR_BOX}<sp><nvSpPr><cNvPr id=\"1025\" name=\"Object 1\"/></nvSpPr>\
                 <spPr><blipFill><a:blip r:embed=\"rId1\"/></blipFill></spPr></sp>"
            )],
            &[("rId1", "image1.emf")],
            &["image1.emf"],
        )
        .into_iter()
        .filter(|(name, _)| name != "xl/embeddings/oleObject1.bin")
        .collect();
        let laid = laid_out(&parts, Faces::carried()).expect("it renders");
        assert!(laid.unshown.is_empty(), "{:?}", laid.unshown);
        assert_eq!(laid.pages[0].report.unshown.count(UnshownKind::Object), 1);
        assert_eq!(laid.pages[0].report.unshown.count(UnshownKind::Drawing), 0);
        assert!(
            laid.pages[0]
                .report
                .notes
                .iter()
                .any(|line| line.contains("Package")),
            "{:?}",
            laid.pages[0].report.notes
        );
    }

    #[test]
    fn media_the_census_counts_is_a_page_picture_loss_when_its_page_places_it() {
        // A media part of no known kind is the document's loss when no page places it; a frame the
        // page draws places it, so the page names the picture it could not embed.
        let parts = drawing_book(
            "",
            &[format!(
                "{ANCHOR_BOX}<pic><blipFill><a:blip r:embed=\"rId1\"/></blipFill></pic>"
            )],
            &[("rId1", "blob.dat")],
            &["blob.dat"],
        );
        let laid = laid_out(&parts, Faces::carried()).expect("it renders");
        assert!(laid.unshown.is_empty(), "{:?}", laid.unshown);
        assert_eq!(laid.pages[0].report.unshown.count(UnshownKind::Picture), 1);
    }

    #[test]
    fn a_picture_the_sheet_names_as_an_object_is_named_once_on_the_page() {
        // A conformant producer may write an object's preview as a picture: the sheet names the frame
        // by its `shapeId`, so the frame is the object's whichever element carries the preview, and
        // the package's vector part is not also an embedded drawing.
        let parts = drawing_book(
            &object_stating("shapeId=\"1025\""),
            &[format!(
                "{ANCHOR_BOX}<pic><nvPicPr><cNvPr id=\"1025\" name=\"Object 1\"/></nvPicPr>\
                 <blipFill><a:blip r:embed=\"rId1\"/></blipFill></pic>"
            )],
            &[("rId1", "image1.emf")],
            &["image1.emf"],
        );
        let laid = laid_out(&parts, Faces::carried()).expect("it renders");
        assert!(laid.unshown.is_empty(), "{:?}", laid.unshown);
        assert_eq!(laid.pages[0].report.unshown.count(UnshownKind::Object), 1);
        assert_eq!(laid.pages[0].report.unshown.count(UnshownKind::Picture), 0);
        assert_eq!(laid.pages[0].report.unshown.count(UnshownKind::Drawing), 0);
    }

    #[test]
    fn a_vector_fill_beside_an_object_the_sheet_hides_is_still_a_drawing_of_its_own() {
        // The hidden sheet embeds an object and states its id, and its drawing holds a second frame
        // with a vector fill of its own: the object's preview is the object, and the other part is
        // still a drawing, counted once at document level rather than lost with the preview.
        let data = format!(
            "<worksheet xmlns=\"{MAIN_NS}\" xmlns:r=\"{REL_NS}\"><sheetData><row r=\"1\">{}</row></sheetData>\
             <oleObjects><oleObject progId=\"Package\" shapeId=\"1025\" r:id=\"rId2\"/></oleObjects>\
             </worksheet>",
            cell("A1", "Hello")
        );
        let mut parts = book(&[("Hidden", &data, Some("hidden"))]);
        drawing(
            &mut parts,
            &format!(
                "<Relationship Id=\"rId1\" Type=\"{REL_NS}/image\" Target=\"../media/image1.emf\"/>\
                 <Relationship Id=\"rId2\" Type=\"{REL_NS}/image\" Target=\"../media/image2.emf\"/>"
            ),
            true,
        );
        let frame = |id: &str, embed: &str| {
            format!(
                "<from><col>0</col><colOff>0</colOff><row>1</row><rowOff>0</rowOff></from>\
                 <to><col>2</col><colOff>0</colOff><row>2</row><rowOff>0</rowOff></to>\
                 <sp><nvSpPr><cNvPr id=\"{id}\" name=\"Frame {id}\"/></nvSpPr>\
                 <spPr><blipFill><a:blip r:embed=\"{embed}\"/></blipFill></spPr></sp>"
            )
        };
        parts.push((
            "xl/drawings/drawing1.xml".to_string(),
            drawing_part(&format!(
                "<twoCellAnchor>{}</twoCellAnchor><twoCellAnchor>{}</twoCellAnchor>",
                frame("1025", "rId1"),
                frame("7", "rId2")
            ))
            .into_bytes(),
        ));
        parts.push(("xl/embeddings/oleObject1.bin".to_string(), b"x".to_vec()));
        parts.push(("xl/media/image1.emf".to_string(), b"x".to_vec()));
        parts.push(("xl/media/image2.emf".to_string(), b"x".to_vec()));
        let laid = laid_out(&parts, Faces::carried()).expect("it renders");
        let lines: Vec<&str> = laid.unshown.iter().map(String::as_str).collect();
        assert!(
            lines
                .iter()
                .any(|line| line.contains("1 embedded object part not drawn")),
            "{lines:?}"
        );
        assert!(
            lines
                .iter()
                .any(|line| line.contains("1 embedded drawing not drawn")),
            "the second frame's part is a drawing of its own: {lines:?}"
        );
    }

    #[test]
    fn an_object_on_a_sheet_past_the_bound_is_still_one_object_loss() {
        // The sheets past the bound are not opened, but the package still holds the object one of
        // them embeds: its preview is the object, counted once, rather than an embedded drawing on
        // top of it.
        let bound = vocabulary().render.pages_max;
        let object = format!(
            "<worksheet xmlns=\"{MAIN_NS}\" xmlns:r=\"{REL_NS}\"><sheetData><row r=\"1\">{}</row></sheetData>\
             <oleObjects><oleObject progId=\"Package\" shapeId=\"1025\" r:id=\"rId2\"/></oleObjects>\
             </worksheet>",
            cell("A1", "Hello")
        );
        let empty = sheet("");
        let names: Vec<String> = (0..=bound).map(|index| format!("S{index}")).collect();
        let mut sheets: Vec<(&str, &str, Option<&str>)> = names
            .iter()
            .map(|name| (name.as_str(), empty.as_str(), None))
            .collect();
        if let Some(last) = sheets.last_mut() {
            last.1 = &object;
        }
        let mut parts = book(&sheets);
        let last = sheets.len();
        parts.push((
            format!("xl/worksheets/_rels/sheet{last}.xml.rels"),
            format!(
                "<Relationships xmlns=\"http://schemas.openxmlformats.org/package/2006/relationships\"><Relationship Id=\"rId1\" Type=\"{REL_NS}/drawing\" \
                 Target=\"../drawings/drawing1.xml\"/>\
                 <Relationship Id=\"rId2\" Type=\"{REL_NS}/oleObject\" \
                 Target=\"../embeddings/oleObject1.bin\"/></Relationships>"
            )
            .into_bytes(),
        ));
        parts.push((
            "xl/drawings/drawing1.xml".to_string(),
            anchored(
                "<from><col>0</col><colOff>0</colOff><row>1</row><rowOff>0</rowOff></from>\
                 <to><col>2</col><colOff>0</colOff><row>2</row><rowOff>0</rowOff></to>\
                 <sp><nvSpPr><cNvPr id=\"1025\" name=\"Object 1\"/></nvSpPr>\
                 <spPr><blipFill><a:blip r:embed=\"rId1\"/></blipFill></spPr></sp>",
            ),
        ));
        parts.push((
            "xl/drawings/_rels/drawing1.xml.rels".to_string(),
            format!(
                "<Relationships xmlns=\"http://schemas.openxmlformats.org/package/2006/relationships\"><Relationship Id=\"rId1\" Type=\"{REL_NS}/image\" \
                 Target=\"../media/image1.emf\"/></Relationships>"
            )
            .into_bytes(),
        ));
        parts.push(("xl/embeddings/oleObject1.bin".to_string(), b"x".to_vec()));
        parts.push(("xl/media/image1.emf".to_string(), b"x".to_vec()));
        let laid = laid_out(&parts, Faces::carried()).expect("it renders");
        assert_eq!(
            laid.pages.len(),
            bound,
            "one page per sheet, up to the bound"
        );
        let lines: Vec<&str> = laid.unshown.iter().map(String::as_str).collect();
        assert!(
            lines
                .iter()
                .any(|line| line.contains("1 embedded object part not drawn")),
            "{lines:?}"
        );
        assert!(
            !lines.iter().any(|line| line.contains("embedded drawing")),
            "the object's preview is not a drawing of its own: {lines:?}"
        );
    }

    #[test]
    fn a_preview_a_picture_anchor_also_names_is_named_once_as_the_object() {
        // One media part is both an object's preview and the image a picture anchor names: the part
        // is the object's preview, so neither anchor is a loss of its own. The package holds the
        // vector part, so the picture anchor would otherwise be a document drawing.
        let data = format!(
            "<worksheet xmlns=\"{MAIN_NS}\" xmlns:r=\"{REL_NS}\"><sheetData><row r=\"1\">{}</row></sheetData>\
             <oleObjects><oleObject progId=\"Package\" shapeId=\"1025\" r:id=\"rId2\"/></oleObjects>\
             </worksheet>",
            cell("A1", "Hello")
        );
        let mut parts = book(&[("Data", &data, None)]);
        drawing(
            &mut parts,
            &format!(
                "<Relationship Id=\"rId1\" Type=\"{REL_NS}/image\" Target=\"../media/image1.emf\"/>"
            ),
            true,
        );
        let object = "<twoCellAnchor><from><col>0</col><colOff>0</colOff><row>1</row>\
                      <rowOff>0</rowOff></from><to><col>2</col><colOff>0</colOff><row>2</row>\
                      <rowOff>0</rowOff></to><sp><nvSpPr><cNvPr id=\"1025\"/></nvSpPr>\
                      <spPr><blipFill><a:blip r:embed=\"rId1\"/></blipFill></spPr></sp>\
                      </twoCellAnchor>";
        let picture = "<twoCellAnchor><from><col>3</col><colOff>0</colOff><row>3</row>\
                       <rowOff>0</rowOff></from><to><col>5</col><colOff>0</colOff><row>5</row>\
                       <rowOff>0</rowOff></to><pic><blipFill><a:blip r:embed=\"rId1\"/>\
                       </blipFill></pic></twoCellAnchor>";
        parts.push((
            "xl/drawings/drawing1.xml".to_string(),
            drawing_part(&format!("{object}{picture}")).into_bytes(),
        ));
        parts.push(("xl/embeddings/oleObject1.bin".to_string(), b"x".to_vec()));
        parts.push(("xl/media/image1.emf".to_string(), b"x".to_vec()));
        let laid = laid_out(&parts, Faces::carried()).expect("it renders");
        assert!(laid.unshown.is_empty(), "{:?}", laid.unshown);
        assert_eq!(laid.pages[0].report.unshown.count(UnshownKind::Object), 1);
        assert_eq!(laid.pages[0].report.unshown.count(UnshownKind::Drawing), 0);
    }

    #[test]
    fn a_hidden_sheet_is_not_drawn_and_is_named() {
        let data = sheet(&format!("<row r=\"1\">{}</row>", cell("A1", "Hidden")));
        let laid = laid_out(&book(&[("Notes", &data, Some("hidden"))]), Faces::carried())
            .expect("it renders");
        assert!(laid.pages.is_empty());
        assert_eq!(laid.unshown.len(), 1, "{:?}", laid.unshown);
        assert!(laid.unshown[0].contains("Notes"), "{:?}", laid.unshown);
    }

    #[test]
    fn a_paper_code_the_renderer_does_not_know_is_named() {
        let data = format!(
            "<worksheet xmlns=\"{MAIN_NS}\" xmlns:r=\"{REL_NS}\"><pageSetup paperSize=\"99\"/><sheetData><row r=\"1\">{}</row></sheetData></worksheet>",
            cell("A1", "Hello")
        );
        let laid = laid_out(&book(&[("Data", &data, None)]), Faces::carried()).expect("it renders");
        // The page is drawn at its default size, so the line states what was done: it is a note, and
        // the page's report of what was not drawn stays empty.
        assert!(
            laid.notes.iter().any(|line| line.contains("paper size 99")),
            "{:?}",
            laid.notes
        );
        assert_eq!(laid.pages[0].report.unshown.drawn(), Vec::<String>::new());
    }

    #[test]
    fn repeated_print_title_rows_are_drawn_on_every_page() {
        let data = format!(
            "<worksheet xmlns=\"{MAIN_NS}\" xmlns:r=\"{REL_NS}\"><sheetData>\
             <row r=\"1\">{}</row><row r=\"2\">{}</row><row r=\"3\">{}</row>\
             </sheetData><rowBreaks count=\"1\"><brk id=\"2\" max=\"1048575\"/></rowBreaks>\
             </worksheet>",
            cell("A1", "Header"),
            cell("A2", "First"),
            cell("A3", "Second")
        );
        let mut parts = book(&[("Data", &data, None)]);
        parts[0].1 = format!(
            "<workbook xmlns=\"{MAIN_NS}\" xmlns:r=\"{REL_NS}\"><sheets>\
             <sheet name=\"Data\" sheetId=\"1\" r:id=\"rId1\"/></sheets>\
             <definedNames><definedName name=\"_xlnm.Print_Titles\">Data!$1:$1</definedName>\
             </definedNames></workbook>"
        )
        .into_bytes();
        let laid = laid_out(&parts, Faces::carried()).expect("it renders");
        assert_eq!(laid.pages.len(), 2, "the row break makes two pages");
        for page in &laid.pages {
            let lines = lines_of(&page.items);
            assert!(
                lines.iter().any(|line| line.text.contains("Header")),
                "the title row is drawn on every page: {lines:?}"
            );
        }
    }

    /// A defined name is read with the format's escape undone, as the reading and the computation
    /// read it, so a `Print_Titles` name spelled with the escape repeats the same title.
    #[test]
    fn print_titles_named_with_the_escape_are_drawn() {
        let data = format!(
            "<worksheet xmlns=\"{MAIN_NS}\" xmlns:r=\"{REL_NS}\"><sheetData>\
             <row r=\"1\">{}</row><row r=\"2\">{}</row><row r=\"3\">{}</row>\
             </sheetData><rowBreaks count=\"1\"><brk id=\"2\" max=\"1048575\"/></rowBreaks>\
             </worksheet>",
            cell("A1", "Header"),
            cell("A2", "First"),
            cell("A3", "Body")
        );
        let mut parts = book(&[("Data", &data, None)]);
        parts[0].1 = format!(
            "<workbook xmlns=\"{MAIN_NS}\" xmlns:r=\"{REL_NS}\"><sheets>\
             <sheet name=\"Data\" sheetId=\"1\" r:id=\"rId1\"/></sheets>\
             <definedNames><definedName name=\"_x005F_xlnm.Print_Titles\">Data!$1:$1</definedName>\
             </definedNames></workbook>"
        )
        .into_bytes();
        let laid = laid_out(&parts, Faces::carried()).expect("it renders");
        assert_eq!(laid.pages.len(), 2, "the row break makes two pages");
        for page in &laid.pages {
            assert!(
                lines_of(&page.items)
                    .iter()
                    .any(|line| line.text.contains("Header")),
                "the escaped title name is recognised and drawn"
            );
        }
    }

    #[test]
    fn repeated_print_title_columns_are_drawn_on_every_page() {
        let data = format!(
            "<worksheet xmlns=\"{MAIN_NS}\" xmlns:r=\"{REL_NS}\"><sheetData>\
             <row r=\"1\">{}{}{}</row></sheetData>\
             <colBreaks count=\"1\"><brk id=\"2\" max=\"16383\"/></colBreaks></worksheet>",
            cell("A1", "Row"),
            cell("B1", "One"),
            cell("C1", "Two")
        );
        let mut parts = book(&[("Data", &data, None)]);
        parts[0].1 = format!(
            "<workbook xmlns=\"{MAIN_NS}\" xmlns:r=\"{REL_NS}\"><sheets>\
             <sheet name=\"Data\" sheetId=\"1\" r:id=\"rId1\"/></sheets>\
             <definedNames><definedName name=\"_xlnm.Print_Titles\">Data!$A:$A</definedName>\
             </definedNames></workbook>"
        )
        .into_bytes();
        let laid = laid_out(&parts, Faces::carried()).expect("it renders");
        assert_eq!(laid.pages.len(), 2, "the column break makes two pages");
        for page in &laid.pages {
            assert!(
                lines_of(&page.items)
                    .iter()
                    .any(|line| line.text.contains("Row")),
                "the title column is drawn on every page"
            );
        }
    }

    /// The text of every run on `page`, joined with a separator.
    fn page_text(page: &Page) -> String {
        page.items
            .iter()
            .filter_map(|item| match item {
                Item::Text(text) => Some(text.text.clone()),
                _ => None,
            })
            .collect::<Vec<_>>()
            .join("|")
    }

    #[test]
    fn sheet_margins_default_to_excels_and_absent_sides_take_their_default() {
        let data = sheet(&format!("<row r=\"1\">{}</row>", cell("A1", "Hi")));
        let laid = laid_out(&book(&[("Data", &data, None)]), Faces::carried()).expect("it renders");
        let line = lines_of(&laid.pages[0].items).remove(0);
        let expected_x = vocabulary().page.sheet_margin_left_pt + CELL_INSET_X_PT;
        assert!(
            (line.x_pt - expected_x).abs() < 0.01,
            "{} is not {expected_x}",
            line.x_pt
        );
        let expected_y = bottom_baseline(default_row_height());
        assert!(
            (line.y_pt - expected_y).abs() < 0.01,
            "{} is not {expected_y}",
            line.y_pt
        );
        let stated = format!(
            "<worksheet xmlns=\"{MAIN_NS}\" xmlns:r=\"{REL_NS}\">\
             <sheetData><row r=\"1\">{}</row></sheetData>\
             <pageMargins left=\"0.5\"/></worksheet>",
            cell("A1", "Hi")
        );
        let laid =
            laid_out(&book(&[("Data", &stated, None)]), Faces::carried()).expect("it renders");
        let line = lines_of(&laid.pages[0].items).remove(0);
        let expected_x = 0.5 * 72.0 + CELL_INSET_X_PT;
        assert!(
            (line.x_pt - expected_x).abs() < 0.01,
            "the stated side moves the text: {} is not {expected_x}",
            line.x_pt
        );
        let expected_y = bottom_baseline(default_row_height());
        assert!(
            (line.y_pt - expected_y).abs() < 0.01,
            "an absent side keeps the sheet default: {} is not {expected_y}",
            line.y_pt
        );
    }

    #[test]
    fn multiple_print_areas_print_in_order_and_exclude_outside_cells() {
        let data = format!(
            "<worksheet xmlns=\"{MAIN_NS}\" xmlns:r=\"{REL_NS}\"><sheetData>\
             <row r=\"1\">{}{}{}</row><row r=\"2\">{}{}{}</row></sheetData></worksheet>",
            cell("A1", "A1"),
            cell("B1", "B1"),
            cell("C1", "C1"),
            cell("A2", "A2"),
            cell("B2", "B2"),
            cell("C2", "C2")
        );
        let mut parts = book(&[("Data", &data, None)]);
        parts[0].1 = format!(
            "<workbook xmlns=\"{MAIN_NS}\" xmlns:r=\"{REL_NS}\"><sheets>\
             <sheet name=\"Data\" sheetId=\"1\" r:id=\"rId1\"/></sheets>\
             <definedNames><definedName name=\"_xlnm.Print_Area\" localSheetId=\"0\">\
             Data!$A$1:$A$2,Data!$C$1:$C$2</definedName></definedNames></workbook>"
        )
        .into_bytes();
        let laid = laid_out(&parts, Faces::carried()).expect("it renders");
        assert_eq!(laid.pages.len(), 2, "one page per area");
        let first = page_text(&laid.pages[0]);
        assert!(
            first.contains("A1") && first.contains("A2"),
            "the first area is drawn: {first}"
        );
        assert!(
            !first.contains("B1") && !first.contains("C1"),
            "cells outside the first area are not drawn: {first}"
        );
        let second = page_text(&laid.pages[1]);
        assert!(
            second.contains("C1") && second.contains("C2"),
            "the second area is drawn in order: {second}"
        );
    }

    #[test]
    fn over_then_down_page_order_swaps_the_band_axes() {
        let data = format!(
            "<worksheet xmlns=\"{MAIN_NS}\" xmlns:r=\"{REL_NS}\"><sheetData>\
             <row r=\"1\">{}{}</row><row r=\"2\">{}{}</row></sheetData>\
             <rowBreaks count=\"1\"><brk id=\"1\" max=\"1048575\"/></rowBreaks>\
             <colBreaks count=\"1\"><brk id=\"1\" max=\"16383\"/></colBreaks></worksheet>",
            cell("A1", "A1"),
            cell("B1", "B1"),
            cell("A2", "A2"),
            cell("B2", "B2")
        );
        let laid = laid_out(&book(&[("Data", &data, None)]), Faces::carried()).expect("it renders");
        let order: Vec<String> = laid.pages.iter().map(page_text).collect();
        assert_eq!(order.len(), 4, "{order:?}");
        assert!(
            order[0].contains("A1") && order[1].contains("A2"),
            "{order:?}"
        );
        let over = format!(
            "<worksheet xmlns=\"{MAIN_NS}\" xmlns:r=\"{REL_NS}\"><sheetData>\
             <row r=\"1\">{}{}</row><row r=\"2\">{}{}</row></sheetData>\
             <pageSetup pageOrder=\"overThenDown\"/>\
             <rowBreaks count=\"1\"><brk id=\"1\" max=\"1048575\"/></rowBreaks>\
             <colBreaks count=\"1\"><brk id=\"1\" max=\"16383\"/></colBreaks></worksheet>",
            cell("A1", "A1"),
            cell("B1", "B1"),
            cell("A2", "A2"),
            cell("B2", "B2")
        );
        let laid = laid_out(&book(&[("Data", &over, None)]), Faces::carried()).expect("it renders");
        let order: Vec<String> = laid.pages.iter().map(page_text).collect();
        assert_eq!(order.len(), 4, "{order:?}");
        assert!(
            order[0].contains("A1") && order[1].contains("B1"),
            "{order:?}"
        );
    }

    #[test]
    fn fit_to_page_scales_only_when_the_switch_is_on() {
        let cells = format!(
            "<row r=\"1\">{}{}{}</row>",
            cell("A1", "Hi"),
            cell("B1", "B"),
            cell("C1", "C")
        );
        let cols = "<cols><col min=\"1\" max=\"3\" width=\"40\" customWidth=\"1\"/></cols>";
        let ignored = format!(
            "<worksheet xmlns=\"{MAIN_NS}\" xmlns:r=\"{REL_NS}\">\
             <pageSetup fitToWidth=\"1\"/>{cols}<sheetData>{cells}</sheetData></worksheet>"
        );
        let laid =
            laid_out(&book(&[("Data", &ignored, None)]), Faces::carried()).expect("it renders");
        assert!(
            laid.pages.len() > 1,
            "fitToWidth without fitToPage is ignored"
        );
        let fitted = format!(
            "<worksheet xmlns=\"{MAIN_NS}\" xmlns:r=\"{REL_NS}\">\
             <sheetPr><pageSetUpPr fitToPage=\"1\"/></sheetPr>\
             <pageSetup fitToWidth=\"1\"/>{cols}<sheetData>{cells}</sheetData></worksheet>"
        );
        let laid =
            laid_out(&book(&[("Data", &fitted, None)]), Faces::carried()).expect("it renders");
        assert_eq!(
            laid.pages.len(),
            1,
            "fitToWidth one page scales to one page"
        );
        let line = lines_of(&laid.pages[0].items)
            .into_iter()
            .find(|line| line.text.contains("Hi"))
            .expect("the cell is drawn");
        assert!(
            line.size_pt < CELL_SIZE_PT,
            "the content is scaled down: {}",
            line.size_pt
        );
        let enlarged = format!(
            "<worksheet xmlns=\"{MAIN_NS}\" xmlns:r=\"{REL_NS}\">\
             <sheetPr><pageSetUpPr fitToPage=\"1\"/></sheetPr>\
             <pageSetup fitToWidth=\"2\"/><sheetData><row r=\"1\">{}</row></sheetData></worksheet>",
            cell("A1", "Hi")
        );
        let laid =
            laid_out(&book(&[("Data", &enlarged, None)]), Faces::carried()).expect("it renders");
        let line = lines_of(&laid.pages[0].items)
            .into_iter()
            .find(|line| line.text.contains("Hi"))
            .expect("the cell is drawn");
        assert!(
            (line.size_pt - CELL_SIZE_PT).abs() < 0.01,
            "fit never enlarges content: {}",
            line.size_pt
        );
    }

    #[test]
    fn fit_to_page_holds_the_schema_default_and_counts_repeated_titles_and_headings() {
        let row: String = (0..30u32)
            .map(|column| cell(&format!("{}1", column_letters(column as usize)), "1"))
            .collect();
        let cols = "<cols><col min=\"1\" max=\"30\" width=\"7\" customWidth=\"1\"/></cols>";
        let wide = |setup: &str, options: &str, titles: Option<&str>| {
            let data = format!(
                "<worksheet xmlns=\"{MAIN_NS}\" xmlns:r=\"{REL_NS}\">\
                 <sheetPr><pageSetUpPr fitToPage=\"1\"/></sheetPr>{options}{cols}\
                 <sheetData><row r=\"1\">{row}</row></sheetData>{setup}</worksheet>"
            );
            let mut parts = book(&[("Data", &data, None)]);
            if let Some(titles) = titles {
                parts[0].1 = format!(
                    "<workbook xmlns=\"{MAIN_NS}\" xmlns:r=\"{REL_NS}\"><sheets>\
                     <sheet name=\"Data\" sheetId=\"1\" r:id=\"rId1\"/></sheets>\
                     <definedNames><definedName name=\"_xlnm.Print_Titles\">Data!{titles}\
                     </definedName></definedNames></workbook>"
                )
                .into_bytes();
            }
            laid_out(&parts, Faces::carried()).expect("it renders")
        };
        let default = wide("<pageSetup/>", "", None);
        assert_eq!(
            default.pages.len(),
            1,
            "fitToPage with no fit dimensions holds the schema's one page across and down"
        );
        let titled = wide("<pageSetup fitToWidth=\"2\"/>", "", Some("$A:$A"));
        assert_eq!(
            titled.pages.len(),
            2,
            "two pages across count the repeated title column on each"
        );
        let headed = wide(
            "<pageSetup fitToWidth=\"2\"/>",
            "<printOptions headings=\"1\"/>",
            None,
        );
        assert_eq!(
            headed.pages.len(),
            2,
            "two pages across count the heading band on each"
        );
    }

    #[test]
    fn printed_headings_draw_letters_and_numbers_and_shift_the_cells() {
        let plain = sheet(&format!("<row r=\"1\">{}</row>", cell("A1", "Hi")));
        let plain =
            laid_out(&book(&[("Data", &plain, None)]), Faces::carried()).expect("it renders");
        let plain_line = lines_of(&plain.pages[0].items)
            .into_iter()
            .find(|line| line.text.contains("Hi"))
            .expect("the cell is drawn");
        let headed = format!(
            "<worksheet xmlns=\"{MAIN_NS}\" xmlns:r=\"{REL_NS}\">\
             <printOptions headings=\"1\"/><sheetData><row r=\"1\">{}</row></sheetData></worksheet>",
            cell("A1", "Hi")
        );
        let headed =
            laid_out(&book(&[("Data", &headed, None)]), Faces::carried()).expect("it renders");
        let text = page_text(&headed.pages[0]);
        assert!(
            text.contains('A') && text.contains('1') && text.contains("Hi"),
            "the heading labels and cell are drawn: {text}"
        );
        let headed_line = lines_of(&headed.pages[0].items)
            .into_iter()
            .find(|line| line.text.contains("Hi"))
            .expect("the cell is drawn");
        assert!(
            headed_line.x_pt > plain_line.x_pt + 1.0,
            "the row-number band shifts the cell right"
        );
        assert!(
            headed_line.y_pt > plain_line.y_pt + 1.0,
            "the column-letter band shifts the cell down"
        );
    }

    #[test]
    fn centring_moves_each_page_s_content_block_inward() {
        let plain = sheet(&format!("<row r=\"1\">{}</row>", cell("A1", "Hi")));
        let plain =
            laid_out(&book(&[("Data", &plain, None)]), Faces::carried()).expect("it renders");
        let plain_line = lines_of(&plain.pages[0].items)
            .into_iter()
            .find(|line| line.text.contains("Hi"))
            .expect("the cell is drawn");
        let centred = format!(
            "<worksheet xmlns=\"{MAIN_NS}\" xmlns:r=\"{REL_NS}\">\
             <printOptions horizontalCentered=\"1\" verticalCentered=\"1\"/>\
             <sheetData><row r=\"1\">{}</row></sheetData></worksheet>",
            cell("A1", "Hi")
        );
        let centred =
            laid_out(&book(&[("Data", &centred, None)]), Faces::carried()).expect("it renders");
        let centred_line = lines_of(&centred.pages[0].items)
            .into_iter()
            .find(|line| line.text.contains("Hi"))
            .expect("the cell is drawn");
        assert!(
            centred_line.x_pt > plain_line.x_pt + 1.0,
            "the content block is centred horizontally"
        );
        assert!(
            centred_line.y_pt > plain_line.y_pt + 1.0,
            "the content block is centred vertically"
        );
    }

    #[test]
    fn black_and_white_draws_colours_as_grey() {
        let styles = format!(
            "<styleSheet xmlns=\"{MAIN_NS}\"><fonts count=\"1\"><font>\
             <color rgb=\"FFFF0000\"/></font></fonts><fills count=\"2\">\
             <fill><patternFill patternType=\"none\"/></fill>\
             <fill><patternFill patternType=\"gray125\"/></fill></fills>\
             <borders count=\"1\"><border/></borders>\
             <cellXfs count=\"1\"><xf numFmtId=\"0\" fontId=\"0\" fillId=\"0\" borderId=\"0\"/>\
             </cellXfs></styleSheet>"
        );
        let data = format!(
            "<worksheet xmlns=\"{MAIN_NS}\" xmlns:r=\"{REL_NS}\">\
             <pageSetup blackAndWhite=\"1\"/><sheetData><row r=\"1\">\
             <c r=\"A1\" s=\"0\" t=\"inlineStr\"><is><t>Red</t></is></c>\
             </row></sheetData></worksheet>"
        );
        let laid = laid_out(&styled(&data, &styles), Faces::carried()).expect("it renders");
        let text = laid.pages[0]
            .items
            .iter()
            .find_map(|item| match item {
                Item::Text(text) => Some(text),
                _ => None,
            })
            .expect("the cell is drawn");
        let colour = text.style.colour;
        assert!(
            (colour[0] - colour[1]).abs() < 1e-9 && (colour[1] - colour[2]).abs() < 1e-9,
            "the colour is grey: {colour:?}"
        );
        assert!(colour[0] < 0.5, "red becomes dark grey: {colour:?}");
    }

    #[test]
    fn draft_quality_is_named_as_an_unhonoured_print_option() {
        let data = format!(
            "<worksheet xmlns=\"{MAIN_NS}\" xmlns:r=\"{REL_NS}\">\
             <pageSetup draft=\"1\"/><sheetData><row r=\"1\">{}</row>\
             <row r=\"2\">{}</row></sheetData>\
             <rowBreaks count=\"1\"><brk id=\"1\" max=\"1048575\"/></rowBreaks></worksheet>",
            cell("A1", "First"),
            cell("A2", "Second")
        );
        let laid = laid_out(&book(&[("Data", &data, None)]), Faces::carried()).expect("it renders");
        assert_eq!(laid.pages.len(), 2);
        assert_eq!(
            laid.pages[0].report.unshown.count(UnshownKind::PrintOption),
            1
        );
        assert_eq!(
            laid.pages[1].report.unshown.count(UnshownKind::PrintOption),
            0
        );
    }

    #[test]
    fn printed_headers_and_footers_draw_their_codes_and_name_what_they_cannot() {
        let data = format!(
            "<worksheet xmlns=\"{MAIN_NS}\" xmlns:r=\"{REL_NS}\">\
             <sheetData><row r=\"1\">{}</row></sheetData>\
             <headerFooter><oddHeader>&amp;LReport &amp;P of &amp;N&amp;R&amp;A &amp;F</oddHeader>\
             <oddFooter>&amp;CDate &amp;D &amp;T</oddFooter></headerFooter></worksheet>",
            cell("A1", "Hi")
        );
        let formula = crate::FormulaInput {
            moment: Some(crate::Moment {
                unix_seconds: 1_704_067_200,
                zone_offset_minutes: 0,
            }),
            seed: None,
        };
        let laid = super::render(
            &book(&[("Data", &data, None)]),
            "book.xlsx",
            Faces::carried(),
            &formula,
        )
        .expect("it renders");
        let text = page_text(&laid.pages[0]);
        assert!(text.contains("Report 1 of 1"), "{text}");
        assert!(text.contains("Data"), "{text}");
        assert!(text.contains("book.xlsx"), "{text}");
        assert!(text.contains("Date 2024-01-01 00:00"), "{text}");

        let options = format!(
            "<worksheet xmlns=\"{MAIN_NS}\" xmlns:r=\"{REL_NS}\">\
             <sheetData><row r=\"1\">{}</row></sheetData>\
             <pageSetup draft=\"1\"/>\
             <headerFooter><oddHeader>&amp;LPicture &amp;G&amp;CStrike &amp;S&amp;RUnknown &amp;Z</oddHeader>\
             <oddFooter>&amp;CDate &amp;D</oddFooter></headerFooter></worksheet>",
            cell("A1", "Hi")
        );
        let laid =
            laid_out(&book(&[("Data", &options, None)]), Faces::carried()).expect("it renders");
        let stated = &laid.pages[0].report.stated;
        assert!(
            stated.contains(&vocabulary().marks.format("render_print_picture", &[])),
            "{stated:?}"
        );
        assert!(
            stated.contains(
                &vocabulary()
                    .marks
                    .format("render_print_code_unhonoured", &[("code", "&S")])
            ),
            "{stated:?}"
        );
        assert!(
            stated.contains(
                &vocabulary()
                    .marks
                    .format("render_print_field_unknown", &[("code", "&Z")])
            ),
            "{stated:?}"
        );
        assert!(
            stated.contains(
                &vocabulary()
                    .marks
                    .format("render_print_moment_missing", &[])
            ),
            "{stated:?}"
        );
    }

    #[test]
    fn an_anchored_drawing_on_a_print_area_is_placed_at_the_print_area_s_origin() {
        let shape = "<sp><nvSpPr><cNvPr id=\"2\" name=\"Box\"/></nvSpPr>\
                     <spPr><a:prstGeom prst=\"rect\"><a:avLst/></a:prstGeom>\
                     <a:solidFill><a:srgbClr val=\"FF0000\"/></a:solidFill></spPr></sp>";
        let picture = "<pic><nvPicPr><cNvPr id=\"2\" name=\"Picture\"/></nvPicPr>\
                       <blipFill><a:blip r:embed=\"rId1\"/></blipFill></pic>";
        let picture_shape = "<sp><nvSpPr><cNvPr id=\"2\" name=\"Picture\"/></nvSpPr>\
                             <spPr><a:prstGeom prst=\"rect\"><a:avLst/></a:prstGeom>\
                             <a:blipFill><a:blip r:embed=\"rId1\"/></a:blipFill></spPr></sp>";
        let anchor = "<from><col>2</col><colOff>0</colOff><row>2</row><rowOff>0</rowOff></from>\
                      <to><col>3</col><colOff>0</colOff><row>3</row><rowOff>0</rowOff></to>";
        let rows = format!(
            "<row r=\"3\">{}{}</row><row r=\"4\">{}</row>",
            cell("C3", "A"),
            cell("D3", "B"),
            cell("D4", "C")
        );
        let defined = "<definedName name=\"_xlnm.Print_Area\">Data!$C$3:$D$4</definedName>";
        let canvas = sheet_canvas();
        for body in [shape, picture, picture_shape] {
            let parts = print_setup_book(&rows, defined, anchor, body, true);
            let laid = laid_out(&parts, Faces::carried()).expect("it renders");
            assert_eq!(laid.pages.len(), 1);
            let (left, top, right, bottom) = bounds_of(&laid.pages[0]);
            assert!(
                (left - canvas.left).abs() < 0.01,
                "{left} vs {}",
                canvas.left
            );
            assert!((top - canvas.top).abs() < 0.01, "{top} vs {}", canvas.top);
            assert!(
                (right - left - default_column_width()).abs() < 0.01,
                "the drawing keeps its column's width: {}",
                right - left
            );
            assert!(
                (bottom - top - default_row_height()).abs() < 0.01,
                "the drawing keeps its row's height: {}",
                bottom - top
            );
        }
    }

    #[test]
    fn an_anchored_drawing_spanning_a_print_title_gap_does_not_keep_the_gap_s_extent() {
        let shape = "<sp><nvSpPr><cNvPr id=\"2\" name=\"Box\"/></nvSpPr>\
                     <spPr><a:prstGeom prst=\"rect\"><a:avLst/></a:prstGeom>\
                     <a:solidFill><a:srgbClr val=\"FF0000\"/></a:solidFill></spPr></sp>";
        let anchor = "<from><col>0</col><colOff>0</colOff><row>0</row><rowOff>0</rowOff></from>\
                      <to><col>1</col><colOff>0</colOff><row>5</row><rowOff>0</rowOff></to>";
        let mut rows = String::new();
        for row in 1..=6 {
            write!(
                rows,
                "<row r=\"{row}\">{}</row>",
                cell(&format!("A{row}"), "x")
            )
            .expect("writing to a string cannot fail");
        }
        let defined = "<definedName name=\"_xlnm.Print_Area\">Data!$A$5:$A$6</definedName>\
                       <definedName name=\"_xlnm.Print_Titles\">Data!$1:$2</definedName>";
        let parts = print_setup_book(&rows, defined, anchor, shape, false);
        let laid = laid_out(&parts, Faces::carried()).expect("it renders");
        assert_eq!(laid.pages.len(), 1);
        let (left, top, right, bottom) = bounds_of(&laid.pages[0]);
        let canvas = sheet_canvas();
        assert!(
            (left - canvas.left).abs() < 0.01,
            "{left} vs {}",
            canvas.left
        );
        assert!((top - canvas.top).abs() < 0.01, "{top} vs {}", canvas.top);
        assert!(
            (right - left - default_column_width()).abs() < 0.01,
            "{}",
            right - left
        );
        assert!(
            (bottom - top - 3.0 * default_row_height()).abs() < 0.01,
            "the gap between the print title and the print area takes no height: {}",
            bottom - top
        );
    }

    #[test]
    fn an_anchored_drawing_ending_at_a_middle_print_title_band_keeps_its_drawn_extent() {
        let shape = "<sp><nvSpPr><cNvPr id=\"2\" name=\"Box\"/></nvSpPr>\
                     <spPr><a:prstGeom prst=\"rect\"><a:avLst/></a:prstGeom>\
                     <a:solidFill><a:srgbClr val=\"FF0000\"/></a:solidFill></spPr></sp>";
        let anchor = "<from><col>0</col><colOff>0</colOff><row>0</row><rowOff>0</rowOff></from>\
                      <to><col>3</col><colOff>0</colOff><row>1</row><rowOff>0</rowOff></to>";
        let rows = format!(
            "<row r=\"1\">{}{}{}{}</row>",
            cell("A1", "A"),
            cell("B1", "B"),
            cell("C1", "C"),
            cell("D1", "D")
        );
        let defined = "<definedName name=\"_xlnm.Print_Area\">Data!$A$1:$D$1</definedName>\
                       <definedName name=\"_xlnm.Print_Titles\">Data!$C:$C</definedName>";
        let parts = print_setup_book(&rows, defined, anchor, shape, false);
        let laid = laid_out(&parts, Faces::carried()).expect("it renders");
        assert_eq!(laid.pages.len(), 1);
        let (left, top, right, bottom) = bounds_of(&laid.pages[0]);
        let canvas = sheet_canvas();
        let title_width = default_column_width();
        assert!(
            (left - (canvas.left + title_width)).abs() < 0.01,
            "the drawing starts after the repeated title column: {left} vs {}",
            canvas.left + title_width
        );
        assert!((top - canvas.top).abs() < 0.01, "{top} vs {}", canvas.top);
        assert!(
            (right - left - 2.0 * default_column_width()).abs() < 0.01,
            "the drawing keeps its drawn columns: {}",
            right - left
        );
        assert!(
            (bottom - top - default_row_height()).abs() < 0.01,
            "{}",
            bottom - top
        );
    }

    #[test]
    fn a_print_title_inside_the_print_area_does_not_split_it_into_extra_pages() {
        let columns = format!(
            "<row r=\"1\">{}{}{}{}</row>",
            cell("A1", "A"),
            cell("B1", "B"),
            cell("C1", "C"),
            cell("D1", "D")
        );
        let rows = format!(
            "<row r=\"1\">{}</row><row r=\"2\">{}</row><row r=\"3\">{}</row><row r=\"4\">{}</row>",
            cell("A1", "A"),
            cell("A2", "B"),
            cell("A3", "C"),
            cell("A4", "D")
        );
        for (rows_xml, area, titles) in [
            (columns, "Data!$A$1:$D$1", "Data!$C:$C"),
            (rows, "Data!$A$1:$A$4", "Data!$2:$2"),
        ] {
            let data = sheet(&rows_xml);
            let mut parts = book(&[("Data", &data, None)]);
            parts[0].1 = format!(
                "<workbook xmlns=\"{MAIN_NS}\" xmlns:r=\"{REL_NS}\"><sheets>\
                 <sheet name=\"Data\" sheetId=\"1\" r:id=\"rId1\"/></sheets><definedNames>\
                 <definedName name=\"_xlnm.Print_Area\">{area}</definedName>\
                 <definedName name=\"_xlnm.Print_Titles\">{titles}</definedName>\
                 </definedNames></workbook>"
            )
            .into_bytes();
            let laid = laid_out(&parts, Faces::carried()).expect("it renders");
            assert_eq!(laid.pages.len(), 1, "{area} {titles}");
            let text = page_text(&laid.pages[0]);
            for letter in ["A", "B", "C", "D"] {
                assert!(text.contains(letter), "{letter} in {text}");
            }
        }
    }

    #[test]
    fn a_print_formula_naming_two_sheets_keeps_only_the_first_sheet_s_ranges() {
        let (sheet, ranges) = parse_print_formula("Data!$A$1:$B$2,Other!$C$3:$D$4,Data!$E$5:$F$6");
        assert_eq!(sheet.as_deref(), Some("Data"));
        assert_eq!(ranges.len(), 2);
        assert_eq!(ranges[0].columns, Some((0, 2)));
        assert_eq!(ranges[1].columns, Some((4, 6)));
    }

    #[test]
    fn printed_header_sections_default_to_centre_and_consume_colour_and_style_codes() {
        let header = |text: &str| {
            let data = format!(
                "<worksheet xmlns=\"{MAIN_NS}\" xmlns:r=\"{REL_NS}\">\
                 <sheetData><row r=\"1\">{}</row></sheetData>\
                 <headerFooter><oddHeader>{text}</oddHeader></headerFooter></worksheet>",
                cell("A1", "Hi")
            );
            laid_out(&book(&[("Data", &data, None)]), Faces::carried()).expect("it renders")
        };
        let x_of = |text: &str, needle: &str| {
            let laid = header(text);
            lines_of(&laid.pages[0].items)
                .into_iter()
                .find(|line| line.text.contains(needle))
                .map_or(f64::NAN, |line| line.x_pt)
        };
        let plain = x_of("Hello", "Hello");
        let centred = x_of("&amp;CHello", "Hello");
        let left = x_of("&amp;LHello", "Hello");
        assert!(
            (plain - centred).abs() < 0.01,
            "unmarked header text is centred: {plain} vs {centred}"
        );
        assert!(centred > left + 1.0, "centre is right of left");

        let laid = header("&amp;LBefore &amp;KFF0000After");
        let text = page_text(&laid.pages[0]);
        assert!(text.contains("Before") && text.contains("After"), "{text}");
        assert!(
            !text.contains("FF0000"),
            "the colour argument is consumed: {text}"
        );
        assert!(
            laid.pages[0].report.stated.contains(
                &vocabulary()
                    .marks
                    .format("render_print_code_unhonoured", &[("code", "&K")])
            ),
            "{:?}",
            laid.pages[0].report.stated
        );
        let laid = header("&amp;K01+000Theme");
        let text = page_text(&laid.pages[0]);
        assert!(
            text.contains("Theme") && !text.contains("01+000"),
            "the theme colour argument is consumed: {text}"
        );

        let laid = header("&amp;L&amp;\"Calibri,Bold\"Bold");
        assert!(
            laid.pages[0].items.iter().any(
                |item| matches!(item, Item::Text(text) if text.text.contains("Bold") && text.style.bold)
            ),
            "the style suffix makes the text bold"
        );
        assert!(
            !laid.pages[0]
                .report
                .stated
                .iter()
                .any(|line| line.contains("Calibri,Bold")),
            "the style suffix is honoured, not named: {:?}",
            laid.pages[0].report.stated
        );
        let laid = header("&amp;L&amp;\"Calibri,Wide\"Text");
        assert!(
            laid.pages[0]
                .report
                .stated
                .contains(&vocabulary().marks.format(
                    "render_print_code_unhonoured",
                    &[("code", "&\"Calibri,Wide\"")]
                )),
            "{:?}",
            laid.pages[0].report.stated
        );
        let laid = header("&amp;L&amp;\nText");
        assert!(
            laid.pages[0]
                .report
                .stated
                .iter()
                .all(|line| !line.contains('\n')),
            "a document's line break is folded out of the report: {:?}",
            laid.pages[0].report.stated
        );
    }

    #[test]
    fn unhonoured_print_options_and_clipped_print_areas_are_named() {
        let options = |page_setup: &str, area: &str| {
            let data = format!(
                "<worksheet xmlns=\"{MAIN_NS}\" xmlns:r=\"{REL_NS}\">\
                 <sheetData><row r=\"1\">{}</row></sheetData>{page_setup}</worksheet>",
                cell("A1", "Hi")
            );
            let mut parts = book(&[("Data", &data, None)]);
            if !area.is_empty() {
                parts[0].1 = format!(
                    "<workbook xmlns=\"{MAIN_NS}\" xmlns:r=\"{REL_NS}\"><sheets>\
                     <sheet name=\"Data\" sheetId=\"1\" r:id=\"rId1\"/></sheets>\
                     <definedNames><definedName name=\"_xlnm.Print_Area\">Data!{area}\
                     </definedName></definedNames></workbook>"
                )
                .into_bytes();
            }
            laid_out(&parts, Faces::carried()).expect("it renders")
        };
        let named = options(
            "<pageSetup cellComments=\"atEnd\" errors=\"dash\" copies=\"2\"/>",
            "$A$1:$C$100",
        );
        assert_eq!(
            named.pages[0]
                .report
                .unshown
                .count(UnshownKind::PrintOption),
            4,
            "three unhonoured options and the clipped print area are named"
        );
        let defaults = options(
            "<pageSetup cellComments=\"none\" errors=\"displayed\" copies=\"1\" \
             usePrinterDefaults=\"1\" horizontalDpi=\"600\" verticalDpi=\"600\" \
             paperWidth=\"0\" paperHeight=\"0\"/>",
            "",
        );
        assert_eq!(
            defaults.pages[0]
                .report
                .unshown
                .count(UnshownKind::PrintOption),
            0,
            "attributes stating the format's defaults are not named"
        );
        let non_default = options(
            "<pageSetup usePrinterDefaults=\"0\" horizontalDpi=\"300\" verticalDpi=\"600\" \
             paperWidth=\"21000\"/>",
            "",
        );
        assert_eq!(
            non_default.pages[0]
                .report
                .unshown
                .count(UnshownKind::PrintOption),
            3,
            "a printer-default, resolution or explicit paper dimension that differs from the \
             schema is named"
        );
    }

    #[test]
    fn header_footer_scale_and_margin_alignment_follow_the_sheet() {
        let header = |attributes: &str| {
            let data = format!(
                "<worksheet xmlns=\"{MAIN_NS}\" xmlns:r=\"{REL_NS}\">\
                 <sheetData><row r=\"1\">{}</row></sheetData>\
                 <pageSetup scale=\"50\"/><headerFooter {attributes}>\
                 <oddHeader>&amp;LLeft</oddHeader></headerFooter></worksheet>",
                cell("A1", "Hi")
            );
            laid_out(&book(&[("Data", &data, None)]), Faces::carried()).expect("it renders")
        };
        let default = header("");
        let line = lines_of(&default.pages[0].items)
            .into_iter()
            .find(|line| line.text.contains("Left"))
            .expect("the header is drawn");
        assert!(
            (line.size_pt - CELL_SIZE_PT * 0.5).abs() < 0.01,
            "{}",
            line.size_pt
        );
        assert!(
            (line.x_pt - sheet_canvas().left).abs() < 0.01,
            "{}",
            line.x_pt
        );
        let unscaled = header("scaleWithDoc=\"0\" alignWithMargins=\"0\"");
        let line = lines_of(&unscaled.pages[0].items)
            .into_iter()
            .find(|line| line.text.contains("Left"))
            .expect("the header is drawn");
        assert!(
            (line.size_pt - CELL_SIZE_PT).abs() < 0.01,
            "{}",
            line.size_pt
        );
        assert!(line.x_pt.abs() < 0.01, "{}", line.x_pt);
    }

    #[test]
    fn printed_page_numbers_run_across_sheets_and_restart_when_stated() {
        let first = format!(
            "<worksheet xmlns=\"{MAIN_NS}\" xmlns:r=\"{REL_NS}\"><sheetData>\
             <row r=\"1\">{}</row><row r=\"2\">{}</row></sheetData>\
             <rowBreaks count=\"1\"><brk id=\"1\" max=\"1048575\"/></rowBreaks>\
             <headerFooter differentFirst=\"1\" differentOddEven=\"1\">\
             <oddHeader>&amp;LOdd &amp;P/&amp;N</oddHeader>\
             <evenHeader>&amp;LEven &amp;P/&amp;N</evenHeader>\
             <firstHeader>&amp;LFirst &amp;P/&amp;N</firstHeader></headerFooter></worksheet>",
            cell("A1", "A1"),
            cell("A2", "A2")
        );
        let second = format!(
            "<worksheet xmlns=\"{MAIN_NS}\" xmlns:r=\"{REL_NS}\">\
             <pageSetup useFirstPageNumber=\"1\" firstPageNumber=\"5\"/>\
             <sheetData><row r=\"1\">{}</row><row r=\"2\">{}</row></sheetData>\
             <rowBreaks count=\"1\"><brk id=\"1\" max=\"1048575\"/></rowBreaks>\
             <headerFooter differentOddEven=\"1\">\
             <oddHeader>&amp;LOdd &amp;P/&amp;N</oddHeader>\
             <evenHeader>&amp;LEven &amp;P/&amp;N</evenHeader></headerFooter></worksheet>",
            cell("A1", "B1"),
            cell("A2", "B2")
        );
        let mut parts = book(&[("First", &first, None), ("Second", &second, None)]);
        parts[0].1 = format!(
            "<workbook xmlns=\"{MAIN_NS}\" xmlns:r=\"{REL_NS}\"><sheets>\
             <sheet name=\"First\" sheetId=\"1\" r:id=\"rId1\"/>\
             <sheet name=\"Second\" sheetId=\"2\" r:id=\"rId2\"/></sheets></workbook>"
        )
        .into_bytes();
        let laid = laid_out(&parts, Faces::carried()).expect("it renders");
        assert_eq!(laid.pages.len(), 4);
        let texts: Vec<String> = laid.pages.iter().map(page_text).collect();
        assert!(texts[0].contains("First 1/4"), "{texts:?}");
        assert!(texts[1].contains("Even 2/4"), "{texts:?}");
        assert!(texts[2].contains("Odd 5/4"), "{texts:?}");
        assert!(texts[3].contains("Even 6/4"), "{texts:?}");
    }

    #[test]
    fn a_hidden_row_draws_nothing_and_is_named_on_the_sheet_s_first_page() {
        let data = format!(
            "<worksheet xmlns=\"{MAIN_NS}\" xmlns:r=\"{REL_NS}\"><sheetData><row r=\"1\">{}</row>\
             <row r=\"2\" hidden=\"1\"><c r=\"A2\"><v>1200</v></c></row>\
             <row r=\"3\">{}</row></sheetData></worksheet>",
            cell("A1", "North"),
            cell("A3", "7")
        );
        let laid = laid_out(&book(&[("Data", &data, None)]), Faces::carried()).expect("it renders");
        let lines = lines_of(&laid.pages[0].items);
        assert_eq!(lines.len(), 2, "{lines:?}");
        assert!(
            !lines.iter().any(|line| line.text.contains("1200")),
            "the hidden row draws nothing: {lines:?}"
        );
        let stated = vocabulary().marks.format(
            "render_sheet_hidden_rows",
            &[("count", "1"), ("s", ""), ("are", "is"), ("rows", "2")],
        );
        assert_eq!(laid.pages[0].report.stated, vec![stated]);
    }

    #[test]
    fn a_hidden_column_draws_nothing_and_is_named_on_the_sheet_s_first_page() {
        let data = format!(
            "<worksheet xmlns=\"{MAIN_NS}\" xmlns:r=\"{REL_NS}\"><cols><col min=\"2\" max=\"2\" width=\"10\" hidden=\"1\"/></cols>\
             <sheetData><row r=\"1\">{}<c r=\"B1\"><v>1200</v></c>\
             <c r=\"C1\"><v>7</v></c></row></sheetData></worksheet>",
            cell("A1", "North")
        );
        let laid = laid_out(&book(&[("Data", &data, None)]), Faces::carried()).expect("it renders");
        let lines = lines_of(&laid.pages[0].items);
        assert_eq!(lines.len(), 1, "{lines:?}");
        assert_eq!(lines[0].text, "North 7");
        let stated = vocabulary().marks.format(
            "render_sheet_hidden_columns",
            &[
                ("count", "1"),
                ("s", ""),
                ("are", "is"),
                ("columns", &column_letters(1)),
            ],
        );
        assert_eq!(laid.pages[0].report.stated, vec![stated]);
    }

    #[test]
    fn a_sheet_s_own_default_height_and_width_place_its_cells() {
        let stated = format!(
            "<worksheet xmlns=\"{MAIN_NS}\" xmlns:r=\"{REL_NS}\"><sheetFormatPr defaultRowHeight=\"30\" defaultColWidth=\"20\"/>\
             <sheetData><row r=\"1\"><c r=\"A1\"><v>42</v></c></row></sheetData></worksheet>",
        );
        let laid =
            laid_out(&book(&[("Data", &stated, None)]), Faces::carried()).expect("it renders");
        let line = lines_of(&laid.pages[0].items).remove(0);
        let margin = sheet_canvas().left;
        let expected_x = margin + column_width_pt(20.0) - CELL_INSET_X_PT - cell_width("42");
        assert!(
            (line.x_pt - expected_x).abs() < 0.01,
            "{} is not {expected_x}",
            line.x_pt
        );
        let expected_y = bottom_baseline(30.0);
        assert!(
            (line.y_pt - expected_y).abs() < 0.01,
            "{} is not {expected_y}",
            line.y_pt
        );
    }

    #[test]
    fn an_anchor_is_held_inside_the_grid_by_its_own_axis() {
        let xml = drawing_part(
            "<twoCellAnchor><from><col>0</col><colOff>0</colOff>\
             <row>2000000</row><rowOff>0</rowOff></from>\
             <to><col>20000</col><colOff>0</colOff><row>1</row><rowOff>0</rowOff></to>\
             </twoCellAnchor>",
        );
        let parts: Vec<(String, Vec<u8>)> = Vec::new();
        let package = Package::new(&parts);
        let rels = BTreeMap::new();
        let theme = paint::ThemeScheme::default();
        let map = BTreeMap::new();
        let context = paint::Context::plain(&theme, &map);
        let (anchors, fault) = anchors(
            xml.as_bytes(),
            &package,
            &rels,
            &context,
            Faces::carried(),
            &SheetMetrics::default(),
        );
        assert!(fault.is_none(), "the fixture is a whole part");
        assert_eq!(anchors.len(), 1);
        assert_eq!(anchors[0].first_row, GRID_ROWS - 1);
        assert_eq!(anchors[0].last_column, Some(GRID_COLUMNS - 1));
        assert_eq!(anchors[0].last_row, Some(1));
    }

    #[test]
    fn an_anchor_row_is_numbered_from_zero_where_a_sheet_row_starts_at_one() {
        let anchor = Anchor {
            first_column: 1,
            first_row: 1,
            last_column: Some(3),
            last_row: Some(2),
            ..Anchor::default()
        };
        let columns = [0.0, 48.0, 96.0, 144.0, 192.0];
        let rows = [0.0, 0.0, 15.0, 30.0, 45.0];
        let (x, y, width, height) = box_of(&anchor, &columns, &rows);
        assert_eq!((x, y, width, height), (48.0, 15.0, 96.0, 15.0));
    }

    #[test]
    fn a4_is_drawn_at_the_vocabulary_s_own_page() {
        let size = sheet_canvas().size;
        assert_eq!(paper_size(9), Some(size));
        assert_eq!(paper_size(10), Some(size));
    }

    #[test]
    fn a_date_format_is_drawn_the_way_the_code_states_it() {
        // 46024 is 2026-01-02 in Excel's 1900 system, and the code states day, month and a two-digit
        // year, so the page draws `02/01/26`; the reading spells the cell's own format the same way.
        let data = format!(
            "<worksheet xmlns=\"{MAIN_NS}\" xmlns:r=\"{REL_NS}\"><sheetData><row r=\"1\"><c r=\"A1\" s=\"1\"><v>46024</v></c>\
                    </row></sheetData></worksheet>"
        );
        let mut parts = book(&[("Data", &data, None)]);
        parts.push((
            STYLES_PART.to_string(),
            format!(
            "<styleSheet xmlns=\"{MAIN_NS}\"><numFmts count=\"1\"><numFmt numFmtId=\"164\" formatCode=\"dd/mm/yy\"/>\
             </numFmts><cellXfs count=\"2\"><xf numFmtId=\"0\" fontId=\"0\"/>\
             <xf numFmtId=\"164\" fontId=\"0\"/></cellXfs></styleSheet>"
            )
            .into_bytes(),
        ));
        let laid = laid_out(&parts, Faces::carried()).expect("it renders");
        let lines = lines_of(&laid.pages[0].items);
        assert_eq!(lines.len(), 1, "{lines:?}");
        assert_eq!(lines[0].text, "02/01/26");
    }

    #[test]
    fn a_linked_video_s_still_is_drawn_beside_the_link_it_names() {
        // The anchor states a video it plays and the still it shows: the link names a file outside
        // the package, so the sheet's page names it, and the still is a raster part of its own, so
        // the page draws it rather than leaving it neither drawn nor named.
        let anchor = format!(
            "<twoCellAnchor>{ANCHOR_BOX}<pic><nvPicPr><cNvPr id=\"1\" name=\"Video 1\"/>\
             <nvPr><a:videoFile r:link=\"rId2\"/></nvPr></nvPicPr>\
             <blipFill><a:blip r:embed=\"rId1\"/></blipFill></pic></twoCellAnchor>"
        );
        let data = sheet(&format!("<row r=\"1\">{}</row>", cell("A1", "Hello")));
        let mut parts = book(&[("Data", &data, None)]);
        drawing(
            &mut parts,
            &format!(
                "<Relationship Id=\"rId1\" Type=\"{REL_NS}/image\" Target=\"../media/image1.png\"/>\
                 <Relationship Id=\"rId2\" Type=\"{REL_NS}/video\" Target=\"clip.mp4\" \
                 TargetMode=\"External\"/>"
            ),
            false,
        );
        parts.push((
            "xl/drawings/drawing1.xml".to_string(),
            drawing_part(&anchor).into_bytes(),
        ));
        parts.push((
            "xl/media/image1.png".to_string(),
            crate::test_support::build::png(),
        ));
        let laid = laid_out(&parts, Faces::carried()).expect("it renders");
        assert_eq!(laid.pages[0].report.unshown.count(UnshownKind::Link), 1);
        assert_eq!(pictures_of(&laid.pages[0].items).len(), 1);
        assert!(laid.unshown.is_empty(), "{:?}", laid.unshown);
    }

    #[test]
    fn a_linked_video_the_workbook_embeds_leaves_its_still_the_page_s() {
        // The link resolves to a video part the package holds, so the document's report counts it and
        // the page names nothing for it. The still the same frame carries is a raster part the census
        // does not count, so the page still draws it rather than leaving it neither drawn nor named.
        let anchor = format!(
            "<twoCellAnchor>{ANCHOR_BOX}<pic><nvPicPr><cNvPr id=\"1\" name=\"Video 1\"/>\
             <nvPr><a:videoFile r:link=\"rId2\"/></nvPr></nvPicPr>\
             <blipFill><a:blip r:embed=\"rId1\"/></blipFill></pic></twoCellAnchor>"
        );
        let data = sheet(&format!("<row r=\"1\">{}</row>", cell("A1", "Hello")));
        let mut parts = book(&[("Data", &data, None)]);
        drawing(
            &mut parts,
            &format!(
                "<Relationship Id=\"rId1\" Type=\"{REL_NS}/image\" Target=\"../media/image1.png\"/>\
                 <Relationship Id=\"rId2\" Type=\"{REL_NS}/video\" Target=\"../media/clip.mp4\"/>"
            ),
            false,
        );
        parts.push((
            "xl/drawings/drawing1.xml".to_string(),
            drawing_part(&anchor).into_bytes(),
        ));
        parts.push((
            "xl/media/image1.png".to_string(),
            crate::test_support::build::png(),
        ));
        parts.push(("xl/media/clip.mp4".to_string(), b"MP4".to_vec()));
        let laid = laid_out(&parts, Faces::carried()).expect("it renders");
        assert_eq!(laid.pages[0].report.unshown.count(UnshownKind::Link), 0);
        assert_eq!(pictures_of(&laid.pages[0].items).len(), 1);
        assert_eq!(laid.unshown.len(), 1, "{:?}", laid.unshown);
    }

    #[test]
    fn a_link_naming_no_id_is_still_a_link() {
        // The anchor states a video and names no id of its own. The three families answer one markup
        // the same way: the page names a link, and the still the frame carries is drawn beside it.
        let anchor = format!(
            "<twoCellAnchor>{ANCHOR_BOX}<pic><nvPicPr><cNvPr id=\"1\" name=\"Video 1\"/>\
             <nvPr><a:videoFile/></nvPr></nvPicPr>\
             <blipFill><a:blip r:embed=\"rId1\"/></blipFill></pic></twoCellAnchor>"
        );
        let data = sheet(&format!("<row r=\"1\">{}</row>", cell("A1", "Hello")));
        let mut parts = book(&[("Data", &data, None)]);
        drawing(
            &mut parts,
            &format!(
                "<Relationship Id=\"rId1\" Type=\"{REL_NS}/image\" Target=\"../media/image1.png\"/>"
            ),
            false,
        );
        parts.push((
            "xl/drawings/drawing1.xml".to_string(),
            drawing_part(&anchor).into_bytes(),
        ));
        parts.push((
            "xl/media/image1.png".to_string(),
            crate::test_support::build::png(),
        ));
        let laid = laid_out(&parts, Faces::carried()).expect("it renders");
        assert_eq!(laid.pages[0].report.unshown.count(UnshownKind::Link), 1);
        assert_eq!(pictures_of(&laid.pages[0].items).len(), 1);
        assert!(laid.unshown.is_empty(), "{:?}", laid.unshown);
    }

    #[test]
    fn a_nested_group_without_a_transform_uses_its_enclosing_placement() {
        let shape = "<sp><nvSpPr><cNvPr id=\"2\" name=\"Child\"/></nvSpPr>\
             <spPr><a:xfrm><a:off x=\"127000\" y=\"63500\"/>\
             <a:ext cx=\"254000\" cy=\"127000\"/></a:xfrm>\
             <a:prstGeom prst=\"rect\"><a:avLst/></a:prstGeom>\
             <a:solidFill><a:srgbClr val=\"FF0000\"/></a:solidFill></spPr></sp>";
        let outer = "<grpSp><grpSpPr><a:xfrm><a:off x=\"0\" y=\"0\"/>\
             <a:ext cx=\"1270000\" cy=\"635000\"/><a:chOff x=\"0\" y=\"0\"/>\
             <a:chExt cx=\"635000\" cy=\"317500\"/></a:xfrm></grpSpPr>";
        let bounds = |shapes: String| {
            let parts = drawing_book("", &[format!("{ANCHOR_BOX}{shapes}")], &[], &[]);
            let laid = laid_out(&parts, Faces::carried()).expect("it renders");
            bounds_of(&laid.pages[0])
        };
        let plain = bounds(shape.to_string());
        let placed = bounds(format!("{outer}{shape}</grpSp>"));
        let nested = bounds(format!("{outer}<grpSp><grpSpPr/>{shape}</grpSp></grpSp>"));
        // The outer group maps its 50 × 25 point child space onto the two-column, one-row anchor,
        // and the nested group without a transform leaves that placement alone.
        let column = super::default_column_width();
        let row = super::default_row_height();
        let left = sheet_canvas().left + 10.0 * (2.0 * column / 50.0);
        let top = sheet_canvas().top + row + 5.0 * (row / 25.0);
        let right = left + 20.0 * (2.0 * column / 50.0);
        let bottom = top + 10.0 * (row / 25.0);
        for (name, actual) in [("placed", placed), ("nested", nested)] {
            assert!(
                (actual.0 - left).abs() < 0.01
                    && (actual.1 - top).abs() < 0.01
                    && (actual.2 - right).abs() < 0.01
                    && (actual.3 - bottom).abs() < 0.01,
                "{name}: {actual:?} vs ({left}, {top}, {right}, {bottom})"
            );
        }
        assert!(
            (plain.2 - plain.0 - 20.0).abs() < 0.01,
            "the plain shape is not scaled by the group: {plain:?}"
        );
    }

    #[test]
    fn a_shape_frame_is_held_to_the_page_bound() {
        let boxed = shape_box((0.0, 0.0, f64::MAX, 1e308), &[], None);
        let max = vocabulary().render.page_pt_max;
        assert_eq!(boxed.frame.width, max);
        assert_eq!(boxed.frame.height, max);
        assert!(boxed.frame.x.is_finite() && boxed.frame.y.is_finite());
    }

    /// A workbook of one sheet with a styles part.
    fn styled(sheet_xml: &str, styles: &str) -> Vec<(String, Vec<u8>)> {
        let mut parts = book(&[("Data", sheet_xml, None)]);
        parts.push((STYLES_PART.to_string(), styles.as_bytes().to_vec()));
        parts
    }

    /// The rules on a page's one page, in paint order.
    fn rules(laid: &Laid) -> Vec<Rule> {
        laid.pages[0]
            .items
            .iter()
            .filter_map(|item| match item {
                Item::Rule(rule) => Some(rule.clone()),
                _ => None,
            })
            .collect()
    }

    /// Whether two colours agree to within a channel step.
    fn near(actual: Colour, expected: Colour) -> bool {
        (0..3).all(|channel| (actual[channel] - expected[channel]).abs() < 0.002)
    }

    #[test]
    fn fills_draw_rgb_indexed_and_theme_colours_behind_cells() {
        let theme = r#"<a:theme xmlns:a="http://schemas.openxmlformats.org/drawingml/2006/main"><a:themeElements><a:clrScheme name="T"><a:dk1><a:srgbClr val="000000"/></a:dk1><a:lt1><a:srgbClr val="FFFFFF"/></a:lt1><a:dk2><a:srgbClr val="111111"/></a:dk2><a:lt2><a:srgbClr val="EEEEEE"/></a:lt2><a:accent1><a:srgbClr val="336699"/></a:accent1><a:accent2><a:srgbClr val="000000"/></a:accent2><a:accent3><a:srgbClr val="000000"/></a:accent3><a:accent4><a:srgbClr val="000000"/></a:accent4><a:accent5><a:srgbClr val="000000"/></a:accent5><a:accent6><a:srgbClr val="000000"/></a:accent6><a:hlink><a:srgbClr val="000000"/></a:hlink><a:folHlink><a:srgbClr val="000000"/></a:folHlink></a:clrScheme><a:fontScheme name="F"><a:majorFont/><a:minorFont/></a:fontScheme><a:fmtScheme name="S"/></a:themeElements></a:theme>"#;
        let styles = format!(
            "<styleSheet xmlns=\"{MAIN_NS}\"><colors><indexedColors><rgbColor rgb=\"445566\"/></indexedColors></colors>\
             <fills count=\"5\"><fill><patternFill patternType=\"none\"/></fill>\
             <fill><patternFill patternType=\"solid\"><fgColor rgb=\"FF112233\"/></patternFill></fill>\
             <fill><patternFill patternType=\"solid\"><fgColor indexed=\"0\"/></patternFill></fill>\
             <fill><patternFill patternType=\"solid\"><fgColor theme=\"4\" tint=\"0.5\"/></patternFill></fill>\
             <fill><patternFill patternType=\"lightGrid\"/></fill></fills>\
             <cellXfs count=\"5\"><xf numFmtId=\"0\" fontId=\"0\" fillId=\"0\"/>\
             <xf numFmtId=\"0\" fontId=\"0\" fillId=\"1\"/><xf numFmtId=\"0\" fontId=\"0\" fillId=\"2\"/>\
             <xf numFmtId=\"0\" fontId=\"0\" fillId=\"3\"/><xf numFmtId=\"0\" fontId=\"0\" fillId=\"4\"/>\
             </cellXfs></styleSheet>"
        );
        let data = format!(
            "<worksheet xmlns=\"{MAIN_NS}\" xmlns:r=\"{REL_NS}\"><sheetData><row r=\"1\">\
             <c r=\"A1\" s=\"1\" t=\"inlineStr\"><is><t>A</t></is></c>\
             <c r=\"B1\" s=\"2\" t=\"inlineStr\"><is><t>B</t></is></c>\
             <c r=\"C1\" s=\"3\" t=\"inlineStr\"><is><t>C</t></is></c>\
             <c r=\"D1\" s=\"4\" t=\"inlineStr\"><is><t>D</t></is></c>\
             </row></sheetData></worksheet>"
        );
        let mut parts = styled(&data, &styles);
        parts.push(("xl/theme/theme1.xml".to_string(), theme.as_bytes().to_vec()));
        let laid = laid_out(&parts, Faces::carried()).expect("it renders");
        let fills = rules(&laid);
        assert_eq!(fills.len(), 3, "{fills:?}");
        assert!(
            near(
                fills[0].colour,
                [
                    f64::from(0x11) / 255.0,
                    f64::from(0x22) / 255.0,
                    f64::from(0x33) / 255.0
                ]
            ),
            "{:?}",
            fills[0].colour
        );
        assert!(
            near(
                fills[1].colour,
                [
                    f64::from(0x44) / 255.0,
                    f64::from(0x55) / 255.0,
                    f64::from(0x66) / 255.0
                ]
            ),
            "{:?}",
            fills[1].colour
        );
        let theme = apply_tint(
            [
                f64::from(0x33) / 255.0,
                f64::from(0x66) / 255.0,
                f64::from(0x99) / 255.0,
            ],
            0.5,
        );
        assert!(near(fills[2].colour, theme), "{:?}", fills[2].colour);
        let missing = vocabulary()
            .marks
            .format("render_table_fill_form", &[("form", "lightGrid")]);
        assert!(
            laid.pages[0].report.stated.contains(&missing),
            "{:?}",
            laid.pages[0].report.stated
        );
    }

    #[test]
    fn a_gradient_fill_is_drawn_as_a_gradient_shape() {
        let styles = format!(
            "<styleSheet xmlns=\"{MAIN_NS}\"><fills count=\"2\"><fill><patternFill patternType=\"none\"/></fill>\
             <fill><gradientFill degree=\"90\"><stop position=\"0\"><color rgb=\"FFFF0000\"/></stop>\
             <stop position=\"1\"><color rgb=\"FF0000FF\"/></stop></gradientFill></fill></fills>\
             <cellXfs count=\"2\"><xf numFmtId=\"0\" fillId=\"0\"/><xf numFmtId=\"0\" fillId=\"1\"/></cellXfs>\
             </styleSheet>"
        );
        let data = format!(
            "<worksheet xmlns=\"{MAIN_NS}\" xmlns:r=\"{REL_NS}\"><sheetData><row r=\"1\">\
             <c r=\"A1\" s=\"1\" t=\"inlineStr\"><is><t>A</t></is></c></row></sheetData></worksheet>"
        );
        let laid = laid_out(&styled(&data, &styles), Faces::carried()).expect("it renders");
        let gradient = laid.pages[0].items.iter().any(|item| {
            matches!(item, Item::Shape(shape) if shape.paths.iter().any(|path| {
                matches!(&path.fill, Fill::Gradient(gradient) if gradient.stops.len() == 2)
            }))
        });
        assert!(gradient, "{:?}", laid.pages[0].items.len());
    }

    #[test]
    fn borders_resolve_weight_colour_dash_double_and_diagonal() {
        let styles = format!(
            "<styleSheet xmlns=\"{MAIN_NS}\"><borders count=\"4\">\
             <border/>\
             <border><left style=\"thin\"><color rgb=\"FFFF0000\"/></left>\
             <right style=\"medium\"><color rgb=\"FF0000FF\"/></right>\
             <top style=\"double\"><color rgb=\"FF00FF00\"/></top>\
             <bottom style=\"dotted\"><color rgb=\"FF0000FF\"/></bottom></border>\
             <border diagonalUp=\"1\"><diagonal style=\"thick\"><color rgb=\"FFFF00FF\"/></diagonal></border>\
             <border><left style=\"slantDashDot\"><color rgb=\"FF000000\"/></left></border>\
             </borders>\
             <cellXfs count=\"4\"><xf numFmtId=\"0\" borderId=\"0\"/>\
             <xf numFmtId=\"0\" borderId=\"1\"/><xf numFmtId=\"0\" borderId=\"2\"/>\
             <xf numFmtId=\"0\" borderId=\"3\"/></cellXfs></styleSheet>"
        );
        let data = format!(
            "<worksheet xmlns=\"{MAIN_NS}\" xmlns:r=\"{REL_NS}\"><sheetData><row r=\"1\">\
             <c r=\"A1\" s=\"1\" t=\"inlineStr\"><is><t>A</t></is></c>\
             <c r=\"B1\" s=\"2\" t=\"inlineStr\"><is><t>B</t></is></c>\
             <c r=\"C1\" s=\"3\" t=\"inlineStr\"><is><t>C</t></is></c>\
             </row></sheetData></worksheet>"
        );
        let laid = laid_out(&styled(&data, &styles), Faces::carried()).expect("it renders");
        let rules = rules(&laid);
        assert!(
            rules
                .iter()
                .any(|rule| (rule.width_pt - 0.75).abs() < 0.01
                    && near(rule.colour, [1.0, 0.0, 0.0])),
            "{rules:?}"
        );
        assert!(
            rules.iter().any(
                |rule| (rule.width_pt - 1.5).abs() < 0.01 && near(rule.colour, [0.0, 0.0, 1.0])
            ),
            "{rules:?}"
        );
        let shapes: Vec<&page::Shape> = laid.pages[0]
            .items
            .iter()
            .filter_map(|item| match item {
                Item::Shape(shape) => Some(shape),
                _ => None,
            })
            .collect();
        assert!(
            shapes.iter().any(|shape| shape.paths.iter().any(|path| {
                path.stroke.as_ref().is_some_and(|stroke| {
                    stroke.compound == page::Compound::Double
                        && (stroke.width_pt - 0.75).abs() < 0.01
                })
            })),
            "double border is a compound stroke"
        );
        assert!(
            shapes.iter().any(|shape| shape.paths.iter().any(|path| {
                path.stroke.as_ref().is_some_and(|stroke| {
                    stroke.dash.is_some() && (stroke.width_pt - 0.75).abs() < 0.01
                })
            })),
            "dotted border is dashed"
        );
        assert!(
            shapes.iter().any(|shape| shape.paths.iter().any(|path| {
                path.stroke.as_ref().is_some_and(|stroke| {
                    (stroke.width_pt - 2.25).abs() < 0.01 && path.segments.len() == 2
                })
            })),
            "diagonal thick border is a line path"
        );
        let fallback = vocabulary().marks.format(
            "render_table_border_form",
            &[("form", "slantDashDot"), ("drawn", "dashDot")],
        );
        assert!(
            laid.pages[0].report.notes.contains(&fallback),
            "{:?}",
            laid.pages[0].report.notes
        );
    }

    #[test]
    fn the_heavier_shared_border_is_drawn_once_and_a_tie_keeps_the_left_edge() {
        let styles = format!(
            "<styleSheet xmlns=\"{MAIN_NS}\"><borders count=\"4\"><border/>\
             <border><right style=\"thin\"><color rgb=\"FFFF0000\"/></right></border>\
             <border><left style=\"medium\"><color rgb=\"FF0000FF\"/></left></border>\
             <border><left style=\"thin\"><color rgb=\"FF0000FF\"/></left></border></borders>\
             <cellXfs count=\"4\"><xf numFmtId=\"0\" borderId=\"0\"/><xf numFmtId=\"0\" borderId=\"1\"/>\
             <xf numFmtId=\"0\" borderId=\"2\"/><xf numFmtId=\"0\" borderId=\"3\"/></cellXfs></styleSheet>"
        );
        let data = format!(
            "<worksheet xmlns=\"{MAIN_NS}\" xmlns:r=\"{REL_NS}\"><sheetData>\
             <row r=\"1\"><c r=\"A1\" s=\"1\"/><c r=\"B1\" s=\"2\"/></row>\
             <row r=\"2\"><c r=\"A2\" s=\"1\"/><c r=\"B2\" s=\"3\"/></row>\
             </sheetData></worksheet>"
        );
        let laid = laid_out(&styled(&data, &styles), Faces::carried()).expect("it renders");
        let rules = rules(&laid);
        assert_eq!(rules.len(), 2, "{rules:?}");
        assert!(
            rules.iter().any(
                |rule| (rule.width_pt - 1.5).abs() < 0.01 && near(rule.colour, [0.0, 0.0, 1.0])
            ),
            "the heavier medium blue edge wins: {rules:?}"
        );
        assert!(
            rules
                .iter()
                .any(|rule| (rule.width_pt - 0.75).abs() < 0.01
                    && near(rule.colour, [1.0, 0.0, 0.0])),
            "an equal-width tie keeps the left cell's red edge: {rules:?}"
        );
    }

    #[test]
    fn a_wrapped_cell_grows_an_unstated_row_and_a_stated_row_clips_and_names_its_lines() {
        let styles = format!(
            "<styleSheet xmlns=\"{MAIN_NS}\"><cellXfs count=\"2\"><xf numFmtId=\"0\"/>\
             <xf numFmtId=\"0\"><alignment wrapText=\"1\"/></xf></cellXfs></styleSheet>"
        );
        let data = format!(
            "<worksheet xmlns=\"{MAIN_NS}\" xmlns:r=\"{REL_NS}\">\
             <cols><col min=\"1\" max=\"1\" width=\"10\" customWidth=\"1\"/></cols>\
             <sheetData>\
             <row r=\"1\"><c r=\"A1\" s=\"1\" t=\"inlineStr\"><is><t>alpha beta gamma</t></is></c></row>\
             <row r=\"2\" ht=\"16\" customHeight=\"1\"><c r=\"A2\" s=\"1\" t=\"inlineStr\"><is><t>one two three four</t></is></c></row>\
             <row r=\"3\"><c r=\"A3\" t=\"inlineStr\"><is><t>next</t></is></c></row>\
             </sheetData></worksheet>"
        );
        let laid = laid_out(&styled(&data, &styles), Faces::carried()).expect("it renders");
        let lines = lines_of(&laid.pages[0].items);
        let wrapped_y: Vec<f64> = lines
            .iter()
            .filter(|line| {
                line.text.contains("alpha")
                    || line.text.contains("beta")
                    || line.text.contains("gamma")
            })
            .map(|line| line.y_pt)
            .collect();
        assert!(
            wrapped_y.iter().any(|y| (*y - wrapped_y[0]).abs() > 1.0),
            "the long text wraps to more than one line: {lines:?}"
        );
        let margin = sheet_canvas().left;
        let next = lines
            .iter()
            .find(|line| line.text == "next")
            .expect("row three");
        assert!(
            next.y_pt > margin + 2.0 * default_row_height(),
            "the unstated first row grew: {}",
            next.y_pt
        );
        assert!(
            laid.pages[0]
                .report
                .stated
                .iter()
                .any(|line| line.contains("clipped")),
            "{:?}",
            laid.pages[0].report.stated
        );
    }

    #[test]
    fn a_non_wrapped_text_clips_at_an_occupied_neighbour_and_overflows_otherwise() {
        let styles = format!(
            "<styleSheet xmlns=\"{MAIN_NS}\"><cellXfs count=\"2\"><xf numFmtId=\"0\"/>\
             <xf numFmtId=\"0\"><alignment horizontal=\"right\"/></xf></cellXfs></styleSheet>"
        );
        let long = "a very long line of text";
        let right = format!("<c r=\"B3\" s=\"1\" t=\"inlineStr\"><is><t>{long}</t></is></c>");
        let data = format!(
            "<worksheet xmlns=\"{MAIN_NS}\" xmlns:r=\"{REL_NS}\"><sheetData>\
             <row r=\"1\"><c r=\"A1\" t=\"inlineStr\"><is><t>{long}</t></is></c>{}</row>\
             <row r=\"2\"><c r=\"A2\" t=\"inlineStr\"><is><t>{long}</t></is></c></row>\
             <row r=\"3\">{}{}</row>\
             </sheetData></worksheet>",
            cell("B1", "x"),
            cell("A3", "x"),
            right
        );
        let laid = laid_out(&styled(&data, &styles), Faces::carried()).expect("it renders");
        let runs: Vec<&Text> = laid.pages[0]
            .items
            .iter()
            .filter_map(|item| match item {
                Item::Text(text) if text.text == long => Some(text),
                _ => None,
            })
            .collect();
        assert_eq!(runs.len(), 3, "{runs:?}");
        assert!(
            runs.iter().any(|run| run.clip_x.is_some()),
            "a blocked run is clipped"
        );
        assert!(
            runs.iter().any(|run| run.clip_x.is_none()),
            "an unblocked run overflows"
        );
    }

    #[test]
    fn a_non_wrapped_text_over_empty_cells_clips_at_the_first_occupied_cell() {
        let styles = format!(
            "<styleSheet xmlns=\"{MAIN_NS}\"><cellXfs count=\"1\"><xf numFmtId=\"0\"/></cellXfs></styleSheet>"
        );
        let long = "a very long line of text that passes the empty column";
        let data = format!(
            "<worksheet xmlns=\"{MAIN_NS}\" xmlns:r=\"{REL_NS}\">\
             <cols><col min=\"1\" max=\"3\" width=\"10\" customWidth=\"1\"/></cols>\
             <sheetData><row r=\"1\"><c r=\"A1\" t=\"inlineStr\"><is><t>{long}</t></is></c>{}</row></sheetData>\
             </worksheet>",
            cell("C1", "x")
        );
        let laid = laid_out(&styled(&data, &styles), Faces::carried()).expect("it renders");
        let texts: Vec<&Text> = laid.pages[0]
            .items
            .iter()
            .filter_map(|item| match item {
                Item::Text(text) => Some(text),
                _ => None,
            })
            .collect();
        let overflow = texts
            .iter()
            .find(|text| text.text == long)
            .expect("the long text");
        let occupied = texts
            .iter()
            .find(|text| text.text == "x")
            .expect("the occupied cell");
        let (from, to) = overflow
            .clip_x
            .expect("the occupied cell clips the overflow");
        let occupied_left = occupied.geometry.x_pt - CELL_INSET_X_PT;
        assert!(
            (to - occupied_left).abs() < 0.01,
            "clips at the occupied cell's left edge: {to} vs {occupied_left}"
        );
        assert!(
            (from - overflow.geometry.x_pt).abs() < 0.01,
            "the unoccupied side is not clipped: {from} vs {}",
            overflow.geometry.x_pt
        );
    }

    #[test]
    fn a_merged_range_crossing_a_page_break_continues_and_is_named() {
        let styles = format!(
            "<styleSheet xmlns=\"{MAIN_NS}\">\
             <fills count=\"2\"><fill><patternFill patternType=\"none\"/></fill>\
             <fill><patternFill patternType=\"solid\"><fgColor rgb=\"FFFF0000\"/></patternFill></fill></fills>\
             <borders count=\"2\"><border/><border>\
             <left style=\"thin\"><color rgb=\"FF0000FF\"/></left>\
             <right style=\"thin\"><color rgb=\"FF0000FF\"/></right>\
             <top style=\"thin\"><color rgb=\"FF0000FF\"/></top>\
             <bottom style=\"thin\"><color rgb=\"FF0000FF\"/></bottom>\
             </border></borders>\
             <cellXfs count=\"2\"><xf numFmtId=\"0\" fillId=\"0\" borderId=\"0\"/>\
             <xf numFmtId=\"0\" fillId=\"1\" borderId=\"1\"/></cellXfs></styleSheet>"
        );
        let data = format!(
            "<worksheet xmlns=\"{MAIN_NS}\" xmlns:r=\"{REL_NS}\"><sheetData><row r=\"1\">\
             <c r=\"A1\" s=\"1\" t=\"inlineStr\"><is><t>Anchor</t></is></c></row></sheetData>\
             <mergeCells count=\"1\"><mergeCell ref=\"A1:A2\"/></mergeCells>\
             <rowBreaks count=\"1\"><brk id=\"1\" max=\"1048575\"/></rowBreaks></worksheet>"
        );
        let laid = laid_out(&styled(&data, &styles), Faces::carried()).expect("it renders");
        assert!(laid.pages.len() >= 2, "the row break makes a second page");
        let split = vocabulary()
            .marks
            .get("render_table_merge_split")
            .to_string();
        assert!(laid.pages[0].report.notes.contains(&split));
        assert!(laid.pages[1].report.notes.contains(&split));
        assert!(
            lines_of(&laid.pages[0].items)
                .iter()
                .any(|line| line.text == "Anchor"),
            "the anchor text is drawn once on its own page"
        );
        assert!(
            lines_of(&laid.pages[1].items)
                .iter()
                .all(|line| line.text != "Anchor"),
            "the continuation draws no duplicate anchor text"
        );
        let red = page::colour(Some("FF0000")).unwrap();
        let blue = page::colour(Some("0000FF")).unwrap();
        let row_height = default_row_height();
        let continuation: Vec<&Rule> = laid.pages[1]
            .items
            .iter()
            .filter_map(|item| match item {
                Item::Rule(rule) => Some(rule),
                _ => None,
            })
            .collect();
        assert!(
            continuation
                .iter()
                .any(|rule| near(rule.colour, red) && (rule.height_pt - row_height).abs() < 0.01),
            "the continuation paints the anchor's fill: {continuation:?}"
        );
        assert!(
            continuation.iter().any(|rule| {
                near(rule.colour, blue)
                    && (rule.height_pt - row_height).abs() < 0.01
                    && rule.width_pt < 2.0
            }),
            "the continuation draws its clipped vertical border: {continuation:?}"
        );
        let margin = sheet_canvas().top;
        let horizontal: Vec<&Rule> = continuation
            .iter()
            .copied()
            .filter(|rule| near(rule.colour, blue) && rule.width_pt > rule.height_pt)
            .collect();
        assert!(
            !horizontal.is_empty(),
            "the merged range's bottom edge is drawn: {continuation:?}"
        );
        assert!(
            horizontal
                .iter()
                .all(|rule| rule.y_pt > margin + row_height / 2.0),
            "no border is invented at the band cut: {horizontal:?}"
        );
    }

    #[test]
    fn a_merged_range_continuation_draws_its_conditional_fill() {
        let data = format!(
            "<worksheet xmlns=\"{MAIN_NS}\" xmlns:r=\"{REL_NS}\"><sheetData><row r=\"1\">\
             <c r=\"A1\"><v>10</v></c><c r=\"B1\"><v>0</v></c></row></sheetData>\
             <mergeCells count=\"1\"><mergeCell ref=\"A1:A2\"/></mergeCells>\
             <conditionalFormatting sqref=\"A1:B2\"><cfRule type=\"dataBar\" priority=\"1\">\
             <cfvo type=\"min\"/><cfvo type=\"max\"/><color rgb=\"FF00AA00\"/></cfRule>\
             </conditionalFormatting>\
             <rowBreaks count=\"1\"><brk id=\"1\" max=\"1048575\"/></rowBreaks></worksheet>"
        );
        let laid = laid_out(&book(&[("Data", &data, None)]), Faces::carried()).expect("it renders");
        assert!(laid.pages.len() >= 2, "the row break makes a second page");
        let green = [0.0, f64::from(0xAA) / 255.0, 0.0];
        let row_height = default_row_height();
        let continuation: Vec<&Rule> = laid.pages[1]
            .items
            .iter()
            .filter_map(|item| match item {
                Item::Rule(rule) => Some(rule),
                _ => None,
            })
            .collect();
        assert!(
            continuation
                .iter()
                .any(|rule| near(rule.colour, green) && (rule.height_pt - row_height).abs() < 0.01),
            "the continuation paints the conditional bar: {continuation:?}"
        );
    }

    #[test]
    fn a_filled_but_text_empty_neighbour_does_not_block_overflow() {
        let styles = format!(
            "<styleSheet xmlns=\"{MAIN_NS}\">\
             <fills count=\"2\"><fill><patternFill patternType=\"none\"/></fill>\
             <fill><patternFill patternType=\"solid\"><fgColor rgb=\"FFFF0000\"/></patternFill></fill></fills>\
             <cellXfs count=\"2\"><xf numFmtId=\"0\"/>\
             <xf numFmtId=\"0\" fillId=\"1\" applyFill=\"1\"/></cellXfs></styleSheet>"
        );
        let long = "a very long line of text that passes the filled column";
        let data = format!(
            "<worksheet xmlns=\"{MAIN_NS}\" xmlns:r=\"{REL_NS}\">\
             <cols><col min=\"1\" max=\"3\" width=\"10\" customWidth=\"1\"/></cols>\
             <sheetData><row r=\"1\"><c r=\"A1\" t=\"inlineStr\"><is><t>{long}</t></is></c>\
             <c r=\"B1\" s=\"1\"/>{}</row></sheetData></worksheet>",
            cell("C1", "x")
        );
        let laid = laid_out(&styled(&data, &styles), Faces::carried()).expect("it renders");
        let texts: Vec<&Text> = laid.pages[0]
            .items
            .iter()
            .filter_map(|item| match item {
                Item::Text(text) => Some(text),
                _ => None,
            })
            .collect();
        let overflow = texts
            .iter()
            .find(|text| text.text == long)
            .expect("the long text");
        let occupied = texts
            .iter()
            .find(|text| text.text == "x")
            .expect("the occupied cell");
        let (_, to) = overflow
            .clip_x
            .expect("the occupied cell clips the overflow");
        let occupied_left = occupied.geometry.x_pt - CELL_INSET_X_PT;
        assert!(
            (to - occupied_left).abs() < 0.01,
            "the fill-only cell does not block overflow: {to} vs {occupied_left}"
        );
    }

    #[test]
    fn a_data_bar_on_a_merged_range_continues_its_fraction_across_a_column_break() {
        let data = format!(
            "<worksheet xmlns=\"{MAIN_NS}\" xmlns:r=\"{REL_NS}\">\
             <cols><col min=\"1\" max=\"2\" width=\"10\" customWidth=\"1\"/></cols>\
             <sheetData><row r=\"1\"><c r=\"A1\"><v>7.5</v></c></row></sheetData>\
             <mergeCells count=\"1\"><mergeCell ref=\"A1:B1\"/></mergeCells>\
             <conditionalFormatting sqref=\"A1:B1\"><cfRule type=\"dataBar\" priority=\"1\">\
             <cfvo type=\"num\" val=\"0\"/><cfvo type=\"num\" val=\"10\"/>\
             <color rgb=\"FF00AA00\"/></cfRule></conditionalFormatting>\
             <colBreaks count=\"1\"><brk id=\"1\" max=\"1048575\"/></colBreaks></worksheet>"
        );
        let laid = laid_out(&book(&[("Data", &data, None)]), Faces::carried()).expect("it renders");
        assert!(
            laid.pages.len() >= 2,
            "the column break makes a second page"
        );
        let green = [0.0, f64::from(0xAA) / 255.0, 0.0];
        let column = column_width_pt(10.0);
        let anchor: Vec<&Rule> = laid.pages[0]
            .items
            .iter()
            .filter_map(|item| match item {
                Item::Rule(rule) if near(rule.colour, green) => Some(rule),
                _ => None,
            })
            .collect();
        assert!(
            anchor
                .iter()
                .any(|rule| (rule.width_pt - column).abs() < 0.01),
            "the bar covers the first column: {anchor:?}"
        );
        let continuation: Vec<&Rule> = laid.pages[1]
            .items
            .iter()
            .filter_map(|item| match item {
                Item::Rule(rule) if near(rule.colour, green) => Some(rule),
                _ => None,
            })
            .collect();
        let expected = (column - 3.0 * CELL_INSET_X_PT) / 2.0;
        assert!(
            continuation
                .iter()
                .any(|rule| (rule.width_pt - expected).abs() < 0.01),
            "the bar continues with the remaining quarter: {continuation:?} expected {expected}"
        );
    }

    #[test]
    fn a_merged_side_resolves_each_adjacent_row_separately() {
        let styles = format!(
            "<styleSheet xmlns=\"{MAIN_NS}\"><borders count=\"3\"><border/>\
             <border><left style=\"thin\"><color rgb=\"FF0000FF\"/></left></border>\
             <border><right style=\"medium\"><color rgb=\"FFFF0000\"/></right></border></borders>\
             <cellXfs count=\"3\"><xf numFmtId=\"0\" borderId=\"0\"/>\
             <xf numFmtId=\"0\" borderId=\"1\"/><xf numFmtId=\"0\" borderId=\"2\"/></cellXfs></styleSheet>"
        );
        let data = format!(
            "<worksheet xmlns=\"{MAIN_NS}\" xmlns:r=\"{REL_NS}\"><sheetData>\
             <row r=\"2\"><c r=\"A2\" s=\"2\"/><c r=\"B2\" s=\"1\"/></row>\
             <row r=\"3\"><c r=\"A3\" s=\"0\"/></row>\
             </sheetData><mergeCells count=\"1\"><mergeCell ref=\"B2:B3\"/></mergeCells></worksheet>"
        );
        let laid = laid_out(&styled(&data, &styles), Faces::carried()).expect("it renders");
        let rules = rules(&laid);
        let red = page::colour(Some("FF0000")).unwrap();
        let blue = page::colour(Some("0000FF")).unwrap();
        let row_height = default_row_height();
        let red_rule = rules
            .iter()
            .find(|rule| near(rule.colour, red))
            .expect("the heavier neighbour edge is drawn");
        let blue_rule = rules
            .iter()
            .find(|rule| near(rule.colour, blue))
            .expect("the merged cell's own edge is drawn");
        assert!(
            (red_rule.height_pt - row_height).abs() < 0.01,
            "the red edge stays on the first row: {red_rule:?}"
        );
        assert!(
            (blue_rule.height_pt - row_height).abs() < 0.01,
            "the blue edge covers the second row: {blue_rule:?}"
        );
        assert!(
            (blue_rule.y_pt - red_rule.y_pt).abs() > row_height / 2.0,
            "the two segments sit on different rows: {red_rule:?} {blue_rule:?}"
        );
    }

    #[test]
    fn a_numeric_cell_wider_than_its_box_draws_hashes() {
        let data = format!(
            "<worksheet xmlns=\"{MAIN_NS}\" xmlns:r=\"{REL_NS}\">\
             <cols><col min=\"1\" max=\"1\" width=\"5\" customWidth=\"1\"/></cols>\
             <sheetData><row r=\"1\"><c r=\"A1\"><v>123456789</v></c></row></sheetData></worksheet>"
        );
        let laid = laid_out(&book(&[("Data", &data, None)]), Faces::carried()).expect("it renders");
        let line = lines_of(&laid.pages[0].items).remove(0);
        assert!(!line.text.is_empty(), "hashes fill the cell");
        assert!(
            line.text.chars().all(|character| character == '#'),
            "{}",
            line.text
        );
    }

    #[test]
    fn a_tiny_font_hashes_no_more_than_the_character_bound() {
        let styles = format!(
            "<styleSheet xmlns=\"{MAIN_NS}\"><fonts count=\"2\"><font><sz val=\"11\"/></font>\
             <font><sz val=\"0.01\"/></font></fonts>\
             <cellXfs count=\"2\"><xf numFmtId=\"0\" fontId=\"0\"/>\
             <xf numFmtId=\"0\" fontId=\"1\"/></cellXfs></styleSheet>"
        );
        let data = format!(
            "<worksheet xmlns=\"{MAIN_NS}\" xmlns:r=\"{REL_NS}\">\
             <cols><col min=\"1\" max=\"1\" width=\"100\" customWidth=\"1\"/></cols>\
             <sheetData><row r=\"1\"><c r=\"A1\" s=\"1\"><v>123456789</v></c></row></sheetData></worksheet>"
        );
        let laid = laid_out(&styled(&data, &styles), Faces::carried()).expect("it renders");
        let line = lines_of(&laid.pages[0].items).remove(0);
        assert!(
            line.text.chars().count() <= vocabulary().render.hash_chars_max,
            "the hash run is bounded: {} characters",
            line.text.chars().count()
        );
    }

    #[test]
    fn text_rotation_rotates_about_the_cell_centre_and_stacks_vertically() {
        let styles = format!(
            "<styleSheet xmlns=\"{MAIN_NS}\"><cellXfs count=\"3\"><xf numFmtId=\"0\"/>\
             <xf numFmtId=\"0\"><alignment textRotation=\"45\"/></xf>\
             <xf numFmtId=\"0\"><alignment textRotation=\"255\"/></xf></cellXfs></styleSheet>"
        );
        let data = format!(
            "<worksheet xmlns=\"{MAIN_NS}\" xmlns:r=\"{REL_NS}\"><sheetData><row r=\"1\">\
             <c r=\"A1\" s=\"1\" t=\"inlineStr\"><is><t>Hi</t></is></c>\
             <c r=\"B1\" s=\"2\" t=\"inlineStr\"><is><t>AB</t></is></c>\
             </row></sheetData></worksheet>"
        );
        let laid = laid_out(&styled(&data, &styles), Faces::carried()).expect("it renders");
        let texts: Vec<&Text> = laid.pages[0]
            .items
            .iter()
            .filter_map(|item| match item {
                Item::Text(text) => Some(text),
                _ => None,
            })
            .collect();
        let rotated = texts
            .iter()
            .find(|text| text.text == "Hi")
            .expect("rotated run");
        let transform = rotated.geometry.transform.expect("rotation transform");
        assert!(
            (transform.rotation_deg + 45.0).abs() < 0.01,
            "{}",
            transform.rotation_deg
        );
        let stacked: Vec<&Text> = texts
            .iter()
            .copied()
            .filter(|text| text.text == "A" || text.text == "B")
            .collect();
        assert_eq!(stacked.len(), 2, "{texts:?}");
        let centre = |text: &&Text| text.geometry.x_pt + text.width() / 2.0;
        assert!(
            (centre(&stacked[0]) - centre(&stacked[1])).abs() < 0.01,
            "stacked characters share the centre"
        );
        assert!(
            (stacked[0].geometry.baseline_pt - stacked[1].geometry.baseline_pt).abs() > 1.0,
            "stacked characters stand on separate lines"
        );
    }

    #[test]
    fn vertical_alignment_defaults_to_bottom_and_honours_stated_top_and_center() {
        let styles = format!(
            "<styleSheet xmlns=\"{MAIN_NS}\"><cellXfs count=\"3\"><xf numFmtId=\"0\"/>\
             <xf numFmtId=\"0\"><alignment vertical=\"top\"/></xf>\
             <xf numFmtId=\"0\"><alignment vertical=\"center\"/></xf></cellXfs></styleSheet>"
        );
        let data = format!(
            "<worksheet xmlns=\"{MAIN_NS}\" xmlns:r=\"{REL_NS}\"><sheetData>\
             <row r=\"1\" ht=\"30\" customHeight=\"1\">\
             <c r=\"A1\" t=\"inlineStr\"><is><t>X</t></is></c>\
             <c r=\"B1\" s=\"1\" t=\"inlineStr\"><is><t>X</t></is></c>\
             <c r=\"C1\" s=\"2\" t=\"inlineStr\"><is><t>X</t></is></c>\
             </row></sheetData></worksheet>"
        );
        let laid = laid_out(&styled(&data, &styles), Faces::carried()).expect("it renders");
        let mut runs: Vec<&Text> = laid.pages[0]
            .items
            .iter()
            .filter_map(|item| match item {
                Item::Text(text) if text.text == "X" => Some(text),
                _ => None,
            })
            .collect();
        runs.sort_by(|left, right| left.geometry.x_pt.total_cmp(&right.geometry.x_pt));
        assert_eq!(runs.len(), 3, "{runs:?}");
        let metrics = cell_metrics();
        let margin = sheet_canvas().top;
        let top = margin + CELL_INSET_Y_PT + metrics.ascent_pt;
        let center = margin + (30.0 - metrics.text_height_pt) / 2.0 + metrics.ascent_pt;
        let bottom = margin + 30.0 - CELL_INSET_Y_PT - metrics.descent_pt;
        assert!(
            (runs[0].geometry.baseline_pt - bottom).abs() < 0.01,
            "{} vs {bottom}",
            runs[0].geometry.baseline_pt
        );
        assert!(
            (runs[1].geometry.baseline_pt - top).abs() < 0.01,
            "{} vs {top}",
            runs[1].geometry.baseline_pt
        );
        assert!(
            (runs[2].geometry.baseline_pt - center).abs() < 0.01,
            "{} vs {center}",
            runs[2].geometry.baseline_pt
        );
    }

    #[test]
    fn a_cell_s_text_is_inset_from_its_box() {
        let data = format!(
            "<worksheet xmlns=\"{MAIN_NS}\" xmlns:r=\"{REL_NS}\"><sheetData>\
             <row r=\"1\"><c r=\"A1\" t=\"inlineStr\"><is><t>X</t></is></c></row></sheetData></worksheet>"
        );
        let laid = laid_out(&book(&[("Data", &data, None)]), Faces::carried()).expect("it renders");
        let line = lines_of(&laid.pages[0].items).remove(0);
        let margin = sheet_canvas().left;
        assert!(
            (line.x_pt - (margin + CELL_INSET_X_PT)).abs() < 0.01,
            "{}",
            line.x_pt
        );
        assert!(
            (line.y_pt - bottom_baseline(default_row_height())).abs() < 0.01,
            "{}",
            line.y_pt
        );
    }

    #[test]
    fn a_data_bar_is_drawn_across_its_range_fraction() {
        let data = format!(
            "<worksheet xmlns=\"{MAIN_NS}\" xmlns:r=\"{REL_NS}\"><sheetData><row r=\"1\">\
             <c r=\"A1\"><v>0</v></c><c r=\"B1\"><v>50</v></c><c r=\"C1\"><v>100</v></c>\
             </row></sheetData>\
             <conditionalFormatting sqref=\"A1:C1\"><cfRule type=\"dataBar\" priority=\"1\">\
             <cfvo type=\"min\"/><cfvo type=\"max\"/><color rgb=\"FF00AA00\"/></cfRule>\
             </conditionalFormatting></worksheet>"
        );
        let laid = laid_out(&book(&[("Data", &data, None)]), Faces::carried()).expect("it renders");
        let bars = rules(&laid);
        let green = [0.0, f64::from(0xAA) / 255.0, 0.0];
        let inner = default_column_width() - 2.0 * CELL_INSET_X_PT;
        assert!(
            bars.iter()
                .any(|rule| near(rule.colour, green) && (rule.width_pt - inner * 0.5).abs() < 0.05),
            "a half bar: {bars:?}"
        );
        assert!(
            bars.iter()
                .any(|rule| near(rule.colour, green) && (rule.width_pt - inner).abs() < 0.05),
            "a full bar: {bars:?}"
        );
    }

    #[test]
    fn a_colour_scale_fills_the_cell_with_its_interpolated_colour() {
        let data = format!(
            "<worksheet xmlns=\"{MAIN_NS}\" xmlns:r=\"{REL_NS}\"><sheetData><row r=\"1\">\
             <c r=\"A1\"><v>0</v></c><c r=\"B1\"><v>5</v></c><c r=\"C1\"><v>10</v></c>\
             </row></sheetData>\
             <conditionalFormatting sqref=\"A1:C1\"><cfRule type=\"colorScale\" priority=\"1\">\
             <cfvo type=\"min\"/><cfvo type=\"num\" val=\"5\"/><cfvo type=\"max\"/>\
             <color rgb=\"FFFF0000\"/><color rgb=\"FF00FF00\"/><color rgb=\"FF0000FF\"/>\
             </cfRule></conditionalFormatting></worksheet>"
        );
        let laid = laid_out(&book(&[("Data", &data, None)]), Faces::carried()).expect("it renders");
        let fills = rules(&laid);
        assert_eq!(fills.len(), 3, "{fills:?}");
        assert!(
            fills.iter().any(|rule| near(rule.colour, [1.0, 0.0, 0.0])),
            "{fills:?}"
        );
        assert!(
            fills.iter().any(|rule| near(rule.colour, [0.0, 1.0, 0.0])),
            "{fills:?}"
        );
        assert!(
            fills.iter().any(|rule| near(rule.colour, [0.0, 0.0, 1.0])),
            "{fills:?}"
        );
    }

    #[test]
    fn a_higher_priority_conditional_rule_wins_over_a_lower_one() {
        let data = format!(
            "<worksheet xmlns=\"{MAIN_NS}\" xmlns:r=\"{REL_NS}\"><sheetData>\
             <row r=\"1\"><c r=\"A1\"><v>5</v></c></row></sheetData>\
             <conditionalFormatting sqref=\"A1\">\
             <cfRule type=\"colorScale\" priority=\"1\"><cfvo type=\"num\" val=\"0\"/><cfvo type=\"num\" val=\"10\"/>\
             <color rgb=\"FF00FF00\"/><color rgb=\"FF00FF00\"/></cfRule>\
             <cfRule type=\"colorScale\" priority=\"2\"><cfvo type=\"num\" val=\"0\"/><cfvo type=\"num\" val=\"10\"/>\
             <color rgb=\"FFFF0000\"/><color rgb=\"FFFF0000\"/></cfRule>\
             </conditionalFormatting></worksheet>"
        );
        let laid = laid_out(&book(&[("Data", &data, None)]), Faces::carried()).expect("it renders");
        let fills = rules(&laid);
        assert_eq!(fills.len(), 1, "{fills:?}");
        assert!(
            near(fills[0].colour, [0.0, 1.0, 0.0]),
            "{:?}",
            fills[0].colour
        );
    }

    #[test]
    fn an_icon_set_draws_its_glyph_and_names_a_missing_one() {
        let data = format!(
            "<worksheet xmlns=\"{MAIN_NS}\" xmlns:r=\"{REL_NS}\"><sheetData>\
             <row r=\"1\"><c r=\"A1\"><v>10</v></c><c r=\"B1\"><v>1</v></c></row>\
             <row r=\"2\"><c r=\"A2\"><v>50</v></c><c r=\"B2\"><v>2</v></c></row>\
             <row r=\"3\"><c r=\"A3\"><v>90</v></c></row>\
             </sheetData>\
             <conditionalFormatting sqref=\"A1:A3\"><cfRule type=\"iconSet\" priority=\"1\" iconSet=\"3Arrows\">\
             <cfvo type=\"percent\" val=\"0\"/><cfvo type=\"percent\" val=\"33\"/><cfvo type=\"percent\" val=\"67\"/>\
             </cfRule></conditionalFormatting>\
             <conditionalFormatting sqref=\"B1:B2\"><cfRule type=\"iconSet\" priority=\"2\" iconSet=\"5Boxes\">\
             <cfvo type=\"percent\" val=\"0\"/><cfvo type=\"percent\" val=\"50\"/>\
             </cfRule></conditionalFormatting></worksheet>"
        );
        let laid = laid_out(&book(&[("Data", &data, None)]), Faces::carried()).expect("it renders");
        let icons: Vec<&Text> = laid.pages[0]
            .items
            .iter()
            .filter_map(|item| match item {
                Item::Text(text) if matches!(text.text.as_str(), "↑" | "→" | "↓") => {
                    Some(text)
                }
                _ => None,
            })
            .collect();
        assert_eq!(icons.len(), 3, "{icons:?}");
        assert!(
            icons.iter().any(|text| text.text == "↑")
                && icons.iter().any(|text| text.text == "→")
                && icons.iter().any(|text| text.text == "↓"),
            "all three arrow ranks are drawn"
        );
        assert!(
            icons
                .iter()
                .all(|text| text.style.named.latin.as_deref() == Some("DejaVu Sans")),
            "icons use the carried DejaVu Sans face"
        );
        let missing = vocabulary()
            .marks
            .format("render_icon_missing", &[("icon", "5Boxes")]);
        assert!(
            laid.pages[0].report.stated.contains(&missing),
            "{:?}",
            laid.pages[0].report.stated
        );
    }

    #[test]
    fn a_sparkline_draws_its_values_and_names_unreadable_data() {
        let data = format!(
            "<worksheet xmlns=\"{MAIN_NS}\" xmlns:r=\"{REL_NS}\"><sheetData>\
             <row r=\"1\"><c r=\"A1\"><v>1</v></c></row>\
             <row r=\"2\"><c r=\"A2\"><v>4</v></c></row>\
             <row r=\"3\"><c r=\"A3\"><v>2</v></c></row>\
             </sheetData><extLst><ext uri=\"{{05C60535-1F16-4fd2-B633-F4F36F0B64E0}}\" \
             xmlns:x14=\"http://schemas.microsoft.com/office/spreadsheetml/2009/9/main\" \
             xmlns:xm=\"http://schemas.microsoft.com/office/excel/2006/main\">\
             <x14:sparklineGroups><x14:sparklineGroup>\
             <x14:colorSeries rgb=\"FFFF0000\"/><x14:sparklines>\
             <x14:sparkline><xm:f>Data!A1:A3</xm:f><xm:sqref>B1</xm:sqref></x14:sparkline>\
             <x14:sparkline><xm:f>Data!Z90:Z91</xm:f><xm:sqref>C1</xm:sqref></x14:sparkline>\
             </x14:sparklines></x14:sparklineGroup></x14:sparklineGroups></ext></extLst></worksheet>"
        );
        let laid = laid_out(&book(&[("Data", &data, None)]), Faces::carried()).expect("it renders");
        let spark = laid.pages[0].items.iter().any(|item| {
            matches!(item, Item::Shape(shape) if shape.paths.iter().any(|path| {
                path.stroke.as_ref().is_some_and(|stroke| {
                    near(stroke.ink.colour, [1.0, 0.0, 0.0]) && path.segments.len() == 3
                })
            }))
        });
        assert!(spark, "the sparkline is a three-point polyline");
        let unreadable = vocabulary().marks.get("render_sparkline_unreadable");
        assert!(
            laid.pages[0]
                .report
                .stated
                .iter()
                .any(|line| line == unreadable),
            "{:?}",
            laid.pages[0].report.stated
        );
    }

    #[test]
    fn an_unsupported_conditional_format_is_named_on_the_page() {
        let data = format!(
            "<worksheet xmlns=\"{MAIN_NS}\" xmlns:r=\"{REL_NS}\"><sheetData>\
             <row r=\"1\"><c r=\"A1\"><v>3</v></c></row></sheetData>\
             <conditionalFormatting sqref=\"A1:A2\">\
             <cfRule type=\"cellIs\" priority=\"1\" operator=\"greaterThan\"><formula>5</formula></cfRule>\
             <cfRule type=\"expression\" priority=\"2\"><formula>TRUE</formula></cfRule>\
             </conditionalFormatting></worksheet>"
        );
        let laid = laid_out(&book(&[("Data", &data, None)]), Faces::carried()).expect("it renders");
        let cell_is = vocabulary().marks.format(
            "render_conditional_format",
            &[("kind", "cellIs"), ("range", "A1:A2")],
        );
        let expression = vocabulary().marks.format(
            "render_conditional_format",
            &[("kind", "expression"), ("range", "A1:A2")],
        );
        let stated = &laid.pages[0].report.stated;
        assert!(stated.contains(&cell_is), "{stated:?}");
        assert!(stated.contains(&expression), "{stated:?}");
    }

    #[test]
    fn nested_base_conditional_formats_are_named_in_document_order() {
        let data = format!(
            "<worksheet xmlns=\"{MAIN_NS}\" xmlns:r=\"{REL_NS}\"><sheetData>\
             <row r=\"1\"><c r=\"A1\"><v>1</v></c><c r=\"B1\"><v>2</v></c></row></sheetData>\
             <conditionalFormatting sqref=\"A1\">\
             <conditionalFormatting sqref=\"B1\">\
             <cfRule type=\"cellIs\" priority=\"2\"><formula>5</formula></cfRule>\
             </conditionalFormatting>\
             <cfRule type=\"expression\" priority=\"1\"><formula>TRUE</formula></cfRule>\
             </conditionalFormatting></worksheet>"
        );
        let laid = laid_out(&book(&[("Data", &data, None)]), Faces::carried()).expect("it renders");
        let cell_is = vocabulary().marks.format(
            "render_conditional_format",
            &[("kind", "cellIs"), ("range", "B1")],
        );
        let expression = vocabulary().marks.format(
            "render_conditional_format",
            &[("kind", "expression"), ("range", "A1")],
        );
        let stated = &laid.pages[0].report.stated;
        let inner = stated.iter().position(|line| line == &cell_is);
        let outer = stated.iter().position(|line| line == &expression);
        assert!(
            inner.is_some() && outer.is_some() && inner < outer,
            "{stated:?}"
        );
    }

    #[test]
    fn a_self_closing_base_rule_takes_its_document_order() {
        let data = format!(
            "<worksheet xmlns=\"{MAIN_NS}\" xmlns:r=\"{REL_NS}\"><sheetData>\
             <row r=\"1\"><c r=\"A1\"><v>1</v></c><c r=\"B1\"><v>2</v></c></row></sheetData>\
             <conditionalFormatting sqref=\"A1\">\
             <conditionalFormatting sqref=\"B1\">\
             <cfRule type=\"cellIs\" priority=\"2\"/>\
             </conditionalFormatting>\
             <cfRule type=\"expression\" priority=\"1\"/>\
             </conditionalFormatting></worksheet>"
        );
        let laid = laid_out(&book(&[("Data", &data, None)]), Faces::carried()).expect("it renders");
        let cell_is = vocabulary().marks.format(
            "render_conditional_format",
            &[("kind", "cellIs"), ("range", "B1")],
        );
        let expression = vocabulary().marks.format(
            "render_conditional_format",
            &[("kind", "expression"), ("range", "A1")],
        );
        let stated = &laid.pages[0].report.stated;
        let inner = stated.iter().position(|line| line == &cell_is);
        let outer = stated.iter().position(|line| line == &expression);
        assert!(
            inner.is_some() && outer.is_some() && inner < outer,
            "{stated:?}"
        );
    }

    #[test]
    fn an_unsupported_conditional_format_is_named_only_on_a_page_it_intersects() {
        let data = format!(
            "<worksheet xmlns=\"{MAIN_NS}\" xmlns:r=\"{REL_NS}\"><sheetData>\
             <row r=\"1\"><c r=\"I1\"><v>4</v></c></row>\
             <row r=\"9\"><c r=\"A9\"><v>3</v></c></row></sheetData>\
             <conditionalFormatting sqref=\"A9:A9\">\
             <cfRule type=\"cellIs\" priority=\"1\"><formula>5</formula></cfRule>\
             </conditionalFormatting>\
             <colBreaks count=\"1\"><brk id=\"8\" max=\"1048575\"/></colBreaks></worksheet>"
        );
        let laid = laid_out(&book(&[("Data", &data, None)]), Faces::carried()).expect("it renders");
        let named = vocabulary().marks.format(
            "render_conditional_format",
            &[("kind", "cellIs"), ("range", "A9:A9")],
        );
        assert!(
            laid.pages.len() >= 2,
            "the column break makes a second page"
        );
        assert!(laid.pages[0].report.stated.contains(&named));
        assert!(!laid.pages[1].report.stated.contains(&named));
    }
    #[test]
    fn an_unsupported_conditional_format_beyond_the_present_cells_is_named() {
        let data = format!(
            "<worksheet xmlns=\"{MAIN_NS}\" xmlns:r=\"{REL_NS}\"><dimension ref=\"A1:Z100\"/><sheetData>\
             <row r=\"1\"><c r=\"A1\"><v>4</v></c></row></sheetData>\
             <conditionalFormatting sqref=\"Z100\">\
             <cfRule type=\"cellIs\" priority=\"1\"><formula>5</formula></cfRule>\
             </conditionalFormatting></worksheet>"
        );
        let laid = laid_out(&book(&[("Data", &data, None)]), Faces::carried()).expect("it renders");
        let named = vocabulary().marks.format(
            "render_conditional_format",
            &[("kind", "cellIs"), ("range", "Z100")],
        );
        assert!(laid.pages[0].report.stated.contains(&named));
    }
    #[test]
    fn extended_x14_rules_are_drawn_or_named_like_base_ones() {
        let data = format!(
            "<worksheet xmlns=\"{MAIN_NS}\" xmlns:r=\"{REL_NS}\" \
             xmlns:x14=\"http://schemas.microsoft.com/office/spreadsheetml/2009/9/main\" \
             xmlns:xm=\"http://schemas.microsoft.com/office/excel/2006/main\"><sheetData>\
             <row r=\"1\"><c r=\"A1\"><v>10</v></c><c r=\"B1\"><v>90</v></c></row>\
             </sheetData><extLst><ext uri=\"{{78C0D931-6437-407d-A8EE-F0AAD7539E65}}\">\
             <x14:conditionalFormattings>\
             <x14:conditionalFormatting><x14:cfRule type=\"iconSet\" priority=\"1\">\
             <x14:iconSet iconSet=\"3Stars\"><x14:cfvo type=\"percent\"><xm:f>0</xm:f></x14:cfvo>\
             <x14:cfvo type=\"percent\"><xm:f>33</xm:f></x14:cfvo>\
             <x14:cfvo type=\"percent\"><xm:f>67</xm:f></x14:cfvo></x14:iconSet></x14:cfRule>\
             <xm:sqref>A1</xm:sqref></x14:conditionalFormatting>\
             <x14:conditionalFormatting><x14:cfRule type=\"cellIs\" priority=\"2\">\
             <xm:f>5</xm:f></x14:cfRule><xm:sqref>B1</xm:sqref></x14:conditionalFormatting>\
             </x14:conditionalFormattings></ext></extLst></worksheet>"
        );
        let laid = laid_out(&book(&[("Data", &data, None)]), Faces::carried()).expect("it renders");
        assert!(
            laid.pages[0].items.iter().any(|item| {
                matches!(item, Item::Text(text) if matches!(text.text.as_str(), "★☆☆" | "★★☆" | "★★★"))
            }),
            "the extended icon set draws a star glyph"
        );
        let named = vocabulary().marks.format(
            "render_conditional_format",
            &[("kind", "cellIs"), ("range", "B1")],
        );
        assert!(
            laid.pages[0].report.stated.contains(&named),
            "{:?}",
            laid.pages[0].report.stated
        );
    }

    #[test]
    fn nested_extended_conditional_containers_draw_and_name_their_rules() {
        let data = format!(
            "<worksheet xmlns=\"{MAIN_NS}\" xmlns:r=\"{REL_NS}\" \
             xmlns:x14=\"http://schemas.microsoft.com/office/spreadsheetml/2009/9/main\" \
             xmlns:xm=\"http://schemas.microsoft.com/office/excel/2006/main\"><sheetData>\
             <row r=\"1\"><c r=\"A1\"><v>10</v></c><c r=\"B1\"><v>90</v></c></row>\
             </sheetData><extLst><ext uri=\"{{78C0D931-6437-407d-A8EE-F0AAD7539E65}}\">\
             <x14:conditionalFormattings sqref=\"B1\">\
             <x14:conditionalFormattings sqref=\"A1\">\
             <x14:conditionalFormatting><x14:cfRule type=\"iconSet\" priority=\"1\">\
             <x14:iconSet iconSet=\"3Stars\"><x14:cfvo type=\"percent\"><xm:f>0</xm:f></x14:cfvo>\
             <x14:cfvo type=\"percent\"><xm:f>33</xm:f></x14:cfvo>\
             <x14:cfvo type=\"percent\"><xm:f>67</xm:f></x14:cfvo></x14:iconSet></x14:cfRule>\
             </x14:conditionalFormatting></x14:conditionalFormattings>\
             <x14:conditionalFormatting><x14:cfRule type=\"cellIs\" priority=\"2\">\
             <xm:f>5</xm:f></x14:cfRule></x14:conditionalFormatting>\
             </x14:conditionalFormattings></ext></extLst></worksheet>"
        );
        let laid = laid_out(&book(&[("Data", &data, None)]), Faces::carried()).expect("it renders");
        assert!(
            laid.pages[0].items.iter().any(|item| {
                matches!(item, Item::Text(text) if matches!(text.text.as_str(), "★☆☆" | "★★☆" | "★★★"))
            }),
            "the nested extended icon set draws a star glyph"
        );
        let named = vocabulary().marks.format(
            "render_conditional_format",
            &[("kind", "cellIs"), ("range", "B1")],
        );
        assert!(
            laid.pages[0].report.stated.contains(&named),
            "{:?}",
            laid.pages[0].report.stated
        );
    }

    #[test]
    fn extended_rules_keep_their_own_children_for_deduplication() {
        let xml = r#"<worksheet xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main" xmlns:x14="http://schemas.microsoft.com/office/spreadsheetml/2009/9/main" xmlns:xm="http://schemas.microsoft.com/office/excel/2006/main"><extLst><ext uri="x"><x14:conditionalFormattings><x14:conditionalFormatting sqref="A1"><x14:cfRule type="expression" priority="1"><xm:f>1</xm:f></x14:cfRule><x14:cfRule type="expression" priority="2"><xm:f>2</xm:f></x14:cfRule></x14:conditionalFormatting></x14:conditionalFormattings></ext></extLst></worksheet>"#;
        let mut reader = Reader::from_reader(xml.as_bytes());
        let mut buffer = Vec::new();
        let mut scopes = Scopes::new();
        let mut ext_walk = ExtWalk::default();
        let mut walk = ExtendedConditionalWalk::default();
        let mut sequence = 0u64;
        loop {
            let event = match step(&mut reader, &mut buffer) {
                Step::Event(event) => event,
                Step::LostChunk => {
                    buffer.clear();
                    continue;
                }
                _ => break,
            };
            if scopes.advance(&event).is_err() {
                break;
            }
            match &event {
                Event::Start(element) => {
                    let role = ext_walk.enter(
                        walk_namespace_uri(&scopes, element.name().as_ref()),
                        element.local_name().as_ref(),
                        false,
                    );
                    walk.start(&scopes, element, false, role, &mut sequence);
                }
                Event::Empty(element) => {
                    let role = ext_walk.enter(
                        walk_namespace_uri(&scopes, element.name().as_ref()),
                        element.local_name().as_ref(),
                        true,
                    );
                    walk.start(&scopes, element, true, role, &mut sequence);
                }
                Event::Text(text) => walk.text(&text.xml10_content()),
                Event::GeneralRef(reference) => walk.reference(reference),
                Event::End(end) => {
                    let role = ext_walk.leave();
                    walk.end(&scopes, end, role);
                }
                Event::Eof => break,
                _ => {}
            }
            buffer.clear();
        }
        let mut formulas: Vec<&str> = walk
            .output
            .iter()
            .flat_map(|format| format.rules.iter())
            .map(|rule| rule.canonical.formulas[0].as_str())
            .collect();
        formulas.sort_unstable();
        assert_eq!(formulas, ["1", "2"]);
    }

    #[test]
    fn extended_rules_outside_the_extension_chain_are_not_drawn_or_named() {
        let data = format!(
            "<worksheet xmlns=\"{MAIN_NS}\" xmlns:r=\"{REL_NS}\" \
             xmlns:x14=\"http://schemas.microsoft.com/office/spreadsheetml/2009/9/main\" \
             xmlns:xm=\"http://schemas.microsoft.com/office/excel/2006/main\"><sheetData>\
             <row r=\"1\"><c r=\"A1\"><v>10</v></c><c r=\"B1\"><v>90</v></c></row>\
             </sheetData>\
             <x14:conditionalFormattings><x14:conditionalFormatting sqref=\"A1\">\
             <x14:cfRule type=\"cellIs\"><xm:f>5</xm:f></x14:cfRule>\
             </x14:conditionalFormatting></x14:conditionalFormattings>\
             <extLst><ext uri=\"x\"><x14:conditionalFormattings><x14:conditionalFormatting sqref=\"B1\">\
             <wrap><x14:cfRule type=\"cellIs\"><xm:f>5</xm:f></x14:cfRule></wrap>\
             </x14:conditionalFormatting></x14:conditionalFormattings></ext></extLst></worksheet>"
        );
        let laid = laid_out(&book(&[("Data", &data, None)]), Faces::carried()).expect("it renders");
        let stated = &laid.pages[0].report.stated;
        assert!(
            !stated.iter().any(|line| line.contains("cellIs")),
            "{stated:?}"
        );
    }

    #[test]
    fn base_rules_inside_the_extension_list_are_not_drawn_or_named() {
        let data = format!(
            "<worksheet xmlns=\"{MAIN_NS}\" xmlns:r=\"{REL_NS}\" \
             xmlns:x14=\"http://schemas.microsoft.com/office/spreadsheetml/2009/9/main\" \
             xmlns:xm=\"http://schemas.microsoft.com/office/excel/2006/main\"><sheetData>\
             <row r=\"1\"><c r=\"A1\"><v>10</v></c></row></sheetData>\
             <extLst><ext uri=\"x\"><conditionalFormatting sqref=\"A1\">\
             <cfRule type=\"cellIs\" priority=\"1\"><formula>5</formula></cfRule>\
             </conditionalFormatting></ext></extLst></worksheet>"
        );
        let laid = laid_out(&book(&[("Data", &data, None)]), Faces::carried()).expect("it renders");
        let stated = &laid.pages[0].report.stated;
        assert!(
            !stated.iter().any(|line| line.contains("cellIs")),
            "{stated:?}"
        );
    }

    #[test]
    fn extreme_finite_values_do_not_make_geometry_or_colour_non_finite() {
        let max = f64::MAX;
        assert!(
            mix_colour([max; 3], [-max; 3], 0.5)
                .iter()
                .all(|channel| channel.is_finite())
        );
        let scaled = scale_colour(&[-max, max], &[[0.0; 3], [1.0; 3]], 0.0);
        assert!(scaled.is_some_and(|colour| colour.iter().all(|channel| channel.is_finite())));
        let percent = Cfvo {
            kind: "percent".to_string(),
            val: Some(max),
        };
        assert!(cf_threshold(&percent, -max, max, &[]).is_none());
        assert!(percentile(&[-max, max], 50.0).is_finite());
        assert!(sparkline_y(0.0, 10.0, -max, max, max).is_finite());
    }

    #[test]
    fn a_merged_range_paints_only_its_anchors_fill() {
        let styles = format!(
            "<styleSheet xmlns=\"{MAIN_NS}\">\
             <fills count=\"3\"><fill><patternFill patternType=\"none\"/></fill>\
             <fill><patternFill patternType=\"solid\"><fgColor rgb=\"FFFF0000\"/></patternFill></fill>\
             <fill><patternFill patternType=\"solid\"><fgColor rgb=\"FF0000FF\"/></patternFill></fill></fills>\
             <cellXfs count=\"3\"><xf numFmtId=\"0\" fillId=\"0\"/>\
             <xf numFmtId=\"0\" fillId=\"1\"/><xf numFmtId=\"0\" fillId=\"2\"/></cellXfs></styleSheet>"
        );
        let data = format!(
            "<worksheet xmlns=\"{MAIN_NS}\" xmlns:r=\"{REL_NS}\"><sheetData><row r=\"1\">\
             <c r=\"A1\" s=\"1\" t=\"inlineStr\"><is><t>Anchor</t></is></c>\
             <c r=\"B1\" s=\"2\" t=\"inlineStr\"><is><t>Covered</t></is></c>\
             </row></sheetData><mergeCells count=\"1\"><mergeCell ref=\"A1:B1\"/></mergeCells></worksheet>"
        );
        let laid = laid_out(&styled(&data, &styles), Faces::carried()).expect("it renders");
        let rules = rules(&laid);
        let red = page::colour(Some("FF0000")).unwrap();
        let blue = page::colour(Some("0000FF")).unwrap();
        assert!(
            rules.iter().any(|rule| near(rule.colour, red)),
            "the anchor's fill is drawn"
        );
        assert!(
            rules.iter().all(|rule| !near(rule.colour, blue)),
            "the covered cell's fill is not drawn: {rules:?}"
        );
    }

    #[test]
    fn a_distributed_cell_spreads_its_lines_top_to_bottom() {
        let styles = format!(
            "<styleSheet xmlns=\"{MAIN_NS}\"><cellXfs count=\"2\"><xf numFmtId=\"0\"/>\
             <xf numFmtId=\"0\"><alignment vertical=\"distributed\" wrapText=\"1\"/></xf></cellXfs></styleSheet>"
        );
        let data = format!(
            "<worksheet xmlns=\"{MAIN_NS}\" xmlns:r=\"{REL_NS}\">\
             <cols><col min=\"1\" max=\"1\" width=\"10\" customWidth=\"1\"/></cols>\
             <sheetData><row r=\"1\" ht=\"40\" customHeight=\"1\">\
             <c r=\"A1\" s=\"1\" t=\"inlineStr\"><is><t>alpha beta gamma delta</t></is></c>\
             </row></sheetData></worksheet>"
        );
        let laid = laid_out(&styled(&data, &styles), Faces::carried()).expect("it renders");
        let lines = lines_of(&laid.pages[0].items);
        assert!(lines.len() >= 2, "the cell wraps: {lines:?}");
        let gap = lines[1].y_pt - lines[0].y_pt;
        assert!(
            gap > cell_metrics().text_height_pt + 1.0,
            "the distributed lines are spread apart: {gap} vs {:?}",
            cell_metrics().text_height_pt
        );
    }

    #[test]
    fn a_spent_probe_budget_marks_the_truncated_merge_and_conditional_ranges() {
        let mut merged = HashMap::new();
        merged.insert((0, 0), (1, 0));
        let mut cells = HashMap::new();
        cells.insert(
            0,
            vec![Cell {
                row: 0,
                column: 1,
                text: "x".to_string(),
                numeric: false,
                number: None,
                style: Style::Index(0),
            }],
        );
        let conditional = vec![ConditionalFormat {
            sqref: "A1".to_string(),
            ranges: vec![Merge {
                first: (0, 0),
                last: (0, 0),
            }],
            rules: vec![CfRule {
                kind: "dataBar".to_string(),
                priority: 1,
                ..CfRule::default()
            }],
        }];
        let sheet = Worksheet {
            geometry: Canvas::default(),
            scale: 1.0,
            fit: (None, None),
            fit_to_page: false,
            page_order: PageOrder::DownThenOver,
            black_and_white: false,
            draft: false,
            unhonoured_print_options: 0,
            print_headings: false,
            horizontal_centered: false,
            vertical_centered: false,
            print_areas: Vec::new(),
            print_titles: PrintTitles::default(),
            header_footer: HeaderFooter::default(),
            use_first_page_number: false,
            first_page_number: None,
            columns: Vec::new(),
            column_of: Vec::new(),
            rows: HashMap::new(),
            cells,
            merges: vec![Merge {
                first: (0, 0),
                last: (1, 0),
            }],
            merged,
            row_breaks: Vec::new(),
            col_breaks: Vec::new(),
            gridlines: false,
            default_row_height: 15.0,
            default_column_width: 64.0,
            max_row: 0,
            max_column: 1,
            conditional,
            sparklines: Vec::new(),
            formulas: 0,
            cached: 0,
            probes: std::cell::Cell::new(1),
            merges_truncated: std::cell::Cell::new(false),
            conditional_truncated: std::cell::Cell::new(false),
            stated: Vec::new(),
            comments: HashMap::new(),
        };
        assert!(sheet.merge_at(1, 0).is_none());
        assert!(!sheet.merges_truncated.get(), "the one probe was spent");
        assert!(sheet.merge_at(1, 0).is_none());
        assert!(
            sheet.merges_truncated.get(),
            "the second merge check marks the truncation"
        );
        sheet.conditional_truncated.set(false);
        let data = sheet.conditional_data(&Styles::default(), &paint::ThemeScheme::default());
        assert!(
            sheet.conditional_truncated.get(),
            "a conditional membership check with no probe left marks the truncation"
        );
        assert!(data.membership.is_empty());
    }

    #[test]
    fn an_unreadable_sparkline_location_is_named_once() {
        let data = format!(
            "<worksheet xmlns=\"{MAIN_NS}\" xmlns:r=\"{REL_NS}\"><sheetData>\
             <row r=\"1\"><c r=\"A1\"><v>1</v></c><c r=\"B1\"><v>2</v></c></row>\
             </sheetData><colBreaks count=\"1\"><brk id=\"1\" max=\"1048575\"/></colBreaks>\
             <extLst><ext uri=\"{{05C60535-1F16-4fd2-B633-F4F36F0B64E0}}\" \
             xmlns:x14=\"http://schemas.microsoft.com/office/spreadsheetml/2009/9/main\" \
             xmlns:xm=\"http://schemas.microsoft.com/office/excel/2006/main\">\
             <x14:sparklineGroups><x14:sparklineGroup><x14:sparklines>\
             <x14:sparkline><xm:f>Data!A1:A1</xm:f></x14:sparkline>\
             </x14:sparklines></x14:sparklineGroup></x14:sparklineGroups></ext></extLst></worksheet>"
        );
        let laid = laid_out(&book(&[("Data", &data, None)]), Faces::carried()).expect("it renders");
        assert!(
            laid.pages.len() >= 2,
            "the column break makes a second page"
        );
        let unreadable = vocabulary().marks.get("render_sparkline_unreadable");
        assert!(
            laid.pages[0]
                .report
                .stated
                .iter()
                .any(|line| line == unreadable),
            "{:?}",
            laid.pages[0].report.stated
        );
        assert!(
            laid.pages[1]
                .report
                .stated
                .iter()
                .all(|line| line != unreadable),
            "the loss is not repeated on the next page: {:?}",
            laid.pages[1].report.stated
        );
    }

    #[test]
    fn a_comment_draws_its_indicator_and_names_its_text() {
        let mut parts = book(&[(
            "Data",
            &sheet(&format!(
                "<row r=\"1\">{}{}</row><row r=\"2\" hidden=\"1\">{}</row>",
                cell("A1", "Value"),
                cell("C1", "Outside"),
                cell("B2", "Hidden")
            )),
            None,
        )]);
        parts[0].1 = format!(
            "<workbook xmlns=\"{MAIN_NS}\" xmlns:r=\"{REL_NS}\"><sheets>\
             <sheet name=\"Data\" sheetId=\"1\" r:id=\"rId1\"/></sheets>\
             <definedNames><definedName name=\"_xlnm.Print_Area\" localSheetId=\"0\">\
             Data!$A$1:$B$2</definedName></definedNames></workbook>"
        )
        .into_bytes();
        parts.push((
            "xl/worksheets/_rels/sheet1.xml.rels".to_owned(),
            format!(
                "<Relationships xmlns=\"http://schemas.openxmlformats.org/package/2006/relationships\">\
                 <Relationship Id=\"rId1\" Type=\"{base}/comments\" Target=\"../comments1.xml\"/></Relationships>",
                base = "http://schemas.openxmlformats.org/officeDocument/2006/relationships"
            )
            .into_bytes(),
        ));
        parts.push((
            "xl/comments1.xml".to_owned(),
            format!(
                "<comments xmlns=\"{MAIN_NS}\"><commentList><comment ref=\"A1\"><text>Needs a citation</text></comment><comment ref=\"B2\"><text>On a hidden row</text></comment><comment ref=\"C1\"><text>Outside the print area</text></comment><comment ref=\"C9\"><text>Past the used range</text></comment></commentList></comments>"
            )
            .into_bytes(),
        ));
        let laid = laid_out(&parts, Faces::carried()).expect("it renders");
        let page = &laid.pages[0];
        assert!(
            page.report
                .notes
                .iter()
                .any(|line| line == "comment not drawn: Needs a citation"),
            "{:?}",
            page.report.notes
        );
        for hidden in [
            "On a hidden row",
            "Outside the print area",
            "Past the used range",
        ] {
            assert!(
                page.report
                    .notes
                    .iter()
                    .any(|line| line == &format!("comment not drawn: {hidden}")),
                "a comment on a cell the sheet does not draw is still named: {:?}",
                page.report.notes
            );
        }
        let indicators = page
            .items
            .iter()
            .filter(|item| {
                matches!(
                    item,
                    Item::Shape(shape)
                        if shape.paths.first().is_some_and(|path| matches!(
                            &path.fill,
                            page::Fill::Solid(ink) if near(ink.colour, [1.0, 0.0, 0.0])
                        ))
                )
            })
            .count();
        assert_eq!(indicators, 1, "only the drawn cell shows the indicator");
    }

    #[test]
    fn an_alternate_with_several_choices_and_no_fallback_keeps_later_anchors() {
        let xml = drawing_part(
            "<twoCellAnchor><from><col>0</col><colOff>0</colOff><row>1</row><rowOff>0</rowOff></from>\
             <mc:AlternateContent><mc:Choice Requires=\"a14\"><a:blip r:embed=\"rId1\"/></mc:Choice>\
             <mc:Choice Requires=\"a15\"><a:blip r:embed=\"rId2\"/></mc:Choice></mc:AlternateContent>\
             </twoCellAnchor>\
             <twoCellAnchor><from><col>3</col><colOff>0</colOff><row>1</row><rowOff>0</rowOff></from></twoCellAnchor>",
        );
        let parts: Vec<(String, Vec<u8>)> = Vec::new();
        let package = Package::new(&parts);
        let rels = BTreeMap::new();
        let theme = paint::ThemeScheme::default();
        let map = BTreeMap::new();
        let context = paint::Context::plain(&theme, &map);
        let (anchors, fault) = anchors(
            xml.as_bytes(),
            &package,
            &rels,
            &context,
            Faces::carried(),
            &SheetMetrics::default(),
        );
        assert!(fault.is_none());
        assert_eq!(anchors.len(), 2);
        assert_eq!(anchors[1].first_column, 3);
    }

    #[test]
    fn a_streaming_still_choice_falls_through_to_a_drawable_fallback() {
        let xml = drawing_part(
            "<twoCellAnchor><from><col>0</col><colOff>0</colOff><row>0</row><rowOff>0</rowOff></from>\
             <to><col>1</col><colOff>0</colOff><row>1</row><rowOff>0</rowOff></to>\
             <mc:AlternateContent><mc:Choice Requires=\"p14\"><pic><nvPicPr><cNvPr id=\"1\"/>\
             <nvPr><aink:ink r:embed=\"rId1\"/></nvPr></nvPicPr></pic></mc:Choice>\
             <mc:Fallback><sp><spPr><a:solidFill><a:srgbClr val=\"00FF00\"/>\
             </a:solidFill></spPr></sp></mc:Fallback>\
             </mc:AlternateContent></twoCellAnchor>",
        );
        let parts: Vec<(String, Vec<u8>)> = Vec::new();
        let package = Package::new(&parts);
        let rels = BTreeMap::new();
        let theme = paint::ThemeScheme::default();
        let map = BTreeMap::new();
        let context = paint::Context::plain(&theme, &map);
        let (anchors, fault) = anchors(
            xml.as_bytes(),
            &package,
            &rels,
            &context,
            Faces::carried(),
            &SheetMetrics::default(),
        );
        assert!(fault.is_none());
        assert_eq!(anchors.len(), 1);
        assert!(!anchors[0].ink, "the fallback shape is the drawable branch");
    }

    #[test]
    fn a_streaming_still_choice_takes_a_drawable_fallback_picture() {
        let xml = drawing_part(
            "<twoCellAnchor><from><col>0</col><colOff>0</colOff><row>0</row><rowOff>0</rowOff></from>\
             <to><col>1</col><colOff>0</colOff><row>1</row><rowOff>0</rowOff></to>\
             <mc:AlternateContent><mc:Choice Requires=\"p14\"><pic><nvPicPr><cNvPr id=\"1\"/>\
             <nvPr><aink:ink r:embed=\"rId1\"/></nvPr></nvPicPr></pic></mc:Choice>\
             <mc:Fallback><pic><blipFill><a:blip r:embed=\"rId2\"/></blipFill></pic></mc:Fallback>\
             </mc:AlternateContent></twoCellAnchor>",
        );
        let parts = vec![(
            "xl/media/image1.png".to_string(),
            crate::test_support::build::png(),
        )];
        let package = Package::new(&parts);
        let rels = BTreeMap::from([
            ("rId1".to_string(), "xl/ink/ink1.xml".to_string()),
            ("rId2".to_string(), "xl/media/image1.png".to_string()),
        ]);
        let theme = paint::ThemeScheme::default();
        let map = BTreeMap::new();
        let context = paint::Context::plain(&theme, &map);
        let (anchors, fault) = anchors(
            xml.as_bytes(),
            &package,
            &rels,
            &context,
            Faces::carried(),
            &SheetMetrics::default(),
        );
        assert!(fault.is_none());
        assert_eq!(anchors.len(), 1);
        assert!(anchors[0].ink);
        assert_eq!(anchors[0].embed.as_deref(), Some("rId2"));
        let (root, _) = crate::render::xml::tree(xml.as_bytes()).expect("a drawing tree");
        let planned = planned_anchors(
            &root,
            &package,
            &rels,
            &context,
            Faces::carried(),
            &SheetMetrics::default(),
        );
        assert_eq!(planned.len(), 1);
        assert_eq!(planned[0].anchor.ink, anchors[0].ink);
        assert_eq!(planned[0].anchor.embed, anchors[0].embed);
    }

    #[test]
    fn a_streaming_still_choice_matches_the_tree_for_a_nested_fallback_picture() {
        let xml = drawing_part(
            "<twoCellAnchor><from><col>0</col><colOff>0</colOff><row>0</row><rowOff>0</rowOff></from>\
             <to><col>1</col><colOff>0</colOff><row>1</row><rowOff>0</rowOff></to>\
             <mc:AlternateContent><mc:Choice Requires=\"p14\"><pic><nvPicPr><cNvPr id=\"1\"/>\
             <nvPr><aink:ink r:embed=\"rId1\"/></nvPr></nvPicPr></pic></mc:Choice>\
             <mc:Fallback><mc:AlternateContent><mc:Choice Requires=\"a14\">\
             <pic><blipFill><a:blip r:embed=\"rId2\"/></blipFill></pic></mc:Choice>\
             <mc:Fallback><sp><spPr/></sp></mc:Fallback></mc:AlternateContent></mc:Fallback>\
             </mc:AlternateContent></twoCellAnchor>",
        );
        let parts = vec![(
            "xl/media/image1.png".to_string(),
            crate::test_support::build::png(),
        )];
        let package = Package::new(&parts);
        let rels = BTreeMap::from([
            ("rId1".to_string(), "xl/ink/ink1.xml".to_string()),
            ("rId2".to_string(), "xl/media/image1.png".to_string()),
        ]);
        let theme = paint::ThemeScheme::default();
        let map = BTreeMap::new();
        let context = paint::Context::plain(&theme, &map);
        let (anchors, fault) = anchors(
            xml.as_bytes(),
            &package,
            &rels,
            &context,
            Faces::carried(),
            &SheetMetrics::default(),
        );
        assert!(fault.is_none());
        assert_eq!(anchors.len(), 1);
        assert!(!anchors[0].ink, "the fallback picture branch is chosen");
        assert_eq!(anchors[0].embed.as_deref(), Some("rId2"));
        let (root, _) = crate::render::xml::tree(xml.as_bytes()).expect("a drawing tree");
        let planned = planned_anchors(
            &root,
            &package,
            &rels,
            &context,
            Faces::carried(),
            &SheetMetrics::default(),
        );
        assert_eq!(planned.len(), 1);
        assert_eq!(planned[0].anchor.ink, anchors[0].ink);
        assert_eq!(planned[0].anchor.embed, anchors[0].embed);
    }

    #[test]
    fn a_tree_branch_without_an_anchor_extent_takes_the_fallback() {
        let xml = drawing_part(
            "<twoCellAnchor><mc:AlternateContent><mc:Choice Requires=\"a14\">\
             <pic><blipFill><a:blip r:embed=\"rId1\"/></blipFill></pic></mc:Choice>\
             <mc:Fallback><pic><blipFill><a:blip r:embed=\"rId2\"/></blipFill></pic></mc:Fallback>\
             </mc:AlternateContent></twoCellAnchor>",
        );
        let parts = vec![
            (
                "xl/media/image1.png".to_string(),
                crate::test_support::build::png(),
            ),
            (
                "xl/media/image2.png".to_string(),
                crate::test_support::build::png(),
            ),
        ];
        let package = Package::new(&parts);
        let rels = BTreeMap::from([
            ("rId1".to_string(), "xl/media/image1.png".to_string()),
            ("rId2".to_string(), "xl/media/image2.png".to_string()),
        ]);
        let theme = paint::ThemeScheme::default();
        let map = BTreeMap::new();
        let context = paint::Context::plain(&theme, &map);
        let (root, _) = crate::render::xml::tree(xml.as_bytes()).expect("a drawing tree");
        let planned = planned_anchors(
            &root,
            &package,
            &rels,
            &context,
            Faces::carried(),
            &SheetMetrics::default(),
        );
        assert_eq!(planned.len(), 1);
        assert_eq!(planned[0].anchor.embed.as_deref(), Some("rId2"));
    }

    #[test]
    fn a_streaming_still_markup_choice_is_understood() {
        let xml = drawing_part(
            "<twoCellAnchor><from><col>0</col><colOff>0</colOff><row>0</row><rowOff>0</rowOff></from>\
             <to><col>1</col><colOff>0</colOff><row>1</row><rowOff>0</rowOff></to>\
             <mc:AlternateContent><mc:Choice Requires=\"p14\"><pic><nvPicPr><cNvPr id=\"1\"/>\
             <nvPr><aink:ink r:embed=\"rId1\"/></nvPr></nvPicPr></pic></mc:Choice>\
             <mc:Fallback><pic><blipFill><a:blip r:embed=\"rId2\"/></blipFill></pic></mc:Fallback>\
             </mc:AlternateContent></twoCellAnchor>",
        );
        let parts: Vec<(String, Vec<u8>)> = Vec::new();
        let package = Package::new(&parts);
        let rels = BTreeMap::new();
        let theme = paint::ThemeScheme::default();
        let map = BTreeMap::new();
        let context = paint::Context::plain(&theme, &map);
        let (anchors, fault) = anchors(
            xml.as_bytes(),
            &package,
            &rels,
            &context,
            Faces::carried(),
            &SheetMetrics::default(),
        );
        assert!(fault.is_none());
        assert_eq!(anchors.len(), 1);
        assert!(anchors[0].ink);
        assert_eq!(anchors[0].ink_part.as_deref(), Some("rId1"));
        assert_eq!(anchors[0].embed.as_deref(), Some("rId2"));
    }

    #[test]
    fn a_rejected_last_choice_with_no_fallback_is_kept() {
        let xml = drawing_part(
            "<twoCellAnchor><mc:AlternateContent><mc:Choice Requires=\"a14\">\
             <from><col>4</col><colOff>0</colOff><row>2</row><rowOff>0</rowOff></from>\
             </mc:Choice></mc:AlternateContent></twoCellAnchor>",
        );
        let parts: Vec<(String, Vec<u8>)> = Vec::new();
        let package = Package::new(&parts);
        let rels = BTreeMap::new();
        let theme = paint::ThemeScheme::default();
        let map = BTreeMap::new();
        let context = paint::Context::plain(&theme, &map);
        let (anchors, fault) = anchors(
            xml.as_bytes(),
            &package,
            &rels,
            &context,
            Faces::carried(),
            &SheetMetrics::default(),
        );
        assert!(fault.is_none());
        assert_eq!(anchors.len(), 1);
        assert_eq!(anchors[0].first_column, 4);
        assert_eq!(anchors[0].first_row, 2);
    }

    #[test]
    fn a_chart_branch_whose_part_is_not_drawable_takes_the_fallback() {
        let data = sheet(&format!("<row r=\"1\">{}</row>", cell("A1", "Hello")));
        let mut parts = book(&[("Data", &data, None)]);
        drawing(
            &mut parts,
            &format!(
                "<Relationship Id=\"rId1\" Type=\"{CHART_REL}\" Target=\"../charts/chart1.xml\"/>\
                 <Relationship Id=\"rId2\" Type=\"{REL_NS}/image\" Target=\"../media/image1.png\"/>"
            ),
            false,
        );
        parts.push((
            "xl/drawings/drawing1.xml".to_string(),
            anchored(&format!(
                "{ANCHOR_BOX}<mc:AlternateContent><mc:Choice Requires=\"c14\">\
                 <graphicFrame><a:graphic><a:graphicData \
                 uri=\"http://schemas.openxmlformats.org/drawingml/2006/chart\">\
                 <c:chart r:id=\"rId1\"/></a:graphicData></a:graphic></graphicFrame></mc:Choice>\
                 <mc:Fallback><pic><blipFill><a:blip r:embed=\"rId2\"/></blipFill></pic></mc:Fallback>\
                 </mc:AlternateContent>"
            )),
        ));
        parts.push((
            "xl/media/image1.png".to_string(),
            crate::test_support::build::png(),
        ));
        let laid = laid_out(&parts, Faces::carried()).expect("it renders");
        let page = &laid.pages[0];
        assert_eq!(pictures_of(&page.items).len(), 1);
        assert_eq!(page.report.unshown.count(UnshownKind::Chart), 0);
    }

    #[test]
    fn each_ink_frame_marks_its_own_part_and_an_unused_ink_part_is_counted() {
        let data = sheet(&format!("<row r=\"1\">{}</row>", cell("A1", "Hello")));
        let mut parts = book(&[("Data", &data, None)]);
        drawing(
            &mut parts,
            &format!(
                "<Relationship Id=\"rId1\" Type=\"{REL_NS}/ink\" Target=\"../ink/ink1.xml\"/>\
                 <Relationship Id=\"rId2\" Type=\"{REL_NS}/ink\" Target=\"../ink/ink2.xml\"/>\
                 <Relationship Id=\"rId3\" Type=\"{REL_NS}/ink\" Target=\"../ink/ink3.xml\"/>"
            ),
            false,
        );
        let ink = |id: &str| {
            format!(
                "{ANCHOR_BOX}<pic><nvPicPr><cNvPr id=\"1\"/><nvPr>\
                 <aink:ink r:embed=\"{id}\"/></nvPr></nvPicPr></pic>"
            )
        };
        parts.push((
            "xl/drawings/drawing1.xml".to_string(),
            drawing_part(&format!(
                "<twoCellAnchor>{}</twoCellAnchor><twoCellAnchor>{}</twoCellAnchor>",
                ink("rId1"),
                ink("rId2")
            ))
            .into_bytes(),
        ));
        for index in 1..=3 {
            parts.push((format!("xl/ink/ink{index}.xml"), b"<ink/>".to_vec()));
        }
        let laid = laid_out(&parts, Faces::carried()).expect("it renders");
        let page = &laid.pages[0];
        assert_eq!(page.report.unshown.count(UnshownKind::Ink), 2);
        assert_eq!(
            laid.unshown
                .iter()
                .filter(|line| line.contains("ink drawing"))
                .count(),
            1,
            "{:?}",
            laid.unshown
        );
    }

    #[test]
    fn a_hidden_sheet_preview_is_counted_when_its_object_part_is_not() {
        let data = sheet(&format!("<row r=\"1\">{}</row>", cell("A1", "Visible")));
        let notes = format!(
            "<worksheet xmlns=\"{MAIN_NS}\" xmlns:r=\"{REL_NS}\"><sheetData/><oleObjects>\
             <oleObject progId=\"Package\" shapeId=\"7\" r:id=\"rId2\"/>\
             </oleObjects></worksheet>"
        );
        let mut parts = book(&[("Data", &data, None), ("Notes", &notes, Some("hidden"))]);
        parts.push((
            "xl/worksheets/_rels/sheet2.xml.rels".to_string(),
            format!(
                "<Relationships xmlns=\"http://schemas.openxmlformats.org/package/2006/relationships\">\
                 <Relationship Id=\"rId1\" Type=\"{REL_NS}/drawing\" \
                 Target=\"../drawings/drawing2.xml\"/>\
                 <Relationship Id=\"rId2\" Type=\"{REL_NS}/oleObject\" \
                 Target=\"../embeddings/oleObject1.bin\"/></Relationships>"
            )
            .into_bytes(),
        ));
        parts.push((
            "xl/drawings/drawing2.xml".to_string(),
            anchored(
                "<from><col>0</col><colOff>0</colOff><row>1</row><rowOff>0</rowOff></from>\
                 <to><col>2</col><colOff>0</colOff><row>2</row><rowOff>0</rowOff></to>\
                 <sp><nvSpPr><cNvPr id=\"7\" name=\"Object 1\"/></nvSpPr>\
                 <spPr><blipFill><a:blip r:embed=\"rId1\"/></blipFill></spPr></sp>",
            ),
        ));
        parts.push((
            "xl/drawings/_rels/drawing2.xml.rels".to_string(),
            format!(
                "<Relationships xmlns=\"http://schemas.openxmlformats.org/package/2006/relationships\">\
                 <Relationship Id=\"rId1\" Type=\"{REL_NS}/image\" \
                 Target=\"../media/image1.emf\"/></Relationships>"
            )
            .into_bytes(),
        ));
        parts.push(("xl/media/image1.emf".to_string(), b"x".to_vec()));
        let laid = laid_out(&parts, Faces::carried()).expect("it renders");
        let lines: Vec<&str> = laid.unshown.iter().map(String::as_str).collect();
        assert!(
            lines.iter().any(|line| line.contains("embedded drawing")),
            "{lines:?}"
        );
    }
    #[test]
    fn a_probe_of_a_sheet_no_page_draws_leaves_no_refused_part_line() {
        let data = sheet(&format!("<row r=\"1\">{}</row>", cell("A1", "Visible")));
        let broken = "<worksheet".to_string();
        let mut parts = book(&[("Data", &data, None), ("Broken", &broken, None)]);
        parts.push((
            "xl/worksheets/_rels/sheet2.xml.rels".to_string(),
            format!(
                "<Relationships xmlns=\"http://schemas.openxmlformats.org/package/2006/relationships\">\
                 <Relationship Id=\"rId1\" Type=\"{REL_NS}/drawing\" \
                 Target=\"../drawings/drawing2.xml\"/></Relationships>"
            )
            .into_bytes(),
        ));
        parts.push((
            "xl/drawings/drawing2.xml".to_string(),
            b"<xdr:wsDr".to_vec(),
        ));
        let laid = laid_out(&parts, Faces::carried()).expect("it renders");
        assert!(
            !laid
                .unshown
                .iter()
                .any(|line| line.contains("drawing2.xml")),
            "{:?}",
            laid.unshown
        );
    }

    #[test]
    fn a_chart_in_a_hidden_anchor_column_takes_the_fallback() {
        let data = format!(
            "<worksheet xmlns=\"{MAIN_NS}\" xmlns:r=\"{REL_NS}\"><cols>\
             <col min=\"1\" max=\"2\" width=\"9\" hidden=\"1\"/></cols><sheetData>\
             <row r=\"1\">{}</row></sheetData></worksheet>",
            cell("A1", "Hello")
        );
        let xml = drawing_part(&format!(
            "<twoCellAnchor>{ANCHOR_BOX}<mc:AlternateContent><mc:Choice Requires=\"c14\">\
             <graphicFrame><a:graphic><a:graphicData \
             uri=\"http://schemas.openxmlformats.org/drawingml/2006/chart\">\
             <c:chart r:id=\"rId1\"/></a:graphicData></a:graphic></graphicFrame></mc:Choice>\
             <mc:Fallback><pic><blipFill><a:blip r:embed=\"rId2\"/></blipFill></pic>\
             </mc:Fallback></mc:AlternateContent></twoCellAnchor>"
        ));
        let parts = vec![
            ("xl/worksheets/sheet1.xml".to_string(), data.into_bytes()),
            (
                "xl/charts/chart1.xml".to_string(),
                chart_xml("<a:solidFill><a:srgbClr val=\"FF0000\"/></a:solidFill>"),
            ),
            (
                "xl/media/image1.png".to_string(),
                crate::test_support::build::png(),
            ),
        ];
        let package = Package::new(&parts);
        let rels = BTreeMap::from([
            ("rId1".to_string(), "xl/charts/chart1.xml".to_string()),
            ("rId2".to_string(), "xl/media/image1.png".to_string()),
        ]);
        let theme = paint::ThemeScheme::default();
        let map = BTreeMap::new();
        let context = paint::Context::plain(&theme, &map);
        let metrics = SheetMetrics::read(&package, "xl/worksheets/sheet1.xml");
        let (anchors, fault) = anchors(
            xml.as_bytes(),
            &package,
            &rels,
            &context,
            Faces::carried(),
            &metrics,
        );
        assert!(fault.is_none());
        assert_eq!(anchors.len(), 1);
        assert!(anchors[0].chart.is_none(), "the chart frame has no width");
        assert_eq!(anchors[0].embed.as_deref(), Some("rId2"));
        let (root, _) = crate::render::xml::tree(xml.as_bytes()).expect("a drawing tree");
        let planned = planned_anchors(&root, &package, &rels, &context, Faces::carried(), &metrics);
        assert_eq!(planned.len(), 1);
        assert!(planned[0].anchor.chart.is_none());
        assert_eq!(planned[0].anchor.embed.as_deref(), Some("rId2"));
    }

    #[test]
    fn an_anchor_without_an_extent_does_not_borrow_a_siblings_extent() {
        let xml = drawing_part(
            "<twoCellAnchor><from><col>0</col><colOff>0</colOff><row>0</row><rowOff>0</rowOff></from>\
             <to><col>1</col><colOff>0</colOff><row>1</row><rowOff>0</rowOff></to></twoCellAnchor>\
             <twoCellAnchor><mc:AlternateContent><mc:Choice Requires=\"a14\">\
             <pic><blipFill><a:blip r:embed=\"rId1\"/></blipFill></pic></mc:Choice>\
             <mc:Fallback><pic><blipFill><a:blip r:embed=\"rId2\"/></blipFill></pic></mc:Fallback>\
             </mc:AlternateContent></twoCellAnchor>",
        );
        let parts = vec![
            (
                "xl/media/image1.png".to_string(),
                crate::test_support::build::png(),
            ),
            (
                "xl/media/image2.png".to_string(),
                crate::test_support::build::png(),
            ),
        ];
        let package = Package::new(&parts);
        let rels = BTreeMap::from([
            ("rId1".to_string(), "xl/media/image1.png".to_string()),
            ("rId2".to_string(), "xl/media/image2.png".to_string()),
        ]);
        let theme = paint::ThemeScheme::default();
        let map = BTreeMap::new();
        let context = paint::Context::plain(&theme, &map);
        let (anchors, fault) = anchors(
            xml.as_bytes(),
            &package,
            &rels,
            &context,
            Faces::carried(),
            &SheetMetrics::default(),
        );
        assert!(fault.is_none());
        assert_eq!(anchors.len(), 2);
        assert_eq!(anchors[1].embed.as_deref(), Some("rId2"));
        let (root, _) = crate::render::xml::tree(xml.as_bytes()).expect("a drawing tree");
        let planned = planned_anchors(
            &root,
            &package,
            &rels,
            &context,
            Faces::carried(),
            &SheetMetrics::default(),
        );
        assert_eq!(planned.len(), 2);
        assert_eq!(planned[1].anchor.embed.as_deref(), Some("rId2"));
    }

    #[test]
    fn a_still_choice_with_a_missing_own_blip_uses_its_fallback_picture() {
        let xml = drawing_part(
            "<twoCellAnchor><from><col>0</col><colOff>0</colOff><row>0</row><rowOff>0</rowOff></from>\
             <to><col>1</col><colOff>0</colOff><row>1</row><rowOff>0</rowOff></to>\
             <mc:AlternateContent><mc:Choice Requires=\"p14\"><pic><nvPicPr><cNvPr id=\"1\"/>\
             <nvPr><aink:ink r:embed=\"rId1\"/></nvPr></nvPicPr>\
             <blipFill><a:blip r:embed=\"rIdMissing\"/></blipFill></pic></mc:Choice>\
             <mc:Fallback><pic><blipFill><a:blip r:embed=\"rId2\"/></blipFill></pic></mc:Fallback>\
             </mc:AlternateContent></twoCellAnchor>",
        );
        let parts = vec![(
            "xl/media/image1.png".to_string(),
            crate::test_support::build::png(),
        )];
        let package = Package::new(&parts);
        let rels = BTreeMap::from([
            ("rId1".to_string(), "xl/ink/ink1.xml".to_string()),
            ("rIdMissing".to_string(), "xl/media/missing.png".to_string()),
            ("rId2".to_string(), "xl/media/image1.png".to_string()),
        ]);
        let theme = paint::ThemeScheme::default();
        let map = BTreeMap::new();
        let context = paint::Context::plain(&theme, &map);
        let (anchors, fault) = anchors(
            xml.as_bytes(),
            &package,
            &rels,
            &context,
            Faces::carried(),
            &SheetMetrics::default(),
        );
        assert!(fault.is_none());
        assert_eq!(anchors.len(), 1);
        assert!(anchors[0].ink);
        assert_eq!(anchors[0].embed.as_deref(), Some("rId2"));
        let (root, _) = crate::render::xml::tree(xml.as_bytes()).expect("a drawing tree");
        let planned = planned_anchors(
            &root,
            &package,
            &rels,
            &context,
            Faces::carried(),
            &SheetMetrics::default(),
        );
        assert_eq!(planned.len(), 1);
        assert_eq!(planned[0].anchor.ink, anchors[0].ink);
        assert_eq!(planned[0].anchor.embed, anchors[0].embed);
    }

    #[test]
    fn a_choice_drawing_nothing_falls_through_to_its_fallback_picture() {
        let painted = "<sp><nvSpPr><cNvPr id=\"1\"/></nvSpPr><spPr>\
             <a:xfrm><a:off x=\"0\" y=\"0\"/><a:ext cx=\"500000\" cy=\"500000\"/></a:xfrm>\
             <a:solidFill><a:srgbClr val=\"FF0000\"/></a:solidFill></spPr></sp>";
        let empty = "<sp><nvSpPr><cNvPr id=\"1\"/></nvSpPr><spPr/></sp>";
        let choices = [
            empty.to_string(),
            "<sp><nvSpPr><cNvPr id=\"1\"/></nvSpPr><spPr>\
             <a:xfrm><a:off x=\"0\" y=\"0\"/><a:ext cx=\"0\" cy=\"0\"/></a:xfrm>\
             <a:solidFill><a:srgbClr val=\"FF0000\"/></a:solidFill></spPr></sp>"
                .to_string(),
            format!(
                "<grpSp><grpSpPr><a:xfrm><a:off x=\"0\" y=\"0\"/><a:ext cx=\"1270000\" cy=\"635000\"/>\
                 <a:chOff x=\"0\" y=\"0\"/><a:chExt cx=\"1270000\" cy=\"635000\"/>\
                 </a:xfrm></grpSpPr><grpSp><grpSpPr><a:xfrm><a:off x=\"0\" y=\"0\"/>\
                 <a:ext cx=\"0\" cy=\"0\"/><a:chOff x=\"0\" y=\"0\"/>\
                 <a:chExt cx=\"1270000\" cy=\"635000\"/></a:xfrm></grpSpPr>{painted}</grpSp></grpSp>"
            ),
            format!(
                "<grpSp><grpSpPr><a:xfrm><a:off x=\"0\" y=\"0\"/><a:ext cx=\"1270000\" cy=\"635000\"/>\
                 <a:chOff x=\"0\" y=\"0\"/><a:chExt cx=\"1270000\" cy=\"635000\"/>\
                 </a:xfrm></grpSpPr>{empty}</grpSp>"
            ),
        ];
        for choice in choices {
            let xml = drawing_part(&format!(
                "<twoCellAnchor>{ANCHOR_BOX}<mc:AlternateContent>\
                 <mc:Choice Requires=\"a14\">{choice}</mc:Choice>\
                 <mc:Fallback><pic><blipFill><a:blip r:embed=\"rId1\"/></blipFill></pic>\
                 </mc:Fallback></mc:AlternateContent></twoCellAnchor>"
            ));
            let media = vec![(
                "xl/media/image1.png".to_string(),
                crate::test_support::build::png(),
            )];
            let package = Package::new(&media);
            let rels = BTreeMap::from([("rId1".to_string(), "xl/media/image1.png".to_string())]);
            let theme = paint::ThemeScheme::default();
            let map = BTreeMap::new();
            let context = paint::Context::plain(&theme, &map);
            let (anchors, fault) = anchors(
                xml.as_bytes(),
                &package,
                &rels,
                &context,
                Faces::carried(),
                &SheetMetrics::default(),
            );
            assert!(fault.is_none());
            assert_eq!(anchors.len(), 1);
            assert_eq!(
                anchors[0].embed.as_deref(),
                Some("rId1"),
                "streamed: {choice}"
            );
            let (root, _) = crate::render::xml::tree(xml.as_bytes()).expect("a drawing tree");
            let planned = planned_anchors(
                &root,
                &package,
                &rels,
                &context,
                Faces::carried(),
                &SheetMetrics::default(),
            );
            assert_eq!(planned.len(), 1);
            assert_eq!(
                planned[0].anchor.embed.as_deref(),
                Some("rId1"),
                "tree: {choice}"
            );

            let data = sheet(&format!(
                "<row r=\"1\">{}</row><row r=\"2\">{}</row>",
                cell("A1", "Top"),
                cell("A2", "Under")
            ));
            let mut parts = book(&[("Data", &data, None)]);
            drawing(
                &mut parts,
                &format!(
                    "<Relationship Id=\"rId1\" Type=\"{REL_NS}/image\" \
                     Target=\"../media/image1.png\"/>"
                ),
                false,
            );
            parts.push(("xl/drawings/drawing1.xml".to_string(), xml.into_bytes()));
            parts.push((
                "xl/media/image1.png".to_string(),
                crate::test_support::build::png(),
            ));
            let laid = laid_out(&parts, Faces::carried()).expect("it renders");
            assert_eq!(
                pictures_of(&laid.pages[0].items).len(),
                1,
                "the fallback picture is drawn: {choice}"
            );
        }
    }

    #[test]
    fn a_picture_or_nested_choice_in_a_group_judges_the_group_frame() {
        let picture = "<pic><spPr><a:xfrm><a:off x=\"0\" y=\"0\"/>\
             <a:ext cx=\"1270000\" cy=\"635000\"/></a:xfrm></spPr>\
             <blipFill><a:blip r:embed=\"rIdChoice\"/></blipFill></pic>";
        let nested = "<mc:AlternateContent><mc:Choice Requires=\"a14\">\
             <pic><spPr><a:xfrm><a:off x=\"0\" y=\"0\"/>\
             <a:ext cx=\"1270000\" cy=\"635000\"/></a:xfrm></spPr>\
             <blipFill><a:blip r:embed=\"rIdChoice\"/></blipFill></pic></mc:Choice>\
             <mc:Fallback><pic><blipFill><a:blip r:embed=\"rIdFallback\"/></blipFill></pic>\
             </mc:Fallback></mc:AlternateContent>";
        let group = |inner: &str, ext_lst: &str| {
            format!(
                "<grpSp><grpSpPr><a:xfrm><a:off x=\"0\" y=\"0\"/>\
                 <a:ext cx=\"1270000\" cy=\"635000\"/><a:chOff x=\"0\" y=\"0\"/>\
                 <a:chExt cx=\"1270000\" cy=\"635000\"/></a:xfrm></grpSpPr>\
                 <grpSp><grpSpPr><a:xfrm><a:off x=\"0\" y=\"0\"/>\
                 <a:ext cx=\"0\" cy=\"0\"/><a:chOff x=\"0\" y=\"0\"/>\
                 <a:chExt cx=\"1270000\" cy=\"635000\"/></a:xfrm>{ext_lst}</grpSpPr>{inner}</grpSp></grpSp>"
            )
        };
        let ext_lst = "<a:extLst><a:ext uri=\"{X}\"/></a:extLst>";
        let zero_xfrm_picture = "<pic><spPr><a:xfrm><a:off x=\"0\" y=\"0\"/>\
             <a:ext cx=\"0\" cy=\"0\"/></a:xfrm></spPr>\
             <blipFill><a:blip r:embed=\"rIdChoice\"/></blipFill></pic>";
        for choice in [
            group(picture, ""),
            group(picture, ext_lst),
            group(nested, ext_lst),
            format!(
                "<grpSp><grpSpPr><a:xfrm><a:off x=\"0\" y=\"0\"/>\
                 <a:ext cx=\"1270000\" cy=\"635000\"/><a:chOff x=\"0\" y=\"0\"/>\
                 <a:chExt cx=\"1270000\" cy=\"635000\"/></a:xfrm></grpSpPr>\
                 {zero_xfrm_picture}</grpSp>"
            ),
        ] {
            let xml = drawing_part(&format!(
                "<twoCellAnchor>{ANCHOR_BOX}<mc:AlternateContent>\
                 <mc:Choice Requires=\"a14\">{choice}</mc:Choice>\
                 <mc:Fallback><pic><blipFill><a:blip r:embed=\"rIdFallback\"/></blipFill></pic>\
                 </mc:Fallback></mc:AlternateContent></twoCellAnchor>"
            ));
            let parts = vec![
                (
                    "xl/media/choice.png".to_string(),
                    crate::test_support::build::png(),
                ),
                (
                    "xl/media/fallback.png".to_string(),
                    crate::test_support::build::png(),
                ),
            ];
            let package = Package::new(&parts);
            let rels = BTreeMap::from([
                ("rIdChoice".to_string(), "xl/media/choice.png".to_string()),
                (
                    "rIdFallback".to_string(),
                    "xl/media/fallback.png".to_string(),
                ),
            ]);
            let theme = paint::ThemeScheme::default();
            let map = BTreeMap::new();
            let context = paint::Context::plain(&theme, &map);
            let (anchors, fault) = anchors(
                xml.as_bytes(),
                &package,
                &rels,
                &context,
                Faces::carried(),
                &SheetMetrics::default(),
            );
            assert!(fault.is_none());
            assert_eq!(anchors.len(), 1);
            assert_eq!(
                anchors[0].embed.as_deref(),
                Some("rIdFallback"),
                "streamed: {choice}"
            );
            let (root, _) = crate::render::xml::tree(xml.as_bytes()).expect("a drawing tree");
            let planned = planned_anchors(
                &root,
                &package,
                &rels,
                &context,
                Faces::carried(),
                &SheetMetrics::default(),
            );
            assert_eq!(planned.len(), 1);
            assert_eq!(
                planned[0].anchor.embed.as_deref(),
                Some("rIdFallback"),
                "tree: {choice}"
            );
        }
    }

    #[test]
    fn a_nested_alternate_in_a_grouped_picture_judges_the_group_frame() {
        let picture = "<pic><spPr><a:xfrm><a:off x=\"0\" y=\"0\"/>\
             <a:ext cx=\"1270000\" cy=\"635000\"/></a:xfrm></spPr><blipFill>\
             <mc:AlternateContent><mc:Choice Requires=\"a14\">\
             <a:blip r:embed=\"rIdChoice\"/></mc:Choice>\
             <mc:Fallback><a:blip r:embed=\"rIdFallback\"/></mc:Fallback>\
             </mc:AlternateContent></blipFill></pic>";
        let group = format!(
            "<grpSp><grpSpPr><a:xfrm><a:off x=\"0\" y=\"0\"/>\
             <a:ext cx=\"1270000\" cy=\"635000\"/><a:chOff x=\"0\" y=\"0\"/>\
             <a:chExt cx=\"1270000\" cy=\"635000\"/></a:xfrm></grpSpPr>\
             <grpSp><grpSpPr><a:xfrm><a:off x=\"0\" y=\"0\"/>\
             <a:ext cx=\"0\" cy=\"0\"/><a:chOff x=\"0\" y=\"0\"/>\
             <a:chExt cx=\"1270000\" cy=\"635000\"/></a:xfrm></grpSpPr>{picture}</grpSp></grpSp>"
        );
        let xml = drawing_part(&format!(
            "<twoCellAnchor>{ANCHOR_BOX}<mc:AlternateContent>\
             <mc:Choice Requires=\"a14\">{group}</mc:Choice>\
             <mc:Fallback><pic><blipFill><a:blip r:embed=\"rIdFallback\"/></blipFill></pic>\
             </mc:Fallback></mc:AlternateContent></twoCellAnchor>"
        ));
        let parts = vec![
            (
                "xl/media/choice.png".to_string(),
                crate::test_support::build::png(),
            ),
            (
                "xl/media/fallback.png".to_string(),
                crate::test_support::build::png(),
            ),
        ];
        let rels = BTreeMap::from([
            ("rIdChoice".to_string(), "xl/media/choice.png".to_string()),
            (
                "rIdFallback".to_string(),
                "xl/media/fallback.png".to_string(),
            ),
        ]);
        let (streamed, tree) = both_probe_anchors(&xml, &parts, &rels);
        for (reader, anchor) in [("streamed", streamed), ("tree", tree)] {
            assert_eq!(anchor.embed.as_deref(), Some("rIdFallback"), "{reader}");
        }
    }

    #[test]
    fn a_streamed_fallback_picture_draws_its_svg_part() {
        let choice = "<sp><spPr/></sp>";
        let fallback = "<pic><nvPicPr><cNvPr id=\"2\" name=\"Picture\"/></nvPicPr><blipFill>\
             <a:blip r:embed=\"rIdMissing\"><a:extLst><a:ext \
             uri=\"{96DAC541-7B7A-43D3-8B79-37D633B846F1}\">\
             <asvg:svgBlip xmlns:asvg=\"http://schemas.microsoft.com/office/drawing/2016/SVG/main\" \
             r:embed=\"rIdSvg\"/></a:ext></a:extLst></a:blip></blipFill>\
             <spPr><a:xfrm><a:off x=\"0\" y=\"0\"/><a:ext cx=\"1270000\" cy=\"635000\"/>\
             </a:xfrm></spPr></pic>";
        let anchor = format!(
            "{ANCHOR_BOX}<mc:AlternateContent><mc:Choice Requires=\"a14\">{choice}</mc:Choice>\
             <mc:Fallback>{fallback}</mc:Fallback></mc:AlternateContent>"
        );
        let mut parts = drawing_book(
            "",
            &[anchor],
            &[("rIdMissing", "missing.png"), ("rIdSvg", "image.svg")],
            &["image.svg"],
        );
        real_png(&mut parts, "xl/media/image.svg");
        for (name, bytes) in &mut parts {
            if name == "xl/drawings/drawing1.xml" {
                let text = String::from_utf8(bytes.clone()).expect("utf8");
                *bytes = text
                    .replace("</wsDr>", "<bad xmlns:z=\"&bogus;\"/></wsDr>")
                    .into_bytes();
            }
        }
        let laid = laid_out(&parts, Faces::carried()).expect("it renders");
        let page = &laid.pages[0];
        assert_eq!(pictures_of(&page.items).len(), 1);
        assert_eq!(page.report.unshown.count(UnshownKind::Picture), 0);
    }

    #[test]
    fn a_streamed_shape_probe_matches_the_tree_paint_and_depth() {
        let xfrm = "<a:xfrm><a:off x=\"0\" y=\"0\"/>\
             <a:ext cx=\"1270000\" cy=\"635000\"/></a:xfrm>";
        let shape = |fill: &str| {
            format!("<sp><nvSpPr><cNvPr id=\"1\"/></nvSpPr><spPr>{xfrm}{fill}</spPr></sp>")
        };
        let painted = shape("<a:solidFill><a:srgbClr val=\"FF0000\"/></a:solidFill>");
        let max = vocabulary().render.shape_group_depth_max;
        let mut nested = painted.clone();
        for _ in 0..=max {
            nested = format!(
                "<grpSp><grpSpPr><a:xfrm><a:off x=\"0\" y=\"0\"/>\
                 <a:ext cx=\"1270000\" cy=\"635000\"/><a:chOff x=\"0\" y=\"0\"/>\
                 <a:chExt cx=\"1270000\" cy=\"635000\"/></a:xfrm></grpSpPr>{nested}</grpSp>"
            );
        }
        let zero_group = format!(
            "<grpSp><grpSpPr><a:xfrm><a:off x=\"0\" y=\"0\"/>\
             <a:ext cx=\"1270000\" cy=\"635000\"/><a:chOff x=\"0\" y=\"0\"/>\
             <a:chExt cx=\"1270000\" cy=\"635000\"/></a:xfrm></grpSpPr>\
             <grpSp><grpSpPr><a:xfrm><a:off x=\"0\" y=\"0\"/>\
             <a:ext cx=\"0\" cy=\"0\"/><a:chOff x=\"0\" y=\"0\"/>\
             <a:chExt cx=\"1270000\" cy=\"635000\"/></a:xfrm>\
             <a:extLst><a:ext uri=\"{{X}}\"/></a:extLst></grpSpPr>{painted}</grpSp></grpSp>"
        );
        let choices = [
            shape(
                "<a:pattFill prst=\"pct5\"><a:fgClr><a:srgbClr val=\"FF0000\"/></a:fgClr></a:pattFill>",
            ),
            shape("<a:gradFill/>"),
            shape("<a:solidFill><a:schemeClr val=\"bogus\"/></a:solidFill>"),
            shape(
                "<a:effectLst><a:outerShdw blurRad=\"0\" dist=\"0\" dir=\"0\">\
                   <a:srgbClr val=\"000000\"/></a:outerShdw></a:effectLst>",
            ),
            nested,
            zero_group,
        ];
        for choice in choices {
            let xml = drawing_part(&format!(
                "<twoCellAnchor>{ANCHOR_BOX}<mc:AlternateContent>\
                 <mc:Choice Requires=\"a14\">{choice}</mc:Choice>\
                 <mc:Fallback><pic><blipFill><a:blip r:embed=\"rId1\"/></blipFill></pic>\
                 </mc:Fallback></mc:AlternateContent></twoCellAnchor>"
            ));
            let media = vec![(
                "xl/media/image1.png".to_string(),
                crate::test_support::build::png(),
            )];
            let package = Package::new(&media);
            let rels = BTreeMap::from([("rId1".to_string(), "xl/media/image1.png".to_string())]);
            let theme = paint::ThemeScheme::default();
            let map = BTreeMap::new();
            let context = paint::Context::plain(&theme, &map);
            let (anchors, fault) = anchors(
                xml.as_bytes(),
                &package,
                &rels,
                &context,
                Faces::carried(),
                &SheetMetrics::default(),
            );
            assert!(fault.is_none());
            assert_eq!(anchors.len(), 1);
            assert_eq!(
                anchors[0].embed.as_deref(),
                Some("rId1"),
                "streamed: {choice}"
            );
            let (root, _) = crate::render::xml::tree(xml.as_bytes()).expect("a drawing tree");
            let planned = planned_anchors(
                &root,
                &package,
                &rels,
                &context,
                Faces::carried(),
                &SheetMetrics::default(),
            );
            assert_eq!(planned.len(), 1);
            assert_eq!(
                planned[0].anchor.embed.as_deref(),
                Some("rId1"),
                "tree: {choice}"
            );
        }
    }

    #[test]
    fn a_discarded_fallback_probe_leaves_no_refused_part() {
        let xml = drawing_part(
            "<twoCellAnchor><from><col>0</col><colOff>0</colOff><row>0</row><rowOff>0</rowOff></from>\
             <to><col>1</col><colOff>0</colOff><row>1</row><rowOff>0</rowOff></to>\
             <mc:AlternateContent><mc:Choice Requires=\"p14\"><pic><nvPicPr><cNvPr id=\"1\"/>\
             <nvPr><aink:ink r:embed=\"rId1\"/></nvPr></nvPicPr></pic></mc:Choice>\
             <mc:Fallback><graphicFrame><a:graphic><a:graphicData \
             uri=\"http://schemas.openxmlformats.org/drawingml/2006/chart\">\
             <c:chart r:id=\"rIdChart\"/></a:graphicData></a:graphic></graphicFrame></mc:Fallback>\
             </mc:AlternateContent></twoCellAnchor>",
        );
        let parts = vec![(
            "xl/charts/chart1.xml".to_string(),
            b"<c:chartSpace".to_vec(),
        )];
        let package = Package::new(&parts);
        let rels = BTreeMap::from([
            ("rId1".to_string(), "xl/ink/ink1.xml".to_string()),
            ("rIdChart".to_string(), "xl/charts/chart1.xml".to_string()),
        ]);
        let theme = paint::ThemeScheme::default();
        let map = BTreeMap::new();
        let context = paint::Context::plain(&theme, &map);
        let (anchors, fault) = anchors(
            xml.as_bytes(),
            &package,
            &rels,
            &context,
            Faces::carried(),
            &SheetMetrics::default(),
        );
        assert!(fault.is_none());
        assert_eq!(anchors.len(), 1);
        assert!(
            package.refused_lines().is_empty(),
            "{:?}",
            package.refused_lines()
        );
        let (root, _) = crate::render::xml::tree(xml.as_bytes()).expect("a drawing tree");
        let planned = planned_anchors(
            &root,
            &package,
            &rels,
            &context,
            Faces::carried(),
            &SheetMetrics::default(),
        );
        assert_eq!(planned.len(), 1);
        assert!(
            package.refused_lines().is_empty(),
            "{:?}",
            package.refused_lines()
        );
    }

    #[test]
    fn an_alternate_wrapping_an_anchor_uses_its_fallback_picture_in_both_readers() {
        let xml = drawing_part(
            "<mc:AlternateContent><mc:Choice Requires=\"p14\"><twoCellAnchor>\
             <from><col>0</col><colOff>0</colOff><row>0</row><rowOff>0</rowOff></from>\
             <to><col>1</col><colOff>0</colOff><row>1</row><rowOff>0</rowOff></to>\
             <pic><nvPicPr><cNvPr id=\"1\"/><nvPr><aink:ink r:embed=\"rId1\"/></nvPr></nvPicPr>\
             <blipFill><a:blip r:embed=\"rIdMissing\"/></blipFill></pic></twoCellAnchor></mc:Choice>\
             <mc:Fallback><twoCellAnchor>\
             <from><col>0</col><colOff>0</colOff><row>0</row><rowOff>0</rowOff></from>\
             <to><col>1</col><colOff>0</colOff><row>1</row><rowOff>0</rowOff></to>\
             <pic><blipFill><a:blip r:embed=\"rId2\"/></blipFill></pic></twoCellAnchor>\
             </mc:Fallback></mc:AlternateContent>",
        );
        let parts = vec![(
            "xl/media/image1.png".to_string(),
            crate::test_support::build::png(),
        )];
        let package = Package::new(&parts);
        let rels = BTreeMap::from([
            ("rId1".to_string(), "xl/ink/ink1.xml".to_string()),
            ("rIdMissing".to_string(), "xl/media/missing.png".to_string()),
            ("rId2".to_string(), "xl/media/image1.png".to_string()),
        ]);
        let theme = paint::ThemeScheme::default();
        let map = BTreeMap::new();
        let context = paint::Context::plain(&theme, &map);
        let (anchors, fault) = anchors(
            xml.as_bytes(),
            &package,
            &rels,
            &context,
            Faces::carried(),
            &SheetMetrics::default(),
        );
        assert!(fault.is_none());
        assert_eq!(anchors.len(), 1);
        assert!(anchors[0].ink);
        assert_eq!(anchors[0].embed.as_deref(), Some("rId2"));
        let (root, _) = crate::render::xml::tree(xml.as_bytes()).expect("a drawing tree");
        let planned = planned_anchors(
            &root,
            &package,
            &rels,
            &context,
            Faces::carried(),
            &SheetMetrics::default(),
        );
        assert_eq!(planned.len(), 1);
        assert_eq!(planned[0].anchor.ink, anchors[0].ink);
        assert_eq!(planned[0].anchor.embed, anchors[0].embed);
    }

    /// The anchor both the streaming and tree probes read from one drawing part.
    fn both_probe_anchors(
        xml: &str,
        parts: &[(String, Vec<u8>)],
        rels: &BTreeMap<String, String>,
    ) -> (Anchor, Anchor) {
        let package = Package::new(parts);
        let theme = paint::ThemeScheme::default();
        let map = BTreeMap::new();
        let context = paint::Context::plain(&theme, &map);
        let (anchors, fault) = anchors(
            xml.as_bytes(),
            &package,
            rels,
            &context,
            Faces::carried(),
            &SheetMetrics::default(),
        );
        assert!(fault.is_none());
        assert_eq!(anchors.len(), 1);
        let (root, _) = crate::render::xml::tree(xml.as_bytes()).expect("a drawing tree");
        let planned = planned_anchors(
            &root,
            &package,
            rels,
            &context,
            Faces::carried(),
            &SheetMetrics::default(),
        );
        assert_eq!(planned.len(), 1);
        (anchors[0].clone(), planned[0].anchor.clone())
    }

    #[test]
    fn a_group_branch_takes_anchor_content_the_draw_path_reads() {
        let group = |inner: &str| {
            format!(
                "<grpSp><grpSpPr><a:xfrm><a:off x=\"0\" y=\"0\"/>\
                 <a:ext cx=\"1270000\" cy=\"635000\"/><a:chOff x=\"0\" y=\"0\"/>\
                 <a:chExt cx=\"1270000\" cy=\"635000\"/></a:xfrm></grpSpPr>{inner}</grpSp>"
            )
        };
        let chart = "<graphicFrame><a:graphic><a:graphicData \
             uri=\"http://schemas.openxmlformats.org/drawingml/2006/chart\">\
             <c:chart r:id=\"rIdChart\"/></a:graphicData></a:graphic></graphicFrame>";
        let parts = vec![
            ("xl/charts/chart1.xml".to_string(), chart_xml("")),
            (
                "xl/media/choice.png".to_string(),
                crate::test_support::build::png(),
            ),
            (
                "xl/media/fallback.png".to_string(),
                crate::test_support::build::png(),
            ),
        ];
        let rels = BTreeMap::from([
            ("rIdChart".to_string(), "xl/charts/chart1.xml".to_string()),
            ("rIdChoice".to_string(), "xl/media/choice.png".to_string()),
            (
                "rIdFallback".to_string(),
                "xl/media/fallback.png".to_string(),
            ),
        ]);
        let nested = format!(
            "<mc:AlternateContent><mc:Choice Requires=\"a14\">{chart}</mc:Choice>\
             <mc:Fallback><pic><blipFill><a:blip r:embed=\"rIdFallback\"/></blipFill></pic>\
             </mc:Fallback></mc:AlternateContent>"
        );
        let cases = [
            (chart.to_string(), Some("rIdChart"), None),
            (nested, Some("rIdChart"), None),
            (
                "<a:blip r:embed=\"rIdChoice\"/>".to_string(),
                None,
                Some("rIdChoice"),
            ),
            ("<a:tbl/>".to_string(), None, Some("rIdFallback")),
        ];
        for (inner, chart, embed) in cases {
            let xml = drawing_part(&format!(
                "<twoCellAnchor>{ANCHOR_BOX}<mc:AlternateContent>\
                 <mc:Choice Requires=\"a14\">{}</mc:Choice>\
                 <mc:Fallback><pic><blipFill><a:blip r:embed=\"rIdFallback\"/></blipFill></pic>\
                 </mc:Fallback></mc:AlternateContent></twoCellAnchor>",
                group(&inner)
            ));
            let (streamed, tree) = both_probe_anchors(&xml, &parts, &rels);
            for (reader, anchor) in [("streamed", streamed), ("tree", tree)] {
                assert_eq!(anchor.chart.as_deref(), chart, "{reader}: {inner}");
                assert_eq!(anchor.embed.as_deref(), embed, "{reader}: {inner}");
            }
        }
    }

    #[test]
    fn a_streamed_shape_probe_reads_text_and_nested_alternates_like_the_tree() {
        let xfrm = "<a:xfrm><a:off x=\"0\" y=\"0\"/>\
             <a:ext cx=\"1270000\" cy=\"635000\"/></a:xfrm>";
        let shape = |body: &str| {
            format!(
                "<sp><nvSpPr><cNvPr id=\"1\"/></nvSpPr><spPr>{xfrm}</spPr>\
                 <txBody><a:p><a:r><a:t>{body}</a:t></a:r></a:p></txBody></sp>"
            )
        };
        let parts = vec![(
            "xl/media/fallback.png".to_string(),
            crate::test_support::build::png(),
        )];
        let rels = BTreeMap::from([
            ("rIdInk".to_string(), "xl/ink/ink1.xml".to_string()),
            (
                "rIdFallback".to_string(),
                "xl/media/fallback.png".to_string(),
            ),
        ]);
        let xml = |choice: &str| {
            drawing_part(&format!(
                "<twoCellAnchor>{ANCHOR_BOX}<mc:AlternateContent>\
                 <mc:Choice Requires=\"a14\">{choice}</mc:Choice>\
                 <mc:Fallback><pic><blipFill><a:blip r:embed=\"rIdFallback\"/></blipFill></pic>\
                 </mc:Fallback></mc:AlternateContent></twoCellAnchor>"
            ))
        };
        for text in ["<![CDATA[Hi]]>", "&#x48;i"] {
            let (streamed, tree) = both_probe_anchors(&xml(&shape(text)), &parts, &rels);
            for (reader, anchor) in [("streamed", streamed), ("tree", tree)] {
                assert_eq!(anchor.embed, None, "{reader}: {text}");
            }
        }
        let nested_fill = format!(
            "<sp><nvSpPr><cNvPr id=\"1\"/></nvSpPr><spPr>{xfrm}\
             <mc:AlternateContent><mc:Choice Requires=\"a14\">\
             <a:solidFill><a:srgbClr val=\"FF0000\"/></a:solidFill></mc:Choice>\
             </mc:AlternateContent></spPr></sp>"
        );
        let (streamed, tree) = both_probe_anchors(&xml(&nested_fill), &parts, &rels);
        for (reader, anchor) in [("streamed", streamed), ("tree", tree)] {
            assert_eq!(anchor.embed, None, "{reader}: nested fill");
        }
        let mixed = format!(
            "{}<pic><nvPicPr><cNvPr id=\"2\"/><nvPr>\
             <aink:ink r:embed=\"rIdInk\"/></nvPr></nvPicPr></pic>",
            shape("Text")
        );
        let (streamed, tree) = both_probe_anchors(&xml(&mixed), &parts, &rels);
        for (reader, anchor) in [("streamed", streamed), ("tree", tree)] {
            assert!(anchor.ink, "{reader}: mixed branch takes the shape");
            assert_eq!(
                anchor.embed.as_deref(),
                Some("rIdFallback"),
                "{reader}: mixed branch"
            );
        }
    }

    #[test]
    fn a_picture_with_an_svg_part_is_understood() {
        let choice = "<pic><spPr><a:xfrm><a:off x=\"0\" y=\"0\"/>\
             <a:ext cx=\"1270000\" cy=\"635000\"/></a:xfrm></spPr>\
             <blipFill><a:blip r:embed=\"rIdMissing\"><a:extLst><a:ext \
             uri=\"{96DAC541-7B7A-43D3-8B79-37D633B846F1}\">\
             <asvg:svgBlip xmlns:asvg=\"http://schemas.microsoft.com/office/drawing/2016/SVG/main\" \
             r:embed=\"rIdSvg\"/></a:ext></a:extLst></a:blip></blipFill></pic>";
        let xml = drawing_part(&format!(
            "<twoCellAnchor>{ANCHOR_BOX}<mc:AlternateContent>\
             <mc:Choice Requires=\"a14\">{choice}</mc:Choice>\
             <mc:Fallback><pic><blipFill><a:blip r:embed=\"rIdFallback\"/></blipFill></pic>\
             </mc:Fallback></mc:AlternateContent></twoCellAnchor>"
        ));
        let parts = vec![
            (
                "xl/media/image.svg".to_string(),
                crate::test_support::build::png(),
            ),
            (
                "xl/media/fallback.png".to_string(),
                crate::test_support::build::png(),
            ),
        ];
        let rels = BTreeMap::from([
            ("rIdMissing".to_string(), "xl/media/missing.png".to_string()),
            ("rIdSvg".to_string(), "xl/media/image.svg".to_string()),
            (
                "rIdFallback".to_string(),
                "xl/media/fallback.png".to_string(),
            ),
        ]);
        let (streamed, tree) = both_probe_anchors(&xml, &parts, &rels);
        for (reader, anchor) in [("streamed", streamed), ("tree", tree)] {
            assert_eq!(
                anchor.embed.as_deref(),
                Some("rIdMissing"),
                "{reader}: the SVG branch is taken"
            );
        }
    }

    #[test]
    fn a_group_picture_fill_is_a_picture_the_draw_path_draws() {
        let group = "<grpSp><grpSpPr><a:xfrm><a:off x=\"0\" y=\"0\"/>\
             <a:ext cx=\"1270000\" cy=\"635000\"/><a:chOff x=\"0\" y=\"0\"/>\
             <a:chExt cx=\"1270000\" cy=\"635000\"/></a:xfrm>\
             <a:blipFill><a:blip r:embed=\"rIdChoice\"/></a:blipFill></grpSpPr></grpSp>";
        let xml = drawing_part(&format!(
            "<twoCellAnchor>{ANCHOR_BOX}<mc:AlternateContent>\
             <mc:Choice Requires=\"a14\">{group}</mc:Choice>\
             <mc:Fallback><pic><blipFill><a:blip r:embed=\"rIdFallback\"/></blipFill></pic>\
             </mc:Fallback></mc:AlternateContent></twoCellAnchor>"
        ));
        let parts = vec![
            (
                "xl/media/choice.png".to_string(),
                crate::test_support::build::png(),
            ),
            (
                "xl/media/fallback.png".to_string(),
                crate::test_support::build::png(),
            ),
        ];
        let rels = BTreeMap::from([
            ("rIdChoice".to_string(), "xl/media/choice.png".to_string()),
            (
                "rIdFallback".to_string(),
                "xl/media/fallback.png".to_string(),
            ),
        ]);
        let (streamed, tree) = both_probe_anchors(&xml, &parts, &rels);
        for (reader, anchor) in [("streamed", streamed), ("tree", tree)] {
            assert_eq!(anchor.embed.as_deref(), Some("rIdChoice"), "{reader}");
        }
    }

    #[test]
    fn still_markup_inside_a_shape_that_draws_nothing_takes_the_fallback() {
        let shape = "<sp><nvSpPr><cNvPr id=\"7\" name=\"Object 1\"/><nvPr>\
             <p:oleObj r:id=\"rIdObject\"><p:pic><p:blipFill>\
             <a:blip r:embed=\"rIdChoice\"/></p:blipFill></p:pic></p:oleObj>\
             </nvPr></nvSpPr><spPr/></sp>";
        let xml = drawing_part(&format!(
            "<twoCellAnchor>{ANCHOR_BOX}<mc:AlternateContent>\
             <mc:Choice Requires=\"a14\">{shape}</mc:Choice>\
             <mc:Fallback><pic><blipFill><a:blip r:embed=\"rIdFallback\"/></blipFill></pic>\
             </mc:Fallback></mc:AlternateContent></twoCellAnchor>"
        ));
        let parts = vec![
            (
                "xl/media/choice.png".to_string(),
                crate::test_support::build::png(),
            ),
            (
                "xl/media/fallback.png".to_string(),
                crate::test_support::build::png(),
            ),
        ];
        let rels = BTreeMap::from([
            ("rIdChoice".to_string(), "xl/media/choice.png".to_string()),
            (
                "rIdFallback".to_string(),
                "xl/media/fallback.png".to_string(),
            ),
            (
                "rIdObject".to_string(),
                "xl/embeddings/oleObject1.bin".to_string(),
            ),
        ]);
        let (streamed, tree) = both_probe_anchors(&xml, &parts, &rels);
        for (reader, anchor) in [("streamed", streamed), ("tree", tree)] {
            assert_eq!(anchor.embed.as_deref(), Some("rIdFallback"), "{reader}");
            assert_eq!(anchor.object, None, "{reader}");
        }
    }

    #[test]
    fn a_nested_alternate_inside_a_drawing_shape_is_resolved_like_the_tree() {
        let xfrm = "<a:xfrm><a:off x=\"0\" y=\"0\"/>\
             <a:ext cx=\"1270000\" cy=\"635000\"/></a:xfrm>";
        let shape = format!(
            "<sp><nvSpPr><cNvPr id=\"1\"/></nvSpPr><spPr>{xfrm}\
             <mc:AlternateContent><mc:Choice Requires=\"a14\">\
             <a:blipFill><a:blip r:embed=\"rIdChoice\"/></a:blipFill></mc:Choice>\
             <mc:Fallback><a:blipFill><a:blip r:embed=\"rIdNestedFallback\"/></a:blipFill>\
             </mc:Fallback></mc:AlternateContent></spPr>\
             <txBody><a:p><a:r><a:t>Text</a:t></a:r></a:p></txBody></sp>"
        );
        let xml = drawing_part(&format!(
            "<twoCellAnchor>{ANCHOR_BOX}<mc:AlternateContent>\
             <mc:Choice Requires=\"a14\">{shape}</mc:Choice>\
             <mc:Fallback><pic><blipFill><a:blip r:embed=\"rIdFallback\"/></blipFill></pic>\
             </mc:Fallback></mc:AlternateContent></twoCellAnchor>"
        ));
        let parts = vec![
            (
                "xl/media/choice.png".to_string(),
                crate::test_support::build::png(),
            ),
            (
                "xl/media/nested.png".to_string(),
                crate::test_support::build::png(),
            ),
            (
                "xl/media/fallback.png".to_string(),
                crate::test_support::build::png(),
            ),
        ];
        let rels = BTreeMap::from([
            ("rIdChoice".to_string(), "xl/media/choice.png".to_string()),
            (
                "rIdNestedFallback".to_string(),
                "xl/media/nested.png".to_string(),
            ),
            (
                "rIdFallback".to_string(),
                "xl/media/fallback.png".to_string(),
            ),
        ]);
        let (streamed, tree) = both_probe_anchors(&xml, &parts, &rels);
        for (reader, anchor) in [("streamed", streamed), ("tree", tree)] {
            assert_eq!(anchor.embed.as_deref(), Some("rIdChoice"), "{reader}");
        }
    }

    #[test]
    fn tree_and_streamed_branch_probes_agree_on_fills_and_transforms() {
        let fallback = "<pic><blipFill><a:blip r:embed=\"rIdFallback\"/></blipFill></pic>";
        let parts = vec![(
            "xl/media/fallback.png".to_string(),
            crate::test_support::build::png(),
        )];
        let rels = BTreeMap::from([(
            "rIdFallback".to_string(),
            "xl/media/fallback.png".to_string(),
        )]);
        let choices = [
            "<a:pattFill prst=\"pct5\"><a:fgClr><a:srgbClr val=\"FF0000\"/></a:fgClr>\
             <a:bgClr><a:srgbClr val=\"FFFFFF\"/></a:bgClr></a:pattFill>",
            "<a:xfrm><a:off x=\"0\" y=\"0\"/><a:ext cx=\"1270000\" cy=\"635000\"/></a:xfrm>",
            "<a:grpFill/>",
        ];
        for choice in choices {
            let xml = drawing_part(&format!(
                "<twoCellAnchor>{ANCHOR_BOX}<mc:AlternateContent>\
                 <mc:Choice Requires=\"a14\">{choice}</mc:Choice>\
                 <mc:Fallback>{fallback}</mc:Fallback></mc:AlternateContent></twoCellAnchor>"
            ));
            let (streamed, tree) = both_probe_anchors(&xml, &parts, &rels);
            for (reader, anchor) in [("streamed", streamed), ("tree", tree)] {
                assert_eq!(
                    anchor.embed.as_deref(),
                    Some("rIdFallback"),
                    "{reader}: {choice}"
                );
            }
        }
    }

    #[test]
    fn a_picture_branch_with_an_undecodable_blip_falls_through_on_both_probes() {
        let xml = drawing_part(&format!(
            "<twoCellAnchor>{ANCHOR_BOX}<mc:AlternateContent>\
             <mc:Choice Requires=\"a14\"><pic><blipFill><a:blip r:embed=\"rIdBad\"/></blipFill>\
             <spPr><a:solidFill><a:srgbClr val=\"FF0000\"/></a:solidFill></spPr></pic>\
             </mc:Choice><mc:Fallback><pic><blipFill><a:blip r:embed=\"rIdFallback\"/>\
             </blipFill></pic></mc:Fallback></mc:AlternateContent></twoCellAnchor>"
        ));
        let parts = vec![
            ("xl/media/bad.png".to_string(), b"not an image".to_vec()),
            (
                "xl/media/fallback.png".to_string(),
                crate::test_support::build::png(),
            ),
        ];
        let rels = BTreeMap::from([
            ("rIdBad".to_string(), "xl/media/bad.png".to_string()),
            (
                "rIdFallback".to_string(),
                "xl/media/fallback.png".to_string(),
            ),
        ]);
        let (streamed, tree) = both_probe_anchors(&xml, &parts, &rels);
        for (reader, anchor) in [("streamed", streamed), ("tree", tree)] {
            assert_eq!(anchor.embed.as_deref(), Some("rIdFallback"), "{reader}");
        }
    }

    #[test]
    fn a_nested_picture_property_alternate_does_not_make_an_undecodable_blip_branch_understood() {
        let xml = drawing_part(&format!(
            "<twoCellAnchor>{ANCHOR_BOX}<mc:AlternateContent>\
             <mc:Choice Requires=\"a14\"><pic><blipFill><a:blip r:embed=\"rIdBad\"/>\
             </blipFill><spPr><mc:AlternateContent><mc:Choice Requires=\"a14\">\
             <a:solidFill><a:srgbClr val=\"FF0000\"/></a:solidFill></mc:Choice>\
             <mc:Fallback><a:noFill/></mc:Fallback></mc:AlternateContent></spPr></pic>\
             </mc:Choice><mc:Fallback><pic><blipFill><a:blip r:embed=\"rIdFallback\"/>\
             </blipFill></pic></mc:Fallback></mc:AlternateContent></twoCellAnchor>"
        ));
        let parts = vec![
            ("xl/media/bad.png".to_string(), b"not an image".to_vec()),
            (
                "xl/media/fallback.png".to_string(),
                crate::test_support::build::png(),
            ),
        ];
        let rels = BTreeMap::from([
            ("rIdBad".to_string(), "xl/media/bad.png".to_string()),
            (
                "rIdFallback".to_string(),
                "xl/media/fallback.png".to_string(),
            ),
        ]);
        let (streamed, tree) = both_probe_anchors(&xml, &parts, &rels);
        for (reader, anchor) in [("streamed", streamed), ("tree", tree)] {
            assert_eq!(anchor.embed.as_deref(), Some("rIdFallback"), "{reader}");
        }
    }

    #[test]
    fn a_nested_blip_fill_alternate_with_a_non_picture_fill_falls_through_on_both_probes() {
        let xml = drawing_part(&format!(
            "<twoCellAnchor>{ANCHOR_BOX}<mc:AlternateContent>\
             <mc:Choice Requires=\"a14\"><pic><blipFill><mc:AlternateContent>\
             <mc:Choice Requires=\"a14\"><a:solidFill><a:srgbClr val=\"FF0000\"/>\
             </a:solidFill></mc:Choice><mc:Fallback><a:noFill/></mc:Fallback>\
             </mc:AlternateContent></blipFill></pic></mc:Choice>\
             <mc:Fallback><pic><blipFill><a:blip r:embed=\"rIdFallback\"/>\
             </blipFill></pic></mc:Fallback></mc:AlternateContent></twoCellAnchor>"
        ));
        let parts = vec![(
            "xl/media/fallback.png".to_string(),
            crate::test_support::build::png(),
        )];
        let rels = BTreeMap::from([(
            "rIdFallback".to_string(),
            "xl/media/fallback.png".to_string(),
        )]);
        let (streamed, tree) = both_probe_anchors(&xml, &parts, &rels);
        for (reader, anchor) in [("streamed", streamed), ("tree", tree)] {
            assert_eq!(anchor.embed.as_deref(), Some("rIdFallback"), "{reader}");
        }
    }

    #[test]
    fn a_nested_picture_property_alternate_with_still_markup_is_understood_on_both_probes() {
        let xml = drawing_part(&format!(
            "<twoCellAnchor>{ANCHOR_BOX}<mc:AlternateContent>\
             <mc:Choice Requires=\"a14\"><pic><blipFill><a:blip r:embed=\"rIdBad\"/>\
             </blipFill><spPr><mc:AlternateContent><mc:Choice Requires=\"a14\">\
             <aink:ink r:embed=\"rIdInk\"/></mc:Choice>\
             <mc:Fallback><a:noFill/></mc:Fallback></mc:AlternateContent></spPr></pic>\
             </mc:Choice><mc:Fallback><sp><spPr><a:solidFill>\
             <a:srgbClr val=\"00FF00\"/></a:solidFill></spPr></sp>\
             </mc:Fallback></mc:AlternateContent></twoCellAnchor>"
        ));
        let parts = vec![("xl/media/bad.png".to_string(), b"not an image".to_vec())];
        let rels = BTreeMap::from([
            ("rIdBad".to_string(), "xl/media/bad.png".to_string()),
            ("rIdInk".to_string(), "xl/ink/ink1.xml".to_string()),
        ]);
        let (streamed, tree) = both_probe_anchors(&xml, &parts, &rels);
        for (reader, anchor) in [("streamed", streamed), ("tree", tree)] {
            assert!(anchor.ink, "{reader}");
            assert_eq!(anchor.embed.as_deref(), Some("rIdBad"), "{reader}");
        }
    }

    #[test]
    fn a_fallback_picture_with_nested_still_markup_is_understood_on_both_probes() {
        let xml = drawing_part(&format!(
            "<twoCellAnchor>{ANCHOR_BOX}<mc:AlternateContent>\
             <mc:Choice Requires=\"a14\"><pic><nvPicPr><cNvPr id=\"1\"/><nvPr>\
             <am3d:model3d r:embed=\"rIdModel\"/></nvPr></nvPicPr></pic></mc:Choice>\
             <mc:Fallback><pic><spPr><mc:AlternateContent><mc:Choice Requires=\"a14\">\
             <aink:ink r:embed=\"rIdInk\"/></mc:Choice>\
             <mc:Fallback><a:noFill/></mc:Fallback></mc:AlternateContent></spPr></pic>\
             </mc:Fallback></mc:AlternateContent></twoCellAnchor>"
        ));
        let rels = BTreeMap::from([
            ("rIdModel".to_string(), "xl/media/model.glb".to_string()),
            ("rIdInk".to_string(), "xl/ink/ink1.xml".to_string()),
        ]);
        let (streamed, tree) = both_probe_anchors(&xml, &[], &rels);
        for (reader, anchor) in [("streamed", streamed), ("tree", tree)] {
            assert!(anchor.ink, "{reader}");
            assert!(!anchor.model, "{reader}");
        }
    }

    #[test]
    fn a_probe_carries_a_groups_fill_into_a_nested_grp_fill_choice() {
        let xfrm = "<a:xfrm><a:off x=\"0\" y=\"0\"/>\
             <a:ext cx=\"1270000\" cy=\"635000\"/></a:xfrm>";
        let group_xfrm = "<a:xfrm><a:off x=\"0\" y=\"0\"/>\
             <a:ext cx=\"1270000\" cy=\"635000\"/><a:chOff x=\"0\" y=\"0\"/>\
             <a:chExt cx=\"1270000\" cy=\"635000\"/></a:xfrm>";
        let shape = format!(
            "<sp><nvSpPr><cNvPr id=\"1\"/></nvSpPr><spPr>{xfrm}\
             <mc:AlternateContent><mc:Choice Requires=\"a14\"><a:grpFill/></mc:Choice>\
             <mc:Fallback><a:noFill/></mc:Fallback></mc:AlternateContent></spPr></sp>"
        );
        let group = format!(
            "<grpSp><grpSpPr>{group_xfrm}<a:solidFill><a:srgbClr val=\"FF0000\"/>\
             </a:solidFill></grpSpPr>{shape}</grpSp>"
        );
        let xml = drawing_part(&format!(
            "<twoCellAnchor>{ANCHOR_BOX}<mc:AlternateContent>\
             <mc:Choice Requires=\"a14\">{group}</mc:Choice>\
             <mc:Fallback><pic><blipFill><a:blip r:embed=\"rIdFallback\"/></blipFill></pic>\
             </mc:Fallback></mc:AlternateContent></twoCellAnchor>"
        ));
        let parts = vec![(
            "xl/media/fallback.png".to_string(),
            crate::test_support::build::png(),
        )];
        let rels = BTreeMap::from([(
            "rIdFallback".to_string(),
            "xl/media/fallback.png".to_string(),
        )]);
        let (streamed, tree) = both_probe_anchors(&xml, &parts, &rels);
        for (reader, anchor) in [("streamed", streamed), ("tree", tree)] {
            assert_eq!(anchor.embed, None, "{reader}");
        }
    }

    #[test]
    fn a_group_properties_alternate_transform_sets_the_probed_shape_frame() {
        let zero = "<a:xfrm><a:off x=\"0\" y=\"0\"/>\
             <a:ext cx=\"0\" cy=\"0\"/><a:chOff x=\"0\" y=\"0\"/>\
             <a:chExt cx=\"1270000\" cy=\"635000\"/></a:xfrm>";
        let positive = "<a:xfrm><a:off x=\"0\" y=\"0\"/>\
             <a:ext cx=\"1270000\" cy=\"635000\"/><a:chOff x=\"0\" y=\"0\"/>\
             <a:chExt cx=\"1270000\" cy=\"635000\"/></a:xfrm>";
        let outer = "<a:xfrm><a:off x=\"0\" y=\"0\"/>\
             <a:ext cx=\"1270000\" cy=\"635000\"/><a:chOff x=\"0\" y=\"0\"/>\
             <a:chExt cx=\"1270000\" cy=\"635000\"/></a:xfrm>";
        let properties = format!(
            "<mc:AlternateContent><mc:Choice Requires=\"a14\">{zero}\
             <a:solidFill><a:srgbClr val=\"FF0000\"/></a:solidFill></mc:Choice>\
             <mc:Fallback>{positive}<a:solidFill><a:srgbClr val=\"00FF00\"/></a:solidFill>\
             </mc:Fallback></mc:AlternateContent>"
        );
        let shape = "<sp><nvSpPr><cNvPr id=\"1\"/></nvSpPr><spPr>\
             <a:solidFill><a:srgbClr val=\"0000FF\"/></a:solidFill></spPr></sp>";
        let group = format!(
            "<grpSp><grpSpPr>{outer}</grpSpPr>\
             <grpSp><grpSpPr>{properties}</grpSpPr>{shape}</grpSp></grpSp>"
        );
        let xml = drawing_part(&format!(
            "<twoCellAnchor>{ANCHOR_BOX}<mc:AlternateContent>\
             <mc:Choice Requires=\"a14\">{group}</mc:Choice>\
             <mc:Fallback><pic><blipFill><a:blip r:embed=\"rIdFallback\"/></blipFill></pic>\
             </mc:Fallback></mc:AlternateContent></twoCellAnchor>"
        ));
        let parts = vec![(
            "xl/media/fallback.png".to_string(),
            crate::test_support::build::png(),
        )];
        let rels = BTreeMap::from([(
            "rIdFallback".to_string(),
            "xl/media/fallback.png".to_string(),
        )]);
        let (streamed, tree) = both_probe_anchors(&xml, &parts, &rels);
        for (reader, anchor) in [("streamed", streamed), ("tree", tree)] {
            assert_eq!(anchor.embed.as_deref(), Some("rIdFallback"), "{reader}");
        }
    }

    #[test]
    fn a_filled_empty_group_does_not_take_a_branch_over_its_fallback() {
        let group_xfrm = "<a:xfrm><a:off x=\"0\" y=\"0\"/>\
             <a:ext cx=\"1270000\" cy=\"635000\"/><a:chOff x=\"0\" y=\"0\"/>\
             <a:chExt cx=\"1270000\" cy=\"635000\"/></a:xfrm>";
        let group = format!(
            "<grpSp><grpSpPr>{group_xfrm}<a:solidFill><a:srgbClr val=\"FF0000\"/>\
             </a:solidFill></grpSpPr></grpSp>"
        );
        let xml = drawing_part(&format!(
            "<twoCellAnchor>{ANCHOR_BOX}<mc:AlternateContent>\
             <mc:Choice Requires=\"a14\">{group}</mc:Choice>\
             <mc:Fallback><pic><blipFill><a:blip r:embed=\"rIdFallback\"/></blipFill></pic>\
             </mc:Fallback></mc:AlternateContent></twoCellAnchor>"
        ));
        let parts = vec![(
            "xl/media/fallback.png".to_string(),
            crate::test_support::build::png(),
        )];
        let rels = BTreeMap::from([(
            "rIdFallback".to_string(),
            "xl/media/fallback.png".to_string(),
        )]);
        let (streamed, tree) = both_probe_anchors(&xml, &parts, &rels);
        for (reader, anchor) in [("streamed", streamed), ("tree", tree)] {
            assert_eq!(anchor.embed.as_deref(), Some("rIdFallback"), "{reader}");
        }
    }

    #[test]
    fn an_object_preview_fallback_names_its_effect_once() {
        let svg = "<a:blip r:embed=\"rIdMissing\"><a:extLst><a:ext \
             uri=\"{96DAC541-7B7A-43D3-8B79-37D633B846F1}\">\
             <asvg:svgBlip xmlns:asvg=\"http://schemas.microsoft.com/office/drawing/2016/SVG/main\" \
             r:embed=\"rIdSvg\"/></a:ext></a:extLst></a:blip>";
        let anchor = format!(
            "{ANCHOR_BOX}<sp><nvSpPr><cNvPr id=\"1025\" name=\"Object 1\"/><nvPr>\
             <p:oleObj r:id=\"rId2\"><p:pic><p:blipFill>{svg}</p:blipFill></p:pic>\
             </p:oleObj></nvPr></nvSpPr><spPr>\
             <a:xfrm><a:off x=\"0\" y=\"0\"/><a:ext cx=\"1270000\" cy=\"635000\"/></a:xfrm>\
             <a:blipFill><a:blip r:embed=\"rIdMissing\"/></a:blipFill>\
             <a:effectLst><a:glow rad=\"63500\"><a:srgbClr val=\"FF0000\"/></a:glow>\
             </a:effectLst></spPr></sp>"
        );
        let mut parts = drawing_book(
            &object_stating("shapeId=\"1025\""),
            &[anchor],
            &[("rIdMissing", "missing.png"), ("rIdSvg", "image.svg")],
            &["missing.png", "image.svg"],
        );
        real_png(&mut parts, "xl/media/image.svg");
        let laid = laid_out(&parts, Faces::carried()).expect("it renders");
        let page = &laid.pages[0];
        assert_eq!(pictures_of(&page.items).len(), 1);
        let effects = page.report.unshown.count(UnshownKind::ShapeEffect)
            + page.report.unshown.count(UnshownKind::PictureEffect);
        assert_eq!(effects, 1, "{:?}", page.report.unshown);
    }

    #[test]
    fn an_object_preview_fallback_names_a_style_effect_once() {
        let svg = "<a:blip r:embed=\"rIdMissing\"><a:extLst><a:ext \
             uri=\"{96DAC541-7B7A-43D3-8B79-37D633B846F1}\">\
             <asvg:svgBlip xmlns:asvg=\"http://schemas.microsoft.com/office/drawing/2016/SVG/main\" \
             r:embed=\"rIdSvg\"/></a:ext></a:extLst></a:blip>";
        let anchor = format!(
            "{ANCHOR_BOX}<sp><nvSpPr><cNvPr id=\"1025\" name=\"Object 1\"/><nvPr>\
             <p:oleObj r:id=\"rId2\"><p:pic><p:blipFill>{svg}</p:blipFill></p:pic>\
             </p:oleObj></nvPr></nvSpPr><spPr>\
             <a:xfrm><a:off x=\"0\" y=\"0\"/><a:ext cx=\"1270000\" cy=\"635000\"/></a:xfrm>\
             <a:blipFill><a:blip r:embed=\"rIdMissing\"/></a:blipFill></spPr>\
             <style><a:effectRef idx=\"bad\"/></style></sp>"
        );
        let mut parts = drawing_book(
            &object_stating("shapeId=\"1025\""),
            &[anchor],
            &[("rIdMissing", "missing.png"), ("rIdSvg", "image.svg")],
            &["missing.png", "image.svg"],
        );
        real_png(&mut parts, "xl/media/image.svg");
        let laid = laid_out(&parts, Faces::carried()).expect("it renders");
        let page = &laid.pages[0];
        assert_eq!(pictures_of(&page.items).len(), 1);
        let effects = page.report.unshown.count(UnshownKind::ShapeEffect)
            + page.report.unshown.count(UnshownKind::PictureEffect);
        assert_eq!(effects, 1, "{:?}", page.report.unshown);
    }

    #[test]
    fn a_grp_fill_choice_inside_a_grouped_shape_requires_a_drawable_group_picture() {
        let xfrm = "<a:xfrm><a:off x=\"0\" y=\"0\"/>\
             <a:ext cx=\"1270000\" cy=\"635000\"/></a:xfrm>";
        let group_xfrm = "<a:xfrm><a:off x=\"0\" y=\"0\"/>\
             <a:ext cx=\"1270000\" cy=\"635000\"/><a:chOff x=\"0\" y=\"0\"/>\
             <a:chExt cx=\"1270000\" cy=\"635000\"/></a:xfrm>";
        let shape = format!(
            "<sp><nvSpPr><cNvPr id=\"1\"/></nvSpPr><spPr>{xfrm}\
             <mc:AlternateContent><mc:Choice Requires=\"a14\"><a:grpFill/></mc:Choice>\
             <mc:Fallback><a:solidFill><a:srgbClr val=\"FF0000\"/></a:solidFill></mc:Fallback>\
             </mc:AlternateContent></spPr></sp>"
        );
        let group = format!(
            "<grpSp><grpSpPr>{group_xfrm}<a:blipFill><a:blip r:embed=\"rIdMissing\"/>\
             </a:blipFill></grpSpPr>{shape}</grpSp>"
        );
        let xml = drawing_part(&format!(
            "<twoCellAnchor>{ANCHOR_BOX}<mc:AlternateContent>\
             <mc:Choice Requires=\"a14\">{group}</mc:Choice>\
             <mc:Fallback><pic><blipFill><a:blip r:embed=\"rIdFallback\"/></blipFill></pic>\
             </mc:Fallback></mc:AlternateContent></twoCellAnchor>"
        ));
        let parts = vec![(
            "xl/media/fallback.png".to_string(),
            crate::test_support::build::png(),
        )];
        let rels = BTreeMap::from([
            ("rIdMissing".to_string(), "xl/media/missing.png".to_string()),
            (
                "rIdFallback".to_string(),
                "xl/media/fallback.png".to_string(),
            ),
        ]);
        let (streamed, tree) = both_probe_anchors(&xml, &parts, &rels);
        for (reader, anchor) in [("streamed", streamed), ("tree", tree)] {
            assert_eq!(anchor.embed.as_deref(), Some("rIdMissing"), "{reader}");
        }
    }

    #[test]
    fn a_group_picture_fill_zeroed_by_its_enclosing_group_takes_the_fallback() {
        let zero = "<a:xfrm><a:off x=\"0\" y=\"0\"/>\
             <a:ext cx=\"0\" cy=\"0\"/><a:chOff x=\"0\" y=\"0\"/>\
             <a:chExt cx=\"1270000\" cy=\"635000\"/></a:xfrm>";
        let positive = "<a:xfrm><a:off x=\"0\" y=\"0\"/>\
             <a:ext cx=\"1270000\" cy=\"635000\"/><a:chOff x=\"0\" y=\"0\"/>\
             <a:chExt cx=\"1270000\" cy=\"635000\"/></a:xfrm>";
        let inner = format!(
            "<grpSp><grpSpPr>{positive}<a:blipFill><a:blip r:embed=\"rIdChoice\"/>\
             </a:blipFill></grpSpPr></grpSp>"
        );
        let middle = format!("<grpSp><grpSpPr>{zero}</grpSpPr>{inner}</grpSp>");
        let outer = format!("<grpSp><grpSpPr>{positive}</grpSpPr>{middle}</grpSp>");
        let xml = drawing_part(&format!(
            "<twoCellAnchor>{ANCHOR_BOX}<mc:AlternateContent>\
             <mc:Choice Requires=\"a14\">{outer}</mc:Choice>\
             <mc:Fallback><pic><blipFill><a:blip r:embed=\"rIdFallback\"/></blipFill></pic>\
             </mc:Fallback></mc:AlternateContent></twoCellAnchor>"
        ));
        let parts = vec![
            (
                "xl/media/choice.png".to_string(),
                crate::test_support::build::png(),
            ),
            (
                "xl/media/fallback.png".to_string(),
                crate::test_support::build::png(),
            ),
        ];
        let rels = BTreeMap::from([
            ("rIdChoice".to_string(), "xl/media/choice.png".to_string()),
            (
                "rIdFallback".to_string(),
                "xl/media/fallback.png".to_string(),
            ),
        ]);
        let (streamed, tree) = both_probe_anchors(&xml, &parts, &rels);
        for (reader, anchor) in [("streamed", streamed), ("tree", tree)] {
            assert_eq!(anchor.embed.as_deref(), Some("rIdFallback"), "{reader}");
        }
    }

    #[test]
    fn an_object_shape_with_a_non_drawing_own_frame_falls_back_to_its_picture() {
        let content = format!(
            "{ANCHOR_BOX}<mc:AlternateContent><mc:Choice Requires=\"a14\">\
             <sp><nvSpPr><cNvPr id=\"1025\" name=\"Object 1\"/><nvPr>\
             <p:oleObj r:id=\"rIdObject\"><p:pic><p:blipFill>\
             <a:blip r:embed=\"rIdPreview\"/></p:blipFill></p:pic></p:oleObj>\
             </nvPr></nvSpPr><spPr><a:xfrm><a:off x=\"0\" y=\"0\"/>\
             <a:ext cx=\"0\" cy=\"0\"/></a:xfrm></spPr></sp></mc:Choice>\
             <mc:Fallback><pic><blipFill><a:blip r:embed=\"rIdFallback\"/>\
             </blipFill></pic></mc:Fallback></mc:AlternateContent>"
        );
        let parts = vec![
            (
                "xl/media/preview.png".to_string(),
                crate::test_support::build::png(),
            ),
            (
                "xl/media/fallback.png".to_string(),
                crate::test_support::build::png(),
            ),
        ];
        let rels = BTreeMap::from([
            ("rIdPreview".to_string(), "xl/media/preview.png".to_string()),
            (
                "rIdFallback".to_string(),
                "xl/media/fallback.png".to_string(),
            ),
        ]);
        let (streamed, tree) = both_probe_anchors(
            &drawing_part(&format!("<twoCellAnchor>{content}</twoCellAnchor>")),
            &parts,
            &rels,
        );
        for (reader, anchor) in [("streamed", streamed), ("tree", tree)] {
            assert_eq!(anchor.embed.as_deref(), Some("rIdFallback"), "{reader}");
        }
        let mut parts = drawing_book(
            &object_stating("shapeId=\"1025\""),
            &[content],
            &[
                ("rIdPreview", "preview.png"),
                ("rIdFallback", "fallback.png"),
            ],
            &["preview.png", "fallback.png"],
        );
        real_png(&mut parts, "xl/media/preview.png");
        real_png(&mut parts, "xl/media/fallback.png");
        let laid = laid_out(&parts, Faces::carried()).expect("it renders");
        let page = &laid.pages[0];
        assert_eq!(page.report.unshown.count(UnshownKind::Object), 0);
        assert_eq!(pictures_of(&page.items).len(), 1);
    }

    #[test]
    fn a_zero_frame_object_with_only_an_undecodable_svg_preview_names_it_undecodable() {
        let svg = "<a:blip r:embed=\"rIdMissing\"><a:extLst><a:ext \
             uri=\"{96DAC541-7B7A-43D3-8B79-37D633B846F1}\">\
             <asvg:svgBlip xmlns:asvg=\"http://schemas.microsoft.com/office/drawing/2016/SVG/main\" \
             r:embed=\"rIdSvgMissing\"/></a:ext></a:extLst></a:blip>";
        let anchor = format!(
            "{ANCHOR_BOX}<sp><nvSpPr><cNvPr id=\"1025\" name=\"Object 1\"/><nvPr>\
             <p:oleObj r:id=\"rIdObject\"><p:pic><p:blipFill>{svg}</p:blipFill></p:pic>\
             </p:oleObj></nvPr></nvSpPr><spPr><a:xfrm><a:off x=\"0\" y=\"0\"/>\
             <a:ext cx=\"0\" cy=\"0\"/></a:xfrm></spPr></sp>"
        );
        let parts = drawing_book(
            &object_stating("shapeId=\"1025\""),
            &[anchor],
            &[
                ("rIdMissing", "missing.png"),
                ("rIdSvgMissing", "missing.svg"),
            ],
            &["missing.png", "missing.svg"],
        );
        let laid = laid_out(&parts, Faces::carried()).expect("it renders");
        let page = &laid.pages[0];
        let mark = vocabulary().marks.get("render_object_preview_undecodable");
        assert!(page.report.notes.iter().any(|note| note == mark));
    }

    #[test]
    fn a_picture_with_a_decodable_svg_part_draws_it() {
        let choice = "<pic><nvPicPr><cNvPr id=\"1\" name=\"Picture\" descr=\"Choice\"/>\
             </nvPicPr><spPr><a:xfrm><a:off x=\"0\" y=\"0\"/>\
             <a:ext cx=\"1270000\" cy=\"635000\"/></a:xfrm></spPr>\
             <blipFill><a:blip r:embed=\"rIdMissing\"><a:extLst><a:ext \
             uri=\"{96DAC541-7B7A-43D3-8B79-37D633B846F1}\">\
             <asvg:svgBlip xmlns:asvg=\"http://schemas.microsoft.com/office/drawing/2016/SVG/main\" \
             r:embed=\"rIdSvg\"/></a:ext></a:extLst></a:blip></blipFill></pic>";
        let fallback = "<pic><nvPicPr><cNvPr id=\"2\" name=\"Picture\" descr=\"Fallback\"/>\
             </nvPicPr><spPr><a:xfrm><a:off x=\"0\" y=\"0\"/>\
             <a:ext cx=\"1270000\" cy=\"635000\"/></a:xfrm></spPr>\
             <blipFill><a:blip r:embed=\"rIdFallback\"/></blipFill></pic>";
        let mut parts = drawing_book(
            "",
            &[format!(
                "{ANCHOR_BOX}<mc:AlternateContent><mc:Choice Requires=\"a14\">{choice}</mc:Choice>\
                 <mc:Fallback>{fallback}</mc:Fallback></mc:AlternateContent>"
            )],
            &[
                ("rIdMissing", "missing.png"),
                ("rIdSvg", "image.svg"),
                ("rIdFallback", "fallback.png"),
            ],
            &["image.svg", "fallback.png"],
        );
        real_png(&mut parts, "xl/media/image.svg");
        real_png(&mut parts, "xl/media/fallback.png");
        let laid = laid_out(&parts, Faces::carried()).expect("it renders");
        let page = &laid.pages[0];
        assert_eq!(pictures_of(&page.items).len(), 1);
        assert_eq!(page.report.unshown.count(UnshownKind::Picture), 0);
        assert!(
            page.report.notes.iter().any(|note| note.contains("Choice")),
            "{:?}",
            page.report.notes
        );
        assert!(
            page.report
                .notes
                .iter()
                .all(|note| !note.contains("Fallback")),
            "{:?}",
            page.report.notes
        );
    }

    #[test]
    fn a_nested_alternate_in_a_grouped_picture_reads_the_complete_frame() {
        let picture = "<pic><blipFill><mc:AlternateContent><mc:Choice Requires=\"a14\">\
             <a:blip r:embed=\"rIdChoice\"/></mc:Choice>\
             <mc:Fallback><a:blip r:embed=\"rIdFallback\"/></mc:Fallback>\
             </mc:AlternateContent></blipFill><spPr><a:xfrm><a:off x=\"0\" y=\"0\"/>\
             <a:ext cx=\"0\" cy=\"0\"/></a:xfrm></spPr></pic>";
        let shape = "<sp><nvSpPr><cNvPr id=\"9\"/></nvSpPr><spPr>\
             <a:xfrm><a:off x=\"0\" y=\"0\"/><a:ext cx=\"1270000\" cy=\"635000\"/></a:xfrm>\
             <a:solidFill><a:srgbClr val=\"FF0000\"/></a:solidFill></spPr></sp>";
        let group = format!(
            "<grpSp><grpSpPr><a:xfrm><a:off x=\"0\" y=\"0\"/>\
             <a:ext cx=\"1270000\" cy=\"635000\"/><a:chOff x=\"0\" y=\"0\"/>\
             <a:chExt cx=\"1270000\" cy=\"635000\"/></a:xfrm></grpSpPr>{shape}{picture}</grpSp>"
        );
        let xml = drawing_part(&format!(
            "<twoCellAnchor>{ANCHOR_BOX}<mc:AlternateContent>\
             <mc:Choice Requires=\"a14\">{group}</mc:Choice>\
             <mc:Fallback><pic><blipFill><a:blip r:embed=\"rIdFallback\"/></blipFill></pic>\
             </mc:Fallback></mc:AlternateContent></twoCellAnchor>"
        ));
        let parts = vec![
            (
                "xl/media/choice.png".to_string(),
                crate::test_support::build::png(),
            ),
            (
                "xl/media/fallback.png".to_string(),
                crate::test_support::build::png(),
            ),
        ];
        let rels = BTreeMap::from([
            ("rIdChoice".to_string(), "xl/media/choice.png".to_string()),
            (
                "rIdFallback".to_string(),
                "xl/media/fallback.png".to_string(),
            ),
        ]);
        let (streamed, tree) = both_probe_anchors(&xml, &parts, &rels);
        for (reader, anchor) in [("streamed", streamed), ("tree", tree)] {
            assert_eq!(anchor.embed.as_deref(), Some("rIdFallback"), "{reader}");
        }
    }

    #[test]
    fn a_deep_picture_property_subtree_clips_like_the_tree() {
        let mut deep = String::new();
        for _ in 0..140 {
            deep.push_str("<a:e>");
        }
        for _ in 0..140 {
            deep.push_str("</a:e>");
        }
        let picture = format!(
            "<pic><blipFill><mc:AlternateContent><mc:Choice Requires=\"a14\">\
             <a:blip r:embed=\"rIdChoice\"/></mc:Choice>\
             <mc:Fallback><a:blip r:embed=\"rIdFallback\"/></mc:Fallback>\
             </mc:AlternateContent></blipFill><spPr><a:xfrm><a:off x=\"0\" y=\"0\"/>\
             <a:ext cx=\"0\" cy=\"0\"/></a:xfrm>{deep}</spPr></pic>"
        );
        let group = format!(
            "<grpSp><grpSpPr><a:xfrm><a:off x=\"0\" y=\"0\"/>\
             <a:ext cx=\"1270000\" cy=\"635000\"/><a:chOff x=\"0\" y=\"0\"/>\
             <a:chExt cx=\"1270000\" cy=\"635000\"/></a:xfrm></grpSpPr>{picture}</grpSp>"
        );
        let xml = drawing_part(&format!(
            "<twoCellAnchor>{ANCHOR_BOX}{group}</twoCellAnchor>"
        ));
        let parts = vec![
            (
                "xl/media/choice.png".to_string(),
                crate::test_support::build::png(),
            ),
            (
                "xl/media/fallback.png".to_string(),
                crate::test_support::build::png(),
            ),
        ];
        let rels = BTreeMap::from([
            ("rIdChoice".to_string(), "xl/media/choice.png".to_string()),
            (
                "rIdFallback".to_string(),
                "xl/media/fallback.png".to_string(),
            ),
        ]);
        let package = Package::new(&parts);
        let theme = paint::ThemeScheme::default();
        let map = BTreeMap::new();
        let context = paint::Context::plain(&theme, &map);
        let (anchors, fault) = anchors(
            xml.as_bytes(),
            &package,
            &rels,
            &context,
            Faces::carried(),
            &SheetMetrics::default(),
        );
        assert_eq!(fault, Some(crate::render::PartBound::Depth));
        assert_eq!(anchors.len(), 1);
        let (root, _) = crate::render::xml::tree(xml.as_bytes()).expect("a drawing tree");
        let planned = planned_anchors(
            &root,
            &package,
            &rels,
            &context,
            Faces::carried(),
            &SheetMetrics::default(),
        );
        assert_eq!(planned.len(), 1);
        for (reader, anchor) in [("streamed", &anchors[0]), ("tree", &planned[0].anchor)] {
            assert_eq!(anchor.embed.as_deref(), Some("rIdFallback"), "{reader}");
        }
    }

    #[test]
    fn a_group_picture_fill_with_an_svg_part_is_understood() {
        let group = "<grpSp><grpSpPr><a:xfrm><a:off x=\"0\" y=\"0\"/>\
             <a:ext cx=\"1270000\" cy=\"635000\"/><a:chOff x=\"0\" y=\"0\"/>\
             <a:chExt cx=\"1270000\" cy=\"635000\"/></a:xfrm>\
             <a:blipFill><a:blip r:embed=\"rIdMissing\"><a:extLst><a:ext \
             uri=\"{96DAC541-7B7A-43D3-8B79-37D633B846F1}\">\
             <asvg:svgBlip xmlns:asvg=\"http://schemas.microsoft.com/office/drawing/2016/SVG/main\" \
             r:embed=\"rIdSvg\"/></a:ext></a:extLst></a:blip></a:blipFill></grpSpPr></grpSp>";
        let xml = drawing_part(&format!(
            "<twoCellAnchor>{ANCHOR_BOX}<mc:AlternateContent>\
             <mc:Choice Requires=\"a14\">{group}</mc:Choice>\
             <mc:Fallback><pic><blipFill><a:blip r:embed=\"rIdFallback\"/></blipFill></pic>\
             </mc:Fallback></mc:AlternateContent></twoCellAnchor>"
        ));
        let parts = vec![
            (
                "xl/media/image.svg".to_string(),
                crate::test_support::build::png(),
            ),
            (
                "xl/media/fallback.png".to_string(),
                crate::test_support::build::png(),
            ),
        ];
        let rels = BTreeMap::from([
            ("rIdMissing".to_string(), "xl/media/missing.png".to_string()),
            ("rIdSvg".to_string(), "xl/media/image.svg".to_string()),
            (
                "rIdFallback".to_string(),
                "xl/media/fallback.png".to_string(),
            ),
        ]);
        let (streamed, tree) = both_probe_anchors(&xml, &parts, &rels);
        for (reader, anchor) in [("streamed", streamed), ("tree", tree)] {
            assert_eq!(anchor.embed.as_deref(), Some("rIdMissing"), "{reader}");
            assert_eq!(anchor.svg_embed.as_deref(), Some("rIdSvg"), "{reader}");
        }
    }

    #[test]
    fn an_am3d_blip_svg_is_read_by_both_probes() {
        let model = "<pic><nvPicPr><cNvPr id=\"1\"/><nvPr>\
             <am3d:model3d r:embed=\"rIdModel\"/></nvPr></nvPicPr>\
             <blipFill><am3d:blip r:embed=\"rIdMissing\"><a:extLst><a:ext \
             uri=\"{96DAC541-7B7A-43D3-8B79-37D633B846F1}\">\
             <asvg:svgBlip xmlns:asvg=\"http://schemas.microsoft.com/office/drawing/2016/SVG/main\" \
             r:embed=\"rIdSvg\"/></a:ext></a:extLst></am3d:blip></blipFill></pic>";
        let xml = drawing_part(&format!(
            "<twoCellAnchor>{ANCHOR_BOX}{model}</twoCellAnchor>"
        ));
        let rels = BTreeMap::from([
            ("rIdModel".to_string(), "xl/media/model.glb".to_string()),
            ("rIdMissing".to_string(), "xl/media/missing.png".to_string()),
            ("rIdSvg".to_string(), "xl/media/image.svg".to_string()),
        ]);
        let (streamed, tree) = both_probe_anchors(&xml, &[], &rels);
        for (reader, anchor) in [("streamed", streamed), ("tree", tree)] {
            assert_eq!(anchor.poster.as_deref(), Some("rIdMissing"), "{reader}");
            assert_eq!(anchor.svg_embed.as_deref(), Some("rIdSvg"), "{reader}");
        }
    }

    #[test]
    fn a_still_markup_choice_with_an_svg_part_is_understood() {
        let ink = "<pic><nvPicPr><cNvPr id=\"1\"/><nvPr>\
             <aink:ink r:embed=\"rIdInk\"/></nvPr></nvPicPr>\
             <blipFill><a:blip r:embed=\"rIdMissing\"><a:extLst><a:ext \
             uri=\"{96DAC541-7B7A-43D3-8B79-37D633B846F1}\">\
             <asvg:svgBlip xmlns:asvg=\"http://schemas.microsoft.com/office/drawing/2016/SVG/main\" \
             r:embed=\"rIdSvg\"/></a:ext></a:extLst></a:blip></blipFill></pic>";
        let xml = drawing_part(&format!(
            "<twoCellAnchor>{ANCHOR_BOX}<mc:AlternateContent>\
             <mc:Choice Requires=\"a14\">{ink}</mc:Choice>\
             <mc:Fallback><pic><blipFill><a:blip r:embed=\"rIdFallback\"/></blipFill></pic>\
             </mc:Fallback></mc:AlternateContent></twoCellAnchor>"
        ));
        let parts = vec![
            (
                "xl/media/image.svg".to_string(),
                crate::test_support::build::png(),
            ),
            (
                "xl/media/fallback.png".to_string(),
                crate::test_support::build::png(),
            ),
        ];
        let rels = BTreeMap::from([
            ("rIdInk".to_string(), "xl/ink/ink1.xml".to_string()),
            ("rIdMissing".to_string(), "xl/media/missing.png".to_string()),
            ("rIdSvg".to_string(), "xl/media/image.svg".to_string()),
            (
                "rIdFallback".to_string(),
                "xl/media/fallback.png".to_string(),
            ),
        ]);
        let (streamed, tree) = both_probe_anchors(&xml, &parts, &rels);
        for (reader, anchor) in [("streamed", streamed), ("tree", tree)] {
            assert!(anchor.ink, "{reader}");
            assert_eq!(anchor.embed.as_deref(), Some("rIdMissing"), "{reader}");
            assert_eq!(anchor.svg_embed.as_deref(), Some("rIdSvg"), "{reader}");
        }
    }

    #[test]
    fn a_still_markup_choice_with_an_svg_fallback_still_is_understood() {
        let ink = "<pic><nvPicPr><cNvPr id=\"1\"/><nvPr>\
             <aink:ink r:embed=\"rIdInk\"/></nvPr></nvPicPr></pic>";
        let fallback = "<pic><blipFill><a:blip r:embed=\"rIdFallbackMissing\"><a:extLst><a:ext \
             uri=\"{96DAC541-7B7A-43D3-8B79-37D633B846F1}\">\
             <asvg:svgBlip xmlns:asvg=\"http://schemas.microsoft.com/office/drawing/2016/SVG/main\" \
             r:embed=\"rIdSvg\"/></a:ext></a:extLst></a:blip></blipFill></pic>";
        let xml = drawing_part(&format!(
            "<twoCellAnchor>{ANCHOR_BOX}<mc:AlternateContent>\
             <mc:Choice Requires=\"a14\">{ink}</mc:Choice>\
             <mc:Fallback>{fallback}</mc:Fallback></mc:AlternateContent></twoCellAnchor>"
        ));
        let parts = vec![(
            "xl/media/image.svg".to_string(),
            crate::test_support::build::png(),
        )];
        let rels = BTreeMap::from([
            ("rIdInk".to_string(), "xl/ink/ink1.xml".to_string()),
            (
                "rIdFallbackMissing".to_string(),
                "xl/media/missing.png".to_string(),
            ),
            ("rIdSvg".to_string(), "xl/media/image.svg".to_string()),
        ]);
        let (streamed, tree) = both_probe_anchors(&xml, &parts, &rels);
        for (reader, anchor) in [("streamed", streamed), ("tree", tree)] {
            assert!(anchor.ink, "{reader}");
            assert_eq!(
                anchor.embed.as_deref(),
                Some("rIdFallbackMissing"),
                "{reader}"
            );
            assert_eq!(anchor.svg_embed.as_deref(), Some("rIdSvg"), "{reader}");
        }
    }

    #[test]
    fn a_streamed_probe_refuses_a_part_past_the_element_bound() {
        let xml = drawing_part(&format!("<twoCellAnchor>{ANCHOR_BOX}<sp/></twoCellAnchor>"));
        let package = Package::new(&[]);
        let theme = paint::ThemeScheme::default();
        let map = BTreeMap::new();
        let context = paint::Context::plain(&theme, &map);
        let rels = BTreeMap::new();
        let (anchors, fault) = anchors_within(
            xml.as_bytes(),
            &package,
            &rels,
            &context,
            Faces::carried(),
            &SheetMetrics::default(),
            3,
        );
        assert!(anchors.is_empty());
        assert_eq!(fault, Some(crate::render::PartBound::Elements));
    }

    #[test]
    fn an_effect_only_shape_is_named_not_drawn() {
        let parts = drawing_book(
            "",
            &[format!(
                "{ANCHOR_BOX}<sp><nvSpPr><cNvPr id=\"2\" name=\"Effect\"/></nvSpPr>\
                 <spPr><a:effectLst><a:outerShdw blurRad=\"0\" dist=\"0\" dir=\"0\">\
                 <a:srgbClr val=\"000000\"/></a:outerShdw></a:effectLst></spPr></sp>"
            )],
            &[],
            &[],
        );
        let laid = laid_out(&parts, Faces::carried()).expect("it renders");
        assert_eq!(laid.pages[0].report.unshown.count(UnshownKind::Shape), 1);
    }
}
