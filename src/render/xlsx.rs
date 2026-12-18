//! The xlsx arm of the page renderer.
//!
//! A workbook is laid out from the package's own parts: `xl/workbook.xml` states the sheets in the
//! order the workbook keeps them and which of them it hides, `xl/_rels/workbook.xml.rels` names each
//! sheet's part, `xl/sharedStrings.xml` holds the text the `t="s"` cells index into, and
//! `xl/styles.xml` states what a cell's text is drawn in, how its value is formatted and what border
//! stands around it. A worksheet states its own page setup, the sheet's default column width and row
//! height and the width and height of each column range and row, its cells, the ranges they merge
//! and where its pages break.
//!
//! # What it lays out
//!
//! The sheet's page as `pageSetup` and `pageMargins` state it — the size its `paperSize` code names,
//! or the vocabulary's own default page for a code the table does not know, landscape swapped, the
//! stated scale applied to everything drawn, and the vocabulary's margin where the sheet states
//! none. The cells are drawn down the sheet's rows and across its columns, each in its cell format's
//! font, size, weight, colour and horizontal alignment, its value shown by the number format its
//! format names; a merged range is drawn once, across the whole box, and the cells it covers are
//! skipped. A border a cell's format states is drawn as a hairline along that side, and
//! `printOptions` `gridLines` draws the sheet's grid at a quarter of a point. A row or a column range
//! the sheet hides takes no room and draws nothing: its cells' text is not drawn, and the rows and
//! columns it hides are named on the sheet's first page. A row or a column the sheet states no height
//! or width for is drawn at the sheet's own `sheetFormatPr` default, or at the vocabulary's when the
//! sheet states none. Pages break where `rowBreaks` and `colBreaks` state — a break's id is a
//! boundary, the number of rows or columns above it, so a row break naming 5 ends the page after row
//! 5 and a column break naming 3 ends it after column C — and where the next row or column does not
//! fit the printable area. They are numbered down the sheet's rows and then across its columns, as
//! Excel prints them.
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
//! # What the report counts
//!
//! What this arm cannot draw is named by the level that owns it: [`crate::render`] states the rule
//! every family follows.
//!
//! # Where it deliberately differs
//!
//! * The page is the sheet's own only when the sheet states it: a workbook that states no paper is
//!   drawn on the vocabulary's default page, so the same document's absolute positions are this
//!   renderer's own. The outside comparison records that as a decision.
//! * A value is shown by the reading half's own number formatter, so a value reads and renders the
//!   same way: a date is drawn the way its format code spells it (`dd/mm/yy` as `02/01/26`), as the
//!   reading spells it too. A format that formatter does not reproduce shows the stored value.
//! * A cell's text is drawn whole: it is neither clipped to its cell nor truncated by a neighbour
//!   holding text. Excel clips; the line this arm places is the cell's text as stored, one line per
//!   cell, its own breaks drawn as spaces.
//! * A cell's fill is not drawn, and a vertical alignment it states is not honoured: every cell's
//!   text is centred in its row, and a cell whose text is wider than its box spills to the left when
//!   it is right-aligned.
//! * A cell's text is one run in its format's font, which names one family and no slot, so the run
//!   states its Latin face and leaves the other two to it. A cell's direction is the one its
//!   alignment states with `readingOrder`, else its first strong character's; a cell's text is never
//!   wrapped, because a row's height is the sheet's own model of where its text ends.
//! * `fitToWidth`/`fitToHeight` are honoured as a request for one page across or down rather than as
//!   a scale: the columns or the rows are put on one page, not shrunk to fit it.
//! * A comment's note is neither drawn nor counted: it is a note about a cell rather than a shape
//!   on the page, and this arm does not read the anchor a comment carries.
//! * Margins that leave no room on the page — one wider than the paper itself — are the page's own,
//!   and the answer's notes say so: a page with no printable area draws nothing of the sheet.
//!
//! The bounds it enforces are the vocabulary's: the pages one call may produce, the largest page a
//! document may state, and the things one page may hold ([`Page::push`]). A name is recognised by
//! the namespace the part binds and its local name together ([`crate::names`]), so a foreign
//! element in a sheet, a style or a drawing is carried rather than drawn.

use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};
use std::rc::Rc;

use quick_xml::Reader;
use quick_xml::events::{BytesEnd, BytesRef, BytesStart, Event};

use super::frame::{Holds, Media, Stated};
use super::package::{Package, Relationship};
use super::shape::{Fill, Placement as GroupPlacement, apply_placement, paint};
use super::xml::Node;
use crate::font::order::{self, Direction};
use crate::font::set::{Faces, Named, Run};
use crate::formula;
use crate::names::Scopes;
use crate::operation::Failure;
use crate::package::family::{
    SHARED_STRINGS_PART, WORKBOOK_PART, XLSX_BASE, XLSX_STYLES_PART as STYLES_PART,
    XLSX_THEME_PART, XLSX_WORKSHEETS_PREFIX,
};
use crate::reading::ooxml::is_true;
use crate::support::{
    attr, column_index, fault_text, folded_lines, mark, next_event, rel_id, sentence_value,
    unescaped_x_string, xml_cut_short,
};
use crate::unshown::UnshownKind;
use crate::vocabulary::vocabulary;

use super::page::{
    self, Canvas, Colour, EMU_PER_POINT, POINTS_PER_PIXEL, ROTATION_UNITS, Size, colour,
};
use super::{Item, Laid, Page, Rule, Text, parsed};

// ── the numbers this arm states ────────────────────────────────────────────────────────────────
//
// Everything below is format knowledge — Excel's own conversions and the shape of a value's display —
// rather than a bound this engine enforces.

/// The points in an inch: 96 of those pixels.
const POINTS_PER_INCH: f64 = 96.0 * POINTS_PER_PIXEL;

/// The room a cell leaves on its left and its right: a tenth of an inch, as Excel states it.
const CELL_MARGIN_PT: f64 = 0.1 * POINTS_PER_INCH;

/// The twips one point is worth: a worksheet's own lengths are counted in them.
const TWIPS_PER_POINT: f64 = 20.0;

/// The pixels a column's stated width in characters is widened by, the padding Excel adds.
const COLUMN_PADDING_PX: f64 = 5.0;

/// The pixels one character of a column's width is worth at Calibri 11's maximum digit width.
const COLUMN_CHARACTER_PX: f64 = 7.0;

/// The thickness a cell border is drawn at, in points: a hairline, half a point.
const BORDER_PT: f64 = 1.0 / 2.0;

/// The thickness a printed gridline is drawn at, in points.
const GRIDLINE_PT: f64 = 0.25;

/// The grey a printed gridline is drawn in.
const GRIDLINE_COLOUR: Colour = [0.75, 0.75, 0.75];

/// The size a cell whose format names no face is drawn at: Calibri 11, a workbook's own default.
const CELL_SIZE_PT: f64 = 11.0;

/// The face a cell whose format names none is drawn in.
const DEFAULT_FACE: &str = "Calibri";

/// One percent as a fraction: the unit a `pageSetup` scale states its percentage in.
const PERCENT: f64 = 0.01;

/// The smallest and largest percentage a `pageSetup` scale may state: the format's own range, so a
/// percentage no page could be drawn at is drawn at the nearest one it could.
const SCALE_PERCENT_MIN: f64 = 10.0;
const SCALE_PERCENT_MAX: f64 = 400.0;

/// The paper sizes a `pageSetup`'s `paperSize` code names, from the vocabulary: the ISO and ANSI
/// sizes a spreadsheet is usually printed on. A code naming A4 answers the vocabulary's own page
/// rather than a second statement of it, and a code the table does not hold is stated as unknown and
/// drawn on that page.
fn paper_size(code: u32) -> Option<Size> {
    let page = &vocabulary().page;
    if page.a4_codes.contains(&code) {
        return Some(Size {
            width: page.width_pt,
            height: page.height_pt,
        });
    }
    page.sizes
        .iter()
        .find(|(known, _, _)| *known == code)
        .map(|(_, width, height)| Size {
            width: *width,
            height: *height,
        })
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

/// What the workbook part states: its sheets in order, its date system, and whether it repeats
/// titles on every page.
struct Book {
    sheets: Vec<SheetRef>,
    date1904: bool,
    titles: bool,
}

/// One `<sheet>` entry of the workbook.
struct SheetRef {
    name: String,
    id: String,
    hidden: Option<String>,
}

/// The workbook part, or `None` when the package holds no such part, its bytes are not readable
/// XML (recorded on `package` with the fault the reader found), or it carries no workbook element
/// at all.
fn book(package: &Package<'_>) -> Option<Book> {
    let xml = package.part(WORKBOOK_PART)?;
    let mut book = Book {
        sheets: Vec::new(),
        date1904: false,
        titles: false,
    };
    let mut seen = false;
    let mut reader = Reader::from_reader(xml);
    let mut buffer = Vec::new();
    let mut scopes = Scopes::new();
    loop {
        let event = match next_event(&mut reader, &mut buffer) {
            Ok(Some(event)) => event,
            Ok(None) => {
                package.reach(WORKBOOK_PART, super::PartBound::LostChunk);
                continue;
            }
            // A part cut inside a tag is a cut, not a malformed part: the sheets read before it
            // stand, and the cut is named with the part.
            Err(error) if xml_cut_short(&error) => {
                package.reach(WORKBOOK_PART, super::PartBound::CutShort);
                break;
            }
            Err(error) => {
                package.malformed(WORKBOOK_PART, fault_text(&error));
                return None;
            }
        };
        let closes = match scopes.note(&event) {
            Ok(closes) => closes,
            Err(fault) => {
                // The part reached a bound: the walk stops there, and the part is named with the
                // bound it reached rather than passed off as a workbook that states no more sheets.
                package.faulted(WORKBOOK_PART, &fault);
                break;
            }
        };
        if let Event::Start(event) | Event::Empty(event) = &event
            && stated(&scopes, event.name().as_ref(), "spreadsheetml")
        {
            match event.local_name().as_ref() {
                "workbook" => seen = true,
                "sheet" => {
                    if let Some(name) = attr(&scopes, event, "name") {
                        // The whole list is kept rather than the first `pages_max`: the truncation
                        // mark counts the sheets the render did not draw — naming the first few —
                        // and how many there are is only knowable by the walk of the part itself.
                        book.sheets.push(SheetRef {
                            name: unescaped_x_string(&name).into_owned(),
                            id: rel_id(&scopes, event).unwrap_or_default(),
                            hidden: attr(&scopes, event, "state"),
                        });
                    }
                }
                "workbookPr" => {
                    book.date1904 = attr(&scopes, event, "date1904")
                        .as_deref()
                        .is_some_and(is_true);
                }
                "definedName" => {
                    book.titles |= attr(&scopes, event, "name").is_some_and(|name| {
                        unescaped_x_string(&name).eq_ignore_ascii_case("_xlnm.Print_Titles")
                    });
                }
                _ => {}
            }
        }
        if closes {
            scopes.close();
        }
        if matches!(event, Event::Eof) {
            if scopes.still_open() {
                package.reach(WORKBOOK_PART, super::PartBound::CutShort);
            }
            break;
        }
        buffer.clear();
    }
    seen.then_some(book)
}

/// Whether an element is in the namespace the engine calls `namespace`, by the rule
/// [`crate::names`] states.
fn stated(scopes: &Scopes, name: &str, namespace: &str) -> bool {
    scopes.namespace(name) == Some(namespace)
}

/// The part one sheet's cells stand in: the one its relationship names, or the name a producer lays
/// the first sheet's part out at when the list does not name it.
fn sheet_part(
    relationships: &BTreeMap<String, Relationship>,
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
/// cut short after its `<sst>` element is a cut rather than a malformed part: the walk ends there,
/// answers the strings it read and says it stopped, so the caller names the cut with the part. One
/// cut before that element states no string and answers whole: it is drawn as a part holding no
/// table, which is what it states. The answer's second and third values are the losses the part's
/// own walk met — a cut, and a chunk that is not valid UTF-8 — for the caller to record against the
/// part.
fn shared_strings(xml: &[u8]) -> Result<(Vec<String>, bool, bool), super::PartBound> {
    let mut strings = Vec::new();
    let mut current = String::new();
    let mut phonetic = 0usize;
    let mut in_text = false;
    let mut lost_chunk = false;
    let mut reader = Reader::from_reader(xml);
    let mut buffer = Vec::new();
    let mut scopes = Scopes::new();
    loop {
        match next_event(&mut reader, &mut buffer) {
            Ok(Some(Event::Start(event))) => {
                if let Err(fault) = scopes.open(&event) {
                    return Err(super::PartBound::of(&fault));
                }
                if stated(&scopes, event.name().as_ref(), "spreadsheetml") {
                    match event.local_name().as_ref() {
                        "si" => current.clear(),
                        "rPh" => phonetic += 1,
                        "t" => in_text = true,
                        _ => {}
                    }
                }
            }
            Ok(Some(Event::Text(event))) if in_text && phonetic == 0 => {
                current.push_str(&event.xml10_content());
            }
            Ok(Some(Event::GeneralRef(event))) if in_text && phonetic == 0 => {
                append_entity(&mut current, &event);
            }
            Ok(Some(Event::End(event))) => {
                if stated(&scopes, event.name().as_ref(), "spreadsheetml") {
                    match event.local_name().as_ref() {
                        "t" => in_text = false,
                        "rPh" => phonetic = phonetic.saturating_sub(1),
                        "si" => strings.push(std::mem::take(&mut current)),
                        _ => {}
                    }
                }
                scopes.close();
            }
            // A self-closed `<si/>` is still a string: it must hold its index rather than shift
            // every later one.
            Ok(Some(Event::Empty(event))) => {
                if let Err(fault) = scopes.open(&event) {
                    return Err(super::PartBound::of(&fault));
                }
                if stated(&scopes, event.name().as_ref(), "spreadsheetml")
                    && event.local_name().as_ref() == "si"
                {
                    strings.push(std::mem::take(&mut current));
                }
                scopes.close();
            }
            Ok(Some(Event::Eof)) => break,
            Ok(Some(_)) => {}
            Ok(None) => lost_chunk = true,
            Err(error) if xml_cut_short(&error) => break,
            Err(error) => return Err(super::PartBound::Malformed(fault_text(&error))),
        }
        buffer.clear();
    }
    Ok((strings, scopes.still_open(), lost_chunk))
}

// ── the styles ────────────────────────────────────────────────────────────────────────────────

/// A workbook's cell formats, as `xl/styles.xml` states them.
#[derive(Default)]
struct Styles {
    /// Declared number-format codes by id.
    num_fmts: HashMap<u32, String>,
    /// The fonts a cell format may name.
    faces: Vec<Face>,
    /// The borders a cell format may name.
    borders: Vec<Border>,
    /// The cell formats themselves: a cell's `s` indexes this.
    formats: Vec<Format>,
}

/// A font a cell format names.
#[derive(Clone)]
struct Face {
    name: String,
    size_pt: f64,
    bold: bool,
    italic: bool,
    colour: Colour,
}

impl Default for Face {
    fn default() -> Self {
        Self {
            name: DEFAULT_FACE.to_string(),
            size_pt: CELL_SIZE_PT,
            bold: false,
            italic: false,
            colour: page::BLACK,
        }
    }
}

/// One cell format's own statement: the number format its value is shown by, the font it is drawn
/// in, the border around it, and the horizontal alignment it is placed with.
#[derive(Clone, Copy, Default)]
struct Format {
    num_fmt: u32,
    font: usize,
    border: usize,
    horizontal: Option<Horizontal>,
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

/// The four sides of a cell border, each with the colour it is drawn in when the format states one.
#[derive(Clone, Copy, Default)]
struct Border {
    left: Option<Colour>,
    right: Option<Colour>,
    top: Option<Colour>,
    bottom: Option<Colour>,
}

impl Border {
    /// Draw one side in `colour`.
    fn set(&mut self, side: Side, colour: Colour) {
        match side {
            Side::Left => self.left = Some(colour),
            Side::Right => self.right = Some(colour),
            Side::Top => self.top = Some(colour),
            Side::Bottom => self.bottom = Some(colour),
        }
    }
}

/// The block of the styles part being read.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Block {
    Fonts,
    Borders,
    Formats,
}

/// One side of a border being read.
#[derive(Clone, Copy)]
enum Side {
    Left,
    Right,
    Top,
    Bottom,
}

/// The styles part read in one walk, its entries collected as each closes.
struct StyleWalk {
    styles: Styles,
    block: Option<Block>,
    face: Face,
    border: Border,
    format: Format,
    side: Option<Side>,
    side_stated: bool,
    colour: Option<Colour>,
    /// The prefixes in scope, so an element is read by the namespace the part binds and its local
    /// name together.
    scopes: Scopes,
}

impl StyleWalk {
    /// The styles part read from its bytes.
    ///
    /// # Errors
    ///
    /// The part is not readable XML, with the fault the reader found — the caller names the part. A
    /// part cut short after its `<styleSheet>` element is a cut: the walk ends there, answers the
    /// formats it read and says it stopped, so the caller names the cut with the part. One cut before
    /// that element states no format and answers whole: the page is drawn with the defaults, as for a
    /// part stating no format. The answer's second and third values are the losses the walk met — a
    /// cut, and a chunk that is not valid UTF-8 — for the caller to record against the part.
    fn read(xml: &[u8]) -> Result<(Styles, bool, bool), super::PartBound> {
        let mut walk = Self {
            styles: Styles::default(),
            block: None,
            face: Face::default(),
            border: Border::default(),
            format: Format::default(),
            side: None,
            side_stated: false,
            colour: None,
            scopes: Scopes::new(),
        };
        let mut reader = Reader::from_reader(xml);
        let mut buffer = Vec::new();
        let mut lost_chunk = false;
        loop {
            match next_event(&mut reader, &mut buffer) {
                Ok(Some(Event::Start(event))) => {
                    if let Err(fault) = walk.scopes.open(&event) {
                        return Err(super::PartBound::of(&fault));
                    }
                    walk.start(&event, false);
                }
                Ok(Some(Event::Empty(event))) => {
                    if let Err(fault) = walk.scopes.open(&event) {
                        return Err(super::PartBound::of(&fault));
                    }
                    walk.start(&event, true);
                    walk.scopes.close();
                }
                Ok(Some(Event::End(event))) => {
                    walk.end(&event);
                    walk.scopes.close();
                }
                Ok(Some(Event::Eof)) => break,
                Ok(Some(_)) => {}
                Ok(None) => lost_chunk = true,
                Err(error) if xml_cut_short(&error) => break,
                Err(error) => return Err(super::PartBound::Malformed(fault_text(&error))),
            }
            buffer.clear();
        }
        Ok((walk.styles, walk.scopes.still_open(), lost_chunk))
    }

    /// One element opening. `empty` says whether it closes at once.
    fn start(&mut self, event: &BytesStart<'_>, empty: bool) {
        if !stated(&self.scopes, event.name().as_ref(), "spreadsheetml") {
            return;
        }
        match event.local_name().as_ref() {
            "fonts" => self.block = Some(Block::Fonts),
            "borders" => self.block = Some(Block::Borders),
            "cellXfs" => self.block = Some(Block::Formats),
            "numFmt" => {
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
            "font" if self.block == Some(Block::Fonts) => {
                self.face = Face::default();
                if empty {
                    self.styles.faces.push(self.face.clone());
                }
            }
            "sz" if self.block == Some(Block::Fonts) => {
                // A stated size is held to the largest page the vocabulary allows, as a stated row
                // height and column width are, so no size reaches the content stream that a page
                // cannot hold.
                if let Some(size) = attr(&self.scopes, event, "val").and_then(|val| parsed(&val)) {
                    self.face.size_pt = size.clamp(0.0, vocabulary().render.page_pt_max);
                }
            }
            "name" if self.block == Some(Block::Fonts) => {
                if let Some(name) = attr(&self.scopes, event, "val") {
                    self.face.name = unescaped_x_string(&name).into_owned();
                }
            }
            "b" if self.block == Some(Block::Fonts) => {
                self.face.bold = attr(&self.scopes, event, "val")
                    .as_deref()
                    .is_none_or(is_true);
            }
            "i" if self.block == Some(Block::Fonts) => {
                self.face.italic = attr(&self.scopes, event, "val")
                    .as_deref()
                    .is_none_or(is_true);
            }
            "color" if self.block == Some(Block::Fonts) => {
                if let Some(colour) = colour(attr(&self.scopes, event, "rgb").as_deref()) {
                    self.face.colour = colour;
                }
            }
            "border" if self.block == Some(Block::Borders) => {
                self.border = Border::default();
                if empty {
                    self.styles.borders.push(self.border);
                }
            }
            "left" if self.block == Some(Block::Borders) => self.open_side(event, Side::Left),
            "right" if self.block == Some(Block::Borders) => self.open_side(event, Side::Right),
            "top" if self.block == Some(Block::Borders) => self.open_side(event, Side::Top),
            "bottom" if self.block == Some(Block::Borders) => self.open_side(event, Side::Bottom),
            "color" if self.block == Some(Block::Borders) => {
                self.colour = colour(attr(&self.scopes, event, "rgb").as_deref());
            }
            "xf" if self.block == Some(Block::Formats) => {
                self.format = Format {
                    num_fmt: number_attr(&self.scopes, event, "numFmtId"),
                    font: usize::try_from(number_attr(&self.scopes, event, "fontId"))
                        .unwrap_or_default(),
                    border: usize::try_from(number_attr(&self.scopes, event, "borderId"))
                        .unwrap_or_default(),
                    horizontal: None,
                    right_to_left: None,
                };
                if empty {
                    self.styles.formats.push(self.format);
                }
            }
            "alignment" if self.block == Some(Block::Formats) => {
                self.format.horizontal = attr(&self.scopes, event, "horizontal")
                    .as_deref()
                    .and_then(alignment);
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
    fn open_side(&mut self, event: &BytesStart<'_>, side: Side) {
        self.side = Some(side);
        self.side_stated = attr(&self.scopes, event, "style").is_some_and(|style| draws(&style));
        self.colour = None;
    }

    /// One element closing.
    fn end(&mut self, event: &BytesEnd<'_>) {
        if !stated(&self.scopes, event.name().as_ref(), "spreadsheetml") {
            return;
        }
        match event.local_name().as_ref() {
            "fonts" | "borders" | "cellXfs" => self.block = None,
            "font" if self.block == Some(Block::Fonts) => {
                self.styles.faces.push(self.face.clone());
            }
            "border" if self.block == Some(Block::Borders) => {
                self.styles.borders.push(self.border);
            }
            "left" | "right" | "top" | "bottom" => {
                if let Some(side) = self.side.take()
                    && self.side_stated
                {
                    self.border.set(side, self.colour.unwrap_or(page::BLACK));
                }
                self.side_stated = false;
                self.colour = None;
            }
            "xf" if self.block == Some(Block::Formats) => {
                self.styles.formats.push(self.format);
            }
            _ => {}
        }
    }
}

/// One numeric attribute as the index it states.
fn number_attr(scopes: &Scopes, event: &BytesStart<'_>, name: &str) -> u32 {
    attr(scopes, event, name)
        .and_then(|value| value.trim().parse().ok())
        .unwrap_or_default()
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
    /// The format a cell's `s` names, or the schema's default for one it does not.
    fn format(&self, index: usize) -> Format {
        self.formats.get(index).copied().unwrap_or_default()
    }

    /// The font a format's `fontId` names, or the default for one the part does not hold.
    fn face(&self, index: usize) -> Face {
        self.faces.get(index).cloned().unwrap_or_default()
    }

    /// The border a format's `borderId` names, or none at all.
    fn border(&self, index: usize) -> Border {
        self.borders.get(index).copied().unwrap_or_default()
    }

    /// The code a number-format id is declared with.
    fn code(&self, id: u32) -> Option<&String> {
        self.num_fmts.get(&id)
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
fn format_value(value: &formula::Value, style: usize, styles: &Styles, date1904: bool) -> String {
    match value {
        formula::Value::Empty => String::new(),
        formula::Value::Number(number) => {
            let format = styles.format(style);
            let code = styles.code(format.num_fmt);
            let code = code.map(String::as_str);
            crate::numfmt::general_or_display(*number, format.num_fmt, code, date1904)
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

/// One `<col>` range: the zero-based columns it covers and the width it gives them, when it states
/// one.
struct ColumnSpan {
    min: u32,
    max: u32,
    width_pt: Option<f64>,
    hidden: bool,
}

/// One `<row>` the sheet states.
#[derive(Clone, Copy)]
struct RowSpan {
    height_pt: Option<f64>,
    hidden: bool,
}

/// One cell carrying a value, its text already shown by its number format.
struct Cell {
    row: u32,
    column: u32,
    text: String,
    /// Whether the cell holds a number, which is right-aligned unless its format states otherwise.
    numeric: bool,
    /// The cell format its `s` names.
    style: usize,
}

/// One merged range, as its first and last cell.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
struct Merge {
    first: (u32, u32),
    last: (u32, u32),
}

/// What one worksheet states, as this arm lays it out.
struct Worksheet {
    geometry: Canvas,
    /// The scale its page setup states, as a fraction: 1.0 when it states none.
    scale: f64,
    /// The pages across and down its page setup asks its content to fit.
    fit: (Option<u32>, Option<u32>),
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
    placements: Vec<Placement>,
    formulas: usize,
    /// The formula cells this sheet drew from the value the file stores, because the engine could
    /// not compute one. A note of the document's — the page drew what the file stated — so the
    /// sheets' counts are summed into the document's one line rather than repeated per sheet.
    cached: usize,
    /// The range-to-cell tests this sheet's drawing may still spend on merged ranges, and whether it
    /// ran out: a sheet stating millions of ranges over millions of cells is bounded by the
    /// vocabulary's own probe budget, and the ranges it could not check are named.
    probes: std::cell::Cell<usize>,
    /// Whether the probe budget ran out, so some merged range is not merged.
    exhausted: std::cell::Cell<bool>,
    /// Lines this sheet's pages state in this module's own words, naming a loss.
    stated: Vec<String>,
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
        for merge in &self.merges {
            let left = self.probes.get();
            if left == 0 {
                self.exhausted.set(true);
                return false;
            }
            self.probes.set(left - 1);
            if merge.first != (column, row)
                && merge.first.0 <= column
                && column <= merge.last.0
                && merge.first.1 <= row
                && row <= merge.last.1
            {
                return true;
            }
        }
        false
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
    style: usize,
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
    shared: &[String],
    styles: &Styles,
    date1904: bool,
    frames: &[Frame],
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
    let mut settings = Settings::default();
    let mut seen = false;
    let (mut in_columns, mut in_merges) = (false, false);
    // The format puts `<cols>` before the sheet's data, and the reading applies only those; a block
    // written after the data reaches no cell of it, so this arm applies only the ones before.
    let mut data = false;
    let (mut in_rows_break, mut in_columns_break) = (false, false);
    let (mut in_value, mut in_inline, mut in_text) = (false, false, false);
    // A phonetic run inside an inline string is a reading of the cell, not its text.
    let mut phonetic = 0usize;
    let mut row = 0_u32;
    let mut next_column = 0_u32;
    let mut cell: Option<Pending> = None;
    let (mut max_row, mut max_column) = (0_u32, 0_u32);
    let mut formulas = 0_usize;
    let mut cached = 0_usize;

    let mut reader = Reader::from_reader(xml);
    let mut buffer = Vec::new();
    let mut scopes = Scopes::new();
    loop {
        match next_event(&mut reader, &mut buffer) {
            Ok(Some(Event::Start(event))) => {
                if let Err(fault) = scopes.open(&event) {
                    package.faulted(target, &fault);
                    break;
                }
                if !stated(&scopes, event.name().as_ref(), "spreadsheetml") {
                    buffer.clear();
                    continue;
                }
                settings.read(&event, &scopes);
                match event.local_name().as_ref() {
                    name if name == ROW => {
                        let (number, span) = row_span(&scopes, &event, row);
                        row = number;
                        next_column = 0;
                        data = true;
                        rows.insert(row, span);
                    }
                    "worksheet" => seen = true,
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
                            .and_then(column_index)
                            .unwrap_or(next_column)
                            .min(crate::support::GRID_COLUMNS - 1);
                        next_column = column + 1;
                        cell = Some(Pending {
                            column,
                            style: usize::try_from(number_attr(&scopes, &event, "s"))
                                .unwrap_or_default(),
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
                    "rowBreaks" => in_rows_break = true,
                    "colBreaks" => in_columns_break = true,
                    "brk" if in_rows_break => row_breaks.extend(break_of(&scopes, &event)),
                    "brk" if in_columns_break => col_breaks.extend(break_of(&scopes, &event)),
                    _ => {}
                }
            }
            Ok(Some(Event::Empty(event))) => {
                if let Err(fault) = scopes.open(&event) {
                    package.faulted(target, &fault);
                    break;
                }
                if stated(&scopes, event.name().as_ref(), "spreadsheetml") {
                    settings.read(&event, &scopes);
                    match event.local_name().as_ref() {
                        name if name == ROW => {
                            let (number, span) = row_span(&scopes, &event, row);
                            row = number;
                            rows.insert(row, span);
                        }
                        "worksheet" => seen = true,
                        "f" => {
                            if let Some(cell) = cell.as_mut() {
                                cell.formula = true;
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
                        "brk" if in_rows_break => row_breaks.extend(break_of(&scopes, &event)),
                        "brk" if in_columns_break => col_breaks.extend(break_of(&scopes, &event)),
                        _ => {}
                    }
                }
                scopes.close();
            }
            Ok(Some(Event::Text(event))) => {
                let chunk = event.xml10_content();
                if in_value && let Some(cell) = cell.as_mut() {
                    cell.value.push_str(&chunk);
                } else if in_text
                    && phonetic == 0
                    && let Some(cell) = cell.as_mut()
                {
                    cell.inline.push_str(&chunk);
                }
            }
            Ok(Some(Event::GeneralRef(event))) => {
                if let Some(cell) = cell.as_mut() {
                    if in_value {
                        append_entity(&mut cell.value, &event);
                    } else if in_text && phonetic == 0 {
                        append_entity(&mut cell.inline, &event);
                    }
                }
            }
            Ok(Some(Event::End(event))) => {
                if !stated(&scopes, event.name().as_ref(), "spreadsheetml") {
                    scopes.close();
                    buffer.clear();
                    continue;
                }
                match event.local_name().as_ref() {
                    "cols" => in_columns = false,
                    "mergeCells" => in_merges = false,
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
                            let mut shown: Option<(String, bool)> = None;
                            if let Some((held, spill)) = model {
                                if let Some(value) = &held.value {
                                    let value = formula::Spill::shown(spill, value).scalar();
                                    let text = format_value(value, pending.style, styles, date1904);
                                    // A value that shows as nothing — an empty cell, an empty string
                                    // — is a blank cell rather than a value not drawn.
                                    if !text.is_empty() {
                                        shown = Some((text, value.number().is_some()));
                                    }
                                } else if let Some(stated) = &held.stated {
                                    let stated = stated.scalar();
                                    let text =
                                        format_value(stated, pending.style, styles, date1904);
                                    if !text.is_empty() {
                                        cached = cached.saturating_add(1);
                                        shown = Some((text, stated.number().is_some()));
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
                                    shown = Some((text, pending.kind == Kind::Number));
                                }
                            }
                            if let Some((text, numeric)) = shown {
                                max_row = max_row.max(row);
                                max_column = max_column.max(pending.column);
                                cells.entry(row).or_default().push(Cell {
                                    row,
                                    column: pending.column,
                                    numeric,
                                    text,
                                    style: pending.style,
                                });
                            }
                        }
                    }
                    _ => {}
                }
                scopes.close();
            }
            Ok(Some(Event::Eof)) => {
                if scopes.still_open() {
                    package.reach(target, super::PartBound::CutShort);
                }
                break;
            }
            Ok(Some(_)) => {}
            Ok(None) => package.reach(target, super::PartBound::LostChunk),
            // A part cut inside a tag is a cut, not a malformed part: the rows read before it
            // stand, and the cut is named with the part.
            Err(error) if xml_cut_short(&error) => {
                package.reach(target, super::PartBound::CutShort);
                break;
            }
            Err(error) => {
                // The part is present but not readable XML: the fault the reader found is recorded,
                // so the report names the part instead of the walk stopping in silence.
                package.malformed(target, fault_text(&error));
                break;
            }
        }
        buffer.clear();
    }
    if !seen {
        return None;
    }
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
    let mut spilled_rows: Vec<u32> = Vec::new();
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
                .map_or(0, |cell| cell.style);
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
                    });
                    cells.entry(row).or_default().push(Cell {
                        row,
                        column,
                        numeric: value.number().is_some(),
                        text,
                        style,
                    });
                    // The row's set holds what it draws, so a cell two spills cover is drawn once.
                    drawn.entry(row).or_default().insert(column);
                    spilled_rows.push(row);
                    max_row = max_row.max(row);
                    max_column = max_column.max(column);
                }
            }
        }
    }
    spilled_rows.sort_unstable();
    spilled_rows.dedup();
    for row in spilled_rows {
        if let Some(held) = cells.get_mut(&row) {
            // A stable sort, so a row the part states keeps its own order and a spilled cell lands
            // where its column puts it.
            held.sort_by_key(|cell| cell.column);
        }
    }
    let (canvas, margins_refused) = geometry(settings.paper, settings.landscape, settings.margins);
    let mut sheet = Worksheet {
        geometry: canvas,
        scale: settings.scale,
        fit: settings.fit,
        columns,
        column_of: Vec::new(),
        rows,
        cells,
        merges,
        merged: HashMap::new(),
        row_breaks,
        col_breaks,
        gridlines: settings.gridlines,
        default_row_height: settings
            .default_row_height
            .unwrap_or_else(default_row_height),
        default_column_width: settings
            .default_column_width
            .unwrap_or_else(default_column_width),
        max_row,
        max_column,
        placements: Vec::new(),
        formulas,
        cached,
        probes: std::cell::Cell::new(vocabulary().limits.xlsx_range_probes_max),
        exhausted: std::cell::Cell::new(false),
        stated: Vec::new(),
    };
    if margins_refused {
        notes.push(
            crate::vocabulary::vocabulary()
                .marks
                .get("render_margins_refused")
                .to_string(),
        );
    }
    if let Some(code) = settings
        .paper
        .filter(|code| *code != 0 && paper_size(*code).is_none())
    {
        notes.push(
            crate::vocabulary::vocabulary()
                .marks
                .format("render_paper_unknown", &[("code", &code.to_string())]),
        );
    }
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
    let placements = placements(frames);
    for placement in &placements {
        let (column, row) = placement.anchor();
        let (end_column, end_row) = placement.span();
        max_row = max_row.max(row).max(end_row + 1);
        max_column = max_column.max(column).max(end_column);
    }
    sheet.placements = placements;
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
            ("s", crate::support::plural(count)),
            ("are", if count == 1 { "is" } else { "are" }),
            (key, &list),
        ],
    ))
}

/// One hidden range as the line names it: `C:D` for columns and `3-4` for rows.
fn range_name((first, last): (u32, u32), what: Hidden) -> String {
    let (first, last) = match what {
        Hidden::Columns => (
            crate::support::column_letters(usize::try_from(first).unwrap_or_default()),
            crate::support::column_letters(usize::try_from(last).unwrap_or_default()),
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
/// to, its margins, whether it prints its grid, and the defaults it states for the rows and columns
/// that state none.
struct Settings {
    paper: Option<u32>,
    landscape: bool,
    /// The scale as a fraction: 1.0 when the sheet states none.
    scale: f64,
    /// The pages across and down the sheet asks its content to fit.
    fit: (Option<u32>, Option<u32>),
    /// The room it leaves on each side, in points.
    margins: Margins,
    gridlines: bool,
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
}

impl Default for Settings {
    /// A sheet stating no page setup at all.
    fn default() -> Self {
        Self {
            paper: None,
            landscape: false,
            scale: 1.0,
            fit: (None, None),
            margins: Margins::default(),
            gridlines: false,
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
                if let Some(code) = attr(scopes, event, "paperSize")
                    .and_then(|value| value.trim().parse::<u32>().ok())
                {
                    self.paper = Some(code);
                }
                self.landscape = attr(scopes, event, "orientation")
                    .is_some_and(|value| value.eq_ignore_ascii_case("landscape"));
                if let Some(percent) = attr(scopes, event, "scale")
                    .and_then(|value| parsed(&value))
                    .filter(|percent| *percent > 0.0)
                {
                    // The format's own range, so a percentage no page could be drawn at is drawn at
                    // the nearest one it could.
                    self.scale = percent.clamp(SCALE_PERCENT_MIN, SCALE_PERCENT_MAX) * PERCENT;
                }
                self.fit.0 = attr(scopes, event, "fitToWidth")
                    .and_then(|value| value.trim().parse().ok())
                    .filter(|width| *width > 0);
                self.fit.1 = attr(scopes, event, "fitToHeight")
                    .and_then(|value| value.trim().parse().ok())
                    .filter(|height| *height > 0);
            }
            "pageMargins" => {
                self.margins = Margins {
                    left: inches(scopes, event, "left"),
                    right: inches(scopes, event, "right"),
                    top: inches(scopes, event, "top"),
                    bottom: inches(scopes, event, "bottom"),
                };
            }
            "printOptions" => {
                self.gridlines = attr(scopes, event, "gridLines")
                    .as_deref()
                    .is_some_and(is_true);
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
}

/// One margin attribute as points: the sheet states it in inches. The page is held to the largest a
/// render draws, so an inch count that overflows on multiplication never becomes an infinity a
/// column is placed at.
fn inches(scopes: &Scopes, event: &BytesStart<'_>, name: &str) -> Option<f64> {
    attr(scopes, event, name)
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
        .clamp(1, crate::support::GRID_ROWS);
    (
        number,
        RowSpan {
            // A height the part states is drawn from, so a NaN or an infinity falls back to the
            // default rather than reaching the page.
            height_pt: attr(scopes, event, "ht").and_then(|value| parsed(&value)),
            hidden: attr(scopes, event, "hidden")
                .as_deref()
                .is_some_and(is_true),
        },
    )
}

/// The row or column a `<brk>` element breaks after.
fn break_of(scopes: &Scopes, event: &BytesStart<'_>) -> Option<u32> {
    attr(scopes, event, "id")
        .and_then(|id| id.trim().parse().ok())
        .map(|id: u32| id.min(crate::support::GRID_ROWS))
}

/// One `<col>` range as the width it gives its columns, in points. The range is stated in Excel's
/// own one-based column numbers and held here as the zero-based index a cell's reference gives.
fn column_span(scopes: &Scopes, event: &BytesStart<'_>) -> Option<ColumnSpan> {
    // A range whose first column cannot be placed states nothing about any column the grid holds: a
    // `min` that is not a number, or one past the grid's last column, is no range at all.
    let min = attr(scopes, event, "min")
        .and_then(|value| value.trim().parse::<u32>().ok())?
        .checked_sub(1)
        .filter(|min| *min < crate::support::GRID_COLUMNS)?;
    Some(ColumnSpan {
        min,
        max: attr(scopes, event, "max")
            .and_then(|value| value.trim().parse::<u32>().ok())
            .map_or(min, |max| {
                max.saturating_sub(1)
                    .clamp(min, crate::support::GRID_COLUMNS - 1)
            }),
        // A range that states no width — one that states only a style — leaves its columns on the
        // sheet's own default rather than collapsing them.
        width_pt: attr(scopes, event, "width")
            .and_then(|value| parsed(&value))
            .map(column_width_pt),
        hidden: attr(scopes, event, "hidden")
            .as_deref()
            .is_some_and(is_true),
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
            format_number(
                stored,
                format.num_fmt,
                styles.code(format.num_fmt),
                date1904,
            )
        }
    }
}

/// `text` as the page draws it: every break [`one_line`](crate::support::one_line) folds for a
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
    let (column, row) = match crate::package::address::parse_cell(reference) {
        Some(address) if !address.column.as_ref().is_some_and(|part| part.absolute) => {
            let column = crate::package::address::column_index(address.column?.text)?;
            let row = crate::package::address::row_number(address.row?.text)?;
            (column, row)
        }
        _ => tolerated_address(reference)?,
    };
    Some((
        column.min(crate::support::GRID_COLUMNS - 1),
        row.clamp(1, crate::support::GRID_ROWS),
    ))
}

/// The address a reference spells with the marker and sign shapes this arm has always tolerated:
/// `$` and letters between the column and the row, and a leading `+` on the row.
fn tolerated_address(reference: &str) -> Option<(u32, u32)> {
    let letters = reference
        .bytes()
        .take_while(u8::is_ascii_alphabetic)
        .count();
    let column = crate::package::address::column_index(reference.get(..letters)?)?;
    let digits = reference[letters..]
        .trim_start_matches(|character: char| character.is_ascii_alphabetic() || character == '$');
    let digits = digits.strip_prefix('+').unwrap_or(digits);
    Some((column, crate::package::address::row_number(digits)?))
}

/// A sheet's page geometry: the paper its `pageSetup` names, or the vocabulary's own page for one
/// that names none, with its orientation and the margins it states. Code 0 states the printer's own
/// default and is drawn on that same page.
///
/// Margins that leave no room on the page are the page's own rather than the sheet's: a margin
/// wider than its paper states no printable area at all, so it is named and the page is drawn with
/// the room it has.
fn geometry(paper: Option<u32>, landscape: bool, margins: Margins) -> (Canvas, bool) {
    let default = Canvas::default();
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
        header: default.header,
        footer: default.footer,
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

// ── the drawings ──────────────────────────────────────────────────────────────────────────────

/// One thing a sheet's drawings place, or one frame this arm cannot draw.
enum Placement {
    /// A picture at the anchor its drawing states, when the drawing part's tree did not state its
    /// markup, with the media part it names — `None` when the drawing's own relationship list does
    /// not hold the id. The part is decoded when the page that draws it is laid out, so a page the
    /// render does not draw cannot spend the bytes a drawn page's pictures are held to; a part this
    /// arm cannot embed is named as the picture it is. The anchor is boxed to keep the enum small: a
    /// sheet's frames are mostly the other variant.
    Picture {
        anchor: Box<Anchor>,
        part: Option<String>,
    },
    /// A picture shape at the anchor its drawing states, with its own markup, enclosing groups and
    /// the drawing's relationship list.
    PictureShape {
        anchor: Box<Anchor>,
        plan: Rc<PicturePlan>,
        rels: Rc<BTreeMap<String, String>>,
    },
    /// A frame this arm does not draw, at the cell its anchor names, named as what the frame holds.
    Frame {
        column: u32,
        row: u32,
        kind: UnshownKind,
    },
    /// A shape at the anchor its drawing states, with its own properties, enclosing groups and the
    /// drawing's relationship list.
    Shape {
        anchor: Box<Anchor>,
        plan: Rc<ShapePlan>,
        rels: Rc<BTreeMap<String, String>>,
    },
}

impl Placement {
    /// The cell the placement hangs from, which decides the page it is counted on.
    fn anchor(&self) -> (u32, u32) {
        match self {
            Self::Picture { anchor, .. }
            | Self::PictureShape { anchor, .. }
            | Self::Shape { anchor, .. } => (anchor.first_column, anchor.first_row),
            Self::Frame { column, row, .. } => (*column, *row),
        }
    }

    /// The last cell the placement's anchor reaches, so the sheet's column and row offsets cover the
    /// frame it states even when no cell stands there.
    fn span(&self) -> (u32, u32) {
        match self {
            Self::Picture { anchor, .. }
            | Self::PictureShape { anchor, .. }
            | Self::Shape { anchor, .. } => (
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

/// One anchor of a sheet's drawing, and what the package says it holds.
struct Frame {
    anchor: Anchor,
    /// The media part the anchor names, when its drawing's own relationship list holds it.
    part: Option<String>,
    holds: Holds,
    /// The shapes and pictures the anchor holds, when its part was readable as a tree.
    shape: Option<ShapeAnchor>,
}

/// What every worksheet's drawings place, read once for the whole workbook before any page is laid
/// out: each sheet's frames, and the media parts that are the previews of the objects it embeds and
/// the package holds.
///
/// Read by name only: a picture is decoded when the page that draws it asks for it
/// ([`Band::pictures`]), so a hidden sheet, one past the page bound, one whose part will not parse
/// and one no page draws are counted exactly as a drawn page is, and content no page draws cannot
/// spend the bytes a drawn page's pictures are held to.
struct Drawings<'a> {
    frames: BTreeMap<&'a str, Vec<Frame>>,
    /// The workbook's theme, and the logical colour map its shapes resolve against.
    theme: paint::ThemeScheme,
    map: BTreeMap<String, String>,
}

impl<'a> Drawings<'a> {
    /// Every worksheet part the package holds, as its frames.
    fn read(package: &Package<'a>) -> Self {
        let prefix = XLSX_WORKSHEETS_PREFIX;
        let mut frames = BTreeMap::new();
        for name in package.names() {
            if !name.starts_with(prefix)
                || name.contains("/_rels/")
                || !crate::support::is_xml(name)
            {
                continue;
            }
            frames.insert(name, sheet_frames(package, name));
        }
        let theme = package
            .tree(XLSX_THEME_PART)
            .map(|root| paint::ThemeScheme::read(&root))
            .unwrap_or_default();
        Self {
            frames,
            theme,
            map: paint::default_map(),
        }
    }

    /// One sheet's frames, or none for a part the package does not hold.
    fn of(&self, sheet: &str) -> &[Frame] {
        self.frames.get(sheet).map_or(&[], Vec::as_slice)
    }

    /// The media parts the objects the workbook embeds stand for: the image each object's frame
    /// holds, which the object's own part is counted for. Every anchor has a frame here; this yields
    /// only the ones the census counts as an object's, so the skip never hides more parts than the
    /// document counts.
    fn previews(&self) -> impl Iterator<Item = &str> {
        self.frames
            .values()
            .flatten()
            .filter(|frame| matches!(frame.holds, Holds::Object))
            .filter_map(|frame| frame.part.as_deref())
    }
}

/// One sheet's drawing frames: what each anchor of each of its drawings holds, and the media part it
/// names.
///
/// The sheet's own part is streamed here for the objects it states and again by [`worksheet`] when
/// the sheet is drawn: the census must know every sheet's objects before the loop decides which
/// sheets to draw, and only a drawn sheet can afford its cells.
fn sheet_frames(package: &Package<'_>, target: &str) -> Vec<Frame> {
    let objects = object_frames(package, target);
    let mut frames = Vec::new();
    for relationship in package.relationships(target).values() {
        if !relationship
            .kind
            .ends_with(crate::package::family::REL_DRAWING)
        {
            continue;
        }
        let Some(xml) = package.part(&relationship.target) else {
            continue;
        };
        let drawing = package.targets(&relationship.target);
        let (stated, fault) = anchors(xml);
        let planned = package
            .tree(&relationship.target)
            .map(|root| planned_anchors(&root))
            .unwrap_or_default();
        let mut planned = planned.into_iter();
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
            let stated = Stated {
                // The decision is the one Word and PowerPoint ask of their own markup: the workbook
                // arm streams its drawing parts, so it hands over the fields rather than a tree.
                content: super::frame::Names {
                    chart: anchor.chart.as_deref(),
                    diagram: anchor.diagram.as_deref(),
                    linked: anchor.link(),
                    uri: anchor.uri.as_deref(),
                }
                .content(),
                media: match part.as_deref() {
                    None if anchor.embed.is_none() => Media::None,
                    None => Media::Unresolved,
                    Some(part) => Media::Part(part),
                },
                // A frame the document names as an object's, whose own part the census counts, is
                // the object's, whichever element carries the preview; one it does not name, or
                // names without a part the census counts, is what it says it holds.
                object: anchor
                    .shape_id
                    .and_then(|id| objects.get(&id))
                    .map(String::as_str),
            };
            let holds = stated.holds(package, XLSX_BASE, &drawing);
            frames.push(Frame {
                anchor,
                part,
                holds,
                shape,
            });
        }
    }
    frames
}

/// The objects a sheet states, by the `shapeId` each `<oleObject>` names, and the part each one is:
/// the document's own statement of which drawing frame holds an object, which is the only evidence
/// this arm has of it. An entry whose own part the census does not count, or whose reference
/// resolves to no part at all, is kept too — the shared classification asks the census whether it
/// counts the object's part, so one rule answers for all three families. A sheet stating no id names
/// no frame, and the render does not guess one: the object is counted from its part, and a preview
/// written as a picture is a part like any other.
///
/// A chunk of the sheet that is not valid UTF-8 costs the objects it stands in and no other, and the
/// part is named with the hole — the census reads every sheet, including one no page draws.
fn object_frames(package: &Package<'_>, target: &str) -> BTreeMap<u32, String> {
    let relationships = package.relationships(target);
    let mut objects = BTreeMap::new();
    if let Some(xml) = package.part(target) {
        let mut reader = Reader::from_reader(xml);
        let mut buffer = Vec::new();
        let mut scopes = Scopes::new();
        let mut lost_chunk = false;
        loop {
            match next_event(&mut reader, &mut buffer) {
                Ok(Some(Event::Start(event))) => {
                    if let Err(fault) = scopes.open(&event) {
                        package.faulted(target, &fault);
                        break;
                    }
                    if stated(&scopes, event.name().as_ref(), "spreadsheetml")
                        && event.local_name().as_ref() == "oleObject"
                    {
                        object_frame(&scopes, &event, &relationships, &mut objects);
                    }
                }
                Ok(Some(Event::Empty(event))) => {
                    if let Err(fault) = scopes.open(&event) {
                        package.faulted(target, &fault);
                        break;
                    }
                    if stated(&scopes, event.name().as_ref(), "spreadsheetml")
                        && event.local_name().as_ref() == "oleObject"
                    {
                        object_frame(&scopes, &event, &relationships, &mut objects);
                    }
                    scopes.close();
                }
                Ok(Some(Event::End(_))) => scopes.close(),
                Ok(Some(Event::Eof)) | Err(_) => break,
                Ok(None) => lost_chunk = true,
                Ok(Some(_)) => {}
            }
            buffer.clear();
        }
        if lost_chunk {
            package.reach(target, super::PartBound::LostChunk);
        }
    }
    objects
}

/// Note one `<oleObject>`: the `shapeId` it names and the part its relationship resolves to.
fn object_frame(
    scopes: &Scopes,
    event: &BytesStart<'_>,
    relationships: &BTreeMap<String, Relationship>,
    objects: &mut BTreeMap<u32, String>,
) {
    let shape = attr(scopes, event, "shapeId").and_then(|value| value.trim().parse::<u32>().ok());
    let part = rel_id(scopes, event).map(|id| {
        relationships
            .get(&id)
            .map_or(id, |held| held.target.clone())
    });
    if let (Some(shape), Some(part)) = (shape, part) {
        objects.insert(shape, part);
    }
}

/// The pictures a sheet's frames place, and the frames this arm cannot draw, in the sheet's own cell
/// coordinates. A picture carries the part it names rather than the decoded picture: the page that
/// draws it decodes it.
fn placements(frames: &[Frame]) -> Vec<Placement> {
    let mut placements = Vec::new();
    for frame in frames {
        let shape = frame.shape.as_ref().filter(|shape| !shape.plans.is_empty());
        let kind = match frame.holds {
            Holds::Counted | Holds::Object => continue,
            Holds::Picture => {
                if let Some(shape) = shape {
                    push_shapes(&mut placements, shape);
                } else {
                    placements.push(Placement::Picture {
                        anchor: Box::new(frame.anchor.clone()),
                        part: frame.part.clone(),
                    });
                }
                continue;
            }
            // A video or an audio link is not played, so the sheet's page names it; the still picture
            // the same frame carries is a part of its own, drawn as the picture it is.
            Holds::Link => {
                placements.push(Placement::Frame {
                    column: frame.anchor.first_column,
                    row: frame.anchor.first_row,
                    kind: UnshownKind::Link,
                });
                if let Some(shape) = shape {
                    push_shapes(&mut placements, shape);
                } else {
                    placements.push(Placement::Picture {
                        anchor: Box::new(frame.anchor.clone()),
                        part: frame.part.clone(),
                    });
                }
                continue;
            }
            Holds::Unshown(UnshownKind::Shape) if shape.is_some() => {
                if let Some(shape) = shape {
                    push_shapes(&mut placements, shape);
                }
                continue;
            }
            Holds::Unshown(kind) => kind,
        };
        placements.push(Placement::Frame {
            column: frame.anchor.first_column,
            row: frame.anchor.first_row,
            kind,
        });
    }
    placements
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
            ChildPlan::Shape(plan) => placements.push(Placement::Shape {
                anchor: Box::new(shape.anchor.clone()),
                plan: Rc::clone(plan),
                rels: Rc::clone(&shape.rels),
            }),
            ChildPlan::Picture(plan) => placements.push(Placement::PictureShape {
                anchor: Box::new(shape.anchor.clone()),
                plan: Rc::clone(plan),
                rels: Rc::clone(&shape.rels),
            }),
        }
    }
}

/// The chart parts a chart sheet draws: the charts its own relationships name, and the charts of the
/// drawing it names. The chart sheet's own line accounts for them, so the document report does not
/// count the same chart twice.
fn chart_sheet_charts(package: &Package<'_>, sheet: &str) -> Vec<String> {
    let mut charts = Vec::new();
    for relationship in package.relationships(sheet).values() {
        if relationship
            .kind
            .ends_with(crate::package::family::REL_CHART)
            || relationship
                .kind
                .ends_with(crate::package::family::REL_CHART_EX)
        {
            charts.push(relationship.target.clone());
        } else if relationship
            .kind
            .ends_with(crate::package::family::REL_DRAWING)
        {
            for chart in package.relationships(&relationship.target).values() {
                if chart.kind.ends_with(crate::package::family::REL_CHART)
                    || chart.kind.ends_with(crate::package::family::REL_CHART_EX)
                {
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

/// One anchor a drawing part states: a frame at the sheet's first cell, holding nothing, when the
/// part states none of its fields.
#[derive(Clone, Default)]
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

/// Every anchor a drawing part states, and the loss its walk met: a part cut inside a tag is a cut
/// rather than a malformed part, so it answers the anchors it read and no fault, exactly as a part
/// that ends at an element boundary does, and a part holding a chunk that is not valid UTF-8 answers
/// the anchors around the hole and names the hole.
fn anchors(xml: &[u8]) -> (Vec<Anchor>, Option<super::PartBound>) {
    let mut anchors = Vec::new();
    let mut bound: Option<super::PartBound> = None;
    let mut anchor: Option<Anchor> = None;
    let mut field: Option<AnchorField> = None;
    let mut in_from = false;
    let mut in_to = false;
    let mut reader = Reader::from_reader(xml);
    let mut buffer = Vec::new();
    let mut scopes = Scopes::new();
    loop {
        match next_event(&mut reader, &mut buffer) {
            Ok(Some(Event::Start(event))) => {
                if let Err(fault) = scopes.open(&event) {
                    return (anchors, Some(super::PartBound::of(&fault)));
                }
                anchor_element(
                    &scopes,
                    &event,
                    &mut anchor,
                    &mut field,
                    &mut in_from,
                    &mut in_to,
                );
            }
            Ok(Some(Event::Empty(event))) => {
                if let Err(fault) = scopes.open(&event) {
                    return (anchors, Some(super::PartBound::of(&fault)));
                }
                anchor_element(
                    &scopes,
                    &event,
                    &mut anchor,
                    &mut field,
                    &mut in_from,
                    &mut in_to,
                );
                scopes.close();
            }
            Ok(Some(Event::Text(event))) => {
                if let (Some(anchor), Some(field)) = (anchor.as_mut(), field) {
                    let value: i64 = event.xml10_content().trim().parse().unwrap_or_default();
                    anchor.set(field, value, in_from, in_to);
                }
            }
            Ok(Some(Event::End(event))) => {
                let namespace = scopes.namespace(event.name().as_ref());
                if namespace.is_some() {
                    let in_ns = |expected: &str| namespace == Some(expected);
                    match event.local_name().as_ref() {
                        "from" if in_ns("xdr") => in_from = false,
                        "to" if in_ns("xdr") => in_to = false,
                        "col" | "colOff" | "rowOff" | "cx" | "cy" if in_ns("xdr") => {
                            field = None;
                        }
                        name if name == ROW && in_ns("xdr") => field = None,
                        "twoCellAnchor" | "oneCellAnchor" | "absoluteAnchor" if in_ns("xdr") => {
                            if let Some(anchor) = anchor.take() {
                                anchors.push(anchor);
                            }
                        }
                        _ => {}
                    }
                }
                scopes.close();
            }
            Ok(Some(Event::Eof)) => break,
            Ok(Some(_)) => {}
            Ok(None) => bound = bound.or(Some(super::PartBound::LostChunk)),
            Err(error) if xml_cut_short(&error) => break,
            Err(error) => {
                return (
                    anchors,
                    Some(super::PartBound::Malformed(fault_text(&error))),
                );
            }
        }
        buffer.clear();
    }
    (anchors, bound)
}

/// Note one anchor element, read in the namespace `scopes` states for it, by the rule
/// [`crate::names`] states.
fn anchor_element(
    scopes: &Scopes,
    event: &BytesStart<'_>,
    anchor: &mut Option<Anchor>,
    field: &mut Option<AnchorField>,
    in_from: &mut bool,
    in_to: &mut bool,
) {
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
        "chart" if in_ns("c") => {
            if let Some(anchor) = anchor.as_mut()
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
        let column = number.min(crate::support::GRID_COLUMNS - 1);
        let row = number.min(crate::support::GRID_ROWS - 1);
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

/// One anchor read from a drawing part's tree, with the shapes and pictures it holds.
struct PlannedAnchor {
    anchor: Anchor,
    plans: Vec<ChildPlan>,
    issues: Vec<UnshownKind>,
}

/// Every anchor of a drawing part's tree, in document order, with its shape and picture children.
fn planned_anchors(root: &Node) -> Vec<PlannedAnchor> {
    let mut nodes = Vec::new();
    collect_anchor_nodes(root, &mut nodes);
    nodes
        .into_iter()
        .map(|node| {
            let mut plans = Vec::new();
            let mut issues = Vec::new();
            for child in &node.children {
                match child.name.as_str() {
                    "xdr:sp" | "xdr:cxnSp" => {
                        plans.push(ChildPlan::Shape(Rc::new(shape_plan(child, &[]))));
                    }
                    "xdr:pic" => plans.push(ChildPlan::Picture(Rc::new(picture_plan(child, &[])))),
                    "xdr:grpSp" => {
                        collect_group(child, &mut Vec::new(), 0, &mut plans, &mut issues);
                    }
                    _ => {}
                }
            }
            PlannedAnchor {
                anchor: read_anchor(node),
                plans,
                issues,
            }
        })
        .collect()
}

/// Every anchor element below `node`, in document order.
fn collect_anchor_nodes<'a>(node: &'a Node, anchors: &mut Vec<&'a Node>) {
    for child in &node.children {
        if matches!(
            child.name.as_str(),
            "xdr:twoCellAnchor" | "xdr:oneCellAnchor" | "xdr:absoluteAnchor"
        ) {
            anchors.push(child);
        } else {
            collect_anchor_nodes(child, anchors);
        }
    }
}

/// One anchor's cell range and extent, read from its tree.
fn read_anchor(node: &Node) -> Anchor {
    let mut anchor = Anchor::default();
    if let Some(from) = node.child("xdr:from") {
        read_anchor_part(&mut anchor, from, true);
    }
    if let Some(to) = node.child("xdr:to") {
        read_anchor_part(&mut anchor, to, false);
    }
    if let Some(pos) = node.child("xdr:pos") {
        if let Some(x) = pos
            .attribute("x")
            .and_then(|value| value.trim().parse().ok())
        {
            anchor.set(AnchorField::ColumnOff, x, true, false);
        }
        if let Some(y) = pos
            .attribute("y")
            .and_then(|value| value.trim().parse().ok())
        {
            anchor.set(AnchorField::RowOff, y, true, false);
        }
    }
    if let Some(ext) = node.child("xdr:ext") {
        if let Some(cx) = ext
            .attribute("cx")
            .and_then(|value| value.trim().parse().ok())
        {
            anchor.set(AnchorField::Width, cx, false, false);
        }
        if let Some(cy) = ext
            .attribute("cy")
            .and_then(|value| value.trim().parse().ok())
        {
            anchor.set(AnchorField::Height, cy, false, false);
        }
    }
    anchor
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
fn shape_plan(node: &Node, groups: &[Rc<Node>]) -> ShapePlan {
    ShapePlan {
        properties: node.child("xdr:spPr").cloned(),
        style: node.child("xdr:style").cloned(),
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
fn picture_plan(node: &Node, groups: &[Rc<Node>]) -> PicturePlan {
    PicturePlan {
        properties: node.child("xdr:spPr").cloned(),
        blip_fill: node.child("xdr:blipFill").cloned(),
        alt: node
            .child("xdr:nvPicPr")
            .and_then(|nv| nv.child("xdr:cNvPr"))
            .and_then(|pr| pr.attribute("descr"))
            .map(str::to_string),
        groups: groups.to_vec(),
    }
}

/// Collect the shapes and pictures a group holds, stopping at the vocabulary's group nesting bound.
fn collect_group(
    node: &Node,
    groups: &mut Vec<Rc<Node>>,
    depth: usize,
    plans: &mut Vec<ChildPlan>,
    issues: &mut Vec<UnshownKind>,
) {
    if depth >= vocabulary().render.shape_group_depth_max {
        issues.push(UnshownKind::Shape);
        return;
    }
    let properties = node.child("xdr:grpSpPr").map(|node| Rc::new(node.clone()));
    if let Some(properties) = &properties {
        groups.push(Rc::clone(properties));
    }
    for child in &node.children {
        match child.name.as_str() {
            "xdr:sp" | "xdr:cxnSp" => {
                plans.push(ChildPlan::Shape(Rc::new(shape_plan(child, groups))));
            }
            "xdr:pic" => plans.push(ChildPlan::Picture(Rc::new(picture_plan(child, groups)))),
            "xdr:grpSp" => collect_group(child, groups, depth + 1, plans, issues),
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
/// is named with its part and the fault the reader found. A page past the size bound is refused by
/// the finishing pass every family shares.
#[expect(
    clippy::too_many_lines,
    reason = "one workbook's whole layout: the formula pass, every sheet's pages and the census of \
              the parts no page draws"
)]
pub(crate) fn render(
    parts: &[(String, Vec<u8>)],
    faces: &Faces,
    formula: &crate::FormulaInput,
) -> Result<Laid, Failure> {
    let faces = faces.document();
    let faces = &faces;
    let package = Package::new(parts);
    // A workbook part that is not readable XML is named with its part and the fault the reader
    // found; one the package does not hold, or one that carries no workbook element, is refused as
    // a file that could not be read.
    let workbook = book(&package).ok_or_else(|| match package.refused() {
        Some((part, bound)) => bound.failure(&part),
        None => super::refusal("render_unreadable"),
    })?;
    let relationships = package.relationships(WORKBOOK_PART);
    let mut laid = Laid::default();
    // A styles or shared-string part that is present but not readable XML is named with its part and
    // the fault the reader found, and the page is drawn with the defaults, exactly as the reading of
    // the same workbook answers: the cells' text and formats are what the part would have stated, so
    // the loss is the part's, not the sheet's.
    let styles = match package.part(STYLES_PART) {
        Some(xml) => match StyleWalk::read(xml) {
            Ok((styles, cut, lost_chunk)) => {
                crate::support::note_ending(&mut laid.unshown, STYLES_PART, cut, lost_chunk);
                styles
            }
            Err(bound) => {
                laid.unshown.push(bound.line(STYLES_PART));
                Styles::default()
            }
        },
        None => Styles::default(),
    };
    let shared = match package.part(SHARED_STRINGS_PART) {
        Some(xml) => match shared_strings(xml) {
            Ok((strings, cut, lost_chunk)) => {
                crate::support::note_ending(
                    &mut laid.unshown,
                    SHARED_STRINGS_PART,
                    cut,
                    lost_chunk,
                );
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
    if workbook.titles {
        laid.unshown.push(
            crate::vocabulary::vocabulary()
                .marks
                .get("render_print_titles")
                .to_string(),
        );
    }
    let mut complete = true;
    let mut cached = 0_usize;
    let bound = vocabulary().render.pages_max;
    // Every sheet's drawings, read before any page is laid out: an embedded object's own preview is
    // the object where the census counts the object's own part, so the part its frame holds is
    // skipped from the census whether or not a page draws the sheet that states it — a hidden sheet,
    // a sheet past the bound and one no page reaches are counted as a drawn page is. A sheet part
    // that will not parse states no object, so no frame of it is the object's and its preview is the
    // drawing or picture it is; and a sheet whose drawing part the package does not hold states no
    // frame at all, so the object it names is counted from its own part while the preview it places
    // is a part no anchor names — two parts, two losses.
    // A chart a chart sheet draws is added to the skip set below, as the chart sheet is met: a hidden
    // or truncated chart sheet's chart is therefore still counted, as the chart part it is.
    let drawings = Drawings::read(&package);
    let mut accounted: BTreeSet<String> = drawings.previews().map(str::to_string).collect();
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
        if entry.hidden.is_some() {
            laid.unshown.push(vocabulary().marks.format(
                "render_sheet_hidden",
                &[("name", &sentence_value(entry.name.clone()))],
            ));
            continue;
        }
        if relationships.get(&entry.id).is_some_and(|relationship| {
            relationship
                .kind
                .ends_with(crate::package::family::REL_CHARTSHEET)
        }) {
            // The chart sheet's own chart is its content: the chart sheet's line names it, so the
            // chart part is not counted a second time.
            accounted.extend(chart_sheet_charts(&package, &target));
            laid.unshown.push(
                UnshownKind::ChartSheet
                    .drawn(1)
                    .expect("the rendering marks a chart sheet it did not draw"),
            );
            continue;
        }
        let sheet = worksheet(
            &package,
            &target,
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
        let every_page = draw(
            &mut laid,
            &mut sheet,
            &styles,
            &package,
            &entry.name,
            faces,
            &drawings,
        );
        cached = cached.saturating_add(sheet.cached);
        if !every_page {
            complete = false;
            break;
        }
        if sheet.exhausted.get() {
            laid.unshown.push(
                vocabulary()
                    .marks
                    .get("render_merges_truncated")
                    .to_string(),
            );
        }
    }
    // A workbook that drew a formula's value from the file's cache says so once, with the document's
    // other notes: the page drew what the file stated, and the count is what the document drew that
    // way. One line for the document, because a note is a statement about the document and two
    // sheets drawing one value each are two values, not two identical sentences.
    if cached > 0 {
        laid.notes.push(vocabulary().marks.format(
            "render_formula_cached",
            &[
                ("count", &cached.to_string()),
                ("s", crate::support::plural(cached)),
            ],
        ));
    }
    if !complete {
        laid.unshown.push(super::finish::truncated_mark());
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
    // The media, diagram, chart and embedded-object parts the package holds and no page draws are
    // counted from the parts themselves, as a reading of the same package counts them; an embedded
    // object's own preview is the object where the census counts the object's own part, so the parts
    // its frames name are skipped here.
    for line in super::package::unopened(&package, XLSX_BASE, &accounted).drawn() {
        laid.unshown.push(line);
    }
    laid.faces = Some(faces.clone());
    Ok(laid)
}

/// One sheet's pages, and whether every page it states was drawn.
fn draw(
    laid: &mut Laid,
    sheet: &mut Worksheet,
    styles: &Styles,
    package: &Package<'_>,
    name: &str,
    faces: &Faces,
    drawings: &Drawings<'_>,
) -> bool {
    let bound = vocabulary().render.pages_max;
    // The bound is checked before the grid's offsets are built: a sheet whose rows or columns reach
    // a million allocates them only to draw no page, and the caller's truncation is the answer.
    if laid.pages.len() >= bound {
        return false;
    }
    let first = laid.pages.len();
    let columns = column_offsets(sheet);
    let rows = row_offsets(sheet);
    // A scale shrinks everything drawn, so it widens the content the printable area holds.
    let across = sheet.geometry.across() / sheet.scale;
    let down = sheet.geometry.down() / sheet.scale;
    let (column_bands, columns_complete) = column_bands(sheet, &columns, across);
    let (row_bands, rows_complete) = row_bands(sheet, &rows, down);
    let mut complete = columns_complete && rows_complete;
    let placements = std::mem::take(&mut sheet.placements);
    let mut opening = true;
    'pages: for (first_column, last_column) in &column_bands {
        for (first_row, last_row) in &row_bands {
            if laid.pages.len() >= bound {
                complete = false;
                break 'pages;
            }
            let mut page = Page::new(sheet.geometry.size.width, sheet.geometry.size.height);
            // What the picture is a picture of: a sheet's pages are numbered within the sheet, so a
            // page of a workbook says which sheet it belongs to.
            page.identity.source = Some(vocabulary().marks.format(
                "render_sheet_source",
                &[
                    ("name", &sentence_value(name.to_string())),
                    ("n", &(laid.pages.len() - first + 1).to_string()),
                ],
            ));
            if opening {
                for line in &sheet.stated {
                    page.state(line.clone());
                }
                if sheet.formulas > 0 {
                    page.add_unshown(UnshownKind::Formula, sheet.formulas);
                }
                opening = false;
            }
            let band = Band {
                sheet,
                styles,
                faces,
                package,
                columns: &columns,
                rows: &rows,
                first_column: *first_column,
                last_column: *last_column,
                first_row: *first_row,
                last_row: *last_row,
                origin_x: offset(&columns, *first_column),
                origin_y: offset(&rows, *first_row),
                theme: &drawings.theme,
                map: &drawings.map,
            };
            band.draw(&mut page, &placements);
            // A column wider than the printable area cannot be banded any narrower, so the values in
            // it are drawn past the page's edge. The page names them, once per page they fall on,
            // rather than leaving the loss to be read as content that is not there.
            let outside = page.named_outside();
            if outside > 0 {
                page.state(vocabulary().marks.format(
                    "render_wide_column",
                    &[
                        ("count", &outside.to_string()),
                        ("s", crate::support::plural(outside)),
                    ],
                ));
            }
            laid.pages.push(page);
        }
    }
    complete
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
fn row_offsets(sheet: &Worksheet) -> Vec<f64> {
    let mut offsets = Vec::with_capacity(sheet.max_row as usize + 2);
    let mut at = 0.0;
    offsets.push(at);
    for row in 1..=sheet.max_row {
        offsets.push(at);
        at += sheet.row_height(row);
    }
    offsets.push(at);
    offsets
}

/// The row bands a sheet's pages hold, each as the first row and one past its last, and whether the
/// sheet's rows were all banded.
fn row_bands(sheet: &Worksheet, rows: &[f64], down: f64) -> (Vec<(u32, u32)>, bool) {
    let bound = vocabulary().render.pages_max;
    let mut bands = Vec::new();
    if sheet.fit.1 == Some(1) {
        if sheet.max_row > 0 {
            bands.push((1, sheet.max_row + 1));
        }
    } else {
        let mut start = 0_u32;
        let mut start_y = 0.0;
        for row in 1..=sheet.max_row {
            let (top, bottom) = (offset(rows, row), offset(rows, row + 1));
            if bottom <= top {
                continue;
            }
            if start == 0 {
                start = row;
                start_y = top;
            }
            if sheet.row_breaks.binary_search(&row).is_ok() {
                bands.push((start, row + 1));
                start = 0;
            } else if row > start && bottom - start_y > down {
                bands.push((start, row));
                start = row;
                start_y = top;
            }
            // The bound stops the walk, not a band the sheet's own last row closes.
            if bands.len() >= bound && row < sheet.max_row {
                return (bands, false);
            }
        }
        if start != 0 {
            bands.push((start, sheet.max_row + 1));
        }
    }
    if bands.is_empty() {
        // A sheet stating no row is still a page: it carries the sheet's own stated lines and its
        // formula count, which a sheet with no band would drop.
        bands.push((1, 1));
    }
    (bands, true)
}

/// The column bands a sheet's pages hold, each as its first column and one past its last, and
/// whether the sheet's columns were all banded.
fn column_bands(sheet: &Worksheet, columns: &[f64], across: f64) -> (Vec<(u32, u32)>, bool) {
    let bound = vocabulary().render.pages_max;
    let mut bands = Vec::new();
    if sheet.fit.0 == Some(1) {
        if sheet.max_column > 0 || !columns.is_empty() {
            bands.push((0, sheet.max_column + 1));
        }
    } else {
        let mut start: Option<u32> = None;
        let mut start_x = 0.0;
        for column in 0..=sheet.max_column {
            let (left, right) = (offset(columns, column), offset(columns, column + 1));
            if right <= left {
                continue;
            }
            let first = *start.get_or_insert(column);
            if first == column {
                start_x = left;
            }
            // A break's `id` is a boundary — the number of rows or columns above it — so a column's
            // own index, counted from zero, is one below the id a break after it states.
            if sheet.col_breaks.binary_search(&(column + 1)).is_ok() {
                bands.push((first, column + 1));
                start = None;
            } else if column > first && right - start_x > across {
                bands.push((first, column));
                start = Some(column);
                start_x = left;
            }
            if bands.len() >= bound && column < sheet.max_column {
                return (bands, false);
            }
        }
        if let Some(first) = start {
            bands.push((first, sheet.max_column + 1));
        }
    }
    if bands.is_empty() {
        // A sheet stating no column is still a page, as one stating no row is.
        bands.push((0, 1));
    }
    (bands, true)
}

/// One page's band of the sheet, and everything it needs to draw it.
struct Band<'a> {
    sheet: &'a Worksheet,
    styles: &'a Styles,
    /// The faces the page's text is measured and drawn with.
    faces: &'a Faces,
    /// The package, so the page that draws a picture decodes the part it names and no other.
    package: &'a Package<'a>,
    columns: &'a [f64],
    rows: &'a [f64],
    first_column: u32,
    last_column: u32,
    first_row: u32,
    last_row: u32,
    origin_x: f64,
    origin_y: f64,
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
    rotation_deg: Option<f64>,
    rels: Option<&'a BTreeMap<String, String>>,
}

impl Band<'_> {
    /// The page's own x for a content x, the scale applied.
    fn x(&self, content: f64) -> f64 {
        self.sheet.geometry.left + content * self.sheet.scale
    }

    /// The page's own y for a content y.
    fn y(&self, content: f64) -> f64 {
        self.sheet.geometry.top + content * self.sheet.scale
    }

    /// Draw the band onto `page`.
    fn draw(&self, page: &mut Page, placements: &[Placement]) {
        let right = offset(self.columns, self.last_column) - self.origin_x;
        let bottom = offset(self.rows, self.last_row) - self.origin_y;
        if self.sheet.gridlines {
            self.gridlines(page, right, bottom);
        }
        for row in self.first_row..self.last_row {
            let Some(cells) = self.sheet.cells.get(&row) else {
                continue;
            };
            for cell in cells {
                if cell.column < self.first_column || cell.column >= self.last_column {
                    continue;
                }
                // A hidden row or column takes no room, so its cell has no box to draw in: its
                // text would land on its neighbour's. A cell under a merged range's first one is
                // drawn by that one.
                if self.sheet.hidden_row(cell.row)
                    || self.sheet.hidden_column(cell.column)
                    || self.sheet.covered(cell.row, cell.column)
                {
                    continue;
                }
                self.cell(page, cell, right, bottom);
            }
        }
        for placement in placements {
            self.anchored(page, placement);
        }
    }

    /// The printed grid: a hairline along every row's top and every column's left, and along the
    /// band's own last row and column.
    fn gridlines(&self, page: &mut Page, right: f64, bottom: f64) {
        let scale = self.sheet.scale;
        for row in self.first_row..=self.last_row {
            if self.sheet.hidden_row(row) {
                continue;
            }
            let y = offset(self.rows, row) - self.origin_y;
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
        for column in self.first_column..=self.last_column {
            if self.sheet.hidden_column(column) {
                continue;
            }
            let x = offset(self.columns, column) - self.origin_x;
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
    }

    /// Draw one cell's text and the border its format states.
    #[expect(
        clippy::too_many_lines,
        reason = "one cell: its box, the face it is drawn in, where its value stands, the run it \
                  becomes and the borders around it"
    )]
    fn cell(&self, page: &mut Page, cell: &Cell, right: f64, bottom: f64) {
        let scale = self.sheet.scale;
        let left = offset(self.columns, cell.column) - self.origin_x;
        let top = offset(self.rows, cell.row) - self.origin_y;
        // A merged range's first cell is drawn across the whole box, so its alignment and its
        // borders are the box's own rather than the first column's.
        let (last_column, last_row) = self
            .sheet
            .merged
            .get(&(cell.column, cell.row))
            .map_or((cell.column + 1, cell.row + 1), |(column, row)| {
                (column + 1, row + 1)
            });
        let box_right = (offset(self.columns, last_column) - self.origin_x).min(right);
        let box_bottom = (offset(self.rows, last_row) - self.origin_y).min(bottom);
        let (width, height) = (box_right - left, box_bottom - top);
        let format = self.styles.format(cell.style);
        let face = self.styles.face(format.font);
        // A workbook's font record names one family and no slot, so a cell's run states its Latin
        // face and leaves the other two to it.
        let named = Named {
            latin: Some(face.name.clone()),
            ..Named::default()
        };
        let stated = format
            .right_to_left
            .map(|rtl| if rtl { Direction::Rtl } else { Direction::Ltr });
        let characters: Vec<char> = cell.text.chars().collect();
        let direction = order::base(&characters, stated);
        let metrics = self
            .faces
            .metrics(&named, &cell.text, face.bold, face.italic, face.size_pt);
        let line = metrics.text_height_pt;
        let descent = metrics.descent_pt;
        let baseline = top + f64::midpoint(height, line) - descent;
        let advance = page.measure(
            self.faces,
            &Run {
                text: &cell.text,
                named: &named,
                bold: face.bold,
                italic: face.italic,
                direction,
                kerning: false,
                ligatures: false,
                letter_spacing_pt: 0.0,
            },
            face.size_pt,
        );
        let alignment = format.horizontal.unwrap_or(if cell.numeric {
            Horizontal::Right
        } else {
            Horizontal::Left
        });
        let inner = left + CELL_MARGIN_PT;
        let inner_width = (width - 2.0 * CELL_MARGIN_PT).max(0.0);
        let x = match alignment {
            Horizontal::Left => inner,
            Horizontal::Right => inner + inner_width - advance,
            Horizontal::Center => inner + (inner_width - advance) / 2.0,
        };
        let overwide = offset(self.columns, cell.column + 1) - offset(self.columns, cell.column)
            > self.sheet.geometry.across() / scale;
        let held = page.items.len();
        page.push_text(
            self.faces,
            Text {
                text: cell.text.clone(),
                geometry: page::TextGeometry {
                    x_pt: self.x(x),
                    baseline_pt: self.y(baseline),
                    size_pt: face.size_pt * scale,
                    transform: None,
                },
                style: page::TextStyle {
                    bold: face.bold,
                    italic: face.italic,
                    colour: face.colour,
                    spaced: true,
                    named,
                    direction,
                    kerning: false,
                    ligatures: false,
                    letter_spacing_pt: 0.0,
                },
                shape: None,
                reported: None,
                clip_x: None,
                word: None,
            },
        );
        // A column the sheet states wider than the printable area cannot be banded any narrower, so
        // a value in it is drawn past the page's side and the page's own line names it: the finishing
        // pass does not name the same loss twice. The tests are the finishing pass's own, on the run
        // it holds, so a value that fits or is not drawn at all is not counted and cannot swallow
        // another column's loss; only a sideways crossing is the column's, so a value that falls
        // below the page is still named by the finishing pass.
        if overwide
            && let Some(Item::Text(text)) = page.items.get(held)
            && Page::drawable(text)
            && Page::past_side(text, page.geometry.width_pt)
        {
            page.name_outside();
        }
        let border = self.styles.border(format.border);
        let sides = [
            (border.left, left, top, BORDER_PT, height),
            (border.right, box_right - BORDER_PT, top, BORDER_PT, height),
            (border.top, left, top, width, BORDER_PT),
            (
                border.bottom,
                left,
                box_bottom - BORDER_PT,
                width,
                BORDER_PT,
            ),
        ];
        for (colour, x, y, box_width, box_height) in sides {
            let Some(colour) = colour else {
                continue;
            };
            page.push(Item::Rule(Rule {
                x_pt: self.x(x),
                y_pt: self.y(y),
                width_pt: box_width * scale,
                height_pt: box_height * scale,
                colour,
                transform: None,
                restate: None,
            }));
        }
    }

    /// Draw one anchor in drawing order — a picture, a frame named, or a shape — decoding a picture
    /// only where the page that holds it is being laid out.
    fn anchored(&self, page: &mut Page, placement: &Placement) {
        let scale = self.sheet.scale;
        match placement {
            Placement::Picture { anchor, part } => {
                if !self.holds(anchor.first_column, anchor.first_row) {
                    return;
                }
                let (left, top, width, height) = box_of(anchor, self.columns, self.rows);
                let frame = page::Frame {
                    x: super::shape::held(self.x(left - self.origin_x)),
                    y: super::shape::held(self.y(top - self.origin_y)),
                    width: super::shape::held(width * scale),
                    height: super::shape::held(height * scale),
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
                        rotation_deg: Some(anchor.rotation_deg),
                        rels: None,
                    },
                );
            }
            Placement::PictureShape { anchor, plan, rels } => {
                if !self.holds(anchor.first_column, anchor.first_row) {
                    return;
                }
                let (left, top, width, height) = box_of(anchor, self.columns, self.rows);
                let (boxed, placement, lost) = if plan.groups.is_empty() {
                    (
                        page::Frame {
                            x: super::shape::held(left),
                            y: super::shape::held(top),
                            width: super::shape::held(width),
                            height: super::shape::held(height),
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
                    x: super::shape::held(self.x(boxed.x - self.origin_x)),
                    y: super::shape::held(self.y(boxed.y - self.origin_y)),
                    width: super::shape::held(boxed.width * scale),
                    height: super::shape::held(boxed.height * scale),
                };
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
                        rotation_deg: None,
                        rels: Some(rels.as_ref()),
                    },
                );
            }
            Placement::Frame { column, row, kind } => {
                if self.holds(*column, *row) {
                    page.add_unshown(*kind, 1);
                }
            }
            Placement::Shape { anchor, plan, rels } => {
                if self.holds(anchor.first_column, anchor.first_row) {
                    self.shape(page, anchor, plan, rels);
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
            rotation_deg,
            rels,
        } = *source;
        let context = paint::Context {
            theme: self.theme,
            map: self.map,
            rels,
            group_fill: None,
            group_picture: None,
        };
        let mut issues = Vec::new();
        let mut painted = paint::picture_shape(properties, frame, &context);
        if let Some(rotation_deg) = rotation_deg {
            painted.paint.transform.rotation_deg = rotation_deg;
        }
        let data = match blip_fill {
            Some(node) => Some(paint::picture_fill_data(node, &context, &mut issues)),
            None => fallback.map(|part| paint::PictureFill {
                part: Some(part.to_string()),
                ..paint::PictureFill::default()
            }),
        };
        let Some(data) = data else {
            page.add_unshown(UnshownKind::Picture, 1);
            return;
        };
        painted.issues.extend(issues);
        if lost && !painted.issues.contains(&super::shape::Issue::Property) {
            painted.issues.push(super::shape::Issue::Property);
        }
        let (item, ..) = super::picture::place(
            page,
            self.package,
            &data,
            alt,
            painted.paint,
            painted.issues,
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
    ) {
        let scale = self.sheet.scale;
        let (left, top, width, height) = box_of(anchor, self.columns, self.rows);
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
            x: super::shape::held(self.x(boxed.x - self.origin_x)),
            y: super::shape::held(self.y(boxed.y - self.origin_y)),
            width: super::shape::held(boxed.width * scale),
            height: super::shape::held(boxed.height * scale),
        };
        let mut group_fill: Option<Fill> = None;
        let mut group_picture: Option<paint::PictureFill> = None;
        let mut group_issues = Vec::new();
        for group in &plan.groups {
            let mut own_picture = None;
            let fill = super::shape::fill_child(group).map(|element| {
                let context = paint::Context {
                    theme: self.theme,
                    map: self.map,
                    rels: Some(rels),
                    group_fill: group_fill.as_ref(),
                    group_picture: group_picture.as_ref(),
                };
                let read = paint::fill_element(element, &context, &mut group_issues);
                own_picture = read.picture;
                read.fill
            });
            if let Some(fill) = fill {
                group_picture = own_picture;
                group_fill = Some(fill);
            }
        }
        super::shape::note_issues(page, group_issues);
        let context = paint::Context {
            theme: self.theme,
            map: self.map,
            rels: Some(rels),
            group_fill: group_fill.as_ref(),
            group_picture: group_picture.as_ref(),
        };
        let mut painted = paint::read(
            plan.properties.as_ref(),
            plan.style.as_ref(),
            frame,
            &context,
        );
        if lost && !painted.issues.contains(&super::shape::Issue::Property) {
            painted.issues.push(super::shape::Issue::Property);
        }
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
    }

    /// Whether a cell stands in this band. An anchor numbers its rows from zero and a band's rows
    /// from one.
    fn holds(&self, column: u32, row: u32) -> bool {
        (self.first_column..self.last_column).contains(&column)
            && (self.first_row..self.last_row).contains(&(row + 1))
    }
}

/// One shape's frame, its enclosing group placement and whether a stated transform could not be
/// parsed or composed.
struct ShapeBox {
    frame: page::Frame,
    placement: GroupPlacement,
    lost: bool,
}

/// The shape's box in content points and the placement its enclosing groups give it.
fn shape_box(
    base: (f64, f64, f64, f64),
    groups: &[Rc<Node>],
    properties: Option<&Node>,
) -> ShapeBox {
    let (base_x, base_y, base_width, base_height) = base;
    let anchor = page::Frame {
        x: super::shape::held(base_x),
        y: super::shape::held(base_y),
        width: super::shape::held(base_width),
        height: super::shape::held(base_height),
    };
    let mut placement = GroupPlacement::identity();
    let mut fallback = anchor;
    let mut lost = false;
    for (index, group) in groups.iter().enumerate() {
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
        if groups.is_empty() {
            GroupPlacement::scale_translate(1.0, 1.0, anchor.x, anchor.y).frame(frame)
        } else {
            placement.frame(frame)
        }
    } else {
        fallback
    };
    ShapeBox {
        frame: page::Frame {
            x: super::shape::held(mapped.x),
            y: super::shape::held(mapped.y),
            width: super::shape::held(mapped.width),
            height: super::shape::held(mapped.height),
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
        super::render(parts, faces, &crate::FormulaInput::default())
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
            "<wsDr xmlns=\"{DRAWING_NS}\" xmlns:a=\"{SHAPE_NS}\" xmlns:c=\"{CHART_NS}\" xmlns:dgm=\"{DIAGRAM_NS}\" xmlns:r=\"{REL_NS}\">{anchors}</wsDr>"
        )
    }

    /// One drawing part holding `anchor`.
    fn anchored(anchor: &str) -> Vec<u8> {
        drawing_part(&format!("<twoCellAnchor>{anchor}</twoCellAnchor>")).into_bytes()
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
    fn cell_metrics() -> crate::font::set::Metrics {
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
            },
            CELL_SIZE_PT,
        )
    }

    /// The baseline a row of `height` puts a cell's text on: centred, less the face's descent.
    fn centred_baseline(height: f64) -> f64 {
        let margin = Canvas::default().left;
        margin + f64::midpoint(height, cell_metrics().text_height_pt) - cell_metrics().descent_pt
    }

    #[test]
    fn a_one_sheet_workbook_is_one_page_of_the_default_page() {
        let data = sheet(&format!("<row r=\"1\">{}</row>", cell("A1", "Hello")));
        let laid = laid_out(&book(&[("Data", &data, None)]), Faces::carried()).expect("it renders");
        assert_eq!(laid.pages.len(), 1);
        let size = Canvas::default().size;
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
        let expected = centred_baseline(default_row_height());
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
            Some((crate::support::GRID_COLUMNS - 1, 1)),
            "a column past the grid is clamped"
        );
        assert_eq!(
            cell_address("B0"),
            Some((1, 1)),
            "a row before the grid is clamped"
        );
        assert_eq!(
            cell_address("B1048577"),
            Some((1, crate::support::GRID_ROWS)),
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
        let margin = Canvas::default().left;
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
        // The sheet asks for one page across, so its over-wide first column shares a page with the
        // second: the first column's own text is short and left-aligned, drawn inside the page and no
        // loss at all, and the second column's long value crosses the page's edge and is named by the
        // finishing pass. A count of the runs in the wide column, rather than of the runs it puts
        // outside, would take the second value's loss for one already named.
        let long = "x".repeat(200);
        let data = format!(
            "<worksheet xmlns=\"{MAIN_NS}\" xmlns:r=\"{REL_NS}\"><pageSetup fitToWidth=\"1\"/>\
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
        let margin = Canvas::default().left;
        let column = column_width_pt(20.0);
        let expected_x = margin + column - CELL_MARGIN_PT - cell_width("42");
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
        let expected_y = centred_baseline(30.0);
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
    fn a_chart_sheet_names_its_chart_once() {
        // A chart sheet's chart is the sheet's own content: the chart sheet's line names it, so the
        // chart part it draws is not counted a second time as a chart of its own.
        let parts = vec![
            (
                WORKBOOK_PART.to_string(),
                format!(
                    "<workbook xmlns=\"{MAIN_NS}\" xmlns:r=\"{REL_NS}\"><sheets>\
                     <sheet name=\"Data\" sheetId=\"1\" r:id=\"rId1\"/>\
                     <sheet name=\"Chart\" sheetId=\"2\" r:id=\"rId2\"/></sheets></workbook>"
                )
                .into_bytes(),
            ),
            (
                "xl/_rels/workbook.xml.rels".to_string(),
                format!(
                    "<Relationships xmlns=\"http://schemas.openxmlformats.org/package/2006/relationships\">\
                     <Relationship Id=\"rId1\" Type=\"{WORKSHEET_REL}\" \
                     Target=\"worksheets/sheet1.xml\"/>\
                     <Relationship Id=\"rId2\" Type=\"{REL_NS}/chartsheet\" \
                     Target=\"chartsheets/sheet1.xml\"/></Relationships>"
                )
                .into_bytes(),
            ),
            (
                "xl/worksheets/sheet1.xml".to_string(),
                sheet(&format!("<row r=\"1\">{}</row>", cell("A1", "Hello"))).into_bytes(),
            ),
            (
                "xl/chartsheets/sheet1.xml".to_string(),
                format!(
                    "<chartsheet xmlns=\"{MAIN_NS}\" xmlns:r=\"{REL_NS}\">\
                     <drawing r:id=\"rId1\"/></chartsheet>"
                )
                .into_bytes(),
            ),
            (
                "xl/chartsheets/_rels/sheet1.xml.rels".to_string(),
                format!(
                    "<Relationships xmlns=\"http://schemas.openxmlformats.org/package/2006/relationships\"><Relationship Id=\"rId1\" Type=\"{REL_NS}/drawing\" \
                     Target=\"../drawings/drawing1.xml\"/></Relationships>"
                )
                .into_bytes(),
            ),
            (
                "xl/drawings/_rels/drawing1.xml.rels".to_string(),
                format!(
                    "<Relationships xmlns=\"http://schemas.openxmlformats.org/package/2006/relationships\"><Relationship Id=\"rId1\" Type=\"{CHART_REL}\" \
                     Target=\"../charts/chart1.xml\"/></Relationships>"
                )
                .into_bytes(),
            ),
            (
                "xl/charts/chart1.xml".to_string(),
                b"<chartSpace/>".to_vec(),
            ),
        ];
        let laid = laid_out(&parts, Faces::carried()).expect("it renders");
        let lines: Vec<&str> = laid.unshown.iter().map(String::as_str).collect();
        assert!(
            lines.iter().any(|line| line.contains("chart sheet")),
            "{lines:?}"
        );
        assert!(
            !lines.iter().any(|line| line.contains("chart not drawn")),
            "the chart sheet's own chart is not a second loss: {lines:?}"
        );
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
                .any(|segment| matches!(segment, crate::render::page::PathSegment::Curve(..))),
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
    fn a_diagram_frame_is_counted_from_its_part_not_the_frame() {
        // SmartArt is drawn by the diagram's own data parts, which the census counts: the frame that
        // names the diagram is not a drawing of the page's.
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
    fn an_object_frame_with_a_vector_preview_is_one_object_loss_and_no_page_loss() {
        // Excel names an embedded object twice: the sheet states an `<oleObject>` with a `shapeId`,
        // and the drawing's anchor carries the same id on its shape, with the object's preview as a
        // fill. The object's part is the document's loss, and the preview it names is the object
        // rather than a drawing of its own.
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
            !lines.iter().any(|line| line.contains("embedded drawing")),
            "the object's preview is not a drawing of its own: {lines:?}"
        );
        for kind in [
            UnshownKind::Object,
            UnshownKind::Drawing,
            UnshownKind::Picture,
        ] {
            assert_eq!(
                laid.pages[0].report.unshown.count(kind),
                0,
                "the object's frame is not a page's loss"
            );
        }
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
    fn an_object_reference_that_resolves_nowhere_is_the_missing_part() {
        // The sheet names the frame as an embedded object's and the reference it names resolves to no
        // part at all: the frame holds nothing, so the page names the missing part rather than an
        // unsupported shape.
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
        assert_eq!(
            laid.pages[0].report.unshown.count(UnshownKind::MissingPart),
            1
        );
        assert_eq!(laid.pages[0].report.unshown.count(UnshownKind::Shape), 0);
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
    fn an_object_whose_own_part_is_absent_is_not_an_object() {
        // The sheet names a frame as an object's, but the object's own part is not in the package:
        // there is no object for the report to count, so the frame is what it holds — its EMF preview
        // is one embedded drawing, counted once from the part.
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
        assert_eq!(
            laid.unshown,
            [vocabulary()
                .marks
                .format("render_unshown_drawing", &[("count", "1"), ("s", "")])]
        );
        assert_eq!(laid.pages[0].report.unshown.count(UnshownKind::Object), 0);
        assert_eq!(laid.pages[0].report.unshown.count(UnshownKind::Drawing), 0);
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
    fn a_picture_the_sheet_names_as_an_object_is_counted_once_as_the_object() {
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
        assert_eq!(
            laid.pages[0].report.unshown.count(UnshownKind::Picture),
            0,
            "the object's frame is not the page's picture"
        );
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
    fn a_preview_a_picture_anchor_also_names_is_counted_once_as_the_object() {
        // One media part is both an object's preview and the image a picture anchor names: the part
        // is counted once, as the object, so neither anchor is a loss of its own. The package holds
        // the vector part, so the picture anchor would otherwise be a document drawing.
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
            !lines.iter().any(|line| line.contains("embedded drawing")),
            "the part is counted once, as the object: {lines:?}"
        );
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
    fn repeated_print_titles_are_named() {
        let data = sheet(&format!("<row r=\"1\">{}</row>", cell("A1", "Hello")));
        let mut parts = book(&[("Data", &data, None)]);
        parts[0].1 = format!(
            "<workbook xmlns=\"{MAIN_NS}\" xmlns:r=\"{REL_NS}\"><sheets>\
             <sheet name=\"Data\" sheetId=\"1\" r:id=\"rId1\"/></sheets>\
             <definedNames><definedName name=\"_xlnm.Print_Titles\">Data!$1:$1</definedName>\
             </definedNames></workbook>"
        )
        .into_bytes();
        let laid = laid_out(&parts, Faces::carried()).expect("it renders");
        assert!(
            laid.unshown.iter().any(|line| line.contains("titles")),
            "{:?}",
            laid.unshown
        );
    }

    /// A defined name is read with the format's escape undone, as the reading and the computation
    /// read it, so a `Print_Titles` name spelled with the escape is the same built-in name.
    #[test]
    fn print_titles_named_with_the_escape_are_recognised() {
        let data = sheet(&format!("<row r=\"1\">{}</row>", cell("A1", "Hello")));
        let mut parts = book(&[("Data", &data, None)]);
        parts[0].1 = format!(
            "<workbook xmlns=\"{MAIN_NS}\" xmlns:r=\"{REL_NS}\"><sheets>\
             <sheet name=\"Data\" sheetId=\"1\" r:id=\"rId1\"/></sheets>\
             <definedNames><definedName name=\"_x005F_xlnm.Print_Titles\">Data!$1:$1</definedName>\
             </definedNames></workbook>"
        )
        .into_bytes();
        let laid = laid_out(&parts, Faces::carried()).expect("it renders");
        assert!(
            laid.unshown.iter().any(|line| line.contains("titles")),
            "{:?}",
            laid.unshown
        );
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
                ("columns", &crate::support::column_letters(1)),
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
        let margin = Canvas::default().left;
        let expected_x = margin + column_width_pt(20.0) - CELL_MARGIN_PT - cell_width("42");
        assert!(
            (line.x_pt - expected_x).abs() < 0.01,
            "{} is not {expected_x}",
            line.x_pt
        );
        let expected_y = centred_baseline(30.0);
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
        let (anchors, fault) = anchors(xml.as_bytes());
        assert!(fault.is_none(), "the fixture is a whole part");
        assert_eq!(anchors.len(), 1);
        assert_eq!(anchors[0].first_row, crate::support::GRID_ROWS - 1);
        assert_eq!(
            anchors[0].last_column,
            Some(crate::support::GRID_COLUMNS - 1)
        );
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
        let size = Canvas::default().size;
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
        let left = page::Canvas::default().left + 10.0 * (2.0 * column / 50.0);
        let top = page::Canvas::default().top + row + 5.0 * (row / 25.0);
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
}
