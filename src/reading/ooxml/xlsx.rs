//! The Excel (`.xlsx`/`.xlsm`) reader: the workbook part, its shared-string table and the
//! worksheet parts, their annotations — hidden geometry, panes, filters, conditional formats and
//! data validations ([`super::xlsx_features`]) — the cell comments and hyperlinks they name and
//! the workbook's defined names, plus the embedded media and charts. [`super`] owns the ZIP
//! plumbing; this module is the whole Excel half, built on the package helpers there.
//!
//! # Invariants
//!
//! - **A value is shown the way Excel shows it, or not at all.** A cell's number format
//!   decides what is printed ([`numfmt`]); a format this reader cannot read, reproduce or
//!   display prints the value it has under a mark rather than passing a raw number off as the
//!   display — the file's own stored text under the stored-value mark
//!   ([`mark`](crate::support::mark) `number_stored_mark`), or a value the engine computed
//!   under the computed-stored mark (`number_computed_mark`), so the reading never claims the
//!   file stored a number the engine computed — and a wrong one is never invented. The one
//!   exception, stated rather than marked: a `t="d"` cell holds ISO text and is shown as the
//!   workbook wrote it.
//! - **A part the package left incomplete is never passed off as a whole one.** A part cut
//!   short — the workbook, a sheet, the styles, the string table — delivers what it states; a
//!   part cut before the element it is read for states nothing, and the workbook part is the
//!   one declined whole, because every sheet comes from the element that never opened
//!   ([`crate::support::xml_cut_short`] states the rule and which parts it covers). A string
//!   table that does not hold the string a cell asks for counts that cell as lost; an
//!   unreadable relationship list falls back to the parts' conventional names
//!   (`xlsx_note_rels`).
//! - **Structure is marked, never silently dropped**, by range rather than by cell. The merge
//!   and link lists are swept down the sheet's rows ([`RowSweep`]), and the tests are bounded
//!   by [`max_range_probes`], past which the rest of the marks are reported, not worked through.
//! - **A formula is computed, and the file's own value is named where it differs.** The formula
//!   engine reads the same package and computes each formula cell; the cell's line carries the
//!   value it computed beside the formula, and the value the file states when the two differ. A
//!   formula the engine could not compute keeps the value the file stores — marked as the file's
//!   own — and names the reason it has none. What the engine computes, what it refuses and why is
//!   `crate::formula`'s rule, stated there and not here.

use super::chart;
use super::pivot;
use super::xlsx_features;
use super::{
    DiagramCache, Part, Rels, VectorTexts, append_entity, bound_unreadable, discard_artifacts,
    malformed, note_once, part_malformed_note, part_note, read_relationships, relationships_noted,
    resolve_part, scan_names, unopened_parts, unreadable,
};
use crate::names::{Fault, Scopes};
use crate::package::address::{Accept, leading_column, parse_cell};
use crate::package::content_types::ContentTypes;
use crate::package::rels::{Relationship, related_part, target_where, targets};
use crate::package::threaded::is_stub_of;
use crate::package::{Entry, Package};
use crate::reading::output::{
    column_letters, note, sheet_header, stated_number, text_block, text_lines,
};
use crate::reading::pictures::{self, Placement};
use crate::reading::{DocOutcome, SkippedImages, ensure_out_dir};
use crate::support::{
    GRID_COLUMNS, Step, attr, cut_short, depth_first_by_parent, flatten, is_true, mark, note_depth,
    note_ending, note_fault, one_line, part_cut_note, part_directory, part_lost_chunk_note,
    part_unreadable_note, printed_x_string, rel_id, rels_part_for, scope_fault, sentence_value,
    step, too_deep_note, truncate, unescaped_x_string,
};
use crate::symbols::symbols;
use crate::unshown::{Unshown, UnshownKind};
use crate::vocabulary::{Family, vocabulary, xlsx_link_kind};
use crate::{formula, number};
use quick_xml::Reader;
use quick_xml::events::{BytesStart, Event};
use std::cmp::Reverse;
use std::collections::{BTreeMap, BTreeSet, BinaryHeap, HashMap, HashSet};
use std::io::{Read, Seek};
use std::path::Path;
use std::rc::Rc;

use crate::package::family::{
    REL_CHART, REL_CHART_EX, REL_CHARTSHEET, REL_COMMENTS, REL_DRAWING, REL_PERSON,
    REL_SHARED_STRINGS, REL_STYLES, REL_THREADED_COMMENT, SHARED_STRINGS_PART, WORKBOOK_PART,
    WORKBOOK_RELS_PART, XLSX_BASE, XLSX_CHARTS_PREFIX, XLSX_CHARTSHEETS_PREFIX,
    XLSX_DIAGRAMS_PREFIX, XLSX_EMBEDDINGS_PREFIX, XLSX_MEDIA_PREFIX,
    XLSX_STYLES_PART as STYLES_PART, XLSX_WORKSHEETS_PREFIX,
};
/// Base a worksheet's relationships resolve against: a comment target is relative to it.
const SHEET_BASE: &str = XLSX_WORKSHEETS_PREFIX;
/// The tail of the relationship kind naming a chart sheet (`…/relationships/chartsheet`).
const CHART_SHEET_REL: &str = REL_CHARTSHEET;

/// Extract sheet text and embedded images from an `.xlsx`/`.xlsm` package: every sheet in
/// workbook order as `Sheet "<name>":` plus one indented line per valued cell, with hidden
/// geometry, merged ranges and hyperlinks marked, comments and defined names following, and a
/// sheet whose part is missing or not readable XML costing only itself and a note naming it. A
/// formula cell carries the value `formula` computed for it beside its formula text, and the value
/// the file states where the two differ.
#[must_use]
pub(crate) fn convert_xlsx(
    bytes: &[u8],
    out_dir: &Path,
    formula: &crate::FormulaInput,
) -> DocOutcome {
    let Ok(mut archive) = Package::open(bytes) else {
        return unreadable(Family::Xlsx);
    };
    let out_dir_existed = out_dir.exists();
    let outcome = convert_xlsx_package(&mut archive, out_dir, formula);
    if let Some(error) = archive.fault() {
        discard_artifacts(&outcome, out_dir, out_dir_existed);
        return bound_unreadable(Family::Xlsx, error);
    }
    outcome
}

/// [`convert_xlsx`] over a package already opened under both bounds.
#[expect(
    clippy::too_many_lines,
    reason = "one workbook's parts are read in order, each loss named where it is found"
)]
fn convert_xlsx_package<R: Read + Seek>(
    archive: &mut Package<R>,
    out_dir: &Path,
    formula: &crate::FormulaInput,
) -> DocOutcome {
    let mut notes = Vec::new();
    // The workbook part is read in one walk: sheets, date system and defined names come out
    // of it, along with whether the part was cut short.
    let mut scopes = Scopes::new();
    let workbook = match archive
        .read(WORKBOOK_PART)
        .unwrap_or(Entry::Unreadable)
        .bytes()
    {
        Some(xml) => match workbook(&xml, &mut scopes) {
            Ok(workbook) => {
                note_depth(&mut notes, &scopes, WORKBOOK_PART);
                workbook
            }
            // A workbook part that is present but not readable XML is refused with its own name
            // and the fault the reader found; one cut before its workbook element is declined whole
            // and names the cut with the part; one that is absent or holds no workbook element is
            // the file that could not be read.
            Err(PartFault::Malformed(reason)) => return malformed(WORKBOOK_PART, &reason),
            Err(PartFault::Cut) => {
                return DocOutcome::Unreadable {
                    reason: part_cut_note(WORKBOOK_PART),
                };
            }
            Err(PartFault::NotThePart) => return unreadable(Family::Xlsx),
        },
        None => return unreadable(Family::Xlsx),
    };
    // The relationships are read once: sheet parts, the shared-string table, styles and
    // persons are named by kind, and each sheet then resolves its own comments. A part that states
    // no readable list — none at all, one that is no relationship list, or an entry that cannot be
    // read back — leaves every part at its conventional name, which `rels_lost` says once; one whose
    // walk stopped on a fault is named with the part and the fault, and no generic note is added
    // beside it.
    let workbook_rels = relationships_noted(archive, WORKBOOK_RELS_PART, &mut notes);
    let rels_lost = matches!(&workbook_rels, Rels::Absent);
    let rels = workbook_rels.or_default();

    // Named by kind like the styles part, so a producer laying it out elsewhere is read.
    let shared_part = related_part(
        &rels,
        XLSX_BASE,
        |kind| kind.ends_with(REL_SHARED_STRINGS),
        SHARED_STRINGS_PART,
    );
    let shared = read_shared_strings(archive, &shared_part, &mut notes);
    let shared = shared.as_slice();

    ensure_out_dir(out_dir);

    if rels_lost {
        notes.push(mark("xlsx_note_rels").to_owned());
    }
    if workbook.cut {
        notes.push(part_cut_note(WORKBOOK_PART));
    } else if workbook.sheets.is_empty() {
        notes.push(mark("xlsx_note_no_sheets").to_owned());
    }
    if workbook.lost_chunk {
        notes.push(part_lost_chunk_note(WORKBOOK_PART));
    }
    // The formulas are computed once, over the package this reader already holds: a cell's line
    // shows the value the engine computed beside the formula, and the file's own value where the
    // two differ.
    let computed = formula::compute(&mut formula::ZipPackage(archive), formula);
    notes.extend(computed.notes());
    let persons = read_persons(archive, &rels, &mut notes);
    let styles = read_styles(archive, &rels, &mut notes);
    let mut unshown = Unshown::default();
    let mut skipped = SkippedImages::default();
    let mut vector = VectorTexts::load(archive, XLSX_MEDIA_PREFIX);
    let mut placements: Vec<Placement> = Vec::new();
    let mut named_objects: HashSet<String> = HashSet::new();
    let content_types = ContentTypes::load(archive);

    let book = Book {
        shared,
        styles: &styles,
        date1904: workbook.date1904,
    };
    let charts = chart::read_charts(archive, XLSX_CHARTS_PREFIX, workbook.date1904);
    let mut diagrams = DiagramCache::default();
    let (mut blocks, lost, chart_sheets, described, pivots_described) = sheet_blocks(
        archive,
        SheetWalk {
            workbook: &workbook,
            rels: &rels,
            book,
            computed: &computed,
            persons: &persons,
            charts: &charts,
            notes: &mut notes,
            unshown: &mut unshown,
            vector: &mut vector,
            diagrams: &mut diagrams,
            pictures: &mut placements,
            named_objects: &mut named_objects,
            content_types: &content_types,
        },
    );
    let (images, statements) = super::deliver_pictures(
        archive,
        &vector,
        &placements,
        out_dir,
        &mut skipped,
        &mut unshown,
        &mut notes,
    );
    if let Some(block) = pictures::block(&statements) {
        blocks.push(block);
    }
    // Census after the sheets: a chart sheet draws one of its charts, and a chart printed
    // where it sits is not a loss.
    unshown.merge(&unopened_parts(
        archive,
        XLSX_CHARTS_PREFIX,
        Some(XLSX_DIAGRAMS_PREFIX),
        XLSX_EMBEDDINGS_PREFIX,
        Some(&chart_sheets),
        &described,
        &named_objects,
        &mut notes,
    ));
    unshown.add(
        UnshownKind::Pivot,
        archive
            .names()
            .into_iter()
            .filter(|name| pivot::is_pivot_table_part(name) && !pivots_described.contains(name))
            .count(),
    );
    // Defined names are workbook-level: they follow every sheet, never repeated into one.
    if !workbook.defined_names.is_empty() {
        blocks.push(text_lines(
            mark("block_defined_names"),
            &defined_name_lines(&workbook.defined_names, &workbook.sheets),
        ));
    }
    // A missing, truncated or partly unreadable string table leaves every cell indexing into
    // it empty — all of the text of a spreadsheet-authored file, so it is said out loud.
    if lost > 0 {
        notes.push(note(
            "note_xlsx_cells_lost",
            &[("count", &lost.to_string())],
        ));
    }
    notes.extend(skipped.notes());
    // The parts the formula reader could not read are named last, once the reading's own walks
    // have named the parts they share with it.
    for note in computed.part_notes() {
        if !notes.contains(note) {
            notes.push(note.clone());
        }
    }
    let description = super::description(archive, &mut notes);
    let page_text = !blocks.is_empty();
    if let Some(description) = description {
        blocks.insert(0, description);
    }
    let text = blocks.join("\n\n").trim_end().to_string();
    DocOutcome::text(text, images, notes, unshown).with_page_text(page_text)
}

/// The workbook and caches one sheet walk threads through.
struct SheetWalk<'a> {
    workbook: &'a Workbook,
    rels: &'a [Relationship],
    book: Book<'a>,
    computed: &'a formula::Computed,
    persons: &'a HashMap<String, String>,
    charts: &'a HashMap<String, chart::ChartRead>,
    notes: &'a mut Vec<String>,
    unshown: &'a mut Unshown,
    vector: &'a mut VectorTexts,
    diagrams: &'a mut DiagramCache,
    pictures: &'a mut Vec<Placement>,
    named_objects: &'a mut HashSet<String>,
    content_types: &'a ContentTypes,
}

/// Walk every sheet the workbook declares, in workbook order: their blocks, the shared-string
/// cells they lose between them, the chart parts the chart sheets draw — excluded from the
/// caller's census so no chart is named twice — and those printed where they sit.
#[expect(
    clippy::too_many_lines,
    reason = "one walk over every sheet and its drawing and chart parts"
)]
fn sheet_blocks<R: Read + Seek>(
    archive: &mut Package<R>,
    walk: SheetWalk<'_>,
) -> (
    Vec<String>,
    usize,
    HashSet<String>,
    HashSet<String>,
    HashSet<String>,
) {
    let SheetWalk {
        workbook,
        rels,
        book,
        computed,
        persons,
        charts,
        notes,
        unshown,
        vector,
        diagrams,
        pictures,
        named_objects,
        content_types,
    } = walk;
    let mut blocks = Vec::new();
    let mut lost = 0usize;
    let mut chart_sheets: HashSet<String> = HashSet::new();
    let mut described = HashSet::new();
    let mut seen_drawings: HashSet<String> = HashSet::new();
    let mut drawing_cache = SheetDrawingCache::default();
    let sheet_names: Vec<String> = workbook
        .sheets
        .iter()
        .map(|entry| entry.name.clone())
        .collect();
    let mut pivots_read = 0_usize;
    let mut pivots_described: HashSet<String> = HashSet::new();
    for (index, entry) in workbook.sheets.iter().enumerate() {
        let name = entry.shown();
        let (part, is_chart_sheet) = resolve_sheet(rels, entry, index);
        // The sheet's own relationships name its comments and hyperlink targets, the latter
        // resolving through the shared id -> target map.
        let sheet_rels = sheet_relationships(archive, &part, &name, notes);
        diagrams.load_rels(archive, &sheet_rels, part_directory(&part), notes);
        let drawings = sheet_drawing_parts(
            archive,
            &part,
            &sheet_rels,
            &mut drawing_cache,
            diagrams,
            notes,
        );
        let charts_here = sheet_charts(&part, &sheet_rels, &drawings, notes);
        let (mut chart_lines, chart_described) = chart::lines(charts, &charts_here);
        // A chart sheet's tab always says what it is, and its chart follows under that line; the
        // sheet's loss is said unless every chart it draws was described where it sits.
        if is_chart_sheet {
            let all_described =
                !charts_here.is_empty() && chart_described.len() == charts_here.len();
            if !all_described {
                unshown.add(UnshownKind::ChartSheet, 1);
            }
            chart_sheets.extend(charts_here.iter().map(|(part, _)| part.clone()));
            chart_lines.insert(0, mark("xlsx_chart_sheet").to_owned());
        }
        let link_targets = targets(&sheet_rels);
        let table_filters = xlsx_features::table_filters(archive, &sheet_rels, &part, notes);
        // A sheet part the package does not carry is a loss said the way a part that parses but
        // is no sheet is; one that is present but not readable XML is named with its part and
        // fault instead, and one cut short with the cut. A chart sheet's tab is known without its
        // part and had no cells to read.
        let mut scopes = Scopes::new();
        let rows = archive
            .read(&part)
            .unwrap_or(Entry::Unreadable)
            .bytes()
            .map(|xml| {
                sheet_rows(
                    &xml,
                    book,
                    &link_targets,
                    &table_filters,
                    computed.sheet(&entry.name),
                    &mut scopes,
                )
            });
        // A chart the sheet's relationships name is described where its lines are printed: a chart
        // sheet's tab carries them under it, and a sheet whose own rows are delivered carries them
        // beside them. A chart a chart sheet draws is the sheet's and a described chart was
        // delivered, so the census counts only the charts in neither list.
        let rows_delivered = matches!(&rows, Some(Ok(_)));
        if is_chart_sheet || rows_delivered {
            described.extend(chart_described);
        }
        if is_chart_sheet && !rows_delivered {
            blocks.push(sheet_block(entry, &chart_lines));
        }
        match rows {
            // A part cut before its `<worksheet>` element states no cell: the cut is named with the
            // part, as the page view names it, and no block says the sheet held nothing.
            Some(Err(PartFault::Cut)) => {
                notes.push(part_cut_note(&part));
            }
            Some(Ok(read)) => {
                note_depth(notes, &scopes, &part);
                note_ending(notes, &part, read.cut, read.lost_chunk);
                lost += read.lost_strings;
                sheet_losses(&name, &read, notes);
                let mut lines = read.lines;
                let comments = cell_comments(archive, &sheet_rels, &name, persons, notes);
                lines.extend(comment_lines(comments, &name, notes));
                lines.extend(chart_lines);
                let pivots = pivot::Pivots {
                    sheets: &sheet_names,
                    rels,
                    caches: &workbook.pivot_caches,
                };
                lines.extend(pivot::sheet_pivots(
                    archive,
                    &part,
                    &sheet_rels,
                    &pivots,
                    &mut pivots_read,
                    &mut pivots_described,
                ));
                lines.extend(sheet_drawings(
                    &drawings,
                    &name,
                    &mut DrawingReads {
                        diagrams,
                        vector,
                        pictures,
                        named_objects,
                        content_types,
                        notes,
                        unshown,
                        described: &mut described,
                        seen: &mut seen_drawings,
                    },
                ));
                blocks.push(sheet_block(entry, &lines));
            }
            Some(Err(PartFault::Malformed(reason))) => {
                notes.push(part_malformed_note(&part, &reason));
            }
            Some(Err(PartFault::NotThePart)) | None => {
                // A chart sheet's tab is known without its own part, so only a sheet that is no
                // chart sheet is named as one that could not be read.
                if !is_chart_sheet {
                    notes.push(note("note_xlsx_sheet_unreadable", &[("name", &name)]));
                }
            }
        }
    }
    (blocks, lost, chart_sheets, described, pivots_described)
}

/// One sheet's block: the header its name and state print, over its lines — or
/// the mark a sheet with no valued cell carries in place of them. A chart sheet
/// always has its own line, so its tab is never read as a sheet that held nothing.
fn sheet_block(entry: &SheetEntry, lines: &[String]) -> String {
    text_block(
        &sheet_header(&entry.shown(), entry.state.as_deref()),
        mark("xlsx_no_values"),
        lines,
    )
}

/// Resolve one `<sheet>` entry: the part it names — its relationship's target, or the
/// conventional name for its position when the package declares none — and whether the
/// workbook declares it a chart sheet. The workbook says so two ways: the relationship's kind
/// and the `chartsheets/` directory Excel's targets name; such a sheet is named a chart sheet
/// rather than one that could not be read, since there were never cells to read.
fn resolve_sheet(rels: &[Relationship], entry: &SheetEntry, index: usize) -> (String, bool) {
    let rel = rels.iter().find(|rel| rel.id == entry.id);
    let part = rel.map_or_else(
        || format!("{SHEET_BASE}sheet{}.xml", index + 1),
        |rel| resolve_part(XLSX_BASE, &rel.target),
    );
    let chart_sheet = rel.is_some_and(|rel| rel.kind.ends_with(CHART_SHEET_REL))
        || part.starts_with(XLSX_CHARTSHEETS_PREFIX);
    (part, chart_sheet)
}

/// Add one bounded-tail note for a sheet when `count` items were left out at `max`.
fn left_out_note(notes: &mut Vec<String>, name: &str, count: usize, max: usize, mark: &str) {
    if count == 0 {
        return;
    }
    notes.push(note(
        mark,
        &[
            ("name", name),
            ("count", &count.to_string()),
            ("max", &max.to_string()),
        ],
    ));
}

/// The notes one sheet's reading adds: the hyperlinks whose target it could not
/// resolve, the merged ranges it could not mark, the range marks it could not
/// afford, and the column definitions — the ones it read too late for them to reach
/// a cell, the ones whose column it cannot place, and the ones whose range names an
/// end it cannot read.
fn sheet_losses(name: &str, read: &SheetRead, notes: &mut Vec<String>) {
    if read.lost_links > 0 {
        notes.push(note(
            "note_xlsx_links_lost",
            &[("name", name), ("count", &read.lost_links.to_string())],
        ));
    }
    if read.lost_merges > 0 {
        notes.push(note(
            "note_xlsx_merges_lost",
            &[("name", name), ("count", &read.lost_merges.to_string())],
        ));
    }
    if read.late_columns > 0 {
        notes.push(note(
            "note_xlsx_columns_late",
            &[("name", name), ("count", &read.late_columns.to_string())],
        ));
    }
    if read.lost_columns > 0 {
        notes.push(note(
            "note_xlsx_columns_lost",
            &[("name", name), ("count", &read.lost_columns.to_string())],
        ));
    }
    if read.partial_columns > 0 {
        notes.push(note(
            "note_xlsx_columns_partial",
            &[("name", name), ("count", &read.partial_columns.to_string())],
        ));
    }
    let limits = &vocabulary().limits;
    left_out_note(
        notes,
        name,
        read.hidden_rows_left_out,
        limits.xlsx_hidden_lines_max,
        "note_xlsx_hidden_rows_left_out",
    );
    left_out_note(
        notes,
        name,
        read.hidden_columns_left_out,
        limits.xlsx_hidden_lines_max,
        "note_xlsx_hidden_columns_left_out",
    );
    left_out_note(
        notes,
        name,
        read.conditional_formats_left_out,
        limits.xlsx_conditional_formats_max,
        "note_xlsx_conditional_formats_truncated",
    );
    left_out_note(
        notes,
        name,
        read.validations_left_out,
        limits.xlsx_validations_max,
        "note_xlsx_validations_truncated",
    );
    left_out_note(
        notes,
        name,
        read.truncated_link_targets,
        limits.xlsx_hyperlink_target_chars_max,
        "note_xlsx_link_target_truncated",
    );
    if read.dropped_marks {
        notes.push(note("note_xlsx_marks_dropped", &[("name", name)]));
    }
}

/// The workbook part's own content, read in the part's one walk: its sheets in
/// document order, whether it uses the 1904 date system, and its defined names.
/// The walk that reads them also says whether the part was cut short, so the sheet
/// list and the loss of what followed it are read together rather than by a pass
/// of their own each.
struct Workbook {
    /// The workbook's `<sheet>` entries.
    sheets: Vec<SheetEntry>,
    /// Whether the workbook's `workbookPr` puts it in the 1904 date system.
    date1904: bool,
    /// The workbook's defined names in document order, each with its text.
    defined_names: Vec<DefinedName>,
    /// The workbook's `<pivotCache cacheId>` entries: cache id and relationship id.
    pivot_caches: Vec<(String, String)>,
    /// Whether the part was cut short — at an element boundary or inside a tag — so
    /// the sheets and names it would have listed after that point were not read.
    cut: bool,
    /// Whether a chunk of the part is not valid UTF-8 and was skipped, so what it stated
    /// around that point is delivered without it.
    lost_chunk: bool,
}

/// One `<sheet>` entry of the workbook.
struct SheetEntry {
    /// The sheet's name, decoded ([`unescaped_x_string`]): a sheet is looked up by this spelling,
    /// and printed through [`SheetEntry::shown`].
    name: String,
    /// The relationship id naming the sheet's part.
    id: String,
    /// The visibility state the header marks.
    state: Option<String>,
}

impl SheetEntry {
    /// The sheet's name as a mark prints it: its decoded spelling folded to one line.
    fn shown(&self) -> String {
        one_line(self.name.clone())
    }
}

/// Why a part a workbook's reader came for did not read: its bytes are not readable XML with the
/// fault the reader found, the part is cut before the element it is read for, or the part parses
/// but is not the part it is read as — an error page a producer left in its place, an empty entry,
/// bytes that are no document.
enum PartFault {
    /// The part's bytes are not readable XML, with the fault the reader found.
    Malformed(String),
    /// The part is cut short before the element the reader reads it for.
    Cut,
    /// The part parses but carries no element of the kind the reader reads it for.
    NotThePart,
}

impl PartFault {
    /// The fault for a part whose expected element was not reached: [`Self::Cut`] when the part
    /// stopped short, otherwise [`Self::NotThePart`].
    fn missing(cut: bool) -> Self {
        if cut { Self::Cut } else { Self::NotThePart }
    }
}

/// Whether a workbook part puts its dates in the 1904 system.
pub(crate) fn workbook_date1904(xml: &[u8]) -> bool {
    let mut scopes = Scopes::new();
    workbook(xml, &mut scopes).is_ok_and(|book| book.date1904)
}

/// The workbook part, or why it did not read: [`PartFault::NotThePart`] when it carries no workbook
/// element (an empty entry, an error page, bytes that are no document), [`PartFault::Cut`] when it
/// is cut before that element, and [`PartFault::Malformed`] when its bytes are not readable XML.
/// Every `<sheet>` element is kept, even one this reader cannot fully place: a sheet that vanished
/// here would lose its cells and shift the position every later sheet's scoped defined name is
/// matched by.
#[expect(
    clippy::too_many_lines,
    reason = "the workbook's sheets, date system, defined names and pivot cache list are read in one walk"
)]
fn workbook(xml: &[u8], scopes: &mut Scopes) -> Result<Workbook, PartFault> {
    let mut reader = Reader::from_reader(xml);
    let mut buffer = Vec::new();
    let mut read_workbook = false;
    let mut stopped = false;
    let mut lost_chunk = false;
    let mut sheets = Vec::new();
    let mut date1904: Option<String> = None;
    let mut names = Vec::new();
    let mut pivot_caches = Vec::new();
    let mut current: Option<DefinedName> = None;
    let mut text = String::new();
    // The walk ends where the part does, so the sheets and names read before a cut are delivered;
    // whether it counts as cut is what the walk's own end says.
    loop {
        let event = match step(&mut reader, &mut buffer) {
            Step::Event(event) => event,
            Step::LostChunk => {
                lost_chunk = true;
                continue;
            }
            // A part cut inside a tag is a cut, not a malformed part: the sheets and names read
            // before it stand, exactly as they do for a part that ends at an element boundary.
            Step::Cut => {
                stopped = true;
                break;
            }
            Step::Malformed(reason) => {
                return Err(PartFault::Malformed(reason));
            }
        };
        // The scopes advance before the name is resolved: an element's own declarations apply to its
        // own name as well as to everything below it. A part nested past the bound is read down to
        // it and named by the caller; a declaration that cannot be unescaped leaves no name below it
        // resolvable, so the walk stops there.
        if let Err(fault) = scopes.advance(&event)
            && let Some(reason) = scope_fault(&fault)
        {
            return Err(PartFault::Malformed(reason));
        }
        match event {
            Event::Start(event) => match (
                scopes.namespace(event.name().as_ref()),
                event.local_name().as_ref(),
            ) {
                (Some("spreadsheetml"), "workbook") => read_workbook = true,
                (Some("spreadsheetml"), "sheet") => sheets.push(sheet_entry(scopes, &event)),
                // The first `workbookPr` that declares a date system is the one
                // the workbook's dates are written in.
                (Some("spreadsheetml"), "workbookPr") if date1904.is_none() => {
                    date1904 = attr(scopes, &event, "date1904");
                }
                (Some("spreadsheetml"), "definedName") => {
                    text.clear();
                    current = defined_name(scopes, &event);
                }
                (Some("spreadsheetml"), "pivotCache") => {
                    if let (Some(id), Some(rid)) =
                        (attr(scopes, &event, "cacheId"), rel_id(scopes, &event))
                    {
                        pivot_caches.push((id, rid));
                    }
                }
                _ => {}
            },
            Event::Empty(event) => match (
                scopes.namespace(event.name().as_ref()),
                event.local_name().as_ref(),
            ) {
                (Some("spreadsheetml"), "workbook") => read_workbook = true,
                (Some("spreadsheetml"), "sheet") => sheets.push(sheet_entry(scopes, &event)),
                (Some("spreadsheetml"), "workbookPr") if date1904.is_none() => {
                    date1904 = attr(scopes, &event, "date1904");
                }
                (Some("spreadsheetml"), "definedName") => {
                    if let Some(name) = defined_name(scopes, &event) {
                        names.push(name);
                    }
                }
                (Some("spreadsheetml"), "pivotCache") => {
                    if let (Some(id), Some(rid)) =
                        (attr(scopes, &event, "cacheId"), rel_id(scopes, &event))
                    {
                        pivot_caches.push((id, rid));
                    }
                }
                _ => {}
            },
            // A defined name's text is the character data of its own element (a
            // plain string or a CDATA section), entity references resolved.
            Event::Text(event) if current.is_some() => {
                text.push_str(&event.xml10_content());
            }
            Event::CData(event) if current.is_some() => {
                text.push_str(&event.xml10_content());
            }
            Event::GeneralRef(event) if current.is_some() => {
                append_entity(&mut text, &event);
            }
            // A name whose element never closes is dropped rather than costing the
            // ones before it; the part's cut is said by the caller.
            Event::End(event) => {
                if scopes.namespace(event.name().as_ref()) == Some("spreadsheetml")
                    && event.local_name().as_ref() == "definedName"
                    && let Some(mut name) = current.take()
                {
                    name.text = printed_x_string(text.trim());
                    names.push(name);
                }
            }
            Event::Eof => break,
            _ => {}
        }
        buffer.clear();
    }
    // A part carrying no workbook element is read like one the package does not carry — every sheet
    // comes from the element that never opened, so a cut before it is declined whole and names the
    // cut with the part; a part cut short after it still yields the sheets and names it got to, with
    // `cut` saying so.
    let cut = cut_short(stopped, scopes, lost_chunk);
    if !read_workbook {
        return Err(PartFault::missing(cut));
    }
    Ok(Workbook {
        sheets,
        date1904: date1904.as_deref().is_some_and(is_true),
        defined_names: names,
        pivot_caches,
        cut,
        lost_chunk,
    })
}

/// One `<sheet .../>` entry: the name it carries, the relationship id naming its
/// part, and the state it marks. The name and state are unprefixed; the relationship id is
/// `r:id`.
fn sheet_entry(scopes: &Scopes, event: &BytesStart<'_>) -> SheetEntry {
    SheetEntry {
        name: unescaped_x_string(&attr(scopes, event, "name").unwrap_or_default()).into_owned(),
        id: rel_id(scopes, event).unwrap_or_default(),
        state: attr(scopes, event, "state"),
    }
}

/// One workbook `<definedName>`: its name, the sheet its `localSheetId` names
/// (a zero-based index into the workbook's sheets), and its text.
struct DefinedName {
    name: String,
    local_sheet: Option<u32>,
    text: String,
}

/// One `<definedName .../>` as a name, or `None` when it carries no `name` or is a service name
/// Excel writes for itself (`_xlnm.…`: print areas, `_FilterDatabase`, …) and never shows.
fn defined_name(scopes: &Scopes, event: &BytesStart<'_>) -> Option<DefinedName> {
    let stated = attr(scopes, event, "name")?;
    let name = unescaped_x_string(&stated);
    if name.to_ascii_lowercase().starts_with("_xlnm.") {
        return None;
    }
    Some(DefinedName {
        local_sheet: attr(scopes, event, "localSheetId").and_then(|id| id.trim().parse().ok()),
        name: one_line(name.into_owned()),
        text: String::new(),
    })
}

/// One line per defined name: a sheet-local one names the sheet its `localSheetId` indexes, a
/// workbook-level one is bare. A name carrying no text is left out rather than printed bare.
fn defined_name_lines(names: &[DefinedName], sheets: &[SheetEntry]) -> Vec<String> {
    names
        .iter()
        .filter(|name| !name.text.is_empty())
        .map(|name| {
            match name
                .local_sheet
                .and_then(|index| sheets.get(index as usize))
            {
                Some(sheet) => note(
                    "xlsx_defined_name_local",
                    &[
                        ("name", &name.name),
                        ("sheet", &sheet.shown()),
                        ("ref", &name.text),
                    ],
                ),
                None => note(
                    "xlsx_defined_name",
                    &[("name", &name.name), ("ref", &name.text)],
                ),
            }
        })
        .collect()
}

/// Read `xl/sharedStrings.xml` into the strings a `t="s"` cell indexes: each `<si>` is the
/// concatenation of its `<t>` texts, rich-text runs included and a phonetic run — a reading of
/// the cell, drawn above it rather than being part of its text — left out. Names are resolved by
/// [`crate::names`], so a foreign `<si>` occupies no index.
///
/// The answer says whether the part stopped short and whether a chunk of it was not valid UTF-8 and
/// was skipped: the strings around either loss are still read, and the caller names the loss with
/// the part.
///
/// # Errors
///
/// The part is not readable XML, with the fault the reader found.
fn shared_strings(xml: &[u8], scopes: &mut Scopes) -> Result<(Vec<String>, bool, bool), String> {
    let mut reader = Reader::from_reader(xml);
    let mut buffer = Vec::new();
    let mut strings = Vec::new();
    let mut current = String::new();
    let mut phonetic = 0usize;
    let mut in_text = false;
    let mut stopped = false;
    let mut lost_chunk = false;
    loop {
        match step(&mut reader, &mut buffer) {
            Step::Event(event) => {
                // The scopes advance before the name is resolved: an element's own declarations
                // apply to its own name as well as to everything below it. A part nested past the
                // bound is read down to it and named by the caller; a declaration that cannot be
                // unescaped leaves no name below it resolvable, so the walk stops there.
                if let Err(fault) = scopes.advance(&event)
                    && let Some(reason) = scope_fault(&fault)
                {
                    return Err(reason);
                }
                match event {
                    Event::Start(event) => {
                        match (
                            scopes.namespace(event.name().as_ref()),
                            event.local_name().as_ref(),
                        ) {
                            (Some("spreadsheetml"), "si") => current.clear(),
                            (Some("spreadsheetml"), "rPh") => phonetic += 1,
                            (Some("spreadsheetml"), "t") => in_text = true,
                            _ => {}
                        }
                    }
                    Event::Text(event) if in_text && phonetic == 0 => {
                        current.push_str(&event.xml10_content());
                    }
                    Event::GeneralRef(event) if in_text && phonetic == 0 => {
                        append_entity(&mut current, &event);
                    }
                    Event::End(event) => {
                        match (
                            scopes.namespace(event.name().as_ref()),
                            event.local_name().as_ref(),
                        ) {
                            (Some("spreadsheetml"), "t") => in_text = false,
                            (Some("spreadsheetml"), "rPh") => {
                                phonetic = phonetic.saturating_sub(1);
                            }
                            (Some("spreadsheetml"), "si") => {
                                strings.push(std::mem::take(&mut current));
                            }
                            _ => {}
                        }
                    }
                    // A self-closed `<si/>` is still a shared string, so it must occupy
                    // its index rather than shift every later one.
                    Event::Empty(event)
                        if scopes.namespace(event.name().as_ref()) == Some("spreadsheetml")
                            && event.local_name().as_ref() == "si" =>
                    {
                        strings.push(std::mem::take(&mut current));
                    }
                    Event::Eof => break,
                    _ => {}
                }
            }
            Step::LostChunk => lost_chunk = true,
            // A part cut inside a tag is a cut, not a malformed part: the strings read before
            // it stand, and the cells that reach past it are counted as lost.
            Step::Cut => {
                stopped = true;
                break;
            }
            Step::Malformed(reason) => return Err(reason),
        }
        buffer.clear();
    }
    let cut = cut_short(stopped, scopes, lost_chunk);
    Ok((strings, cut, lost_chunk))
}

/// The workbook's shared-string table: the strings it states, with a part cut short delivering the
/// ones it reached and named with the part, and one that is not readable XML named with the fault the
/// reader found. A chunk that is not valid UTF-8 is named with the part beside the strings around it.
/// A missing table keeps the loss its cells already state.
fn read_shared_strings<R: Read + Seek>(
    archive: &mut Package<R>,
    part: &str,
    notes: &mut Vec<String>,
) -> Vec<String> {
    let Some(xml) = archive.read(part).unwrap_or(Entry::Unreadable).bytes() else {
        return Vec::new();
    };
    let mut scopes = Scopes::new();
    match shared_strings(&xml, &mut scopes) {
        Ok((strings, cut, lost_chunk)) => {
            note_ending(notes, part, cut, lost_chunk);
            note_depth(notes, &scopes, part);
            strings
        }
        Err(reason) => {
            notes.push(part_malformed_note(part, &reason));
            Vec::new()
        }
    }
}

/// The workbook's cell formats.
#[derive(Default)]
pub(crate) struct Styles {
    /// Declared `numFmt` code by id.
    num_fmts: HashMap<u32, String>,
    /// The `numFmtId` of each `cellXfs` entry, in order: a cell's `s` indexes this, and `None`
    /// is an entry this reader could not read — the value the cell has is then shown under a
    /// mark rather than as a display.
    cell_xfs: Vec<Option<u32>>,
    /// The `fontId` of each `cellXfs` entry, in order, resolved like `cell_xfs`.
    cell_fonts: Vec<Option<u32>>,
    /// Declared font names by id, in `<fonts>` order; `None` for a font stating no name.
    fonts: Vec<Option<String>>,
    /// One description per `<dxfs>` entry, in order: a conditional format rule's `dxfId` indexes
    /// this list.
    dxfs: Vec<String>,
    /// Whether the workbook's formats were there to read and no table came back: the part is
    /// missing, will not parse, or declares a format but no cell format to name it from. Every
    /// cell then shows the value it has under a mark, not one of a workbook declaring no format.
    lost: bool,
}

impl Styles {
    /// The cell formats of a styles part, `Default` when the part does not read as a stylesheet.
    pub(crate) fn from_styles_part(xml: &[u8]) -> Self {
        let mut scopes = Scopes::new();
        styles(xml, &mut scopes).map_or_else(|_| Self::default(), |(styles, _, _)| styles)
    }

    /// The number-format id and code a cell's style shows a number by; a style that states no
    /// readable format, or no style at all, shows the workbook's general format.
    pub(crate) fn number_format(&self, style: Option<usize>) -> (u32, Option<&str>) {
        let id = style
            .and_then(|index| self.cell_xfs.get(index).copied().flatten())
            .unwrap_or(0);
        (id, self.num_fmts.get(&id).map(String::as_str))
    }

    /// The font name a cell's style names, or `None` when the style or the font states none.
    fn font_name(&self, style: Style) -> Option<&str> {
        let index = match style {
            Style::Index(index) => index,
            Style::None => 0,
            Style::Unread => return None,
        };
        let font = match self.cell_fonts.get(index) {
            Some(font) => (*font)?,
            None if index == 0 && !self.lost => 0,
            None => return None,
        };
        self.fonts.get(font as usize)?.as_deref()
    }

    /// The description of the `<dxfs>` entry a conditional format rule's `dxfId` names, or `None`
    /// when that entry was not read or states nothing to describe.
    pub(super) fn dxf_description(&self, id: &str) -> Option<&str> {
        let index: usize = id.trim().parse().ok()?;
        self.dxfs
            .get(index)
            .map(String::as_str)
            .filter(|description| !description.is_empty())
    }
}

/// Parse `xl/styles.xml`. [`PartFault::Malformed`] when it cannot be read as XML;
/// [`PartFault::NotThePart`] when it carries anything but a stylesheet element — an error page parses
/// as XML just as happily — or declares a format but no cell format to name it from, because a
/// workbook whose formats were not read is not one to pass its cells off as unformatted. A part cut
/// short answers the formats it reached and says so, and its caller names the cut with the part; so
/// does one holding a chunk that is not valid UTF-8, whose formats around it are read.
#[expect(clippy::too_many_lines)] // one arm per stylesheet element, in a single streaming pass
fn styles(xml: &[u8], scopes: &mut Scopes) -> Result<(Styles, bool, bool), PartFault> {
    let mut part = Part::new(xml);
    let mut reader = Reader::from_reader(xml);
    let mut buffer = Vec::new();
    let mut num_fmts = HashMap::new();
    // Whether a chunk of the part is not valid UTF-8 and was skipped: the formats around it are
    // read, and the caller names the hole with the part.
    let mut stopped = false;
    let mut lost_chunk = false;
    // The base styles a cell format may inherit from, and the cell formats as the things each
    // declares: its own `numFmtId` and `fontId`, the base style it names, and whether it applies
    // the number format and the font.
    let mut base_xfs: Vec<Option<u32>> = Vec::new();
    let mut base_fonts: Vec<Option<u32>> = Vec::new();
    let mut cell_xfs: Vec<CellXf> = Vec::new();
    let mut fonts: Vec<Option<String>> = Vec::new();
    let mut dxfs = xlsx_features::DxfCollector::new();
    let mut features_live = true;
    // Whether the stylesheet declares any format at all — a `numFmt` (a malformed one is still
    // a format the workbook claims), a cell-format list, or a base-style list.
    let mut declares_formats = false;
    let (mut in_fonts, mut in_cell_xfs, mut in_base_xfs) = (false, false, false);
    loop {
        let event = match step(&mut reader, &mut buffer) {
            Step::Event(event) => event,
            Step::LostChunk => {
                lost_chunk = true;
                continue;
            }
            // A part cut inside a tag is a cut: the formats it reached are delivered, as they are
            // for a part that ends at an element boundary.
            Step::Cut => {
                stopped = true;
                break;
            }
            Step::Malformed(reason) => return Err(PartFault::Malformed(reason)),
        };
        // The scopes advance before the name is resolved: an element's own declarations apply to its
        // own name as well as to everything below it. A part nested past the bound is read down to
        // it and named by the caller; a declaration that cannot be unescaped leaves no name below it
        // resolvable, so the walk stops there.
        let advanced = scopes.advance(&event);
        if let Err(fault) = &advanced {
            if let Some(reason) = scope_fault(fault) {
                return Err(PartFault::Malformed(reason));
            }
            features_live = false;
        }
        if features_live {
            dxfs.advance(scopes, &event);
        }
        match event {
            Event::Start(event) => {
                match (
                    scopes.namespace(event.name().as_ref()),
                    event.local_name().as_ref(),
                ) {
                    (Some("spreadsheetml"), "styleSheet") => part.kind_seen(),
                    (Some("spreadsheetml"), "fonts") => in_fonts = true,
                    (Some("spreadsheetml"), "font") if in_fonts => fonts.push(None),
                    (Some("spreadsheetml"), "name") if in_fonts => {
                        set_font_name(scopes, &event, &mut fonts);
                    }
                    (Some("spreadsheetml"), "cellXfs") => {
                        in_cell_xfs = true;
                        declares_formats = true;
                    }
                    (Some("spreadsheetml"), "cellStyleXfs") => {
                        in_base_xfs = true;
                        declares_formats = true;
                    }
                    (Some("spreadsheetml"), "numFmt") => {
                        declares_formats = true;
                        add_num_fmt(scopes, &event, &mut num_fmts);
                    }
                    (Some("spreadsheetml"), "xf") if in_cell_xfs || in_base_xfs => {
                        collect_xf(
                            scopes,
                            &event,
                            in_cell_xfs,
                            &mut cell_xfs,
                            &mut base_xfs,
                            &mut base_fonts,
                        );
                    }
                    _ => {}
                }
            }
            Event::Empty(event) => {
                match (
                    scopes.namespace(event.name().as_ref()),
                    event.local_name().as_ref(),
                ) {
                    (Some("spreadsheetml"), "styleSheet") => part.kind_seen(),
                    (Some("spreadsheetml"), "font") if in_fonts => fonts.push(None),
                    (Some("spreadsheetml"), "name") if in_fonts => {
                        set_font_name(scopes, &event, &mut fonts);
                    }
                    (Some("spreadsheetml"), "cellXfs" | "cellStyleXfs") => {
                        declares_formats = true;
                    }
                    (Some("spreadsheetml"), "numFmt") => {
                        declares_formats = true;
                        add_num_fmt(scopes, &event, &mut num_fmts);
                    }
                    (Some("spreadsheetml"), "xf") if in_cell_xfs || in_base_xfs => {
                        collect_xf(
                            scopes,
                            &event,
                            in_cell_xfs,
                            &mut cell_xfs,
                            &mut base_xfs,
                            &mut base_fonts,
                        );
                    }
                    _ => {}
                }
            }
            Event::End(event) => {
                match (
                    scopes.namespace(event.name().as_ref()),
                    event.local_name().as_ref(),
                ) {
                    (Some("spreadsheetml"), "fonts") => in_fonts = false,
                    (Some("spreadsheetml"), "cellXfs") => in_cell_xfs = false,
                    (Some("spreadsheetml"), "cellStyleXfs") => in_base_xfs = false,
                    _ => {}
                }
            }
            Event::Eof => break,
            _ => {}
        }
        buffer.clear();
    }
    let cut = cut_short(stopped, scopes, lost_chunk);
    // A cut styles part, or one carrying anything but a stylesheet element, would otherwise
    // leave every cell at the schema's default with nothing said.
    if !part.is_the_part() {
        return Err(PartFault::missing(cut));
    }
    // A stylesheet declaring a format but no cell format to name it from loses its formats
    // rather than reading as a workbook that declares no format for any cell.
    if cell_xfs.is_empty() && declares_formats {
        return Err(PartFault::missing(cut));
    }
    // A cell format declaring no format of its own and not applying it shows the one its base
    // style holds. Resolving here keeps every cell lookup a plain index into `cell_xfs`.
    let (cell_xfs, cell_fonts) = cell_xfs
        .into_iter()
        .map(|xf| {
            (
                inherit_xf(xf.num_fmt, xf.base, xf.applies_number, &base_xfs),
                inherit_xf(xf.font, xf.base, xf.applies_font, &base_fonts),
            )
        })
        .unzip();
    Ok((
        Styles {
            num_fmts,
            cell_xfs,
            cell_fonts,
            fonts,
            dxfs: dxfs.finish(),
            lost: false,
        },
        cut,
        lost_chunk,
    ))
}

/// Resolve one `cellXfs` declaration against the base styles: a declaration naming the default and
/// not applying it inherits its base style's, while one applying its own keeps it even when that is
/// the default.
fn inherit_xf(own: Option<u32>, base: Base, applies: bool, bases: &[Option<u32>]) -> Option<u32> {
    match (own, base) {
        // The inherited value cannot be read (the base style's declaration is unreadable, or its
        // `xfId` is not one to place), so the entry reads as underivable.
        (Some(0), Base::Unread) if !applies => None,
        (Some(0), Base::Index(base)) if !applies => bases
            .get(base as usize)
            .copied()
            // A base list that does not hold the entry the format names: entry 0 stands for the
            // schema's default base style, while a later entry the list does not hold leaves the
            // value underivable.
            .unwrap_or_else(|| (base == 0).then_some(0)),
        // A format that applies its own declaration keeps it, even when that declaration is the
        // default: the format claims what it shows, so it is not handed the base style's.
        (own, _) => own,
    }
}

/// One `cellXfs` entry as the stylesheet states it: its number format and font, the base style it
/// inherits from, and whether it applies each.
struct CellXf {
    num_fmt: Option<u32>,
    font: Option<u32>,
    base: Base,
    applies_number: bool,
    applies_font: bool,
}

/// Record an `xf`: a cell format (`numFmtId`, `fontId`, the base style it inherits from and whether
/// it applies the number format and the font — only these together decide what a cell shows) or,
/// before `cellXfs`, a base style's own `numFmtId` and `fontId`.
fn collect_xf(
    scopes: &Scopes,
    event: &BytesStart<'_>,
    in_cell_xfs: bool,
    cell_xfs: &mut Vec<CellXf>,
    base_xfs: &mut Vec<Option<u32>>,
    base_fonts: &mut Vec<Option<u32>>,
) {
    if in_cell_xfs {
        cell_xfs.push(CellXf {
            num_fmt: xf_num_fmt_id(scopes, event),
            font: xf_font_id(scopes, event),
            base: xf_base_id(scopes, event),
            applies_number: attr(scopes, event, "applyNumberFormat")
                .as_deref()
                .is_some_and(is_true),
            applies_font: attr(scopes, event, "applyFont")
                .as_deref()
                .is_some_and(is_true),
        });
    } else {
        base_xfs.push(xf_num_fmt_id(scopes, event));
        base_fonts.push(xf_font_id(scopes, event));
    }
}

/// Record a `<name val="..."/>` inside `<fonts>`: the name of the font entry being read.
fn set_font_name(scopes: &Scopes, event: &BytesStart<'_>, fonts: &mut [Option<String>]) {
    if let Some(name) = attr(scopes, event, "val")
        && let Some(font) = fonts.last_mut()
    {
        *font = Some(unescaped_x_string(&name).into_owned());
    }
}

/// Record a `<numFmt numFmtId formatCode/>`; both attributes are required, so a
/// malformed entry is skipped.
fn add_num_fmt(scopes: &Scopes, event: &BytesStart<'_>, formats: &mut HashMap<u32, String>) {
    let (Some(id), Some(code)) = (
        attr(scopes, event, "numFmtId"),
        attr(scopes, event, "formatCode"),
    ) else {
        return;
    };
    if let Ok(id) = id.trim().parse() {
        formats.insert(id, unescaped_x_string(&code).into_owned());
    }
}

/// The `numFmtId` an `xf` declares: `Some(0)`, the default format, when it
/// declares none, and `None` when the attribute is there and does not parse — an
/// entry whose own format this reader cannot read.
fn xf_num_fmt_id(scopes: &Scopes, event: &BytesStart<'_>) -> Option<u32> {
    match attr(scopes, event, "numFmtId") {
        None => Some(0),
        Some(id) => id.trim().parse().ok(),
    }
}

/// The `fontId` an `xf` declares: `Some(0)`, the default font, when it declares none, and `None`
/// when the attribute is there and does not parse.
fn xf_font_id(scopes: &Scopes, event: &BytesStart<'_>) -> Option<u32> {
    match attr(scopes, event, "fontId") {
        None => Some(0),
        Some(id) => id.trim().parse().ok(),
    }
}

/// The base style an `xf` names by its `xfId`, whose number format the entry shows
/// where it declares none of its own and does not apply it.
#[derive(Clone, Copy)]
enum Base {
    None,
    Index(u32),
    /// The entry names a base style this reader cannot read.
    Unread,
}

/// The base style an `xf` names.
fn xf_base_id(scopes: &Scopes, event: &BytesStart<'_>) -> Base {
    match attr(scopes, event, "xfId") {
        None => Base::None,
        Some(id) => id.trim().parse().map_or(Base::Unread, Base::Index),
    }
}

/// The workbook's styles part: the first relationship whose kind names a styles
/// part, else the conventional name.
fn styles_part(rels: &[Relationship]) -> String {
    related_part(
        rels,
        XLSX_BASE,
        |kind| kind.ends_with(REL_STYLES),
        STYLES_PART,
    )
}

/// The workbook's cell formats, read from the part its `/styles` relationship names (the
/// conventional one as a fallback): the schema default when the workbook carries no such part,
/// plus a note when a part that was there to read yielded no table. Such a workbook declares no
/// format for any cell — bar one naming a format the missing table would have held.
///
/// A part that is present but not readable XML is named with its own name and the fault the reader
/// found, rather than passed off as a workbook declaring no format; a missing part keeps the
/// formats-lost note, and a chunk that is not valid UTF-8 is named with the part beside the formats
/// around it.
fn read_styles<R: Read + Seek>(
    archive: &mut Package<R>,
    rels: &[Relationship],
    notes: &mut Vec<String>,
) -> Styles {
    let declared = rels.iter().any(|rel| rel.kind.ends_with(REL_STYLES));
    let part = styles_part(rels);
    let mut scopes = Scopes::new();
    let read = match archive.read(&part).unwrap_or(Entry::Unreadable) {
        Entry::Bytes(xml) => Some(styles(&xml, &mut scopes)),
        Entry::Missing if !declared => return Styles::default(),
        // A part the workbook says it carries and the package does not is as much a loss.
        Entry::Missing | Entry::Unreadable => None,
    };
    let lost = || Styles {
        lost: true,
        ..Styles::default()
    };
    match read {
        Some(Ok((styles, cut, lost_chunk))) => {
            // A part cut short delivers the formats it reached; the loss is named with the part.
            note_ending(notes, &part, cut, lost_chunk);
            note_depth(notes, &scopes, &part);
            styles
        }
        Some(Err(PartFault::Malformed(reason))) => {
            notes.push(part_malformed_note(&part, &reason));
            lost()
        }
        // A cut part before its stylesheet element, or one that declares formats but reached no
        // cell format, is named with its cut rather than as a workbook declaring no format.
        Some(Err(PartFault::Cut)) => {
            notes.push(part_cut_note(&part));
            lost()
        }
        Some(Err(PartFault::NotThePart)) | None => {
            notes.push(mark("xlsx_note_styles").to_owned());
            lost()
        }
    }
}

/// A sheet's own relationships, and the note a part that is there and cannot be
/// read is said in rather than passed off as a sheet with none. A part cut short
/// delivers the relationships it reached — the entries before the cut are what the
/// sheet's pictures and charts are named by — and the loss is named with the part.
fn sheet_relationships<R: Read + Seek>(
    archive: &mut Package<R>,
    part: &str,
    name: &str,
    notes: &mut Vec<String>,
) -> Vec<Relationship> {
    let rels_part = rels_part_for(part);
    match read_relationships(archive, &rels_part) {
        Ok(mut declared) => {
            if declared.entries.is_some() || declared.cut || declared.lost_chunk {
                let rels = declared.entries.take().unwrap_or_default();
                declared.report(notes, &rels_part);
                rels
            } else {
                notes.push(note("note_xlsx_sheet_rels_unreadable", &[("name", name)]));
                Vec::new()
            }
        }
        Err(fault) => {
            note_fault(notes, &rels_part, &fault);
            Vec::new()
        }
    }
}

/// One drawing part a sheet names: its part, its bytes when readable, and the relationships read
/// once for both the chart and the text walks.
struct SheetDrawing {
    part: String,
    xml: Option<Vec<u8>>,
    rels: Vec<Relationship>,
}

/// The drawing parts one workbook names, read once even when several sheets share one.
#[derive(Default)]
struct SheetDrawingCache {
    parts: HashMap<String, Rc<SheetDrawing>>,
}

/// The drawing parts one sheet names, in relationship order, each read once.
fn sheet_drawing_parts<R: Read + Seek>(
    archive: &mut Package<R>,
    sheet_part: &str,
    rels: &[Relationship],
    cache: &mut SheetDrawingCache,
    diagrams: &mut DiagramCache,
    notes: &mut Vec<String>,
) -> Vec<Rc<SheetDrawing>> {
    let base = part_directory(sheet_part);
    let mut parts = Vec::new();
    for rel in rels.iter().filter(|rel| rel.kind.ends_with(REL_DRAWING)) {
        let part = resolve_part(base, &rel.target);
        let drawing = if let Some(drawing) = cache.parts.get(&part) {
            Rc::clone(drawing)
        } else {
            let xml = archive.read(&part).unwrap_or(Entry::Unreadable).bytes();
            let drawing_rels = if xml.is_some() {
                let drawing_rels =
                    relationships_noted(archive, &rels_part_for(&part), notes).or_default();
                diagrams.load_rels(archive, &drawing_rels, part_directory(&part), notes);
                drawing_rels
            } else {
                Vec::new()
            };
            let drawing = Rc::new(SheetDrawing {
                part: part.clone(),
                xml,
                rels: drawing_rels,
            });
            cache.parts.insert(part, Rc::clone(&drawing));
            drawing
        };
        parts.push(drawing);
    }
    parts
}

/// The chart parts a sheet draws, in order: a chart sheet's own chart, named by its
/// relationships or by the drawing it references (what Excel writes), and a worksheet's
/// charts, named by its drawing — which may hold several. A drawing this reader cannot follow names
/// no chart, and the census names the chart part it would have described; a drawing whose own
/// relationships cannot be read is named in `notes` with the part and the fault.
fn sheet_charts(
    part: &str,
    rels: &[Relationship],
    drawings: &[Rc<SheetDrawing>],
    notes: &mut Vec<String>,
) -> Vec<(String, Option<String>)> {
    let base = part_directory(part);
    let mut charts: Vec<(String, Option<String>)> = Vec::new();
    let mut seen: HashSet<String> = HashSet::new();
    for rel in rels.iter().filter(|rel| {
        !rel.external && (rel.kind.ends_with(REL_CHART) || rel.kind.ends_with(REL_CHART_EX))
    }) {
        let chart = resolve_part(base, &rel.target);
        if seen.insert(chart.clone()) {
            charts.push((chart, None));
        }
    }
    for drawing in drawings {
        let Some(xml) = drawing.xml.as_deref() else {
            continue;
        };
        let (named, lines) = chart::chart_parts(
            xml,
            &drawing.rels,
            part_directory(&drawing.part),
            &drawing.part,
        );
        for line in lines {
            note_once(notes, line);
        }
        for (chart, name) in named {
            if seen.insert(chart.clone()) {
                charts.push((chart, name));
            }
        }
    }
    charts
}

/// The workbook walk's context for one sheet's drawing parts.
pub(super) struct DrawingReads<'a> {
    pub(super) diagrams: &'a DiagramCache,
    pub(super) vector: &'a mut VectorTexts,
    pub(super) pictures: &'a mut Vec<Placement>,
    pub(super) named_objects: &'a mut HashSet<String>,
    pub(super) content_types: &'a ContentTypes,
    pub(super) notes: &'a mut Vec<String>,
    pub(super) unshown: &'a mut Unshown,
    pub(super) described: &'a mut HashSet<String>,
    pub(super) seen: &'a mut HashSet<String>,
}

/// The text one sheet's drawing parts carry, in drawing order: its shapes, vector drawings and
/// diagrams. A drawing part present but not readable is named and counted.
fn sheet_drawings(
    drawings: &[Rc<SheetDrawing>],
    sheet: &str,
    reads: &mut DrawingReads<'_>,
) -> Vec<String> {
    let mut lines = Vec::new();
    for drawing in drawings {
        let first = reads.seen.insert(drawing.part.clone());
        let result = drawing.xml.as_deref().map_or(Err(()), |xml| {
            super::xlsx_drawing::drawing_lines(
                xml,
                &drawing.rels,
                part_directory(&drawing.part),
                sheet,
                reads,
            )
            .map_err(|_| ())
        });
        match result {
            Ok(read) => {
                if first {
                    if read.deep {
                        note_once(reads.notes, too_deep_note(&drawing.part));
                    }
                    note_ending(reads.notes, &drawing.part, read.cut, read.lost_chunk);
                }
                lines.extend(read.lines);
            }
            Err(()) if first => {
                let part = sentence_value(drawing.part.clone());
                note_once(
                    reads.notes,
                    note("note_xlsx_drawing_unreadable", &[("part", &part)]),
                );
                reads.unshown.add(UnshownKind::Drawing, 1);
            }
            Err(()) => {}
        }
    }
    lines
}

/// The workbook's person names, from the part its `/person` relationship names: a `personId`
/// the part does not hold — absent, unreadable, or no relationship list at all — leaves that
/// thread's author unresolved, which its sheet says. A part holding a chunk that is not valid UTF-8
/// is read around it, and the part is named with the hole.
fn read_persons<R: Read + Seek>(
    archive: &mut Package<R>,
    rels: &[Relationship],
    notes: &mut Vec<String>,
) -> HashMap<String, String> {
    let Some(part) = target_where(rels, XLSX_BASE, |kind| kind.ends_with(REL_PERSON)) else {
        return HashMap::new();
    };
    let xml = match archive.read(&part).unwrap_or(Entry::Unreadable) {
        Entry::Bytes(xml) => xml,
        Entry::Unreadable => {
            notes.push(part_unreadable_note(&part));
            return HashMap::new();
        }
        Entry::Missing => return HashMap::new(),
    };
    let (persons, ending) = scan_names(&xml, &["person"], person_entry);
    if ending.report(notes, &part) {
        return HashMap::new();
    }
    persons.into_iter().collect()
}

/// One `<person id displayName/>` entry, or `None` when either attribute is absent. The display name
/// is kept as the part states it: [`Comment::new`] undoes the format's escape and folds it to the
/// one line a comment's line carries.
fn person_entry(event: &BytesStart<'_>) -> Option<(String, String)> {
    // The scan matches the registry's entries by local name alone, so the attributes are the
    // unprefixed ones the format writes; a fresh scope resolves a bare name to exactly those.
    let scopes = Scopes::new();
    let id = attr(&scopes, event, "id")?;
    let name = attr(&scopes, event, "displayName")?;
    Some((id, name))
}

/// One cell comment: the cell it is attached to, its author and its text, both with the part's
/// escapes undone. The text keeps its lines — a threaded discussion's legacy stub leads each entry
/// with a line, which is what tells it from a comment written by a person — and its shown line
/// collapses them.
struct Comment {
    reference: String,
    author: Author,
    text: String,
    /// The threaded entry's id, when it states one.
    id: Option<String>,
    /// The id of the threaded entry this one answers, when it states one.
    parent: Option<String>,
    /// When delivered as a reply: the parent comment's 1-based order among the cell's comments.
    reply_to: Option<usize>,
}

/// A comment's author: none named, one this reader resolved, or one the workbook names and
/// this reader could not — a `personId` the person names do not hold, an `authorId` past its
/// authors list. Such an author is said per sheet, never passed off as a comment by nobody.
#[derive(PartialEq)]
enum Author {
    None,
    Named(String),
    Lost,
}

impl Comment {
    /// The comment, or `None` when its text is blank once whitespace is collapsed
    /// — a comment that shows nothing is not worth a line of its own. Its text and the author's
    /// name are read with the part's escapes undone, and the author is made one line here, since it
    /// stands inside the comment's own line.
    fn new(reference: String, author: Author, text: &str) -> Option<Self> {
        if flatten(text).is_empty() {
            return None;
        }
        Some(Self {
            reference,
            author: match author {
                Author::Named(name) if name.is_empty() => Author::None,
                Author::Named(name) => Author::Named(printed_x_string(&name)),
                author => author,
            },
            text: unescaped_x_string(text).into_owned(),
            id: None,
            parent: None,
            reply_to: None,
        })
    }

    /// A threaded entry, keeping the id and parent id its part states.
    fn threaded(
        reference: String,
        author: Author,
        text: &str,
        id: Option<String>,
        parent: Option<String>,
    ) -> Option<Self> {
        let mut comment = Self::new(reference, author, text)?;
        comment.id = id;
        comment.parent = parent;
        Some(comment)
    }

    /// The comment's line: its cell, its author when one is known, its text in one
    /// line whatever lines the part wrote it in. A reply names the comment it answers.
    fn line(&self) -> String {
        let text = flatten(&self.text);
        if let Some(parent) = self.reply_to {
            let n = parent.to_string();
            return match &self.author {
                Author::Named(author) => note(
                    "xlsx_comment_reply",
                    &[
                        ("ref", &self.reference),
                        ("n", &n),
                        ("author", author),
                        ("text", &text),
                    ],
                ),
                Author::None | Author::Lost => note(
                    "xlsx_comment_reply_no_author",
                    &[("ref", &self.reference), ("n", &n), ("text", &text)],
                ),
            };
        }
        match &self.author {
            Author::Named(author) => note(
                "xlsx_comment",
                &[
                    ("ref", &self.reference),
                    ("author", author),
                    ("text", &text),
                ],
            ),
            Author::None | Author::Lost => note(
                "xlsx_comment_no_author",
                &[("ref", &self.reference), ("text", &text)],
            ),
        }
    }
}

/// What a comments part's walk answered: the entries it reached, whether its bytes stopped before
/// the part did — a cut part delivers what it states, and the caller names the cut with it — and
/// whether a chunk of it is not valid UTF-8, which the caller names with the part too.
struct Comments {
    entries: Vec<Comment>,
    cut: bool,
    lost_chunk: bool,
}

/// The comments in a legacy `xl/comments<N>.xml` part: its `commentList` entries, each with the
/// name its `authorId` indexes into the part's `authors`. The text is the nested character data
/// of `<text>`, so a plain string, a `<t>` run and a rich `<r>` all read the same.
///
/// A chunk that is not valid UTF-8 costs the entries it holds and no others: the walk goes on past
/// it, and the answer says the part was holed.
#[expect(
    clippy::too_many_lines,
    reason = "one walk of a comments part, whose state is the authors, the entry and the text open \
              and the part's own scopes"
)]
fn legacy_comments(xml: &[u8]) -> Result<Option<Comments>, Fault> {
    let mut part = Part::new(xml);
    let mut reader = Reader::from_reader(xml);
    let mut buffer = Vec::new();
    let mut authors: Vec<String> = Vec::new();
    let mut author_text = String::new();
    let mut in_author = false;
    let mut current: Option<(String, Option<String>)> = None;
    let mut text = String::new();
    let mut in_text = false;
    let mut comments = Vec::new();
    let mut stopped = false;
    let mut lost_chunk = false;
    // This walk matches its entries by local name alone (the module doc's exception), so its
    // attributes are the unprefixed ones the format writes; a fresh scope resolves a bare name
    // to exactly those. The scope stack still follows every element, so it answers whether the
    // part stopped short.
    let mut scopes = Scopes::new();
    loop {
        let event = match step(&mut reader, &mut buffer) {
            Step::Event(event) => event,
            Step::LostChunk => {
                lost_chunk = true;
                continue;
            }
            Step::Cut => {
                stopped = true;
                break;
            }
            Step::Malformed(reason) => {
                return Err(Fault::Malformed(reason));
            }
        };
        if let Err(fault) = scopes.advance(&event) {
            if fault.malformed().is_some() {
                return Err(fault);
            }
            return Ok(None);
        }
        match event {
            Event::Start(event) => match event.local_name().as_ref() {
                "comments" => part.kind_seen(),
                "author" => {
                    in_author = true;
                    author_text.clear();
                }
                "comment" => {
                    current = Some((
                        attr(&scopes, &event, "ref").unwrap_or_default(),
                        attr(&scopes, &event, "authorId"),
                    ));
                    text.clear();
                }
                "text" if current.is_some() => in_text = true,
                _ => {}
            },
            Event::Empty(event) if event.local_name().as_ref() == "comments" => {
                part.kind_seen();
            }
            Event::Empty(event) if event.local_name().as_ref() == "author" => {
                // An empty author still occupies its index, so the entries after
                // it keep their `authorId`.
                authors.push(String::new());
            }
            Event::Text(event) => {
                if in_author {
                    author_text.push_str(&event.xml10_content());
                } else if in_text {
                    text.push_str(&event.xml10_content());
                }
            }
            Event::GeneralRef(event) => {
                if in_author {
                    append_entity(&mut author_text, &event);
                } else if in_text {
                    append_entity(&mut text, &event);
                }
            }
            Event::End(event) => match event.local_name().as_ref() {
                "author" => {
                    in_author = false;
                    // Kept as the part states it: [`Comment::new`] undoes the escape and folds the
                    // name to the one line the comment's line carries.
                    authors.push(std::mem::take(&mut author_text));
                }
                "text" => in_text = false,
                "comment" => {
                    if let Some((reference, author_id)) = current.take() {
                        // An `authorId` the authors list does not hold names an
                        // author that is in the file but not in this answer.
                        let author = match author_id {
                            Some(id) => id
                                .trim()
                                .parse::<usize>()
                                .ok()
                                .and_then(|index| authors.get(index).cloned())
                                .map_or(Author::Lost, Author::Named),
                            None => Author::None,
                        };
                        if let Some(comment) = Comment::new(reference, author, &text) {
                            comments.push(comment);
                        }
                    }
                }
                _ => {}
            },
            Event::Eof => break,
            _ => {}
        }
        buffer.clear();
    }
    // A part that is no comments document is declined whole — an error page parses as happily as
    // the real thing — while an empty entry declares none; a cut one delivers what it reached and
    // names the cut with the part.
    let cut = cut_short(stopped, &scopes, lost_chunk);
    if !part.is_the_part() && !cut {
        return Ok(None);
    }
    Ok(Some(Comments {
        entries: comments,
        cut,
        lost_chunk,
    }))
}

/// The comments in a modern `xl/threadedComments/threadedComment<N>.xml` part, each with the
/// name its `personId` maps to — [`Author::Lost`] when the person names do not hold it.
///
/// A chunk that is not valid UTF-8 costs the entries it holds and no others, as in the legacy walk.
fn threaded_comments(
    xml: &[u8],
    persons: &HashMap<String, String>,
) -> Result<Option<Comments>, Fault> {
    let mut part = Part::new(xml);
    let mut reader = Reader::from_reader(xml);
    let mut buffer = Vec::new();
    let mut current: Option<(String, Author, Option<String>, Option<String>)> = None;
    let mut text = String::new();
    let mut in_text = false;
    let mut comments = Vec::new();
    let mut stopped = false;
    let mut lost_chunk = false;
    // As in the legacy walk: entries by local name alone, attributes the unprefixed ones, with
    // the scope stack still following every element so it answers whether the part stopped short.
    let mut scopes = Scopes::new();
    loop {
        let event = match step(&mut reader, &mut buffer) {
            Step::Event(event) => event,
            Step::LostChunk => {
                lost_chunk = true;
                continue;
            }
            Step::Cut => {
                stopped = true;
                break;
            }
            Step::Malformed(reason) => {
                return Err(Fault::Malformed(reason));
            }
        };
        if let Err(fault) = scopes.advance(&event) {
            if fault.malformed().is_some() {
                return Err(fault);
            }
            return Ok(None);
        }
        match event {
            Event::Start(event) => match event.local_name().as_ref() {
                "ThreadedComments" => part.kind_seen(),
                "threadedComment" => {
                    let author = match attr(&scopes, &event, "personId") {
                        Some(id) => persons
                            .get(&id)
                            .cloned()
                            .map_or(Author::Lost, Author::Named),
                        None => Author::None,
                    };
                    let id = attr(&scopes, &event, "id")
                        .map(|value| value.trim().to_owned())
                        .filter(|value| !value.is_empty());
                    let parent = attr(&scopes, &event, "parentId")
                        .map(|value| value.trim().to_owned())
                        .filter(|value| !value.is_empty());
                    current = Some((
                        attr(&scopes, &event, "ref").unwrap_or_default(),
                        author,
                        id,
                        parent,
                    ));
                    text.clear();
                }
                "text" if current.is_some() => in_text = true,
                _ => {}
            },
            Event::Empty(event) if event.local_name().as_ref() == "ThreadedComments" => {
                part.kind_seen();
            }
            Event::Text(event) if in_text => {
                text.push_str(&event.xml10_content());
            }
            Event::GeneralRef(event) if in_text => append_entity(&mut text, &event),
            Event::End(event) => match event.local_name().as_ref() {
                "text" => in_text = false,
                "threadedComment" => {
                    if let Some((reference, author, id, parent)) = current.take()
                        && let Some(comment) =
                            Comment::threaded(reference, author, &text, id, parent)
                    {
                        comments.push(comment);
                    }
                }
                _ => {}
            },
            Event::Eof => break,
            _ => {}
        }
        buffer.clear();
    }
    // As for the legacy part: a discussion that is no threaded-comment list is declined whole, and
    // one cut short delivers the entries it reached and names the cut with the part.
    let cut = cut_short(stopped, &scopes, lost_chunk);
    if !part.is_the_part() && !cut {
        return Ok(None);
    }
    Ok(Some(Comments {
        entries: comments,
        cut,
        lost_chunk,
    }))
}

/// The sheet's cell comments: its threaded comments and its legacy ones, a thread replacing
/// the legacy stub of its own discussion. Each unreadable part gets a note of its own, and one cut
/// short or holding a chunk that is not valid UTF-8 is named with its own name.
fn cell_comments<R: Read + Seek>(
    archive: &mut Package<R>,
    rels: &[Relationship],
    name: &str,
    persons: &HashMap<String, String>,
    notes: &mut Vec<String>,
) -> Vec<Comment> {
    // Every comment of a cell is kept, in the order the parts read: a threaded
    // discussion is a thread, so its entries are all shown.
    let mut by_cell: BTreeMap<String, Vec<Comment>> = BTreeMap::new();
    if let Some(part) = target_where(rels, SHEET_BASE, |kind| kind.ends_with(REL_COMMENTS)) {
        match archive.read(&part).unwrap_or(Entry::Unreadable) {
            Entry::Bytes(xml) => match legacy_comments(&xml) {
                Ok(Some(Comments {
                    entries,
                    cut,
                    lost_chunk,
                })) => {
                    note_ending(notes, &part, cut, lost_chunk);
                    for comment in entries {
                        by_cell
                            .entry(comment.reference.clone())
                            .or_default()
                            .push(comment);
                    }
                }
                Ok(None) => {
                    notes.push(note("note_xlsx_comments_unreadable", &[("name", name)]));
                }
                Err(fault) => notes.push(part_note(&part, &fault)),
            },
            Entry::Missing => {
                notes.push(note("note_xlsx_comments_unreadable", &[("name", name)]));
            }
            Entry::Unreadable => notes.push(part_unreadable_note(&part)),
        }
    }
    if let Some(part) = target_where(rels, SHEET_BASE, |kind| {
        kind.ends_with(REL_THREADED_COMMENT)
    }) {
        match archive.read(&part).unwrap_or(Entry::Unreadable) {
            Entry::Bytes(xml) => match threaded_comments(&xml, persons) {
                Ok(Some(Comments {
                    entries,
                    cut,
                    lost_chunk,
                })) => {
                    note_ending(notes, &part, cut, lost_chunk);
                    let mut threaded: BTreeMap<String, Vec<Comment>> = BTreeMap::new();
                    for comment in entries {
                        threaded
                            .entry(comment.reference.clone())
                            .or_default()
                            .push(comment);
                    }
                    for (reference, entries) in threaded {
                        let thread = order_thread(entries);
                        let thread_texts: Vec<&str> =
                            thread.iter().map(|comment| comment.text.as_str()).collect();
                        let cell = by_cell.entry(reference).or_default();
                        // A real workbook keeps the discussion's own text in the legacy
                        // part as a stub; a legacy comment the thread does not carry is a
                        // comment of its own, so it keeps its line.
                        cell.retain(|comment| !is_stub_of(&comment.text, &thread_texts));
                        let offset = cell.len();
                        for mut comment in thread {
                            if let Some(parent) = comment.reply_to {
                                comment.reply_to = Some(offset + parent);
                            }
                            cell.push(comment);
                        }
                    }
                }
                Ok(None) => notes.push(note(
                    "note_xlsx_threaded_comments_unreadable",
                    &[("name", name)],
                )),
                Err(fault) => notes.push(part_note(&part, &fault)),
            },
            Entry::Missing => notes.push(note(
                "note_xlsx_threaded_comments_unreadable",
                &[("name", name)],
            )),
            Entry::Unreadable => notes.push(part_unreadable_note(&part)),
        }
    }
    by_cell.into_values().flatten().collect()
}

/// One cell's threaded entries in thread order: each root in file order, then its replies
/// depth-first in file order. A reply's `reply_to` is its parent's 1-based position in this
/// order; an entry whose parent id names none in the cell is a root in file order.
fn order_thread(entries: Vec<Comment>) -> Vec<Comment> {
    let index_by_id: HashMap<&str, usize> = entries
        .iter()
        .enumerate()
        .filter_map(|(index, comment)| comment.id.as_deref().map(|id| (id, index)))
        .collect();
    let parents: Vec<Option<usize>> = entries
        .iter()
        .enumerate()
        .map(|(index, comment)| {
            comment
                .parent
                .as_deref()
                .and_then(|id| index_by_id.get(id).copied())
                .filter(|parent| *parent != index)
        })
        .collect();
    let order = depth_first_by_parent(&parents);
    let mut position = vec![0usize; entries.len()];
    for (index, (entry, _)) in order.iter().enumerate() {
        position[*entry] = index + 1;
    }
    let mut slots: Vec<Option<Comment>> = entries.into_iter().map(Some).collect();
    order
        .into_iter()
        .map(|(index, parent)| {
            let mut comment = slots[index].take().expect("each entry is ordered once");
            if let Some(parent) = parent {
                comment.reply_to = Some(position[parent]);
            }
            comment
        })
        .collect()
}

/// The sheet's comment lines, one per comment, sorted by the (row, column) of their cell. A
/// comment whose cell reference cannot be parsed is left out and counted rather than printed
/// under an address that is not one.
fn comment_lines(comments: Vec<Comment>, name: &str, notes: &mut Vec<String>) -> Vec<String> {
    let total = comments.len();
    let mut placed: Vec<((u32, u32), Comment)> = comments
        .into_iter()
        .filter_map(|comment| {
            cell_position(&comment.reference).map(|(column, row)| ((row, column), comment))
        })
        .collect();
    if placed.len() < total {
        notes.push(note(
            "note_xlsx_comments_lost",
            &[
                ("name", name),
                ("count", &(total - placed.len()).to_string()),
            ],
        ));
    }
    let lost_authors = placed
        .iter()
        .filter(|(_, comment)| comment.author == Author::Lost)
        .count();
    if lost_authors > 0 {
        notes.push(note(
            "note_xlsx_comment_authors_lost",
            &[("name", name), ("count", &lost_authors.to_string())],
        ));
    }
    placed.sort_by_key(|(position, _)| *position);
    placed
        .into_iter()
        .map(|(_, comment)| comment.line())
        .collect()
}

/// What a cell needs to render: the workbook's shared strings, its formats and
/// its date system.
#[derive(Clone, Copy)]
struct Book<'a> {
    shared: &'a [String],
    styles: &'a Styles,
    date1904: bool,
}

/// What one worksheet pass yields: its rendered lines, and how many `t="s"` strings, hyperlinks
/// and merges were lost — a link or merge whose `r:id`/`ref` is not declared, missing, or not a
/// range this reader can parse. All are reported by the caller as notes.
struct SheetRead {
    lines: Vec<String>,
    lost_strings: usize,
    lost_links: usize,
    lost_merges: usize,
    /// The `<col>` definitions the sheet wrote after its data, where they reach no
    /// cell of it — reported by the caller.
    late_columns: usize,
    /// The `<col>` definitions whose column this reader cannot place, so nothing of
    /// them is applied — reported by the caller.
    lost_columns: usize,
    /// The `<col>` definitions whose declared end this reader cannot read, so only
    /// the column each one starts at is hidden or styled — reported by the caller.
    partial_columns: usize,
    /// The sheet declared more merged ranges and links than this reader could
    /// mark, so its later marks are missing — reported by the caller.
    dropped_marks: bool,
    /// Hidden rows beyond the stated bound — reported by the caller.
    hidden_rows_left_out: usize,
    /// Hidden columns beyond the stated bound — reported by the caller.
    hidden_columns_left_out: usize,
    /// Conditional format rules beyond the stated bound — reported by the caller.
    conditional_formats_left_out: usize,
    /// Data validations beyond the stated bound — reported by the caller.
    validations_left_out: usize,
    /// Hyperlink targets cut to the stated character bound — reported by the caller.
    truncated_link_targets: usize,
    /// The part stops before its own end: what it states is delivered, and the caller
    /// names the cut with the part.
    cut: bool,
    /// A chunk of the part is not valid UTF-8 and was skipped: what it states around it is
    /// delivered, and the caller names the hole with the part.
    lost_chunk: bool,
}

/// The lines of one worksheet: hidden-geometry, pane and filter annotations first, then the
/// conditional formats and data validations, then the table filters, then one line per valued
/// cell, then a line per hyperlink its cells do not show. [`PartFault::Malformed`] on an XML error that is not
/// a cut, with the fault the reader found; [`PartFault::NotThePart`] when the part is not a
/// worksheet — an error page a producer left in its place; [`PartFault::Cut`] for a part cut
/// before its `<worksheet>` element, which states no cell.
#[expect(clippy::too_many_lines)] // one arm per worksheet element, in a single streaming pass
fn sheet_rows(
    xml: &[u8],
    book: Book<'_>,
    link_targets: &HashMap<String, String>,
    table_filters: &[String],
    computed: Option<&formula::SheetComputed>,
    scopes: &mut Scopes,
) -> Result<SheetRead, PartFault> {
    let mut part = Part::new(xml);
    let mut reader = Reader::from_reader(xml);
    let mut buffer = Vec::new();
    let mut stopped = false;
    let mut lost_chunk = false;
    let mut cells: Vec<CellLine> = Vec::new();
    let mut lost = 0usize;
    let mut row_number = 0u32;
    // Column of the next cell carrying no `r`: real files omit it on runs of cells.
    let mut next_column = 0u32;
    let mut cell: Option<Cell> = None;
    let mut shared_formulas: HashMap<String, String> = HashMap::new();
    let (mut in_value, mut in_text, mut in_formula) = (false, false, false);
    // A phonetic run inside an inline string is a reading of the cell, not its text.
    let mut phonetic = 0usize;
    let (mut in_cols, mut in_merges, mut in_hyperlinks) = (false, false, false);
    let hidden_max = vocabulary().limits.xlsx_hidden_lines_max;
    let mut hidden_rows: BTreeSet<u32> = BTreeSet::new();
    let mut hidden_rows_left_out = 0usize;
    let mut column_state = ColumnIntervals::default();
    let mut columns: Option<Columns> = None;
    // How many `<col>` definitions were written after the first cell settled the columns.
    let mut late_columns = 0usize;
    let mut row_style: Option<Style> = None;
    let mut merges = Vec::new();
    let mut links = Vec::new();
    let (mut lost_links, mut lost_merges, mut lost_columns, mut partial_columns) =
        (0usize, 0usize, 0usize, 0usize);
    let mut truncated_links = 0usize;
    let mut features = xlsx_features::SheetFeatures::new(book.styles);
    let mut features_live = true;
    loop {
        let event = match step(&mut reader, &mut buffer) {
            Step::Event(event) => event,
            Step::LostChunk => {
                lost_chunk = true;
                continue;
            }
            // A part cut inside a tag is a cut: the rows it reached are delivered, as they are for
            // a part that ends at an element boundary.
            Step::Cut => {
                stopped = true;
                break;
            }
            Step::Malformed(reason) => return Err(PartFault::Malformed(reason)),
        };
        // The scopes advance before the name is resolved: an element's own declarations apply to its
        // own name as well as to everything below it. A part nested past the bound is read down to
        // it and named by the caller; a declaration that cannot be unescaped leaves no name below it
        // resolvable, so the walk stops there.
        let advanced = scopes.advance(&event);
        if let Err(fault) = &advanced {
            if let Some(reason) = scope_fault(fault) {
                return Err(PartFault::Malformed(reason));
            }
            features_live = false;
        }
        if features_live {
            features.advance(scopes, &event);
        }
        match event {
            Event::Start(event) => match (
                scopes.namespace(event.name().as_ref()),
                event.local_name().as_ref(),
            ) {
                (
                    Some("spreadsheetml"),
                    "worksheet" | "chartsheet" | "dialogsheet" | "macrosheet",
                ) => {
                    part.kind_seen();
                }
                (Some("spreadsheetml"), "row") => {
                    row_number = next_row_number(scopes, &event, row_number);
                    row_style = row_default_style(scopes, &event);
                    next_column = 0;
                    if attr(scopes, &event, "hidden")
                        .as_deref()
                        .is_some_and(is_true)
                    {
                        record_hidden_row(
                            row_number,
                            hidden_max,
                            &mut hidden_rows,
                            &mut hidden_rows_left_out,
                        );
                    }
                }
                (Some("spreadsheetml"), "cols") => in_cols = true,
                (Some("spreadsheetml"), "col") if in_cols => {
                    if let Some(range) =
                        collect_columns(scopes, &event, &mut lost_columns, &mut partial_columns)
                    {
                        if columns.is_none() {
                            column_state.add(&range);
                        } else {
                            late_columns = late_columns.saturating_add(1);
                        }
                    }
                }
                (Some("spreadsheetml"), "mergeCells") => in_merges = true,
                (Some("spreadsheetml"), "mergeCell") if in_merges => {
                    collect_merge(scopes, &event, &mut merges, &mut lost_merges);
                }
                // `<hyperlinks>` follows `<sheetData>`: collected here, applied after render.
                (Some("spreadsheetml"), "hyperlinks") => in_hyperlinks = true,
                (Some("spreadsheetml"), "hyperlink") if in_hyperlinks => {
                    collect_link(
                        scopes,
                        &event,
                        link_targets,
                        &mut links,
                        &mut lost_links,
                        &mut truncated_links,
                    );
                }
                // `<cols>` precedes `<sheetData>`: the ranges are settled when a cell asks.
                (Some("spreadsheetml"), "c") => {
                    if columns.is_none() {
                        columns = Some(column_state.resolve());
                    }
                    let settled = columns.as_ref().expect("a column state is resolved above");
                    cell = Some(Cell::start(
                        scopes,
                        &event,
                        row_number,
                        row_style,
                        settled,
                        &mut next_column,
                    ));
                }
                (Some("spreadsheetml"), "v") => in_value = true,
                (Some("spreadsheetml"), "t") => in_text = true,
                (Some("spreadsheetml"), "rPh") => phonetic += 1,
                (Some("spreadsheetml"), "f") => {
                    in_formula = true;
                    if let Some(cell) = &mut cell {
                        cell.start_formula(scopes, &event);
                    }
                }
                _ => {}
            },
            Event::Empty(event) => match (
                scopes.namespace(event.name().as_ref()),
                event.local_name().as_ref(),
            ) {
                (
                    Some("spreadsheetml"),
                    "worksheet" | "chartsheet" | "dialogsheet" | "macrosheet",
                ) => {
                    part.kind_seen();
                }
                // A row with no cells still hides, so it counts like any other.
                (Some("spreadsheetml"), "row") => {
                    row_number = next_row_number(scopes, &event, row_number);
                    row_style = row_default_style(scopes, &event);
                    if attr(scopes, &event, "hidden")
                        .as_deref()
                        .is_some_and(is_true)
                    {
                        record_hidden_row(
                            row_number,
                            hidden_max,
                            &mut hidden_rows,
                            &mut hidden_rows_left_out,
                        );
                    }
                }
                (Some("spreadsheetml"), "col") if in_cols => {
                    if let Some(range) =
                        collect_columns(scopes, &event, &mut lost_columns, &mut partial_columns)
                    {
                        if columns.is_none() {
                            column_state.add(&range);
                        } else {
                            late_columns = late_columns.saturating_add(1);
                        }
                    }
                }
                (Some("spreadsheetml"), "mergeCell") if in_merges => {
                    collect_merge(scopes, &event, &mut merges, &mut lost_merges);
                }
                (Some("spreadsheetml"), "hyperlink") if in_hyperlinks => {
                    collect_link(
                        scopes,
                        &event,
                        link_targets,
                        &mut links,
                        &mut lost_links,
                        &mut truncated_links,
                    );
                }
                // A valueless cell still occupies its column, so the counter
                // advances even though there is nothing to emit for it.
                (Some("spreadsheetml"), "c") => {
                    let _ = cell_reference(scopes, &event, row_number, &mut next_column);
                }
                (Some("spreadsheetml"), "f") => {
                    if let Some(cell) = &mut cell {
                        cell.resolve_shared_formula(scopes, &event, &shared_formulas);
                    }
                }
                _ => {}
            },
            Event::Text(event) => {
                if let Some(cell) = &mut cell {
                    let chunk = event.xml10_content();
                    if in_formula {
                        cell.formula.push_str(&chunk);
                    } else if (in_value || in_text) && phonetic == 0 {
                        cell.value.push_str(&chunk);
                    }
                }
            }
            Event::GeneralRef(event) => {
                if let Some(cell) = &mut cell {
                    if in_formula {
                        append_entity(&mut cell.formula, &event);
                    } else if (in_value || in_text) && phonetic == 0 {
                        append_entity(&mut cell.value, &event);
                    }
                }
            }
            Event::End(event) => {
                match (
                    scopes.namespace(event.name().as_ref()),
                    event.local_name().as_ref(),
                ) {
                    (Some("spreadsheetml"), "cols") => in_cols = false,
                    (Some("spreadsheetml"), "mergeCells") => in_merges = false,
                    (Some("spreadsheetml"), "hyperlinks") => in_hyperlinks = false,
                    (Some("spreadsheetml"), "v") => in_value = false,
                    (Some("spreadsheetml"), "t") => in_text = false,
                    (Some("spreadsheetml"), "rPh") => phonetic = phonetic.saturating_sub(1),
                    (Some("spreadsheetml"), "f") => {
                        in_formula = false;
                        if let Some(cell) = &mut cell {
                            cell.end_formula(&mut shared_formulas);
                        }
                    }
                    (Some("spreadsheetml"), "c") => {
                        if let Some(mut cell) = cell.take() {
                            let line = cell.line(book, computed);
                            if cell.shared_lost {
                                lost += 1;
                            }
                            if let Some(line) = line {
                                cells.push(line);
                            }
                        }
                    }
                    _ => {}
                }
            }
            Event::Eof => break,
            _ => {}
        }
        buffer.clear();
    }
    // A part that is no sheet — an error page a producer left in its place — is declined whole; a
    // part cut short states the rows it reached, and the caller names the cut with the part. One cut
    // before its `<worksheet>` element states no row at all: it answers `Err(PartFault::Cut)`, so the
    // caller names the cut rather than a sheet that held nothing.
    let cut = cut_short(stopped, scopes, lost_chunk);
    if !part.is_the_part() {
        return Err(PartFault::missing(cut));
    }
    let columns = columns.unwrap_or_else(|| column_state.resolve());
    // A `<col>` the sheet writes after its data reaches no cell of it: the columns
    // a cell shows are settled the first time a cell asks for them. Those
    // definitions are counted here and reported rather than dropped in silence.
    let hidden_columns_left_out = columns.hidden.len().saturating_sub(hidden_max);
    let shown_hidden_rows = hidden_rows;
    let shown_hidden_columns: BTreeSet<u32> =
        columns.hidden.iter().copied().take(hidden_max).collect();
    let features = features.finish();
    let (rendered, dropped_marks) = render_lines(
        &cells,
        &shown_hidden_rows,
        &shown_hidden_columns,
        features.pane.as_deref(),
        features.filter.as_deref(),
        table_filters,
        &features.conditional_formats,
        &features.validations,
        &merges,
        &links,
    );
    Ok(SheetRead {
        lines: rendered,
        lost_strings: lost,
        lost_links,
        lost_merges,
        late_columns,
        lost_columns,
        partial_columns,
        dropped_marks,
        hidden_rows_left_out,
        hidden_columns_left_out,
        conditional_formats_left_out: features.conditional_formats_left_out,
        validations_left_out: features.validations_left_out,
        truncated_link_targets: truncated_links,
        cut,
        lost_chunk,
    })
}

/// Record one hidden-row entry within the reading's bound: a duplicate of a row already stated is
/// the same line, and every entry past the bound is counted once.
fn record_hidden_row(row: u32, max: usize, shown: &mut BTreeSet<u32>, left_out: &mut usize) {
    if shown.contains(&row) {
        return;
    }
    if shown.len() < max {
        shown.insert(row);
    } else {
        *left_out = left_out.saturating_add(1);
    }
}

/// The number of a `<row>`: its `r`, or one past `previous` when it has none.
fn next_row_number(scopes: &Scopes, event: &BytesStart<'_>, previous: u32) -> u32 {
    attr(scopes, event, "r")
        .and_then(|row| row.trim().parse().ok())
        .unwrap_or(previous.saturating_add(1))
}

/// The style a row gives its own cells: `<row s customFormat="1"/>` styles every cell of the row
/// declaring none, and wins over a covering `<col>` — a row marking it custom but naming no `s`
/// takes the schema's entry 0, and one naming an unreadable `s` gives a format it cannot show.
fn row_default_style(scopes: &Scopes, event: &BytesStart<'_>) -> Option<Style> {
    if !attr(scopes, event, "customFormat")
        .as_deref()
        .is_some_and(is_true)
    {
        return None;
    }
    Some(match attr(scopes, event, "s") {
        None => Style::Index(0),
        Some(style) => style.trim().parse().map_or(Style::Unread, Style::Index),
    })
}

/// Where a cell's number format comes from.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
enum Style {
    /// The cell format a cell shows: the index its own `s` names, else the one its
    /// row or its column gives it.
    Index(usize),
    /// The cell, its row or its column names a style this reader cannot read: no table holds an
    /// entry at it, so the value the cell has is shown under a mark rather than as the schema
    /// default.
    Unread,
    /// The cell names no style of its own and neither its row nor its column gives
    /// it one.
    #[default]
    None,
}

/// One `<col>` element: the columns it covers, whether it hides them, and the cell format a
/// cell of those columns shows when it declares no style of its own.
struct ColumnRange {
    min: u32,
    max: u32,
    hidden: bool,
    style: Option<Style>,
}

/// A sheet's `<col>` elements once resolved: the columns hidden, and the styled column ranges.
#[derive(Default)]
struct Columns {
    hidden: BTreeSet<u32>,
    styles: Vec<(u32, u32, Style)>,
}

/// The column state a sheet's `<col>` entries build as they are read, bounded by the grid's width:
/// hidden ranges merged as intervals and each column's last stated style.
#[derive(Default)]
struct ColumnIntervals {
    hidden: BTreeMap<u32, u32>,
    /// The style in effect from each boundary column on; `None` ends a styled run.
    styles: BTreeMap<u32, Option<Style>>,
}

impl ColumnIntervals {
    fn add(&mut self, range: &ColumnRange) {
        if range.hidden {
            let (mut min, mut max) = (range.min, range.max);
            if let Some((&start, &end)) = self.hidden.range(..=min).next_back()
                && end.saturating_add(1) >= min
            {
                self.hidden.remove(&start);
                min = start;
                max = max.max(end);
            }
            loop {
                let next = self
                    .hidden
                    .range(min..)
                    .next()
                    .map(|(&start, &end)| (start, end));
                match next {
                    Some((start, end)) if start <= max.saturating_add(1) => {
                        self.hidden.remove(&start);
                        max = max.max(end);
                    }
                    _ => break,
                }
            }
            self.hidden.insert(min, max);
        }
        let Some(style) = range.style else {
            return;
        };
        let (min, max) = (range.min, range.max);
        let styled = Some(style);
        let value_at = |styles: &BTreeMap<u32, Option<Style>>, column: u32| {
            styles
                .range(..=column)
                .next_back()
                .and_then(|(_, value)| *value)
        };
        let before = if min > 1 {
            value_at(&self.styles, min - 1)
        } else {
            None
        };
        let after = if max < GRID_COLUMNS {
            value_at(&self.styles, max.saturating_add(1))
        } else {
            None
        };
        let replaced: Vec<u32> = self.styles.range(min..=max).map(|(&key, _)| key).collect();
        for key in replaced {
            self.styles.remove(&key);
        }
        if before != styled {
            self.styles.insert(min, styled);
        }
        if max < GRID_COLUMNS {
            if after == styled {
                self.styles.remove(&max.saturating_add(1));
            } else {
                self.styles.insert(max.saturating_add(1), after);
            }
        }
    }

    fn resolve(&self) -> Columns {
        let mut hidden = BTreeSet::new();
        for (&min, &max) in &self.hidden {
            for column in min..=max {
                hidden.insert(column);
            }
        }
        let mut styles = Vec::new();
        let mut boundaries = self.styles.iter().peekable();
        while let Some((&start, &value)) = boundaries.next() {
            let Some(style) = value else {
                continue;
            };
            let end = boundaries
                .peek()
                .map_or(GRID_COLUMNS, |peek| peek.0.saturating_sub(1));
            if start <= end {
                styles.push((start, end, style));
            }
        }
        Columns { hidden, styles }
    }
}

/// Record a `<col min max hidden="1" style="2"/>`: the 1-based columns it covers and the style
/// it gives them; `min` alone means one column. An element that neither hides nor styles says
/// nothing and loses nothing. One whose `min` cannot be placed is applied to no column at all;
/// one whose `max` does not read still hides or styles the column it starts at — the two losses
/// are counted apart. A `style` this reader cannot read marks those cells as stored.
fn collect_columns(
    scopes: &Scopes,
    event: &BytesStart<'_>,
    lost: &mut usize,
    partial: &mut usize,
) -> Option<ColumnRange> {
    let hidden = attr(scopes, event, "hidden")
        .as_deref()
        .is_some_and(is_true);
    let style = attr(scopes, event, "style")
        .map(|value| value.trim().parse().map_or(Style::Unread, Style::Index));
    if !hidden && style.is_none() {
        return None;
    }
    let Some(min) = attr(scopes, event, "min")
        .and_then(|value| value.trim().parse::<u32>().ok())
        .filter(|min| (1..=GRID_COLUMNS).contains(min))
    else {
        *lost += 1;
        return None;
    };
    let max = match attr(scopes, event, "max") {
        None => min,
        Some(value) => {
            if let Ok(max) = value.trim().parse::<u32>() {
                max.clamp(min, GRID_COLUMNS)
            } else {
                // `min` is placeable, so that column is hidden or styled; only the range's end,
                // and the columns it would have covered beyond `min`, is left out.
                *partial += 1;
                min
            }
        }
    };
    Some(ColumnRange {
        min,
        max,
        hidden,
        style,
    })
}

/// The default style of the column a cell address sits in, or `None` when the
/// sheet gives that column none.
fn column_style(columns: &Columns, reference: &str) -> Option<Style> {
    let column = leading_column(reference)?.saturating_add(1);
    let index = columns
        .styles
        .binary_search_by(|&(min, max, _)| {
            if max < column {
                std::cmp::Ordering::Less
            } else if min > column {
                std::cmp::Ordering::Greater
            } else {
                std::cmp::Ordering::Equal
            }
        })
        .ok()?;
    Some(columns.styles[index].2)
}

/// Record a `<mergeCell ref="A1:C1"/>`. A merge is sheet structure, so one whose ref is missing
/// or unparsable (an inverted `C3:A1` included) is counted as lost; a ref naming one cell
/// covers nothing to mark and is no loss.
fn collect_merge(
    scopes: &Scopes,
    event: &BytesStart<'_>,
    merges: &mut Vec<Merge>,
    lost: &mut usize,
) {
    let Some(reference) = attr(scopes, event, "ref") else {
        *lost += 1;
        return;
    };
    match Rect::parse(&reference) {
        Some(rect) if rect.min_col < rect.max_col || rect.min_row < rect.max_row => {
            merges.push(Merge { rect, reference });
        }
        Some(_) => {}
        None => *lost += 1,
    }
}

/// Record a `<hyperlink ref="A1" r:id="rId1" location="…" display="…" tooltip="…"/>`: a link
/// whose `r:id` the sheet does not declare, or whose `ref` is missing or unparsable, is counted as
/// lost rather than rendered pointing nowhere.
fn collect_link(
    scopes: &Scopes,
    event: &BytesStart<'_>,
    targets: &HashMap<String, String>,
    links: &mut Vec<Link>,
    lost: &mut usize,
    truncated: &mut usize,
) {
    match Link::new(scopes, event, targets, truncated) {
        Some(link) => links.push(link),
        None => *lost += 1,
    }
}

/// A cell's address: its own `r`, or one synthesised from `row` and the running column counter,
/// which is left on the column after this cell either way. An unparsable `r` is kept as the
/// workbook wrote it — a value is never dropped for its address, it just carries no merge or
/// link mark — and made one line ([`one_line`]), since it heads the cell's own line.
fn cell_reference(
    scopes: &Scopes,
    event: &BytesStart<'_>,
    row: u32,
    next_column: &mut u32,
) -> String {
    let Some(reference) = attr(scopes, event, "r") else {
        let reference = format!("{}{}", column_letters(*next_column as usize), row);
        *next_column = next_column.saturating_add(1);
        return reference;
    };
    let reference = one_line(reference);
    if let Some(index) = leading_column(&reference) {
        *next_column = index.saturating_add(1);
    }
    reference
}

/// The rectangle a `ref` covers. Both a merge and a hyperlink are one, so the
/// containment test and the parse live here once. A column is zero-based, a row one-based.
#[derive(Clone, Copy)]
struct Rect {
    min_col: u32,
    min_row: u32,
    max_col: u32,
    max_row: u32,
}

impl Rect {
    /// The rectangle `reference` covers — `A1:C1` or a single `A1` — or `None`
    /// when it is not an address this reader can parse, or its minimum is past
    /// its maximum (an inverted `C3:A1` names no cell at all).
    fn parse(reference: &str) -> Option<Self> {
        if let Some((start, end)) = reference.split_once(':') {
            let (min_col, min_row) = cell_position(start)?;
            let (max_col, max_row) = cell_position(end)?;
            if min_col > max_col || min_row > max_row {
                return None;
            }
            return Some(Self {
                min_col,
                min_row,
                max_col,
                max_row,
            });
        }
        let (column, row) = cell_position(reference)?;
        Some(Self {
            min_col: column,
            min_row: row,
            max_col: column,
            max_row: row,
        })
    }

    /// Whether `(column, row)` falls inside it.
    fn holds(&self, column: u32, row: u32) -> bool {
        column >= self.min_col
            && column <= self.max_col
            && row >= self.min_row
            && row <= self.max_row
    }

    /// Whether `(column, row)` is the rectangle's top-left corner, the cell a
    /// merge's value belongs to.
    fn is_corner(&self, column: u32, row: u32) -> bool {
        column == self.min_col && row == self.min_row
    }
}

/// One `<mergeCell ref="A1:C1"/>`: the rectangle it covers and the ref text as
/// the workbook wrote it.
struct Merge {
    rect: Rect,
    reference: String,
}

/// Where one hyperlink goes: an address outside the workbook, a file path, or a place inside it.
#[derive(Clone, Copy, PartialEq, Eq)]
enum LinkKind {
    External,
    File,
    Location,
}

impl LinkKind {
    fn word(self) -> &'static str {
        xlsx_link_kind(match self {
            Self::External => "external",
            Self::File => "file",
            Self::Location => "location",
        })
    }
}

/// One `<hyperlink>`: the rectangle it covers, its ref, its display text, where it goes and its
/// tooltip, with the part's escapes undone — a target is a URL or a file path, never a package
/// part, kept verbatim otherwise and cut to the stated character bound. Display, target and
/// tooltip are one line ([`one_line`]), since they stand inside the cell's line.
struct Link {
    rect: Rect,
    reference: String,
    display: Option<String>,
    target: String,
    kind: LinkKind,
    tooltip: Option<String>,
}

impl Link {
    /// The link, or `None` when no target is declared or its `ref` does not parse — the link is
    /// then lost rather than rendered pointing nowhere.
    fn new(
        scopes: &Scopes,
        event: &BytesStart<'_>,
        targets: &HashMap<String, String>,
        truncated: &mut usize,
    ) -> Option<Self> {
        let reference = attr(scopes, event, "ref")?;
        let rect = Rect::parse(&reference)?;
        let location = attr(scopes, event, "location").filter(|location| !location.is_empty());
        let linked = match rel_id(scopes, event) {
            Some(id) => Some(one_line(targets.get(&id)?.clone())),
            None => None,
        };
        let (mut target, kind) = match (linked, location) {
            (Some(target), location) => {
                let target = match location {
                    Some(location) => {
                        let location = printed_x_string(&location);
                        if location.starts_with('#') {
                            format!("{target}{location}")
                        } else {
                            format!("{target}#{location}")
                        }
                    }
                    None => target,
                };
                let kind = if target.starts_with('/') {
                    LinkKind::File
                } else {
                    LinkKind::External
                };
                (target, kind)
            }
            (None, Some(location)) => (printed_x_string(&location), LinkKind::Location),
            (None, None) => return None,
        };
        let hash = kind == LinkKind::Location && target.starts_with('#');
        if hash && formula::Error::from_literal(&target).is_none() {
            target = target[1..].to_owned();
        }
        let capped = truncate(&target, vocabulary().limits.xlsx_hyperlink_target_chars_max);
        if capped != target {
            *truncated += 1;
        }
        Some(Self {
            rect,
            reference,
            display: attr(scopes, event, "display").map(|display| printed_x_string(&display)),
            target: capped,
            kind,
            tooltip: attr(scopes, event, "tooltip")
                .map(|tooltip| printed_x_string(&tooltip))
                .filter(|tooltip| !tooltip.is_empty()),
        })
    }
}

/// A cell's value as this reader shows it.
struct Shown {
    /// The text the cell's line carries, mapped through its symbol face and folded to one line.
    text: String,
    /// The text before symbol mapping changed it, when it did, so a hyperlink caption can still be
    /// compared with what the file states.
    raw: Option<String>,
    /// How `text` stands to the value, which is the mark its line carries.
    kind: Mark,
}

/// How a [`Shown`]'s text stands to the value it shows.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Mark {
    /// The text is a display of the value, under no mark.
    Displayed,
    /// The text is the value as the file stores it
    /// ([`mark`](crate::support::mark) `number_stored_mark`).
    Stored,
    /// The text is the engine's own display of a computed number whose cell format this reader
    /// cannot reproduce (`number_computed_mark`).
    ComputedStored,
}

impl Shown {
    /// The value as the cell's format displays it, made one line here: a format code the
    /// workbook wrote may carry a break of its own.
    fn displayed(text: String) -> Self {
        Self {
            text,
            raw: None,
            kind: Mark::Displayed,
        }
    }

    /// The value as the file states it, its escape undone, under the stored-value mark.
    fn stored(text: String) -> Self {
        Self {
            text,
            raw: None,
            kind: Mark::Stored,
        }
    }

    /// The engine's own display of a computed number, under the computed-stored mark: the file
    /// states no text for it, so the line must not say it did.
    fn computed_stored(text: String) -> Self {
        Self {
            text,
            raw: None,
            kind: Mark::ComputedStored,
        }
    }

    /// Whether `text` is the value as the file stores it.
    fn is_stored(&self) -> bool {
        self.kind == Mark::Stored
    }

    fn mark(&self) -> &'static str {
        match self.kind {
            Mark::Displayed => "",
            Mark::Stored => mark("number_stored_mark"),
            Mark::ComputedStored => mark("number_computed_mark"),
        }
    }
}

/// What one cell holds, once its value is rendered.
enum Held {
    /// A value the cell holds, as this reader shows it.
    Value(Shown),
    /// The value and the formula that produces it.
    ValueAndFormula(Shown, String),
    /// A formula whose value is not stored, shown as its own text.
    Formula(String),
}

/// One cell of a sheet, before the marks of the ranges holding it are known: the address as the
/// workbook wrote it, what it holds, and that address as a position. Its line is built in
/// [`render_lines`], where those marks — and the link a caption is weighed against — are known.
struct CellLine {
    /// The cell address, from `r` or synthesised from its row and column.
    reference: String,
    held: Held,
    /// The marks the formula half adds after the value and the formula: what it computed, what
    /// the file states instead, why it computed nothing, the range an array spills into and the
    /// range the file declares for it.
    marks: String,
    /// The address's `(column, row)`, or `None` when it is not one.
    position: Option<(u32, u32)>,
}

impl CellLine {
    /// The line before its range and link marks: the address, the value as shown when the cell
    /// holds one (with its mark), the formula when it holds one, and the marks the formula
    /// half adds.
    fn text(&self) -> String {
        let mut text = match &self.held {
            Held::Value(shown) if shown.is_stored() => note(
                "xlsx_cell_stored",
                &[("ref", &self.reference), ("value", &shown.text)],
            ),
            Held::Value(shown) => {
                let mut line = note(
                    "xlsx_cell",
                    &[("ref", &self.reference), ("value", &shown.text)],
                );
                line.push_str(shown.mark());
                line
            }
            Held::ValueAndFormula(shown, formula) => {
                let mut line = note(
                    "xlsx_cell_formula",
                    &[
                        ("ref", &self.reference),
                        ("value", &shown.text),
                        ("formula", formula),
                    ],
                );
                line.push_str(shown.mark());
                line
            }
            Held::Formula(formula) => note(
                "xlsx_cell_formula_only",
                &[("ref", &self.reference), ("formula", formula)],
            ),
        };
        text.push_str(&self.marks);
        text
    }

    /// The value the cell shows, when it holds one.
    fn shown(&self) -> Option<&Shown> {
        match &self.held {
            Held::Value(shown) | Held::ValueAndFormula(shown, _) => Some(shown),
            Held::Formula(_) => None,
        }
    }
}

/// The position of a cell address as `(column, row)`: a zero-based column and a
/// one-based row (`B12` -> `(1, 12)`), or `None` when the address is not one.
fn cell_position(reference: &str) -> Option<(u32, u32)> {
    parse_cell(reference, Accept::READING)?.cell()
}

/// The most range-to-cell tests one sheet's marks may cost. Both ranges and cells are
/// document-controlled: an ordinary sheet cannot spend this, while one crafted with a million
/// ranges over a million cells is marked up to here and the rest reported, rather than stalling
/// the conversion every reader shares.
fn max_range_probes() -> usize {
    vocabulary().limits.xlsx_range_probes_max
}

/// What one sheet's range marks may spend, and whether they ran out.
struct ProbeBudget {
    left: usize,
    exhausted: bool,
}

impl ProbeBudget {
    /// One range-to-cell test: `false` once the budget is spent, which leaves the
    /// rest of the marks out.
    fn spend(&mut self) -> bool {
        if self.left == 0 {
            self.exhausted = true;
            return false;
        }
        self.left -= 1;
        true
    }
}

/// The worksheet's lines: hidden-geometry annotations and the pane first, then its worksheet
/// filter, conditional formats and data validations, then its table filters, then one line per
/// valued cell — carrying its merge mark, then its link mark and tooltip — and finally a line per
/// link no cell shows. The flag says the sheet's later range marks were left out over
/// [`max_range_probes`].
#[expect(
    clippy::too_many_arguments,
    clippy::too_many_lines,
    reason = "one sheet's annotations, cells and links are laid out in a single pass"
)]
fn render_lines(
    cells: &[CellLine],
    hidden_rows: &BTreeSet<u32>,
    hidden_columns: &BTreeSet<u32>,
    pane: Option<&str>,
    filter: Option<&str>,
    table_filters: &[String],
    conditional_formats: &[String],
    validations: &[String],
    merges: &[Merge],
    hyperlinks: &[Link],
) -> (Vec<String>, bool) {
    let mut lines = Vec::new();
    if !hidden_rows.is_empty() {
        lines.push(note(
            "xlsx_hidden_rows",
            &[("ranges", &compress(hidden_rows, '-', |row| row.to_string()))],
        ));
    }
    if !hidden_columns.is_empty() {
        lines.push(note(
            "xlsx_hidden_columns",
            &[(
                "ranges",
                &compress(hidden_columns, ':', |column| {
                    column_letters(column.saturating_sub(1) as usize)
                }),
            )],
        ));
    }
    if let Some(pane) = pane {
        lines.push(pane.to_owned());
    }
    if let Some(filter) = filter {
        lines.push(filter.to_owned());
    }
    lines.extend(conditional_formats.iter().cloned());
    lines.extend(validations.iter().cloned());
    lines.extend(table_filters.iter().cloned());
    // Cells are marked in document order but swept in position order, so a mark costs only the
    // ranges a cell is really in, not every range declared before it.
    let mut order: Vec<(u32, u32, usize)> = Vec::with_capacity(cells.len());
    for (index, cell) in cells.iter().enumerate() {
        if let Some((column, row)) = cell.position {
            order.push((row, column, index));
        }
    }
    order.sort_unstable();
    let mut budget = ProbeBudget {
        left: max_range_probes(),
        exhausted: false,
    };
    let mut merge_sweep = RowSweep::new(merges.iter().map(|merge| merge.rect));
    let mut link_sweep = RowSweep::new(hyperlinks.iter().map(|link| link.rect));
    let mut merges_at: Vec<Option<(usize, bool)>> = vec![None; cells.len()];
    let mut links_at: Vec<Option<usize>> = vec![None; cells.len()];
    for &(row, column, index) in &order {
        merges_at[index] = containing_merge(column, row, merges, &mut merge_sweep, &mut budget);
        links_at[index] = containing_link(column, row, hyperlinks, &mut link_sweep, &mut budget);
    }
    let mut shown = vec![false; hyperlinks.len()];
    for (index, cell) in cells.iter().enumerate() {
        // A covered cell that kept its own value names the range holding it;
        // the merge's own top-left names the merge instead.
        let mut text = match merges_at[index] {
            Some((merge, true)) => format!(
                "{} {}",
                cell.text(),
                note("xlsx_merged", &[("range", &merges[merge].reference)])
            ),
            Some((merge, false)) if cell.shown().is_some() => format!(
                "{} {}",
                cell.text(),
                note(
                    "xlsx_in_merged_range",
                    &[("range", &merges[merge].reference)]
                )
            ),
            _ => cell.text(),
        };
        if let Some(link) = links_at[index] {
            shown[link] = true;
            let link = &hyperlinks[link];
            text.push(' ');
            // A caption is named in front of the target when the two differ, so a caption this
            // reading would otherwise drop is still read.
            let caption = link.display.as_deref().filter(|caption| {
                !caption.is_empty()
                    && cell.shown().is_none_or(|shown| {
                        shown.text != *caption && shown.raw.as_deref() != Some(*caption)
                    })
            });
            if let Some(caption) = caption {
                text.push_str(&note(
                    "xlsx_link_caption",
                    &[
                        ("kind", link.kind.word()),
                        ("caption", caption),
                        ("target", &link.target),
                    ],
                ));
            } else {
                text.push_str(&note(
                    "xlsx_link",
                    &[("kind", link.kind.word()), ("target", &link.target)],
                ));
            }
            if let Some(tooltip) = &link.tooltip {
                text.push_str(&note("xlsx_tooltip", &[("tooltip", tooltip)]));
            }
        }
        lines.push(text);
    }
    // A link range no cell line covers — a hyperlink over empty cells — still
    // names somewhere to go, so it gets its own line rather than being lost.
    for (index, link) in hyperlinks.iter().enumerate() {
        if shown[index] {
            continue;
        }
        let mut line = match &link.display {
            Some(display) if !display.is_empty() => note(
                "xlsx_link_line",
                &[
                    ("ref", &link.reference),
                    ("display", display),
                    ("kind", link.kind.word()),
                    ("target", &link.target),
                ],
            ),
            _ => note(
                "xlsx_link_line_bare",
                &[
                    ("ref", &link.reference),
                    ("kind", link.kind.word()),
                    ("target", &link.target),
                ],
            ),
        };
        if let Some(tooltip) = &link.tooltip {
            line.push_str(&note("xlsx_tooltip", &[("tooltip", tooltip)]));
        }
        lines.push(line);
    }
    (lines, budget.exhausted)
}

/// A sheet's ranges as a sweep down its rows: a range joins the candidates when its first row is
/// reached and leaves once its last row is passed, so a cell is only tested against a range that
/// can hold it. Testing every cell against every range costs their product; the sweep costs each
/// cell the ranges over its own row, plus one push and one pop per range.
struct RowSweep {
    /// Every range's rectangle, by its index in the sheet's own list.
    rects: Vec<Rect>,
    /// `(first row, range index)` sorted by first row: the ranges not yet reached.
    pending: Vec<(u32, usize)>,
    /// How many of `pending` have been reached.
    reached: usize,
    /// The ranges reached and not yet passed, in the order they leave: the soonest to expire at
    /// the front, so dropping those a row is past costs a pop each however many are held.
    active: BinaryHeap<Reverse<(u32, usize)>>,
}

impl RowSweep {
    /// A sweep over `rects`, ordered by the row each range begins on.
    fn new(rects: impl Iterator<Item = Rect>) -> Self {
        let rects: Vec<Rect> = rects.collect();
        let mut pending: Vec<(u32, usize)> = rects
            .iter()
            .enumerate()
            .map(|(index, rect)| (rect.min_row, index))
            .collect();
        pending.sort_unstable();
        Self {
            rects,
            pending,
            reached: 0,
            active: BinaryHeap::new(),
        }
    }

    /// The ranges spanning `row`, in no particular order. Rows are queried in
    /// increasing order.
    fn covering(&mut self, row: u32) -> impl Iterator<Item = usize> + '_ {
        while self.reached < self.pending.len() && self.pending[self.reached].0 <= row {
            let index = self.pending[self.reached].1;
            self.reached += 1;
            self.active
                .push(Reverse((self.rects[index].max_row, index)));
        }
        while self
            .active
            .peek()
            .is_some_and(|&Reverse((last_row, _))| last_row < row)
        {
            self.active.pop();
        }
        self.active.iter().map(|&Reverse((_, index))| index)
    }
}

/// The index of the first range in document order whose rectangle holds the cell its `holds`
/// closure answers for — `covering` being the ranges spanning that cell's row — or `None`.
/// Every rectangle tested spends one of the sheet's probes.
fn first_holding(
    covering: impl Iterator<Item = usize>,
    budget: &mut ProbeBudget,
    holds: impl Fn(usize) -> bool,
) -> Option<usize> {
    let mut best = None;
    for index in covering {
        if !budget.spend() {
            break;
        }
        if holds(index) {
            best = Some(best.map_or(index, |best: usize| best.min(index)));
        }
    }
    best
}

/// The index of the merge a cell falls in, and whether the cell is that merge's
/// top-left corner — the first merge in document order that holds it.
fn containing_merge(
    column: u32,
    row: u32,
    merges: &[Merge],
    sweep: &mut RowSweep,
    budget: &mut ProbeBudget,
) -> Option<(usize, bool)> {
    let index = first_holding(sweep.covering(row), budget, |index| {
        merges[index].rect.holds(column, row)
    })?;
    Some((index, merges[index].rect.is_corner(column, row)))
}

/// The index of the link a cell falls in, so the line it is rendered on can carry
/// the target and the link is not repeated below.
fn containing_link(
    column: u32,
    row: u32,
    links: &[Link],
    sweep: &mut RowSweep,
    budget: &mut ProbeBudget,
) -> Option<usize> {
    first_holding(sweep.covering(row), budget, |index| {
        links[index].rect.holds(column, row)
    })
}

/// A sorted set of coordinates compressed into runs, each run written by `label`
/// over its endpoints and joined by `joiner`: `5, 12-14` style text.
fn compress(numbers: &BTreeSet<u32>, joiner: char, label: impl Fn(u32) -> String) -> String {
    let mut runs = Vec::new();
    let mut numbers = numbers.iter().copied().peekable();
    while let Some(start) = numbers.next() {
        let mut end = start;
        while numbers.peek().copied() == end.checked_add(1) {
            end += 1;
            numbers.next();
        }
        if start == end {
            runs.push(label(start));
        } else {
            runs.push(format!("{}{joiner}{}", label(start), label(end)));
        }
    }
    runs.join(", ")
}

/// One `<c>` cell being read.
#[derive(Default)]
struct Cell {
    /// The cell address, from `r` or synthesised from its row and column.
    reference: String,
    /// The `t` attribute: how `value` is interpreted.
    kind: Option<String>,
    /// Where this cell's number format comes from: its own `s`, else its row's or column's
    /// default, else nothing — or [`Style::Unread`] for a style this reader cannot read.
    style: Style,
    /// The `<v>`/inline `<t>` text, raw.
    value: String,
    formula: String,
    has_formula: bool,
    /// `si` of a shared formula definition/reference.
    formula_si: Option<String>,
    formula_shared: bool,
    /// A `t="s"` cell whose string the table does not hold: its text is lost, reported as a note.
    shared_lost: bool,
}

impl Cell {
    /// Start a cell from its `<c>` element. A cell with no `s` shows the default style of its
    /// row, else its column's, else none — so its address is settled first.
    fn start(
        scopes: &Scopes,
        event: &BytesStart<'_>,
        row: u32,
        row_style: Option<Style>,
        columns: &Columns,
        next_column: &mut u32,
    ) -> Self {
        let reference = cell_reference(scopes, event, row, next_column);
        let style = match attr(scopes, event, "s") {
            // A cell naming a style this reader cannot read is not one of an
            // unformatted cell: the value it has is shown under a mark rather
            // than passed off as the display, and the cell takes no row or column
            // style either.
            Some(style) => style.trim().parse().map_or(Style::Unread, Style::Index),
            None => row_style
                .or_else(|| column_style(columns, &reference))
                .unwrap_or_default(),
        };
        Self {
            reference,
            kind: attr(scopes, event, "t"),
            style,
            ..Self::default()
        }
    }

    /// On `<f ...>`: the formula this cell holds, and whether it is a shared definition (whose
    /// text is kept for the references that follow) or one of those references.
    fn start_formula(&mut self, scopes: &Scopes, event: &BytesStart<'_>) {
        self.has_formula = true;
        self.formula_si = attr(scopes, event, "si");
        self.formula_shared = attr(scopes, event, "t").as_deref() == Some("shared");
    }

    /// On `</f>`: a shared definition with text teaches the later references of
    /// the same sheet; a shared reference with none borrows the definition's.
    fn end_formula(&mut self, shared: &mut HashMap<String, String>) {
        if !self.formula_shared {
            return;
        }
        let Some(si) = self.formula_si.take() else {
            return;
        };
        if self.formula.is_empty() {
            if let Some(text) = shared.get(&si) {
                self.formula.clone_from(text);
            }
        } else {
            shared.insert(si, self.formula.clone());
        }
    }

    /// A `<f .../>` shared reference: it carries no text of its own.
    fn resolve_shared_formula(
        &mut self,
        scopes: &Scopes,
        event: &BytesStart<'_>,
        shared: &HashMap<String, String>,
    ) {
        self.has_formula = true;
        if attr(scopes, event, "t").as_deref() == Some("shared")
            && let Some(si) = attr(scopes, event, "si")
            && let Some(text) = shared.get(&si)
        {
            self.formula.clone_from(text);
        }
    }

    /// What the cell holds. `None` when it holds neither a value nor a formula. `sheet` is the
    /// formula half's answer for this sheet, whose cell for this address is what the line shows.
    fn line(&mut self, book: Book<'_>, sheet: Option<&formula::SheetComputed>) -> Option<CellLine> {
        let position = cell_position(&self.reference);
        // The model addresses a cell by a 1-based column, the address by a 0-based one.
        let held = sheet.zip(position).and_then(|(sheet, (column, row))| {
            let column = column.checked_add(1)?;
            Some((sheet.cell(column, row)?, sheet.spill(column, row)))
        });
        let (computed, spill) = held.map_or((None, None), |(cell, spill)| (Some(cell), spill));
        let (mut shown, marks) = match computed.and_then(|cell| self.computed(cell, spill, book)) {
            Some(parts) => parts,
            None => (self.value(book), String::new()),
        };
        if let Some(shown) = &mut shown {
            self.fold_shown(shown, book);
        }
        // The formula half reads a shared formula's follower into the text it stands for, so its
        // own text is the one printed; the part's text stands where the engine holds none. Either
        // way it is the workbook's own text like a value, and it is printed on the cell's line, so
        // it is one line too ([`one_line`]).
        // A data table's cells state no formula text of their own — the table's formula is the cell
        // beside it, and Excel writes `<f t="dataTable"/>` on every cell the table fills — so the
        // line names the table rather than printing an empty `(=)`.
        let mut marks = marks;
        let formula = if computed.is_some_and(|cell| cell.data_table) {
            marks.push_str(mark("xlsx_cell_data_table"));
            None
        } else if computed.is_some_and(|cell| cell.formula.is_none()) {
            // The model holds this cell with no formula of its own: a spill's target, a data table's
            // body, a cell of an array's rectangle, or a plain value. The `<f>` the part states on
            // it, where it states one, is the array's or the table's declaration and not this
            // cell's formula, so no line prints an empty `(=)`.
            None
        } else {
            computed
                .and_then(|cell| cell.formula.as_deref())
                .map(|text| one_line(text.to_owned()))
                .or_else(|| {
                    self.has_formula
                        .then(|| printed_x_string(self.formula.trim()))
                })
        };
        let held = match (shown, formula) {
            (Some(shown), Some(formula)) => Held::ValueAndFormula(shown, formula),
            (Some(shown), None) => Held::Value(shown),
            (None, Some(formula)) => Held::Formula(formula),
            (None, None) => return None,
        };
        Some(CellLine {
            position,
            reference: std::mem::take(&mut self.reference),
            held,
            marks,
        })
    }

    /// The cell's symbol family and the spelling its font states, when its font names one of the
    /// legacy symbol faces.
    fn symbol_face<'a>(&self, book: &'a Book<'_>) -> Option<(&'a str, &'static str)> {
        let name = book.styles.font_name(self.style)?;
        let family = symbols().family(name)?;
        Some((name, family))
    }

    /// Map `shown` through the cell's legacy symbol face and fold it to one line, keeping the
    /// unmapped text when mapping changed it.
    fn fold_shown(&self, shown: &mut Shown, book: Book<'_>) {
        let raw = std::mem::take(&mut shown.text);
        let (folded, kept) = match self.symbol_face(&book) {
            Some((name, family)) => {
                let mapped = symbols().reading_run_family(name, family, &raw);
                if mapped == raw {
                    (one_line(raw), None)
                } else {
                    (one_line(mapped), Some(raw))
                }
            }
            None => (one_line(raw), None),
        };
        shown.text = folded;
        shown.raw = kept;
    }

    /// A cell text as its line shows it: mapped through the cell's legacy symbol face when it names
    /// one, then made one line.
    fn fold_text(&self, text: String, book: Book<'_>) -> String {
        let text = match self.symbol_face(&book) {
            Some((name, family)) => symbols().reading_run_family(name, family, &text),
            None => text,
        };
        one_line(text)
    }

    /// What the formula half makes of one cell: the value its line shows and the marks that
    /// qualify it — what it computed, what the file states instead, why it computed nothing and,
    /// for an array's anchor, the range it spills into and the range the file declares for it.
    /// `None` for a cell the model holds as neither a formula nor a spill target, whose value the
    /// part itself states.
    fn computed(
        &self,
        cell: &formula::CellComputed,
        spill: Option<&formula::Spill>,
        book: Book<'_>,
    ) -> Option<(Option<Shown>, String)> {
        if cell.formula.is_none() && !cell.spill {
            return None;
        }
        // The file's own value is shown from the text it states with the format's escape undone,
        // the same reading the page and the computation take, so the three cannot disagree.
        let stored = unescaped_x_string(self.value.trim());
        let stated = cell
            .stated
            .as_ref()
            .and_then(|value| self.computed_shown(value, Some(&stored), book));
        let mut marks = String::new();
        let Some(held) = cell.value.as_ref() else {
            // The engine computed nothing: the value the file stores is what the cell shows, and
            // the reason the engine has none follows it.
            if stated.is_some() {
                marks.push_str(mark("xlsx_cell_from_cache"));
            }
            if let Some(reason) = &cell.uncomputed {
                marks.push_str(&note(
                    "xlsx_formula_uncomputed",
                    &[("reason", &reason.sentence())],
                ));
            }
            marks.push_str(&spill_marks(spill));
            return Some((stated, marks));
        };
        let value = formula::Spill::shown(spill, held).scalar();
        let shown = self.computed_shown(value, None, book);
        if shown.is_none() {
            // A value that shows as nothing leaves the line its formula alone, and the mark says
            // the computation produced nothing.
            marks.push_str(mark("xlsx_cell_computed_nothing"));
        } else if cell.stated.is_none() {
            marks.push_str(mark("xlsx_cell_computed"));
        }
        // The file's own value is named only where the two exist and disagree, and a value that
        // shows as nothing is named as the nothing the file states.
        if let Some(stated_value) = &cell.stated
            && !same_value(value, stated_value)
        {
            marks.push_str(&match &stated {
                Some(shown) => {
                    let text = self.fold_text(shown.text.clone(), book);
                    note("xlsx_cell_states", &[("value", &text)])
                }
                None => mark("xlsx_cell_states_nothing").to_owned(),
            });
        }
        marks.push_str(&spill_marks(spill));
        Some((shown, marks))
    }

    /// A value from the formula half as this cell's own format shows it, or `None` when it shows
    /// as nothing. `stored` is the text the file states for the cell, its escape undone, which a
    /// number the file states falls back to when its format cannot be reproduced; a value the
    /// engine computed passes `None`.
    fn computed_shown(
        &self,
        value: &formula::Value,
        stored: Option<&str>,
        book: Book<'_>,
    ) -> Option<Shown> {
        let shown = match value {
            // Every caller passes one value — the file's stated value, or the element the cell
            // shows — so an array never arrives; the arm is what makes the match total.
            formula::Value::Array(_) => return self.computed_shown(value.scalar(), stored, book),
            formula::Value::Empty => return None,
            formula::Value::Number(number) => self.number(*number, stored, book),
            formula::Value::Text(text) => Shown::displayed(text.clone()),
            formula::Value::Bool(true) => Shown::displayed(mark("xlsx_boolean_true").to_owned()),
            formula::Value::Bool(false) => Shown::displayed(mark("xlsx_boolean_false").to_owned()),
            formula::Value::Error(error) => Shown::displayed(error.literal().to_owned()),
        };
        (!shown.text.is_empty()).then_some(shown)
    }

    /// The cell's value as shown, resolved by the `t` attribute — `None` when it holds none, or
    /// one that shows as nothing. A shared-string or inline string keeps its spacing; every other
    /// type is trimmed of the indentation a pretty-printed part puts inside `<v>`. A text is read
    /// with the format's own escape undone, and a line break in a value becomes one line (`\n`),
    /// so no value can stand where the reader's lines do.
    fn value(&mut self, book: Book<'_>) -> Option<Shown> {
        let shown = match self.kind.as_deref() {
            // A `t="s"` cell holds an index into the table, so one it does not hold is text that
            // was lost: the cell reads empty and the loss is reported through the notes — the
            // channel every unreadable part is reported on — never as text indistinguishable from
            // the workbook's own content.
            Some("s") => {
                let text = self
                    .value
                    .trim()
                    .parse::<usize>()
                    .ok()
                    .and_then(|index| book.shared.get(index));
                let Some(text) = text else {
                    self.shared_lost = true;
                    return None;
                };
                Shown::displayed(unescaped_x_string(text).into_owned())
            }
            Some("b") => Shown::displayed(match unescaped_x_string(self.value.trim()).as_ref() {
                "1" => mark("xlsx_boolean_true").to_owned(),
                "0" => mark("xlsx_boolean_false").to_owned(),
                other => other.to_owned(),
            }),
            Some("inlineStr") => Shown::displayed(unescaped_x_string(&self.value).into_owned()),
            // A numeric cell (`t` absent or `n`) is shown as its number format
            // displays it; text that is not a number is shown as the text it states.
            None | Some("n") => {
                // The text is read with its escapes undone before it is parsed, so a stored
                // `_x0031_` is the number one and the page reads it the same way.
                let raw = unescaped_x_string(self.value.trim());
                match raw.parse::<f64>() {
                    Ok(value) => self.number(value, Some(raw.as_ref()), book),
                    Err(_) => Shown::displayed(raw.into_owned()),
                }
            }
            // Everything else — a `t="str"` cell's text, a `t="d"` cell's ISO date, and a `t="e"`
            // cell, whose stored text is the error's literal — is shown as the text it states: an
            // error is never run through a number format, and none of them is a number to mark.
            _ => Shown::displayed(unescaped_x_string(self.value.trim()).into_owned()),
        };
        (!shown.text.is_empty()).then_some(shown)
    }

    /// A number as the cell's own format shows it: the format's display, General's fifteen digits
    /// where the format is General or none can be read, and — when a readable format cannot be
    /// reproduced — the file's own stored text under the stored mark, or, for a value the engine
    /// computed, General's display under the computed-stored mark.
    fn number(&self, value: f64, stored: Option<&str>, book: Book<'_>) -> Shown {
        let fallback = || match stored {
            Some(text) => Shown::stored(text.to_owned()),
            None => Shown::computed_stored(number::general(value)),
        };
        let Some((id, code)) = self.format(book) else {
            return fallback();
        };
        match stated_number(value, id, code, book.date1904) {
            Some(shown) => Shown::displayed(shown),
            None => fallback(),
        }
    }

    /// The number format this cell shows: the `numFmtId` its style resolves to and the code the
    /// workbook declares for it, or `None` when the format is one this reader cannot read — the
    /// value the cell has is then shown under a mark rather than as a display.
    fn format<'b>(&self, book: Book<'b>) -> Option<(u32, Option<&'b str>)> {
        // `s` defaults to the first entry, so a cell naming none and one naming `0` are the
        // same cell to Excel.
        let index = match self.style {
            Style::Unread => return None,
            Style::Index(index) => index,
            Style::None => 0,
        };
        let id = match book.styles.cell_xfs.get(index) {
            // The schema's default entry 0 — which a cell naming no style also shows —
            // stands in for itself where the workbook declares no format at all, the one
            // way a table this reader did read comes back empty.
            None if index == 0 && !book.styles.lost => 0,
            // Every other entry the table does not hold, and an entry whose own
            // declaration this reader could not read, is a display it cannot know: the
            // cell's stored text is marked rather than passed off as the display.
            None | Some(None) => return None,
            Some(Some(id)) => *id,
        };
        Some((id, book.styles.num_fmts.get(&id).map(String::as_str)))
    }
}

/// The marks an array's anchor carries: the range its result fills — only when it fills more than the
/// anchor's own cell — and the range the file declares for it when that is not the same one, whether
/// the file claims more cells than the result filled or the result fills past the file's claim.
fn spill_marks(spill: Option<&formula::Spill>) -> String {
    let Some(spill) = spill else {
        return String::new();
    };
    let mut marks = String::new();
    if spill.spills_beyond_the_anchor()
        && let Some(range) = spill.range()
    {
        marks.push_str(&note("xlsx_formula_spills", &[("range", &range)]));
    }
    if let Some(declared) = spill.declared() {
        marks.push_str(&note("xlsx_formula_declares", &[("range", &declared)]));
    }
    marks
}

/// Whether two values are the same as the cell displays them: numbers agree at fifteen
/// significant digits ([`crate::number::same`]), text compares exactly — the file's stated text
/// against the computed text is a display comparison, not a formula's case-insensitive one — and
/// a logical value and an error compare as themselves.
fn same_value(left: &formula::Value, right: &formula::Value) -> bool {
    match (left.scalar(), right.scalar()) {
        (formula::Value::Empty, formula::Value::Empty) => true,
        (formula::Value::Number(left), formula::Value::Number(right)) => {
            number::same(*left, *right)
        }
        (formula::Value::Text(left), formula::Value::Text(right)) => left == right,
        (formula::Value::Bool(left), formula::Value::Bool(right)) => left == right,
        (formula::Value::Error(left), formula::Value::Error(right)) => left == right,
        _ => false,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::reading::ooxml::test_fixtures::{COLUMN_CHART, zip_fixture};
    use std::fmt::Write as _;

    const WORKBOOK: &[u8] = br#"<workbook xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main" xmlns:r="http://schemas.openxmlformats.org/officeDocument/2006/relationships"><sheets><sheet name="Data" sheetId="1" r:id="rId1"/><sheet name="More" sheetId="2" r:id="rId2"/></sheets></workbook>"#;

    const WORKBOOK_RELS: &[u8] = br#"<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships"><Relationship Id="rId1" Target="worksheets/sheet1.xml"/><Relationship Id="rId2" Target="/xl/worksheets/sheet2.xml"/></Relationships>"#;
    /// One plain string, one rich-text split across runs, and one written as numeric character
    /// references (every Cyrillic letter becomes `&#NNNN;`).
    const SHARED_STRINGS: &[u8] = br#"<sst xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main"><si><t>hello</t></si><si><r><t>rich</t></r><r><t> text</t></r></si><si><t>&#1046;&#1091;&#1082;</t></si></sst>"#;

    const SHEET_WITH_CELLS: &[u8] = br#"<worksheet xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main" xmlns:r="http://schemas.openxmlformats.org/officeDocument/2006/relationships"><sheetData><row r="1"><c r="A1" t="s"><v>0</v></c><c r="B1"><v>42</v></c></row><row r="2"><c r="A2"><f>SUM(B1:B2)</f></c><c r="B2" t="b"><v>1</v></c></row><row r="3"><c r="A3" t="inlineStr"><is><t>inline</t></is></c><c><v>7</v></c><c t="str"><f>B1&amp;1</f><v>jog</v></c></row><row r="4"><c r="A4" t="s"><v>1</v></c></row><row r="5"><c r="A5" t="s"><v>2</v></c><c r="B5" t="inlineStr"><is><t>&#1054;&#1090;&#1095;&#1105;&#1090;</t></is></c></row></sheetData></worksheet>"#;

    #[test]
    fn xlsx_reads_cells_in_workbook_order() {
        let bytes = zip_fixture(&[
            ("xl/workbook.xml", WORKBOOK),
            ("xl/_rels/workbook.xml.rels", WORKBOOK_RELS),
            ("xl/sharedStrings.xml", SHARED_STRINGS),
            ("xl/worksheets/sheet1.xml", SHEET_WITH_CELLS),
            (
                "xl/worksheets/sheet2.xml",
                b"<worksheet xmlns=\"http://schemas.openxmlformats.org/spreadsheetml/2006/main\"><sheetData/></worksheet>",
            ),
        ]);
        let dir = tempfile::tempdir().expect("tempdir");
        let DocOutcome::Text {
            text,
            images,
            notes,
            ..
        } = convert_xlsx(&bytes, dir.path(), &crate::FormulaInput::default())
        else {
            panic!("expected Text outcome for a well-formed xlsx");
        };
        assert_eq!(
            text,
            "Sheet \"Data\":\n  A1: hello\n  B1: 42\n  A2: 42 (=SUM(B1:B2)) (computed)\n  B2: TRUE\n  A3: inline\n  B3: 7\n  C3: 421 (=B1&1) (the file states jog)\n  A4: rich text\n  A5: Жук\n  B5: Отчёт\n\nSheet \"More\": (no values)"
        );
        assert!(images.is_empty(), "a workbook with no media writes none");
        assert!(notes.is_empty(), "nothing was skipped: {notes:?}");
    }

    #[test]
    fn xlsx_does_not_read_an_embedded_objects_preview_text() {
        let bytes = zip_fixture(&[
            (
                "xl/workbook.xml",
                br#"<workbook xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main" xmlns:r="http://schemas.openxmlformats.org/officeDocument/2006/relationships"><sheets><sheet name="Data" sheetId="1" r:id="rId1"/></sheets></workbook>"#,
            ),
            (
                "xl/_rels/workbook.xml.rels",
                br#"<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships"><Relationship Id="rId1" Target="worksheets/sheet1.xml"/></Relationships>"#,
            ),
            (
                "xl/worksheets/sheet1.xml",
                br#"<worksheet xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main" xmlns:r="http://schemas.openxmlformats.org/officeDocument/2006/relationships"><sheetData><row r="1"><c r="A1"><v>1</v></c></row></sheetData><drawing r:id="rId1"/></worksheet>"#,
            ),
            (
                "xl/worksheets/_rels/sheet1.xml.rels",
                br#"<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships"><Relationship Id="rId1" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/drawing" Target="../drawings/drawing1.xml"/></Relationships>"#,
            ),
            (
                "xl/drawings/drawing1.xml",
                br#"<xdr:wsDr xmlns:xdr="http://schemas.openxmlformats.org/drawingml/2006/spreadsheetDrawing" xmlns:a="http://schemas.openxmlformats.org/drawingml/2006/main"><xdr:twoCellAnchor><xdr:from><xdr:col>0</xdr:col><xdr:row>0</xdr:row></xdr:from><xdr:to><xdr:col>1</xdr:col><xdr:row>1</xdr:row></xdr:to><xdr:sp><xdr:txBody><a:p><a:r><a:t>Visible</a:t></a:r></a:p></xdr:txBody><xdr:oleObj><xdr:txBody><a:p><a:r><a:t>Preview</a:t></a:r></a:p></xdr:txBody></xdr:oleObj></xdr:sp></xdr:twoCellAnchor></xdr:wsDr>"#,
            ),
            (
                "xl/drawings/_rels/drawing1.xml.rels",
                br#"<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships"/>"#,
            ),
        ]);
        let dir = tempfile::tempdir().expect("tempdir");
        let DocOutcome::Text { text, .. } =
            convert_xlsx(&bytes, dir.path(), &crate::FormulaInput::default())
        else {
            panic!("expected Text outcome for a well-formed xlsx");
        };
        assert_eq!(
            text,
            "Sheet \"Data\":\n  A1: 1\n  Embedded object (embedded part) at A1\n  Shape at A1: Visible"
        );
    }

    /// A phonetic run is a reading of the cell, drawn above it rather than being part of its text,
    /// so it must not join the string a `t="s"` cell shows.
    #[test]
    fn xlsx_leaves_a_phonetic_run_out_of_the_string() {
        let (strings, cut, lost_chunk) = shared_strings(
            br#"<sst xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main"><si><t>&#26481;&#20140;</t><rPh sb="0" eb="2"><t>&#12392;&#12358;&#12365;&#12359;&#12358;</t></rPh></si><si><rPh><t>kana</t></rPh><t>plain</t></si></sst>"#,
            &mut Scopes::new(),
        )
        .expect("a readable part");
        assert!(!cut);
        assert!(!lost_chunk);
        assert_eq!(strings, ["東京", "plain"]);
    }

    /// The same rule holds inside an inline string, which is the cell's own text rather than a
    /// table's entry.
    #[test]
    fn xlsx_leaves_a_phonetic_run_out_of_an_inline_string() {
        let bytes = zip_fixture(&[
            ("xl/workbook.xml", WORKBOOK),
            ("xl/_rels/workbook.xml.rels", WORKBOOK_RELS),
            (
                "xl/worksheets/sheet1.xml",
                br#"<worksheet xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main" xmlns:r="http://schemas.openxmlformats.org/officeDocument/2006/relationships"><sheetData><row r="1"><c r="A1" t="inlineStr"><is><t>&#26481;&#20140;</t><rPh sb="0" eb="2"><t>&#12392;&#12358;&#12365;&#12359;&#12358;</t></rPh></is></c></row></sheetData></worksheet>"#,
            ),
            (
                "xl/worksheets/sheet2.xml",
                b"<worksheet xmlns=\"http://schemas.openxmlformats.org/spreadsheetml/2006/main\"><sheetData/></worksheet>",
            ),
        ]);
        let dir = tempfile::tempdir().expect("tempdir");
        let DocOutcome::Text { text, .. } =
            convert_xlsx(&bytes, dir.path(), &crate::FormulaInput::default())
        else {
            panic!("expected Text outcome for a well-formed xlsx");
        };
        assert_eq!(
            text,
            "Sheet \"Data\":\n  A1: 東京\n\nSheet \"More\": (no values)"
        );
    }

    /// A stored value that shows as nothing is still a value the file states: a computed value that
    /// differs from it names the nothing the file states, where a cell that states no value at all
    /// is the one marked as computed.
    #[test]
    fn a_stated_value_that_shows_as_nothing_is_named_as_what_the_file_states() {
        let bytes = zip_fixture(&[
            ("xl/workbook.xml", WORKBOOK),
            ("xl/_rels/workbook.xml.rels", WORKBOOK_RELS),
            (
                "xl/worksheets/sheet1.xml",
                br#"<worksheet xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main" xmlns:r="http://schemas.openxmlformats.org/officeDocument/2006/relationships"><sheetData><row r="1"><c r="A1" t="str"><f>1+1</f><v></v></c><c r="B1" t="str"><f>2+2</f><v>4</v></c><c r="C1"><f>3+3</f></c></row></sheetData></worksheet>"#,
            ),
            (
                "xl/worksheets/sheet2.xml",
                b"<worksheet xmlns=\"http://schemas.openxmlformats.org/spreadsheetml/2006/main\"><sheetData/></worksheet>",
            ),
        ]);
        let dir = tempfile::tempdir().expect("tempdir");
        let DocOutcome::Text { text, .. } =
            convert_xlsx(&bytes, dir.path(), &crate::FormulaInput::default())
        else {
            panic!("expected Text outcome for a well-formed xlsx");
        };
        assert_eq!(
            text,
            "Sheet \"Data\":\n  A1: 2 (=1+1) (the file states nothing)\n  B1: 4 (=2+2) (the file states 4)\n  \
             C1: 6 (=3+3) (computed)\n\nSheet \"More\": (no values)"
        );
    }

    /// A workbook whose relationship list cannot be read still yields its sheets: the parts are
    /// conventionally numbered, so their names are the order.
    #[test]
    fn xlsx_falls_back_to_conventional_sheet_parts() {
        let bytes = zip_fixture(&[
            ("xl/workbook.xml", WORKBOOK),
            (
                "xl/worksheets/sheet1.xml",
                br#"<worksheet xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main" xmlns:r="http://schemas.openxmlformats.org/officeDocument/2006/relationships"><sheetData><row r="1"><c r="A1"><v>1</v></c></row></sheetData></worksheet>"#,
            ),
            (
                "xl/worksheets/sheet2.xml",
                br#"<worksheet xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main" xmlns:r="http://schemas.openxmlformats.org/officeDocument/2006/relationships"><sheetData><row r="1"><c r="B1"><v>2</v></c></row></sheetData></worksheet>"#,
            ),
        ]);
        let dir = tempfile::tempdir().expect("tempdir");
        let DocOutcome::Text { text, notes, .. } =
            convert_xlsx(&bytes, dir.path(), &crate::FormulaInput::default())
        else {
            panic!("expected Text outcome for a well-formed xlsx");
        };
        assert_eq!(text, "Sheet \"Data\":\n  A1: 1\n\nSheet \"More\":\n  B1: 2");
        assert!(notes.is_empty(), "nothing was skipped: {notes:?}");
    }

    /// A part the package left absent or half written costs only what it stood for: a cut
    /// workbook part costs the sheets and names after the cut, a cut sheet part its own sheet, a
    /// cut relationships part the parts it would have named — each loss said, never passed off as
    /// a shorter workbook.
    #[test]
    #[expect(
        clippy::too_many_lines,
        reason = "one fixture asserting every part a cut package loses, in the order it loses them"
    )]
    fn xlsx_reads_parts_the_package_left_missing_or_cut() {
        let data: &[u8] =
            br#"<worksheet xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main" xmlns:r="http://schemas.openxmlformats.org/officeDocument/2006/relationships"><sheetData><row r="1"><c r="A1"><v>1</v></c></row></sheetData></worksheet>"#;
        let more: &[u8] =
            br#"<worksheet xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main" xmlns:r="http://schemas.openxmlformats.org/officeDocument/2006/relationships"><sheetData><row r="1"><c r="A1"><v>2</v></c></row></sheetData></worksheet>"#;
        let two_sheet_rels: &[u8] = br#"<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships"><Relationship Id="rId1" Target="worksheets/sheet1.xml"/><Relationship Id="rId2" Target="worksheets/sheet2.xml"/></Relationships>"#;
        let workbook_cut = part_cut_note(WORKBOOK_PART);
        let styles_cut = part_cut_note("xl/styles.xml");
        let cases = [
            (
                "a sheet part the package does not carry",
                vec![
                    ("xl/workbook.xml", WORKBOOK),
                    ("xl/_rels/workbook.xml.rels", WORKBOOK_RELS),
                    ("xl/worksheets/sheet1.xml", data),
                ],
                "Sheet \"Data\":\n  A1: 1",
                &["sheet \"More\" could not be read"][..],
            ),
            (
                "a sheet part cut at an element boundary",
                vec![
                    (
                        "xl/workbook.xml",
                        br#"<workbook xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main" xmlns:r="http://schemas.openxmlformats.org/officeDocument/2006/relationships"><sheets><sheet name="Data" r:id="rId1"/></sheets></workbook>"#.as_slice(),
                    ),
                    (
                        "xl/_rels/workbook.xml.rels",
                        br#"<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships"><Relationship Id="rId1" Target="worksheets/sheet1.xml"/></Relationships>"#.as_slice(),
                    ),
                    (
                        "xl/worksheets/sheet1.xml",
                        br#"<worksheet xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main" xmlns:r="http://schemas.openxmlformats.org/officeDocument/2006/relationships"><sheetData><row r="1"><c r="A1"><v>1</v></c></row>"#.as_slice(),
                    ),
                ],
                // What the sheet states is delivered, and the cut is named with the part.
                "Sheet \"Data\":\n  A1: 1",
                &[
                    "the part xl/worksheets/sheet1.xml is cut short, so what it states after that \
                     point is not read",
                ][..],
            ),
            (
                "a styles part cut inside its last tag",
                vec![
                    (
                        "xl/workbook.xml",
                        br#"<workbook xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main" xmlns:r="http://schemas.openxmlformats.org/officeDocument/2006/relationships"><sheets><sheet name="Data" r:id="rId1"/></sheets></workbook>"#.as_slice(),
                    ),
                    (
                        "xl/_rels/workbook.xml.rels",
                        br#"<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships"><Relationship Id="rId1" Target="worksheets/sheet1.xml"/></Relationships>"#.as_slice(),
                    ),
                    (
                        "xl/worksheets/sheet1.xml",
                        br#"<worksheet xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main"><sheetData><row r="1"><c r="A1" s="0"><v>2.5</v></c></row></sheetData></worksheet>"#.as_slice(),
                    ),
                    (
                        "xl/styles.xml",
                        br#"<styleSheet xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main"><numFmts count="1"><numFmt numFmtId="164" formatCode="0.00"/></numFmts><cellXfs count="1"><xf numFmtId="164"/></cellXfs><"#.as_slice(),
                    ),
                ],
                // A plain decimal display adds nothing to the stored number, and the cut is named
                // with the part.
                "Sheet \"Data\":\n  A1: 2.5",
                &[styles_cut.as_str()][..],
            ),
            (
                "a workbook part cut right after the second sheet",
                vec![
                    (
                        "xl/workbook.xml",
                        br#"<workbook xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main" xmlns:r="http://schemas.openxmlformats.org/officeDocument/2006/relationships"><sheets><sheet name="Data" r:id="rId1"/><sheet name="More" r:id="rId2"/>"#.as_slice(),
                    ),
                    ("xl/_rels/workbook.xml.rels", two_sheet_rels),
                    ("xl/worksheets/sheet1.xml", data),
                    ("xl/worksheets/sheet2.xml", more),
                ],
                "Sheet \"Data\":\n  A1: 1\n\nSheet \"More\":\n  A1: 2",
                &[workbook_cut.as_str()][..],
            ),
            (
                "a workbook part cut inside the third sheet's tag",
                vec![
                    (
                        "xl/workbook.xml",
                        br#"<workbook xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main" xmlns:r="http://schemas.openxmlformats.org/officeDocument/2006/relationships"><sheets><sheet name="Data" r:id="rId1"/><sheet name="More" r:id="rId2"/><sheet name="Th"#.as_slice(),
                    ),
                    ("xl/_rels/workbook.xml.rels", two_sheet_rels),
                    ("xl/worksheets/sheet1.xml", data),
                    ("xl/worksheets/sheet2.xml", more),
                ],
                "Sheet \"Data\":\n  A1: 1\n\nSheet \"More\":\n  A1: 2",
                &[workbook_cut.as_str()][..],
            ),
            (
                "workbook and sheet relationships parts cut at an element boundary",
                vec![
                    (
                        "xl/workbook.xml",
                        br#"<workbook xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main" xmlns:r="http://schemas.openxmlformats.org/officeDocument/2006/relationships"><sheets><sheet name="Data" r:id="rId1"/></sheets></workbook>"#.as_slice(),
                    ),
                    (
                        "xl/_rels/workbook.xml.rels",
                        br#"<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships"><Relationship Id="rId1" Target="worksheets/sheet1.xml">"#.as_slice(),
                    ),
                    ("xl/worksheets/sheet1.xml", data),
                    (
                        "xl/worksheets/_rels/sheet1.xml.rels",
                        br#"<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships"><Relationship Id="rId1""#.as_slice(),
                    ),
                    (
                        "xl/comments1.xml",
                        br#"<comments><authors><author>Ivan</author></authors><commentList><comment ref="A1" authorId="0"><text>note</text></comment></commentList></comments>"#.as_slice(),
                    ),
                ],
                // Both lists stop after the entry that names what they came for: the sheet is read
                // and its comments part is looked for, and each cut is named with its own part
                // rather than the list being thrown away.
                "Sheet \"Data\":\n  A1: 1",
                &[
                    "the part xl/_rels/workbook.xml.rels is cut short, so what it states after that \
                     point is not read",
                    "the part xl/worksheets/_rels/sheet1.xml.rels is cut short, so what it states \
                     after that point is not read",
                ],
            ),
        ];
        for (label, parts, expected_text, expected_notes) in cases {
            let bytes = zip_fixture(&parts);
            let dir = tempfile::tempdir().expect("tempdir");
            let DocOutcome::Text { text, notes, .. } =
                convert_xlsx(&bytes, dir.path(), &crate::FormulaInput::default())
            else {
                panic!("expected Text outcome for a readable workbook: {label}");
            };
            assert_eq!(text, expected_text, "{label}");
            assert_eq!(notes, expected_notes, "{label}");
        }
    }

    /// A part that is well-formed XML but carries no element of its own kind — an error page in
    /// its place — is read like a part the package does not carry: no workbook element costs the
    /// whole document, a sheet part is reported unread, a comments part reported lost. A
    /// `<workbook/>` declaring no sheet is a workbook still, and an empty entry declares a sheet
    /// with no values and a comments part with no comments, so neither is a loss.
    #[test]
    fn xlsx_reads_a_part_carrying_no_element_like_a_missing_one() {
        let error_page: &[u8] =
            b"<html><head><title>404</title></head><body>Not Found</body></html>";
        let workbook: &[u8] =
            br#"<workbook xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main" xmlns:r="http://schemas.openxmlformats.org/officeDocument/2006/relationships"><sheets><sheet name="Data" r:id="rId1"/></sheets></workbook>"#;
        let workbook_rels: &[u8] =
            br#"<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships"><Relationship Id="rId1" Target="worksheets/sheet1.xml"/></Relationships>"#;
        let comments_rels: &[u8] = br#"<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships"><Relationship Id="rId2" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/comments" Target="../comments1.xml"/></Relationships>"#;
        let sheet: &[u8] =
            br#"<worksheet xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main" xmlns:r="http://schemas.openxmlformats.org/officeDocument/2006/relationships"><sheetData><row r="1"><c r="A1"><v>1</v></c></row></sheetData></worksheet>"#;
        let cases = [
            (
                "a workbook part that carries no workbook element",
                vec![("xl/workbook.xml", error_page)],
                None,
            ),
            (
                "a workbook element declaring no sheet",
                vec![("xl/workbook.xml", b"<workbook xmlns=\"http://schemas.openxmlformats.org/spreadsheetml/2006/main\"/>".as_slice())],
                Some(("", &[mark("xlsx_note_no_sheets")][..])),
            ),
            (
                "a sheet part that carries no worksheet",
                vec![
                    ("xl/workbook.xml", workbook),
                    ("xl/_rels/workbook.xml.rels", workbook_rels),
                    ("xl/worksheets/_rels/sheet1.xml.rels", comments_rels),
                    ("xl/worksheets/sheet1.xml", error_page),
                    ("xl/comments1.xml", b"".as_slice()),
                ],
                Some(("", &["sheet \"Data\" could not be read"][..])),
            ),
            (
                "a comments part that carries no comments",
                vec![
                    ("xl/workbook.xml", workbook),
                    ("xl/_rels/workbook.xml.rels", workbook_rels),
                    ("xl/worksheets/_rels/sheet1.xml.rels", comments_rels),
                    ("xl/worksheets/sheet1.xml", sheet),
                    ("xl/comments1.xml", error_page),
                ],
                Some((
                    "Sheet \"Data\":\n  A1: 1",
                    &["sheet \"Data\": its comments could not be read"][..],
                )),
            ),
            (
                "entries the package left empty",
                vec![
                    ("xl/workbook.xml", workbook),
                    ("xl/_rels/workbook.xml.rels", workbook_rels),
                    ("xl/worksheets/_rels/sheet1.xml.rels", comments_rels),
                    ("xl/worksheets/sheet1.xml", b"".as_slice()),
                    ("xl/comments1.xml", b"".as_slice()),
                ],
                Some(("Sheet \"Data\": (no values)", &[][..])),
            ),
        ];
        for (label, parts, expected) in cases {
            let bytes = zip_fixture(&parts);
            let dir = tempfile::tempdir().expect("tempdir");
            let Some((expected_text, expected_notes)) = expected else {
                assert!(
                    matches!(
                        convert_xlsx(&bytes, dir.path(), &crate::FormulaInput::default()),
                        DocOutcome::Unreadable { .. }
                    ),
                    "{label}"
                );
                continue;
            };
            let DocOutcome::Text { text, notes, .. } =
                convert_xlsx(&bytes, dir.path(), &crate::FormulaInput::default())
            else {
                panic!("expected Text outcome for a readable workbook: {label}");
            };
            assert_eq!(text, expected_text, "{label}");
            assert_eq!(notes, expected_notes, "{label}");
        }
    }

    /// Shared formulas: a definition teaches the references that come after it, so a reference
    /// with no text of its own still reads back as its formula — translated to the cell it stands
    /// in, as the formula engine reads it.
    #[test]
    fn xlsx_resolves_shared_formulas() {
        let bytes = zip_fixture(&[
            (
                "xl/workbook.xml",
                br#"<workbook xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main" xmlns:r="http://schemas.openxmlformats.org/officeDocument/2006/relationships"><sheets><sheet name="S" r:id="rId1"/></sheets></workbook>"#,
            ),
            (
                "xl/_rels/workbook.xml.rels",
                br#"<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships"><Relationship Id="rId1" Target="worksheets/sheet1.xml"/></Relationships>"#,
            ),
            (
                "xl/worksheets/sheet1.xml",
                br#"<worksheet xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main" xmlns:r="http://schemas.openxmlformats.org/officeDocument/2006/relationships"><sheetData><row r="1"><c r="A1"><f t="shared" ref="A1:A2" si="0">B1*2</f><v>2</v></c></row><row r="2"><c r="A2"><f t="shared" si="0"/><v>4</v></c></row></sheetData></worksheet>"#,
            ),
        ]);
        let dir = tempfile::tempdir().expect("tempdir");
        let DocOutcome::Text { text, .. } =
            convert_xlsx(&bytes, dir.path(), &crate::FormulaInput::default())
        else {
            panic!("expected Text outcome for a well-formed xlsx");
        };
        assert_eq!(
            text,
            "Sheet \"S\":\n  A1: 0 (=B1*2) (the file states 2)\n  A2: 0 (=B2*2) (the file states 4)"
        );
    }

    /// Media and charts are reported the same way the Word path reports its
    /// media: a raster is written through, an undecodable entry is counted, and a
    /// chart is named for the report rather than silently dropped.
    #[test]
    fn xlsx_extracts_media_and_reports_the_charts_it_cannot_draw() {
        let bytes = zip_fixture(&[
            (
                "xl/workbook.xml",
                br#"<workbook xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main" xmlns:r="http://schemas.openxmlformats.org/officeDocument/2006/relationships"><sheets><sheet name="S" r:id="rId1"/></sheets></workbook>"#,
            ),
            (
                "xl/_rels/workbook.xml.rels",
                br#"<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships"><Relationship Id="rId1" Target="worksheets/sheet1.xml"/></Relationships>"#,
            ),
            (
                "xl/worksheets/sheet1.xml",
                br#"<worksheet xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main" xmlns:r="http://schemas.openxmlformats.org/officeDocument/2006/relationships"><sheetData><row r="1"><c r="A1"><v>1</v></c></row></sheetData></worksheet>"#,
            ),
            ("xl/media/pic.png", b"\x89PNG\r\n\x1a\nfake image bytes"),
            ("xl/media/diagram.emf", b"EMF bytes this stack cannot decode"),
            ("xl/media/scan.tiff", b"TIFF bytes this stack does not convert"),
            ("xl/charts/chart1.xml", b"<chart/>"),
        ]);
        let dir = tempfile::tempdir().expect("tempdir");
        let DocOutcome::Text {
            images,
            notes,
            unshown,
            ..
        } = convert_xlsx(&bytes, dir.path(), &crate::FormulaInput::default())
        else {
            panic!("expected Text outcome for a well-formed xlsx");
        };
        assert_eq!(images, vec![dir.path().join("pic.png")]);
        assert_eq!(
            unshown.lines(),
            ["1 chart(s) not shown", "1 embedded drawing(s) not shown",]
        );
        assert_eq!(
            notes,
            ["skipped 1 embedded image(s) in a format this pipeline cannot convert"]
        );
    }

    /// A chart sheet is one chart over a whole tab, and the tab is named for what it is: the
    /// workbook says so through the relationship's kind and the `chartsheets/` directory its part
    /// lives in, so a sheet nothing can be read from is named a chart sheet rather than one that
    /// could not be read. Its chart is resolved through the sheet's own relationships, so it is
    /// not named twice, and its content is printed under the tab's mark.
    #[test]
    fn xlsx_names_a_chart_sheet_by_its_kind() {
        let cases = [
            (
                "chart sheets whose charts the reading cannot describe",
                zip_fixture(&[
                    (
                        "xl/workbook.xml",
                        br#"<workbook xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main" xmlns:r="http://schemas.openxmlformats.org/officeDocument/2006/relationships"><sheets><sheet name="Data" sheetId="1" r:id="rId1"/><sheet name="Chart1" sheetId="2" r:id="rId2"/><sheet name="Chart2" sheetId="3" r:id="rId3"/></sheets></workbook>"#,
                    ),
                    (
                        "xl/_rels/workbook.xml.rels",
                        br#"<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships"><Relationship Id="rId1" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/worksheet" Target="worksheets/sheet1.xml"/><Relationship Id="rId2" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/chartsheet" Target="chartsheets/sheet1.xml"/><Relationship Id="rId3" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/chartsheet" Target="chartsheets/sheet2.xml"/></Relationships>"#,
                    ),
                    (
                        "xl/worksheets/sheet1.xml",
                        br#"<worksheet xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main" xmlns:r="http://schemas.openxmlformats.org/officeDocument/2006/relationships"><sheetData><row r="1"><c r="A1"><v>1</v></c></row></sheetData></worksheet>"#,
                    ),
                    (
                        "xl/chartsheets/sheet1.xml",
                        br#"<chartsheet xmlns:r="http://schemas.openxmlformats.org/officeDocument/2006/relationships"><drawing r:id="rId1"/></chartsheet>"#,
                    ),
                    (
                        "xl/chartsheets/_rels/sheet1.xml.rels",
                        br#"<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships"><Relationship Id="rId1" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/drawing" Target="../drawings/drawing1.xml"/></Relationships>"#,
                    ),
                    (
                        "xl/drawings/drawing1.xml",
                        br#"<xdr:wsDr xmlns:xdr="http://schemas.openxmlformats.org/drawingml/2006/spreadsheetDrawing" xmlns:c="http://schemas.openxmlformats.org/drawingml/2006/chart" xmlns:r="http://schemas.openxmlformats.org/officeDocument/2006/relationships"><c:chart r:id="rId1"/></xdr:wsDr>"#,
                    ),
                    (
                        "xl/drawings/_rels/drawing1.xml.rels",
                        br#"<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships"><Relationship Id="rId1" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/chart" Target="../charts/chart1.xml"/></Relationships>"#,
                    ),
                    ("xl/charts/chart1.xml", b"<chart/>"),
                    (
                        "xl/chartsheets/sheet2.xml",
                        br#"<chartsheet xmlns:r="http://schemas.openxmlformats.org/officeDocument/2006/relationships"/>"#,
                    ),
                    (
                        "xl/chartsheets/_rels/sheet2.xml.rels",
                        br#"<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships"><Relationship Id="rId1" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/chartEx" Target="../charts/chartEx1.xml"/></Relationships>"#,
                    ),
                    (
                        "xl/charts/chartEx1.xml",
                        br#"<cx:chartSpace xmlns:cx="http://schemas.microsoft.com/office/drawing/2014/chartex"><cx:chartData/></cx:chartSpace>"#,
                    ),
                ]),
                "Sheet \"Data\":\n  A1: 1\n\n\
                 Sheet \"Chart1\":\n  (chart sheet)\n  Chart 1: (the chart part could not be read)\n\n\
                 Sheet \"Chart2\":\n  (chart sheet)\n  Chart 1:\n    (no values in the chart part)",
                &["1 chart sheet(s) not shown"][..],
                &[] as &[&str],
            ),
            (
                "a chart sheet whose chart is described",
                charted_workbook("Chart1", true, &[("chart1.xml", COLUMN_CHART.as_bytes())]),
                "Sheet \"Chart1\":\n  (chart sheet)\n  \
                 Chart 1 (column chart):\n    \
                 Title: Sales\n    \
                 Series \"Revenue\": Jan: 10, Feb: 20; name: Sheet1!$B$1\n    \
                 the values shown are the last values the chart used",
                &[] as &[&str],
                &[] as &[&str],
            ),
        ];
        for (label, bytes, expected_text, expected_unshown, expected_notes) in cases {
            let dir = tempfile::tempdir().expect("tempdir");
            let DocOutcome::Text {
                text,
                notes,
                unshown,
                ..
            } = convert_xlsx(&bytes, dir.path(), &crate::FormulaInput::default())
            else {
                panic!("expected Text outcome for a well-formed xlsx: {label}");
            };
            assert_eq!(text, expected_text, "{label}");
            assert_eq!(unshown.lines(), expected_unshown, "{label}");
            assert_eq!(notes, expected_notes, "{label}");
        }
    }

    /// A workbook of one sheet — a chart sheet when `chart_sheet` — drawing the `charts` given,
    /// each filed as `xl/charts/<part>` in the order the drawing names them: the whole chain a
    /// sheet's charts are read through.
    fn charted_workbook(name: &str, chart_sheet: bool, charts: &[(&str, &[u8])]) -> Vec<u8> {
        let content = if chart_sheet {
            r#"<chartsheet xmlns:r="http://schemas.openxmlformats.org/officeDocument/2006/relationships"><drawing r:id="rId1"/></chartsheet>"#
        } else {
            r#"<worksheet xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main" xmlns:r="http://schemas.openxmlformats.org/officeDocument/2006/relationships"><sheetData><row r="1"><c r="A1"><v>1</v></c></row></sheetData><drawing r:id="rId1"/></worksheet>"#
        };
        charted_workbook_stating(name, chart_sheet, content.as_bytes(), charts)
    }

    /// [`charted_workbook`] with the sheet part's own bytes stated by the caller: a sheet part the
    /// package states as something other than a readable sheet.
    fn charted_workbook_stating(
        name: &str,
        chart_sheet: bool,
        sheet: &[u8],
        charts: &[(&str, &[u8])],
    ) -> Vec<u8> {
        let (dir, kind) = if chart_sheet {
            ("chartsheets", "chartsheet")
        } else {
            ("worksheets", "worksheet")
        };
        let mut drawing = String::new();
        let mut drawing_rels = String::new();
        for (index, (part, _)) in charts.iter().enumerate() {
            let _ = write!(drawing, r#"<c:chart r:id="rId{}"/>"#, index + 1);
            let _ = write!(
                drawing_rels,
                r#"<Relationship Id="rId{}" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/chart" Target="../charts/{part}"/>"#,
                index + 1
            );
        }
        let mut parts: Vec<(String, Vec<u8>)> = vec![
            (
                "xl/workbook.xml".to_owned(),
                format!(
                    r#"<workbook xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main" xmlns:r="http://schemas.openxmlformats.org/officeDocument/2006/relationships"><sheets><sheet name="{name}" sheetId="1" r:id="rId1"/></sheets></workbook>"#
                )
                .into_bytes(),
            ),
            (
                "xl/_rels/workbook.xml.rels".to_owned(),
                format!(
                    r#"<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships"><Relationship Id="rId1" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/{kind}" Target="{dir}/sheet1.xml"/></Relationships>"#
                )
                .into_bytes(),
            ),
            (format!("xl/{dir}/sheet1.xml"), sheet.to_vec()),
            (
                format!("xl/{dir}/_rels/sheet1.xml.rels"),
                br#"<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships"><Relationship Id="rId1" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/drawing" Target="../drawings/drawing1.xml"/></Relationships>"#
                    .to_vec(),
            ),
            (
                "xl/drawings/drawing1.xml".to_owned(),
                format!(
                    r#"<xdr:wsDr xmlns:xdr="http://schemas.openxmlformats.org/drawingml/2006/spreadsheetDrawing" xmlns:c="http://schemas.openxmlformats.org/drawingml/2006/chart" xmlns:r="http://schemas.openxmlformats.org/officeDocument/2006/relationships">{drawing}</xdr:wsDr>"#
                )
                .into_bytes(),
            ),
            (
                "xl/drawings/_rels/drawing1.xml.rels".to_owned(),
                format!("<Relationships xmlns=\"http://schemas.openxmlformats.org/package/2006/relationships\">{drawing_rels}</Relationships>").into_bytes(),
            ),
        ];
        parts.extend(
            charts
                .iter()
                .map(|(part, bytes)| (format!("xl/charts/{part}"), bytes.to_vec())),
        );
        let entries: Vec<(&str, &[u8])> = parts
            .iter()
            .map(|(part, bytes)| (part.as_str(), bytes.as_slice()))
            .collect();
        zip_fixture(&entries)
    }

    #[test]
    fn xlsx_reports_a_chart_a_sheet_whose_part_states_nothing_names() {
        // The sheet part stops inside its root start tag, so the sheet states no cell and its chart
        // is printed nowhere: the chart stays in the census and is reported as lost rather than
        // vanishing from the answer.
        let bytes = charted_workbook_stating(
            "S",
            false,
            b"<worksheet",
            &[("chart1.xml", COLUMN_CHART.as_bytes())],
        );
        let dir = tempfile::tempdir().expect("tempdir");
        let DocOutcome::Text { unshown, .. } =
            convert_xlsx(&bytes, dir.path(), &crate::FormulaInput::default())
        else {
            panic!("expected Text outcome for a well-formed xlsx");
        };
        assert_eq!(
            unshown.count(UnshownKind::Chart),
            1,
            "{:?}",
            unshown.lines()
        );
        let chart = vocabulary().marks.get("unshown_chart");
        assert!(
            unshown.lines().iter().any(|line| line.contains(chart)),
            "the chart is reported, not only counted: {:?}",
            unshown.lines()
        );
    }

    #[test]
    fn xlsx_describes_every_chart_a_drawing_holds() {
        let pie = br#"<c:chartSpace xmlns:c="http://schemas.openxmlformats.org/drawingml/2006/chart"><c:chart><c:plotArea><c:pieChart><c:ser><c:tx><c:strRef><c:strCache><c:pt idx="0"><c:v>Share</c:v></c:pt></c:strCache></c:strRef></c:tx><c:cat><c:strCache><c:pt idx="0"><c:v>East</c:v></c:pt></c:strCache></c:cat><c:val><c:numCache><c:pt idx="0"><c:v>7</c:v></c:pt></c:numCache></c:val></c:ser></c:pieChart></c:plotArea></c:chart></c:chartSpace>"#;
        let bytes = charted_workbook(
            "S",
            false,
            &[("chart1.xml", COLUMN_CHART.as_bytes()), ("chart2.xml", pie)],
        );
        let dir = tempfile::tempdir().expect("tempdir");
        let DocOutcome::Text { text, unshown, .. } =
            convert_xlsx(&bytes, dir.path(), &crate::FormulaInput::default())
        else {
            panic!("expected Text outcome for a well-formed xlsx");
        };
        assert_eq!(
            text,
            "Sheet \"S\":\n  A1: 1\n  \
             Chart 1 (column chart):\n    \
             Title: Sales\n    \
             Series \"Revenue\": Jan: 10, Feb: 20; name: Sheet1!$B$1\n    \
             the values shown are the last values the chart used\n  \
             Chart 2 (pie chart):\n    \
             Series \"Share\": East: 7\n    \
             the values shown are the last values the chart used"
        );
        assert!(
            unshown.lines().is_empty(),
            "both charts were described: {:?}",
            unshown.lines()
        );
    }

    /// A worksheet's pivot table prints its name, location, source, resolved field layout and
    /// whether the engine can recompute it, and an unreadable pivot part prints its own line.
    /// A pivot whose layout carries sorting, subtotals, grouping, calculated fields, filters or a
    /// non-worksheet source still prints its block, with every reason the engine cannot recompute it.
    /// A pivot part that is missing or not readable prints one unreadable line instead of a block.
    /// The shared-string table is named by a workbook relationship like the styles part, so a
    /// producer laying it out at a non-conventional path still has its strings read. An index the
    /// table does not hold — a table stopping mid-entry, an index past its end, or no table at
    /// all — is text the workbook lost: the cell reads empty and the loss is counted as a note.
    #[test]
    fn xlsx_resolves_the_shared_string_table_through_the_workbook_rels() {
        let cases = [
            (
                "a table that stops mid-entry",
                vec![
                    (
                        "xl/workbook.xml",
                        br#"<workbook xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main" xmlns:r="http://schemas.openxmlformats.org/officeDocument/2006/relationships"><sheets><sheet name="Sheet1" sheetId="1" r:id="rId1"/></sheets></workbook>"#.as_slice(),
                    ),
                    ("xl/sharedStrings.xml", br#"<sst xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main"><si><t>First</t></si><si><t>Sec"#),
                    (
                        "xl/worksheets/sheet1.xml",
                        br#"<worksheet xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main" xmlns:r="http://schemas.openxmlformats.org/officeDocument/2006/relationships"><sheetData><row r="1"><c r="A1" t="s"><v>0</v></c><c r="B1" t="s"><v>1</v></c><c r="C1" t="s"><v>7</v></c></row></sheetData></worksheet>"#.as_slice(),
                    ),
                ],
                "Sheet \"Sheet1\":\n  A1: First",
                &[
                    "the part xl/sharedStrings.xml is cut short, so what it states after that point \
                     is not read",
                    "2 cell(s) left out: the shared string table does not provide their text",
                ][..],
            ),
            (
                "no table at all",
                vec![
                    (
                        "xl/workbook.xml",
                        br#"<workbook xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main" xmlns:r="http://schemas.openxmlformats.org/officeDocument/2006/relationships"><sheets><sheet name="Sheet1" sheetId="1" r:id="rId1"/></sheets></workbook>"#.as_slice(),
                    ),
                    (
                        "xl/worksheets/sheet1.xml",
                        br#"<worksheet xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main" xmlns:r="http://schemas.openxmlformats.org/officeDocument/2006/relationships"><sheetData><row r="1"><c r="A1" t="s"><v>0</v></c></row></sheetData></worksheet>"#.as_slice(),
                    ),
                ],
                "Sheet \"Sheet1\": (no values)",
                &["1 cell(s) left out: the shared string table does not provide their text"][..],
            ),
            (
                "a table at a part named only by the workbook's relationships",
                vec![
                    (
                        "xl/workbook.xml",
                        br#"<workbook xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main" xmlns:r="http://schemas.openxmlformats.org/officeDocument/2006/relationships"><sheets><sheet name="Data" r:id="rId1"/></sheets></workbook>"#.as_slice(),
                    ),
                    (
                        "xl/_rels/workbook.xml.rels",
                        br#"<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships"><Relationship Id="rId1" Target="worksheets/sheet1.xml"/><Relationship Id="rId2" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/sharedStrings" Target="sharedStrings2.xml"/></Relationships>"#.as_slice(),
                    ),
                    ("xl/sharedStrings2.xml", SHARED_STRINGS),
                    (
                        "xl/worksheets/sheet1.xml",
                        br#"<worksheet xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main" xmlns:r="http://schemas.openxmlformats.org/officeDocument/2006/relationships"><sheetData><row r="1"><c r="A1" t="s"><v>0</v></c><c r="B1" t="s"><v>2</v></c></row></sheetData></worksheet>"#.as_slice(),
                    ),
                ],
                "Sheet \"Data\":\n  A1: hello\n  B1: Жук",
                &[][..],
            ),
        ];
        for (label, parts, expected_text, expected_notes) in cases {
            let bytes = zip_fixture(&parts);
            let dir = tempfile::tempdir().expect("tempdir");
            let DocOutcome::Text { text, notes, .. } =
                convert_xlsx(&bytes, dir.path(), &crate::FormulaInput::default())
            else {
                panic!("expected Text outcome for a readable workbook: {label}");
            };
            assert_eq!(text, expected_text, "{label}");
            assert_eq!(notes, expected_notes, "{label}");
        }
    }

    /// A cell is shown the way its number format displays it — a date, a percentage and a custom
    /// currency resolved through `numFmtId`s, the last stated with the format's own escape as well
    /// as with an entity — and the stored text (marked) for a format this reader cannot reproduce
    /// or one that shows nothing.
    #[test]
    fn xlsx_renders_cells_with_their_number_formats() {
        let bytes = zip_fixture(&[
            (
                "xl/workbook.xml",
                br#"<workbook xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main" xmlns:r="http://schemas.openxmlformats.org/officeDocument/2006/relationships"><sheets><sheet name="Data" r:id="rId1"/></sheets></workbook>"#,
            ),
            (
                "xl/_rels/workbook.xml.rels",
                br#"<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships"><Relationship Id="rId1" Target="worksheets/sheet1.xml"/><Relationship Id="rId2" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/styles" Target="styles.xml"/></Relationships>"#,
            ),
            (
                "xl/styles.xml",
                br##"<styleSheet xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main"><numFmts><numFmt numFmtId="164" formatCode="#,##0.00&quot; &#8364;&quot;"/><numFmt numFmtId="165" formatCode="# ?/?"/><numFmt numFmtId="166" formatCode=";;;"/><numFmt numFmtId="167" formatCode="#,##0.00&quot; _x20AC_&quot;"/></numFmts><cellXfs count="7"><xf numFmtId="0"/><xf numFmtId="14"/><xf numFmtId="9"/><xf numFmtId="164"/><xf numFmtId="165"/><xf numFmtId="166"/><xf numFmtId="167"/></cellXfs></styleSheet>"##,
            ),
            (
                "xl/worksheets/sheet1.xml",
                br#"<worksheet xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main" xmlns:r="http://schemas.openxmlformats.org/officeDocument/2006/relationships"><sheetData><row r="1"><c r="A1" s="1"><v>46300</v></c><c r="B1" s="2"><v>0.25</v></c><c r="C1" s="3"><v>1234.5</v></c><c r="D1" s="4"><v>1.5</v></c><c r="E1" s="5"><v>5</v></c><c r="F1"><v>42</v></c><c r="G1" s="6"><v>1234.5</v></c><c r="H1"><v>_x0031_</v></c></row></sheetData></worksheet>"#,
            ),
        ]);
        let dir = tempfile::tempdir().expect("tempdir");
        let DocOutcome::Text { text, notes, .. } =
            convert_xlsx(&bytes, dir.path(), &crate::FormulaInput::default())
        else {
            panic!("expected Text outcome for a well-formed xlsx");
        };
        assert_eq!(
            text,
            "Sheet \"Data\":\n  A1: 46300 (10-05-26)\n  B1: 0.25 (25%)\n  C1: 1234.5 (1,234.50 €)\n  D1: 1.5 (1 1/2)\n  E1: 5 (stored number, format not shown)\n  F1: 42\n  G1: 1234.5 (1,234.50 €)\n  H1: 1"
        );
        assert!(notes.is_empty(), "nothing was skipped: {notes:?}");
    }

    #[test]
    fn xlsx_reads_the_1904_date_system() {
        let bytes = zip_fixture(&[
            (
                "xl/workbook.xml",
                br#"<workbook xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main" xmlns:r="http://schemas.openxmlformats.org/officeDocument/2006/relationships"><workbookPr date1904="1"/><sheets><sheet name="Data" r:id="rId1"/></sheets></workbook>"#,
            ),
            (
                "xl/_rels/workbook.xml.rels",
                br#"<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships"><Relationship Id="rId1" Target="worksheets/sheet1.xml"/><Relationship Id="rId2" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/styles" Target="styles.xml"/></Relationships>"#,
            ),
            (
                "xl/styles.xml",
                br#"<styleSheet xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main"><cellXfs count="1"><xf numFmtId="14"/></cellXfs></styleSheet>"#,
            ),
            (
                "xl/worksheets/sheet1.xml",
                br#"<worksheet xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main" xmlns:r="http://schemas.openxmlformats.org/officeDocument/2006/relationships"><sheetData><row r="1"><c r="A1" s="0"><v>0</v></c></row></sheetData></worksheet>"#,
            ),
        ]);
        let dir = tempfile::tempdir().expect("tempdir");
        let DocOutcome::Text { text, .. } =
            convert_xlsx(&bytes, dir.path(), &crate::FormulaInput::default())
        else {
            panic!("expected Text outcome for a well-formed xlsx");
        };
        assert_eq!(text, "Sheet \"Data\":\n  A1: 0 (01-01-04)");
    }

    /// A cell shows the format its style gives it: a cell format declaring none of its own shows
    /// the one its base style holds, while a format applying its own declaration keeps it, even
    /// `General`. An unreadable base style, an `xfId` that does not parse or one past the
    /// base-style list leaves the format unknown. A cell with no `s` shows its row's default
    /// style — only when the row marks it custom — else its column's; a row or column giving
    /// none leaves the stored number.
    #[test]
    fn xlsx_inherits_a_cell_format_from_its_base_style_or_its_row_or_column() {
        let base_styles: &[u8] = br#"<styleSheet xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main"><cellStyleXfs count="4"><xf numFmtId="0"/><xf numFmtId="14"/><xf numFmtId="9"/><xf numFmtId="bad"/></cellStyleXfs><cellXfs count="9"><xf numFmtId="0"/><xf numFmtId="0" xfId="1"/><xf numFmtId="0" xfId="2" applyNumberFormat="0"><alignment horizontal="center"/></xf><xf numFmtId="0" xfId="1" applyNumberFormat="1"/><xf numFmtId="0" xfId="3"/><xf numFmtId="0" xfId="9"/><xf numFmtId="14" xfId="bad"/><xf numFmtId="0" xfId="bad"/><xf numFmtId="0" xfId="bad" applyNumberFormat="1"/></cellXfs></styleSheet>"#;
        let default_styles: &[u8] = br#"<styleSheet xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main"><cellXfs count="3"><xf numFmtId="0"/><xf numFmtId="14"/><xf numFmtId="9"/></cellXfs></styleSheet>"#;
        let cases = [
            (
                "a cell format inheriting from its base style",
                base_styles,
                br#"<worksheet xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main" xmlns:r="http://schemas.openxmlformats.org/officeDocument/2006/relationships"><sheetData><row r="1"><c r="A1" s="0"><v>45000</v></c><c r="B1" s="1"><v>45000</v></c><c r="C1" s="2"><v>0.25</v></c><c r="D1" s="3"><v>45000</v></c><c r="E1" s="4"><v>45000</v></c><c r="F1" s="5"><v>45000</v></c><c r="G1" s="6"><v>45000</v></c><c r="H1" s="7"><v>45000</v></c><c r="I1" s="8"><v>45000</v></c></row></sheetData></worksheet>"#.as_slice(),
                "Sheet \"Data\":\n  A1: 45000\n  B1: 45000 (03-15-23)\n  C1: 0.25 (25%)\n  D1: 45000\n  \
                 E1: 45000 (stored number, format not shown)\n  \
                 F1: 45000 (stored number, format not shown)\n  G1: 45000 (03-15-23)\n  \
                 H1: 45000 (stored number, format not shown)\n  I1: 45000",
            ),
            (
                "a row's or column's default cell style",
                default_styles,
                br#"<worksheet xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main" xmlns:r="http://schemas.openxmlformats.org/officeDocument/2006/relationships"><cols><col min="2" max="2" style="2"/><col min="4" max="4" style="1"/></cols><sheetData><row r="1" s="1" customFormat="1"><c r="A1"><v>45000</v></c><c r="B1"><v>45000</v></c><c r="C1" s="0"><v>45000</v></c></row><row r="2"><c r="A2"><v>45000</v></c><c><v>0.25</v></c><c r="D2"><v>45000</v></c></row><row r="3" s="1"><c r="A3"><v>45000</v></c></row><row r="4" customFormat="1"><c r="B4"><v>45000</v></c></row></sheetData></worksheet>"#.as_slice(),
                "Sheet \"Data\":\n  A1: 45000 (03-15-23)\n  B1: 45000 (03-15-23)\n  C1: 45000\n  A2: 45000\n  B2: 0.25 (25%)\n  D2: 45000 (03-15-23)\n  A3: 45000\n  B4: 45000",
            ),
            (
                "overlapping column styles keep the last stated",
                default_styles,
                br#"<worksheet xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main" xmlns:r="http://schemas.openxmlformats.org/officeDocument/2006/relationships"><cols><col min="2" max="5" style="2"/><col min="4" max="6" style="1"/></cols><sheetData><row r="1"><c r="A1"><v>45000</v></c><c r="B1"><v>0.25</v></c><c r="D1"><v>45000</v></c><c r="F1"><v>45000</v></c><c r="G1"><v>45000</v></c></row></sheetData></worksheet>"#.as_slice(),
                "Sheet \"Data\":\n  A1: 45000\n  B1: 0.25 (25%)\n  D1: 45000 (03-15-23)\n  F1: 45000 (03-15-23)\n  G1: 45000",
            ),
        ];
        for (label, styles, sheet, expected_text) in cases {
            let bytes = zip_fixture(&[
                (
                    "xl/workbook.xml",
                    br#"<workbook xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main" xmlns:r="http://schemas.openxmlformats.org/officeDocument/2006/relationships"><sheets><sheet name="Data" r:id="rId1"/></sheets></workbook>"#,
                ),
                (
                    "xl/_rels/workbook.xml.rels",
                    br#"<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships"><Relationship Id="rId1" Target="worksheets/sheet1.xml"/><Relationship Id="rId2" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/styles" Target="styles.xml"/></Relationships>"#,
                ),
                ("xl/styles.xml", styles),
                ("xl/worksheets/sheet1.xml", sheet),
            ]);
            let dir = tempfile::tempdir().expect("tempdir");
            let DocOutcome::Text { text, notes, .. } =
                convert_xlsx(&bytes, dir.path(), &crate::FormulaInput::default())
            else {
                panic!("expected Text outcome for a well-formed xlsx: {label}");
            };
            assert_eq!(text, expected_text, "{label}");
            assert!(notes.is_empty(), "nothing was skipped ({label}): {notes:?}");
        }
    }

    /// A styles part the workbook declares and this reader gets no format table out of — a
    /// mismatched end tag, a part that is no stylesheet at all, or one the package does not carry
    /// — costs every cell its format: the loss is said out loud and a cell naming a format reads
    /// as its stored text.
    #[test]
    fn xlsx_reports_styles_it_cannot_read() {
        // Each part with the note it raises: a part that is not readable XML is named with its
        // part and fault, and one that is missing or is no stylesheet keeps the formats-lost note.
        let styles_cut = part_cut_note("xl/styles.xml");
        let part_malformed = note(
            "part_malformed",
            &[
                ("name", "xl/styles.xml"),
                (
                    "reason",
                    "ill-formed document: expected `</cellXfs>`, but `</styleSheet>` was found",
                ),
            ],
        );
        for (styles, expected) in [
            (
                Some(b"<styleSheet xmlns=\"http://schemas.openxmlformats.org/spreadsheetml/2006/main\"><cellXfs></styleSheet>".as_slice()),
                part_malformed.as_str(),
            ),
            (
                Some(b"<html><head><title>404</title></head><body>Not Found</body></html>".as_slice()),
                mark("xlsx_note_styles"),
            ),
            // Truncated at an element boundary, where the events simply end: the cut is named with
            // the part rather than the formats being called unreadable.
            (
                Some(b"<styleSheet xmlns=\"http://schemas.openxmlformats.org/spreadsheetml/2006/main\"><cellXfs>".as_slice()),
                styles_cut.as_str(),
            ),
            (None, mark("xlsx_note_styles")),
        ] {
            let mut parts: Vec<(&str, &[u8])> = vec![
                (
                    "xl/workbook.xml",
                    br#"<workbook xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main" xmlns:r="http://schemas.openxmlformats.org/officeDocument/2006/relationships"><sheets><sheet name="Data" r:id="rId1"/></sheets></workbook>"#,
                ),
                (
                    "xl/_rels/workbook.xml.rels",
                    br#"<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships"><Relationship Id="rId1" Target="worksheets/sheet1.xml"/><Relationship Id="rId2" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/styles" Target="styles.xml"/></Relationships>"#,
                ),
                (
                    "xl/worksheets/sheet1.xml",
                    br#"<worksheet xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main" xmlns:r="http://schemas.openxmlformats.org/officeDocument/2006/relationships"><sheetData><row r="1"><c r="A1" s="3"><v>1234.5</v></c></row></sheetData></worksheet>"#,
                ),
            ];
            if let Some(styles) = styles {
                parts.push(("xl/styles.xml", styles));
            }
            let bytes = zip_fixture(&parts);
            let dir = tempfile::tempdir().expect("tempdir");
            let DocOutcome::Text { text, notes, .. } =
                convert_xlsx(&bytes, dir.path(), &crate::FormulaInput::default())
            else {
                panic!("expected Text outcome for a readable workbook");
            };
            assert_eq!(
                text,
                "Sheet \"Data\":\n  A1: 1234.5 (stored number, format not shown)"
            );
            assert_eq!(notes, [expected]);
        }
    }

    /// A stylesheet declaring a format but no cell format to name it from — a `numFmt`, a
    /// base-style list, or a `cellXfs` holding no entry — is one this reader cannot derive any
    /// cell's format from: every cell comes back as the number it stores, marked, and the loss is
    /// said. A stylesheet declaring nothing, like `<styleSheet/>`, loses nothing. An `s` that is
    /// not even a number, or one the empty table does not hold, marks the stored value as stored
    /// even there. An entry the package left empty declares nothing and has no loss to report,
    /// while a part whose bytes are not a document is a loss and is reported as one.
    #[test]
    fn xlsx_reads_a_stylesheet_declaring_no_cell_format() {
        let workbook: &[u8] =
            br#"<workbook xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main" xmlns:r="http://schemas.openxmlformats.org/officeDocument/2006/relationships"><sheets><sheet name="Data" r:id="rId1"/></sheets></workbook>"#;
        let styles_rels: &[u8] = br#"<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships"><Relationship Id="rId1" Target="worksheets/sheet1.xml"/><Relationship Id="rId2" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/styles" Target="styles.xml"/></Relationships>"#;
        let comments_rels: &[u8] = br#"<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships"><Relationship Id="rId1" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/comments" Target="../comments1.xml"/></Relationships>"#;
        let cells: &[u8] =
            br#"<worksheet xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main" xmlns:r="http://schemas.openxmlformats.org/officeDocument/2006/relationships"><sheetData><row r="1"><c r="A1"><v>1234.5</v></c><c r="B1" s="99999999999999999999"><v>1234.5</v></c><c r="C1" s="0"><v>46300</v></c><c r="D1" s="3"><v>46300</v></c></row></sheetData></worksheet>"#;
        let inline: &[u8] =
            br#"<worksheet xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main" xmlns:r="http://schemas.openxmlformats.org/officeDocument/2006/relationships"><sheetData><row r="1"><c r="A1" t="inlineStr"><is><t>x</t></is></c></row></sheetData></worksheet>"#;
        let stored: &str = "Sheet \"Data\":\n  A1: 1234.5 (stored number, format not shown)\n  \
             B1: 1234.5 (stored number, format not shown)\n  \
             C1: 46300 (stored number, format not shown)\n  \
             D1: 46300 (stored number, format not shown)";
        let inline_text = "Sheet \"Data\":\n  A1: x";
        // label, styles part, workbook relationships, comments part, sheet rels, expected text.
        for (label, styles, rels, comments, sheet_rels, sheet, expected_text, expected_notes) in [
            (
                "a stylesheet declaring nothing",
                b"<styleSheet xmlns=\"http://schemas.openxmlformats.org/spreadsheetml/2006/main\"/>".as_slice(),
                styles_rels, b"".as_slice(), b"".as_slice(),
                cells,
                "Sheet \"Data\":\n  A1: 1234.5\n  \
                 B1: 1234.5 (stored number, format not shown)\n  C1: 46300\n  \
                 D1: 46300 (stored number, format not shown)",
                &[][..],
            ),
            (
                "a cell-format list holding no entry",
                b"<styleSheet xmlns=\"http://schemas.openxmlformats.org/spreadsheetml/2006/main\"><cellXfs/></styleSheet>".as_slice(),
                styles_rels, b"".as_slice(), b"".as_slice(),
                cells,
                stored,
                &[mark("xlsx_note_styles")][..],
            ),
            (
                "a number format with no code",
                br#"<styleSheet xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main"><numFmts><numFmt numFmtId="14"/></numFmts></styleSheet>"#.as_slice(),
                styles_rels, b"".as_slice(), b"".as_slice(),
                cells,
                stored,
                &[mark("xlsx_note_styles")][..],
            ),
            (
                "a number format whose code names no cell format",
                br#"<styleSheet xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main"><numFmts><numFmt numFmtId="14" formatCode="yyyy-mm-dd"/></numFmts></styleSheet>"#.as_slice(),
                styles_rels, b"".as_slice(), b"".as_slice(),
                cells,
                stored,
                &[mark("xlsx_note_styles")][..],
            ),
            (
                "entries the package left empty",
                b"".as_slice(), b"".as_slice(), b"".as_slice(), b"".as_slice(),
                inline,
                inline_text,
                &[][..],
            ),
            (
                "entries holding nothing but a byte-order mark",
                b"\xEF\xBB\xBF".as_slice(),
                b"\xEF\xBB\xBF".as_slice(),
                b"\xEF\xBB\xBF".as_slice(),
                b"\xEF\xBB\xBF".as_slice(),
                inline,
                inline_text,
                &[][..],
            ),
            (
                "entries holding an error page",
                b"Not Found".as_slice(), b"Not Found".as_slice(), b"Not Found".as_slice(),
                comments_rels,
                inline,
                inline_text,
                &[
                    mark("xlsx_note_rels"),
                    mark("xlsx_note_styles"),
                    "sheet \"Data\": its comments could not be read",
                ][..],
            ),
        ] {
            let bytes = zip_fixture(&[
                ("xl/workbook.xml", workbook),
                ("xl/_rels/workbook.xml.rels", rels),
                ("xl/styles.xml", styles),
                ("xl/worksheets/sheet1.xml", sheet),
                ("xl/worksheets/_rels/sheet1.xml.rels", sheet_rels),
                ("xl/comments1.xml", comments),
            ]);
            let dir = tempfile::tempdir().expect("tempdir");
            let DocOutcome::Text { text, notes, .. } = convert_xlsx(&bytes, dir.path(), &crate::FormulaInput::default()) else {
                panic!("expected Text outcome for a readable workbook: {label}");
            };
            assert_eq!(text, expected_text, "{label}");
            assert_eq!(notes, expected_notes, "{label}");
        }
    }

    /// A cell naming a format the workbook's table does not hold — an index past its `cellXfs`,
    /// an entry whose declaration does not parse, an entry inheriting from a base style that does
    /// not parse either, a row or column naming an unreadable `s` — shows its stored value
    /// marked. A formula cell shows the engine's own display under the computed-stored mark,
    /// because the file states no value for it; a cell showing only its formula has no value to
    /// mark.
    #[test]
    fn xlsx_marks_a_cell_whose_format_the_table_does_not_hold() {
        let bytes = zip_fixture(&[
            (
                "xl/workbook.xml",
                br#"<workbook xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main" xmlns:r="http://schemas.openxmlformats.org/officeDocument/2006/relationships"><sheets><sheet name="Data" r:id="rId1"/></sheets></workbook>"#,
            ),
            (
                "xl/_rels/workbook.xml.rels",
                br#"<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships"><Relationship Id="rId1" Target="worksheets/sheet1.xml"/><Relationship Id="rId2" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/styles" Target="styles.xml"/></Relationships>"#,
            ),
            (
                "xl/styles.xml",
                br#"<styleSheet xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main"><cellStyleXfs count="1"><xf numFmtId="14"/></cellStyleXfs><cellXfs count="3"><xf numFmtId="0"/><xf numFmtId="14abc"/><xf numFmtId="0" xfId="bad"/></cellXfs></styleSheet>"#,
            ),
            (
                "xl/worksheets/sheet1.xml",
                br#"<worksheet xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main" xmlns:r="http://schemas.openxmlformats.org/officeDocument/2006/relationships"><cols><col min="3" max="3" style="oops"/></cols><sheetData><row r="1"><c r="A1" s="0"><v>1234.5</v></c><c r="B1" s="3"><v>1234.5</v></c><c r="C1" s="9"><f>SUM(A1)</f></c><c r="D1" s="99999999999999999999"><v>1234.5</v></c><c r="E1" s="1"><v>1234.5</v></c></row><row r="2" s="abc" customFormat="1"><c r="A2"><v>1234.5</v></c><c r="B2"><v>1234.5</v></c></row><row r="3"><c r="A3" s="2"><v>45000</v></c><c r="C3"><v>45000</v></c><c r="D3"><v>45000</v></c></row></sheetData></worksheet>"#,
            ),
        ]);
        let dir = tempfile::tempdir().expect("tempdir");
        let DocOutcome::Text { text, notes, .. } =
            convert_xlsx(&bytes, dir.path(), &crate::FormulaInput::default())
        else {
            panic!("expected Text outcome for a well-formed xlsx");
        };
        assert_eq!(
            text,
            "Sheet \"Data\":\n  A1: 1234.5\n  B1: 1234.5 (stored number, format not shown)\n  \
             C1: 1234.5 (=SUM(A1)) (computed number, format not shown) (computed)\n  \
             D1: 1234.5 (stored number, format not shown)\n  \
             E1: 1234.5 (stored number, format not shown)\n  \
             A2: 1234.5 (stored number, format not shown)\n  \
             B2: 1234.5 (stored number, format not shown)\n  \
             A3: 45000 (stored number, format not shown)\n  \
             C3: 45000 (stored number, format not shown)\n  D3: 45000"
        );
        assert!(notes.is_empty(), "nothing was skipped: {notes:?}");
    }

    /// A number the engine computed under a format this reader cannot reproduce is the engine's
    /// own General display under the computed-stored mark, never the stored-value mark: the file
    /// states no value for the cell, so a line claiming one would be a lie.
    #[test]
    fn xlsx_marks_a_computed_number_whose_format_it_cannot_reproduce_as_computed() {
        let bytes = zip_fixture(&[
            (
                "xl/workbook.xml",
                br#"<workbook xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main" xmlns:r="http://schemas.openxmlformats.org/officeDocument/2006/relationships"><sheets><sheet name="Data" r:id="rId1"/></sheets></workbook>"#,
            ),
            (
                "xl/_rels/workbook.xml.rels",
                br#"<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships"><Relationship Id="rId1" Target="worksheets/sheet1.xml"/><Relationship Id="rId2" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/styles" Target="styles.xml"/></Relationships>"#,
            ),
            (
                "xl/styles.xml",
                br#"<styleSheet xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main"><numFmts><numFmt numFmtId="164" formatCode="0.00 @"/></numFmts><cellXfs count="2"><xf numFmtId="0"/><xf numFmtId="164"/></cellXfs></styleSheet>"#,
            ),
            (
                "xl/worksheets/sheet1.xml",
                br#"<worksheet xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main" xmlns:r="http://schemas.openxmlformats.org/officeDocument/2006/relationships"><sheetData><row r="1"><c r="A1" s="1"><f>1+1</f></c></row></sheetData></worksheet>"#,
            ),
        ]);
        let dir = tempfile::tempdir().expect("tempdir");
        let DocOutcome::Text { text, notes, .. } =
            convert_xlsx(&bytes, dir.path(), &crate::FormulaInput::default())
        else {
            panic!("expected Text outcome for a well-formed xlsx");
        };
        assert_eq!(
            text,
            "Sheet \"Data\":\n  A1: 2 (=1+1) (computed number, format not shown) (computed)"
        );
        assert!(
            !text.contains("stored number"),
            "a computed value is not the file's stored one: {text}"
        );
        assert!(notes.is_empty(), "nothing was skipped: {notes:?}");
    }

    #[test]
    fn xlsx_marks_hidden_sheets_rows_and_columns() {
        let bytes = zip_fixture(&[
            (
                "xl/workbook.xml",
                br#"<workbook xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main" xmlns:r="http://schemas.openxmlformats.org/officeDocument/2006/relationships"><sheets><sheet name="Data" r:id="rId1"/><sheet name="Hidden" state="hidden" r:id="rId2"/><sheet name="Secret" state="VERYHIDDEN" r:id="rId3"/></sheets></workbook>"#,
            ),
            (
                "xl/_rels/workbook.xml.rels",
                br#"<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships"><Relationship Id="rId1" Target="worksheets/sheet1.xml"/><Relationship Id="rId2" Target="worksheets/sheet2.xml"/><Relationship Id="rId3" Target="worksheets/sheet3.xml"/></Relationships>"#,
            ),
            (
                "xl/worksheets/sheet1.xml",
                br#"<worksheet xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main" xmlns:r="http://schemas.openxmlformats.org/officeDocument/2006/relationships"><cols><col min="3" max="5" hidden="1"/><col min="7" hidden="1"/></cols><sheetData><row r="1"><c r="A1"><v>1</v></c></row><row r="5" hidden="1"><c r="A5"><v>5</v></c></row><row r="12" hidden="1"/><row r="13" hidden="true"/><row r="14" hidden="1"/></sheetData></worksheet>"#,
            ),
            (
                "xl/worksheets/sheet2.xml",
                b"<worksheet xmlns=\"http://schemas.openxmlformats.org/spreadsheetml/2006/main\"><sheetData/></worksheet>",
            ),
            (
                "xl/worksheets/sheet3.xml",
                b"<worksheet xmlns=\"http://schemas.openxmlformats.org/spreadsheetml/2006/main\"><sheetData/></worksheet>",
            ),
        ]);
        let dir = tempfile::tempdir().expect("tempdir");
        let DocOutcome::Text { text, .. } =
            convert_xlsx(&bytes, dir.path(), &crate::FormulaInput::default())
        else {
            panic!("expected Text outcome for a well-formed xlsx");
        };
        assert_eq!(
            text,
            "Sheet \"Data\":\n  (hidden rows: 5, 12-14)\n  (hidden columns: C:E, G)\n  A1: 1\n  A5: 5\n\nSheet \"Hidden\" (hidden): (no values)\n\nSheet \"Secret\" (very hidden): (no values)"
        );
    }

    #[test]
    fn hidden_rows_and_columns_past_the_bound_count_entries() {
        let max = vocabulary().limits.xlsx_hidden_lines_max;
        let last = max.saturating_add(1);
        let mut sheet = format!(
            "<worksheet xmlns=\"http://schemas.openxmlformats.org/spreadsheetml/2006/main\"><cols><col min=\"1\" max=\"{last}\" hidden=\"1\"/><col min=\"{last}\" hidden=\"1\"/></cols><sheetData>"
        );
        for row in 1..=last {
            let _ = write!(sheet, "<row r=\"{row}\" hidden=\"1\"/>");
        }
        let _ = write!(
            sheet,
            "<row r=\"{last}\" hidden=\"1\"/></sheetData></worksheet>"
        );
        let (text, notes) = read_sheet(sheet.as_bytes());
        assert_eq!(
            text,
            format!(
                "Sheet \"Data\":\n  (hidden rows: 1-{max})\n  (hidden columns: A:{})",
                column_letters(max.saturating_sub(1))
            )
        );
        assert_eq!(
            notes,
            [
                format!(
                    "sheet \"Data\": 2 hidden row(s) left out: the sheet hides more than the {max} this reading states"
                ),
                format!(
                    "sheet \"Data\": 1 hidden column(s) left out: the sheet hides more than the {max} this reading states"
                ),
            ]
        );
    }

    /// A `<cols>` section written after the sheet's data reaches no cell of it — the columns are
    /// settled when a cell first asks — so it is counted and said. A `<col>` whose `min` cannot
    /// be placed is applied to no column, one whose `max` does not read still hides or styles the
    /// column it starts at: the two are counted apart.
    #[test]
    fn xlsx_reports_late_and_unplaceable_column_definitions() {
        let bytes = zip_fixture(&[
            (
                "xl/workbook.xml",
                br#"<workbook xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main" xmlns:r="http://schemas.openxmlformats.org/officeDocument/2006/relationships"><sheets><sheet name="Data" r:id="rId1"/></sheets></workbook>"#,
            ),
            (
                "xl/_rels/workbook.xml.rels",
                br#"<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships"><Relationship Id="rId1" Target="worksheets/sheet1.xml"/></Relationships>"#,
            ),
            (
                "xl/worksheets/sheet1.xml",
                br#"<worksheet xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main" xmlns:r="http://schemas.openxmlformats.org/officeDocument/2006/relationships"><cols><col min="abc" hidden="1"/><col min="16385" hidden="1"/><col min="2" max="zz" style="1"/><col min="3" max="3" hidden="1"/></cols><sheetData><row r="1"><c r="A1"><v>1</v></c></row></sheetData><cols><col min="4" max="5" hidden="1"/></cols></worksheet>"#,
            ),
        ]);
        let dir = tempfile::tempdir().expect("tempdir");
        let DocOutcome::Text { text, notes, .. } =
            convert_xlsx(&bytes, dir.path(), &crate::FormulaInput::default())
        else {
            panic!("expected Text outcome for a well-formed xlsx");
        };
        assert_eq!(text, "Sheet \"Data\":\n  (hidden columns: C)\n  A1: 1");
        assert_eq!(
            notes,
            [
                "sheet \"Data\": 1 column definition(s) left out: the sheet writes them after \
                 its data, where they reach no cell of it",
                "sheet \"Data\": 2 column definition(s) left out: the columns they hide or \
                 style are not ones this reader can place",
                "sheet \"Data\": 1 column definition(s) cover a range whose end this reader \
                 cannot place, so only the column each one starts at is hidden or styled"
            ]
        );
    }

    /// A merge marks its top-left cell with the range, and a covered cell that kept its own value
    /// with the range holding it; a covered cell with no value emits nothing, and a merge over
    /// one cell is no loss. A merge whose `ref` is missing or unmarkable is counted and reported
    /// rather than dropped in silence, while the rest of the sheet still renders.
    #[test]
    fn xlsx_marks_merged_ranges() {
        let cases = [
            (
                "ranges a cell's marks can be read from",
                br#"<worksheet xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main" xmlns:r="http://schemas.openxmlformats.org/officeDocument/2006/relationships"><sheetData><row r="1"><c r="A1" t="inlineStr"><is><t>Title</t></is></c><c r="B1" t="inlineStr"><is><t>extra</t></is></c></row><row r="3"><c r="A3" t="inlineStr"><is><t>kept</t></is></c></row></sheetData><mergeCells count="3"><mergeCell ref="A1:C1"/><mergeCell ref="A3:B3"/><mergeCell ref="D4"/></mergeCells></worksheet>"#.as_slice(),
                "Sheet \"Data\":\n  A1: Title (merged A1:C1)\n  B1: extra (in merged range A1:C1)\n  A3: kept (merged A3:B3)",
                &[][..],
            ),
            (
                "ranges this reader cannot mark",
                br#"<worksheet xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main" xmlns:r="http://schemas.openxmlformats.org/officeDocument/2006/relationships"><sheetData><row r="1"><c r="A1"><v>1</v></c></row></sheetData><mergeCells count="3"><mergeCell ref="A1:B1"/><mergeCell ref="C3:A1"/><mergeCell/></mergeCells></worksheet>"#.as_slice(),
                "Sheet \"Data\":\n  A1: 1 (merged A1:B1)",
                &["sheet \"Data\": 2 merged range(s) left out: the cell range they name is not one this reader can mark"][..],
            ),
        ];
        for (label, sheet, expected_text, expected_notes) in cases {
            let bytes = zip_fixture(&[
                (
                    "xl/workbook.xml",
                    br#"<workbook xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main" xmlns:r="http://schemas.openxmlformats.org/officeDocument/2006/relationships"><sheets><sheet name="Data" r:id="rId1"/></sheets></workbook>"#,
                ),
                (
                    "xl/_rels/workbook.xml.rels",
                    br#"<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships"><Relationship Id="rId1" Target="worksheets/sheet1.xml"/></Relationships>"#,
                ),
                ("xl/worksheets/sheet1.xml", sheet),
            ]);
            let dir = tempfile::tempdir().expect("tempdir");
            let DocOutcome::Text { text, notes, .. } =
                convert_xlsx(&bytes, dir.path(), &crate::FormulaInput::default())
            else {
                panic!("expected Text outcome for a well-formed xlsx: {label}");
            };
            assert_eq!(text, expected_text, "{label}");
            assert_eq!(notes, expected_notes, "{label}");
        }
    }

    /// A sheet declaring far more merged ranges than any real book pays for the
    /// marks past the reader's budget and says so, rather than stalling the
    /// conversion that every reader shares.
    #[test]
    fn xlsx_reports_range_marks_it_could_not_afford() {
        let mut sheet = String::from(
            "<worksheet xmlns=\"http://schemas.openxmlformats.org/spreadsheetml/2006/main\"><sheetData>",
        );
        for row in 1..=4_096u32 {
            let _ = write!(sheet, "<row r=\"{row}\"><c r=\"A{row}\"><v>1</v></c></row>");
        }
        sheet.push_str("</sheetData><mergeCells count=\"8192\">");
        // Every merge spans every cell's row, so each cell's candidates are the
        // whole list and the budget is spent before the cells are through.
        for _ in 0..8_192u32 {
            sheet.push_str("<mergeCell ref=\"A1:B1048576\"/>");
        }
        sheet.push_str("</mergeCells></worksheet>");
        let bytes = zip_fixture(&[
            (
                "xl/workbook.xml",
                br#"<workbook xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main" xmlns:r="http://schemas.openxmlformats.org/officeDocument/2006/relationships"><sheets><sheet name="Data" r:id="rId1"/></sheets></workbook>"#,
            ),
            (
                "xl/_rels/workbook.xml.rels",
                br#"<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships"><Relationship Id="rId1" Target="worksheets/sheet1.xml"/></Relationships>"#,
            ),
            ("xl/worksheets/sheet1.xml", sheet.as_bytes()),
        ]);
        let dir = tempfile::tempdir().expect("tempdir");
        let DocOutcome::Text { text, notes, .. } =
            convert_xlsx(&bytes, dir.path(), &crate::FormulaInput::default())
        else {
            panic!("expected Text outcome for a well-formed xlsx");
        };
        // The cells before the budget still carry their mark.
        assert!(text.contains("A1: 1 (merged A1:B1048576)"), "{text}");
        assert!(
            notes
                .iter()
                .any(|note| note.contains("later merged ranges and links left out")),
            "the dropped marks are reported: {notes:?}"
        );
    }

    /// A legacy `comments.xml` comment follows the sheet's cells, its author resolved through the
    /// part's `authorId` index and its rich text flattened to one line — while an `authorId` the
    /// authors list does not hold names an author in the file but not in this answer.
    #[test]
    fn xlsx_reads_a_legacy_cell_comment_with_its_author() {
        let bytes = zip_fixture(&[
            (
                "xl/workbook.xml",
                br#"<workbook xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main" xmlns:r="http://schemas.openxmlformats.org/officeDocument/2006/relationships"><sheets><sheet name="Data" r:id="rId1"/></sheets></workbook>"#,
            ),
            (
                "xl/_rels/workbook.xml.rels",
                br#"<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships"><Relationship Id="rId1" Target="worksheets/sheet1.xml"/></Relationships>"#,
            ),
            (
                "xl/worksheets/sheet1.xml",
                br#"<worksheet xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main" xmlns:r="http://schemas.openxmlformats.org/officeDocument/2006/relationships"><sheetData><row r="1"><c r="A1"><v>1</v></c><c r="B1"><v>2</v></c></row></sheetData></worksheet>"#,
            ),
            (
                "xl/worksheets/_rels/sheet1.xml.rels",
                br#"<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships"><Relationship Id="rId1" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/comments" Target="../comments1.xml"/></Relationships>"#,
            ),
            (
                "xl/comments1.xml",
                br#"<comments><authors><author>Ivan_x0020_Petrov</author></authors><commentList><comment ref="A1" authorId="0"><text><r><t>check</t></r><r><t> this</t></r></text></comment><comment ref="B1" authorId="7"><text>no such author</text></comment><comment ref="A1" authorId="0"><text>see _x0041_1</text></comment></commentList></comments>"#,
            ),
        ]);
        let dir = tempfile::tempdir().expect("tempdir");
        let DocOutcome::Text { text, notes, .. } =
            convert_xlsx(&bytes, dir.path(), &crate::FormulaInput::default())
        else {
            panic!("expected Text outcome for a well-formed xlsx");
        };
        // A comment's author and text are printed as the characters the part states, its escapes
        // undone: `Ivan_x0020_Petrov` is the author's name and `_x0041_1` is the cell A1.
        assert_eq!(
            text,
            "Sheet \"Data\":\n  A1: 1\n  B1: 2\n  \
             A1 comment (Ivan Petrov): check this\n  A1 comment (Ivan Petrov): see A1\n  \
             B1 comment: no such author"
        );
        assert_eq!(
            notes,
            ["sheet \"Data\": 1 comment author(s) could not be resolved"]
        );
    }

    /// A comment's author is read with the format's escape undone before it is folded to one line, so
    /// a break its spelling holds becomes the two characters `\n` inside the line rather than a real
    /// break there — the same rule every other name in a reading follows.
    #[test]
    fn a_comment_author_spelling_a_break_is_folded_after_the_escape_is_undone() {
        let bytes = zip_fixture(&[
            (
                "xl/workbook.xml",
                br#"<workbook xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main" xmlns:r="http://schemas.openxmlformats.org/officeDocument/2006/relationships"><sheets><sheet name="Data" r:id="rId1"/></sheets></workbook>"#,
            ),
            (
                "xl/_rels/workbook.xml.rels",
                br#"<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships"><Relationship Id="rId1" Target="worksheets/sheet1.xml"/></Relationships>"#,
            ),
            (
                "xl/worksheets/sheet1.xml",
                br#"<worksheet xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main" xmlns:r="http://schemas.openxmlformats.org/officeDocument/2006/relationships"><sheetData><row r="1"><c r="A1"><v>1</v></c><c r="B1"><v>2</v></c></row></sheetData></worksheet>"#,
            ),
            (
                "xl/worksheets/_rels/sheet1.xml.rels",
                br#"<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships"><Relationship Id="rId1" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/comments" Target="../comments1.xml"/></Relationships>"#,
            ),
            (
                "xl/comments1.xml",
                br#"<comments><authors><author>Legacy_x000A_Author</author></authors><commentList><comment ref="A1" authorId="0"><text>one</text></comment><comment ref="B1" authorId="0"><text>two</text></comment></commentList></comments>"#,
            ),
        ]);
        let dir = tempfile::tempdir().expect("tempdir");
        let DocOutcome::Text { text, .. } =
            convert_xlsx(&bytes, dir.path(), &crate::FormulaInput::default())
        else {
            panic!("expected Text outcome for a well-formed xlsx");
        };
        assert_eq!(
            text,
            "Sheet \"Data\":\n  A1: 1\n  B1: 2\n  A1 comment (Legacy\\nAuthor): one\n  \
             B1 comment (Legacy\\nAuthor): two"
        );
    }

    /// A threaded discussion comes back whole, each entry named through the workbook's persons
    /// part. The stub a real workbook keeps in the legacy part — Excel's `[Threaded comment]`
    /// preamble and each entry behind a `Comment:`/`Reply:` lead — is not repeated, while a
    /// legacy comment of its own keeps its line, and a cell with no thread keeps its legacy one.
    #[test]
    fn xlsx_reads_a_thread_without_repeating_its_legacy_stub() {
        let bytes = zip_fixture(&[
            (
                "xl/workbook.xml",
                br#"<workbook xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main" xmlns:r="http://schemas.openxmlformats.org/officeDocument/2006/relationships"><sheets><sheet name="Data" r:id="rId1"/></sheets></workbook>"#,
            ),
            (
                "xl/_rels/workbook.xml.rels",
                br#"<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships"><Relationship Id="rId1" Target="worksheets/sheet1.xml"/><Relationship Id="rId9" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/person" Target="persons/person.xml"/></Relationships>"#,
            ),
            (
                "xl/worksheets/sheet1.xml",
                br#"<worksheet xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main" xmlns:r="http://schemas.openxmlformats.org/officeDocument/2006/relationships"><sheetData><row r="1"><c r="A1"><v>1</v></c><c r="A2"><v>2</v></c><c r="A3"><v>3</v></c><c r="A4"><v>4</v></c></row></sheetData></worksheet>"#,
            ),
            (
                "xl/worksheets/_rels/sheet1.xml.rels",
                br#"<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships"><Relationship Id="rId1" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/comments" Target="../comments1.xml"/><Relationship Id="rId2" Type="http://schemas.microsoft.com/office/2017/10/relationships/threadedComment" Target="../threadedComments/threadedComment1.xml"/></Relationships>"#,
            ),
            // The legacy part as Excel writes it for a threaded discussion: its preamble, then
            // each entry behind a `Comment:`/`Reply:` lead — the shape the stub is recognized in.
            (
                "xl/comments1.xml",
                br#"<comments><authors><author>Old Author</author></authors><commentList><comment ref="A1" authorId="0"><text>[Threaded comment]

Your version of Excel allows you to read this threaded comment; however, any edits to it will get removed if the file is opened in a newer version of Excel. Learn more: https://go.microsoft.com/fwlink/?linkid=870924

Comment:
threaded wins
Reply:
a reply</text></comment><comment ref="A2" authorId="0"><text>legacy two</text></comment><comment ref="A3" authorId="0"><text>an older note</text></comment><comment ref="A4" authorId="0"><text>wins</text></comment></commentList></comments>"#,
            ),
            (
                "xl/threadedComments/threadedComment1.xml",
                br#"<ThreadedComments><threadedComment ref="A1" personId="{P1}"><text>threaded wins</text></threadedComment><threadedComment ref="A1" personId="{P2}"><text>a reply</text></threadedComment><threadedComment ref="A3"><text>a newer thread</text></threadedComment><threadedComment ref="A4" personId="{P1}"><text>threaded wins</text></threadedComment></ThreadedComments>"#,
            ),
            (
                "xl/persons/person.xml",
                br#"<personList><person id="{P1}" displayName="Ivan Petrov"/><person id="{P2}" displayName="Maria"/></personList>"#,
            ),
        ]);
        let dir = tempfile::tempdir().expect("tempdir");
        let DocOutcome::Text { text, notes, .. } =
            convert_xlsx(&bytes, dir.path(), &crate::FormulaInput::default())
        else {
            panic!("expected Text outcome for a well-formed xlsx");
        };
        assert_eq!(
            text,
            "Sheet \"Data\":\n  A1: 1\n  A2: 2\n  A3: 3\n  A4: 4\n  \
             A1 comment (Ivan Petrov): threaded wins\n  A1 comment (Maria): a reply\n  \
             A2 comment (Old Author): legacy two\n  \
             A3 comment (Old Author): an older note\n  A3 comment: a newer thread\n  \
             A4 comment (Old Author): wins\n  A4 comment (Ivan Petrov): threaded wins"
        );
        // A thread naming no person loses no author, so nothing is said.
        assert!(notes.is_empty(), "nothing was skipped: {notes:?}");
    }

    /// A threaded discussion's replies are delivered under the comment they answer, in thread
    /// order, and name their parent's order among the cell's comments; an entry whose parent id
    /// names none is a root in file order, and the legacy stub is not repeated.
    #[test]
    fn xlsx_marks_threaded_comment_replies_under_their_parents() {
        let bytes = zip_fixture(&[
            (
                "xl/workbook.xml",
                br#"<workbook xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main" xmlns:r="http://schemas.openxmlformats.org/officeDocument/2006/relationships"><sheets><sheet name="Data" r:id="rId1"/></sheets></workbook>"#,
            ),
            (
                "xl/_rels/workbook.xml.rels",
                br#"<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships"><Relationship Id="rId1" Target="worksheets/sheet1.xml"/><Relationship Id="rId9" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/person" Target="persons/person.xml"/></Relationships>"#,
            ),
            (
                "xl/worksheets/sheet1.xml",
                br#"<worksheet xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main" xmlns:r="http://schemas.openxmlformats.org/officeDocument/2006/relationships"><sheetData><row r="1"><c r="A1"><v>1</v></c></row></sheetData></worksheet>"#,
            ),
            (
                "xl/worksheets/_rels/sheet1.xml.rels",
                br#"<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships"><Relationship Id="rId1" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/comments" Target="../comments1.xml"/><Relationship Id="rId2" Type="http://schemas.microsoft.com/office/2017/10/relationships/threadedComment" Target="../threadedComments/threadedComment1.xml"/></Relationships>"#,
            ),
            (
                "xl/comments1.xml",
                br#"<comments><authors><author>Old Author</author></authors><commentList><comment ref="A1" authorId="0"><text>kept note</text></comment><comment ref="A1" authorId="0"><text>[Threaded comment]

Your version of Excel allows you to read this threaded comment; however, any edits to it will get removed if the file is opened in a newer version of Excel. Learn more: https://go.microsoft.com/fwlink/?linkid=870924

Comment:
root text
Reply:
first reply
Reply:
nested reply
Reply:
second reply
Reply:
orphan reply</text></comment></commentList></comments>"#,
            ),
            (
                "xl/threadedComments/threadedComment1.xml",
                br#"<ThreadedComments><threadedComment ref="A1" id="1" personId="{P1}"><text>root text</text></threadedComment><threadedComment ref="A1" id="2" parentId="1" personId="{P2}"><text>first reply</text></threadedComment><threadedComment ref="A1" id="3" parentId="2" personId="{P3}"><text>nested reply</text></threadedComment><threadedComment ref="A1" id="4" parentId="1" personId="{P2}"><text>second reply</text></threadedComment><threadedComment ref="A1" id="5" parentId="missing" personId="{P1}"><text>orphan reply</text></threadedComment></ThreadedComments>"#,
            ),
            (
                "xl/persons/person.xml",
                br#"<personList><person id="{P1}" displayName="Ann"/><person id="{P2}" displayName="Bob"/><person id="{P3}" displayName="Cat"/></personList>"#,
            ),
        ]);
        let dir = tempfile::tempdir().expect("tempdir");
        let DocOutcome::Text { text, notes, .. } =
            convert_xlsx(&bytes, dir.path(), &crate::FormulaInput::default())
        else {
            panic!("expected Text outcome for a well-formed xlsx");
        };
        assert_eq!(
            text,
            "Sheet \"Data\":\n  A1: 1\n  \
             A1 comment (Old Author): kept note\n  \
             A1 comment (Ann): root text\n  \
             A1 reply to comment 2 (Bob): first reply\n  \
             A1 reply to comment 3 (Cat): nested reply\n  \
             A1 reply to comment 2 (Bob): second reply\n  \
             A1 comment (Ann): orphan reply"
        );
        assert!(notes.is_empty(), "nothing was skipped: {notes:?}");
    }

    /// A comment naming an author this reader cannot resolve — a `personId` the person names do
    /// not hold, whether the part is absent, has no person list, or is not declared at all — has
    /// an author in the file but not in this answer, which its sheet says.
    #[test]
    fn xlsx_reports_a_comment_author_it_cannot_resolve() {
        for (declared, persons) in [
            (true, None),
            // An error page in the part's place reads as well-formed XML.
            (
                true,
                Some(
                    b"<html><head><title>404</title></head><body>Not Found</body></html>"
                        .as_slice(),
                ),
            ),
            (false, None),
        ] {
            let rels: &[u8] = if declared {
                br#"<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships"><Relationship Id="rId1" Target="worksheets/sheet1.xml"/><Relationship Id="rId9" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/person" Target="persons/person.xml"/></Relationships>"#
            } else {
                br#"<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships"><Relationship Id="rId1" Target="worksheets/sheet1.xml"/></Relationships>"#
            };
            let mut parts: Vec<(&str, &[u8])> = vec![
                (
                    "xl/workbook.xml",
                    br#"<workbook xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main" xmlns:r="http://schemas.openxmlformats.org/officeDocument/2006/relationships"><sheets><sheet name="Data" r:id="rId1"/></sheets></workbook>"#,
                ),
                ("xl/_rels/workbook.xml.rels", rels),
                (
                    "xl/worksheets/sheet1.xml",
                    br#"<worksheet xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main" xmlns:r="http://schemas.openxmlformats.org/officeDocument/2006/relationships"><sheetData><row r="1"><c r="A1"><v>1</v></c></row></sheetData></worksheet>"#,
                ),
                (
                    "xl/worksheets/_rels/sheet1.xml.rels",
                    br#"<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships"><Relationship Id="rId2" Type="http://schemas.microsoft.com/office/2017/10/relationships/threadedComment" Target="../threadedComments/threadedComment1.xml"/></Relationships>"#,
                ),
                (
                    "xl/threadedComments/threadedComment1.xml",
                    br#"<ThreadedComments><threadedComment ref="A1" personId="{P1}"><text>threaded wins</text></threadedComment></ThreadedComments>"#,
                ),
            ];
            if let Some(persons) = persons {
                parts.push(("xl/persons/person.xml", persons));
            }
            let bytes = zip_fixture(&parts);
            let dir = tempfile::tempdir().expect("tempdir");
            let DocOutcome::Text { text, notes, .. } =
                convert_xlsx(&bytes, dir.path(), &crate::FormulaInput::default())
            else {
                panic!("expected Text outcome for a well-formed xlsx");
            };
            assert_eq!(
                text,
                "Sheet \"Data\":\n  A1: 1\n  A1 comment: threaded wins"
            );
            assert_eq!(
                notes,
                ["sheet \"Data\": 1 comment author(s) could not be resolved"]
            );
        }
    }

    /// A hyperlink marks the cell it covers with the raw target its `r:id`
    /// resolves to (never re-resolved as a part), a target written as `location`
    /// is used as-is, and a link over no valued cell gets its own line.
    #[test]
    fn xlsx_marks_hyperlinks_on_their_cells_and_alone() {
        let bytes = zip_fixture(&[
            (
                "xl/workbook.xml",
                br#"<workbook xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main" xmlns:r="http://schemas.openxmlformats.org/officeDocument/2006/relationships"><sheets><sheet name="Data" r:id="rId1"/></sheets></workbook>"#,
            ),
            (
                "xl/_rels/workbook.xml.rels",
                br#"<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships"><Relationship Id="rId1" Target="worksheets/sheet1.xml"/></Relationships>"#,
            ),
            (
                "xl/worksheets/_rels/sheet1.xml.rels",
                br#"<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships"><Relationship Id="rId1" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/hyperlink" Target="https://example.com/a" TargetMode="External"/></Relationships>"#,
            ),
            (
                "xl/worksheets/sheet1.xml",
                br#"<worksheet xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main" xmlns:r="http://schemas.openxmlformats.org/officeDocument/2006/relationships"><sheetData><row r="1"><c r="A1" t="inlineStr"><is><t>Site</t></is></c><c r="B1"><v>2</v></c><c r="E1" t="inlineStr"><is><t>Report</t></is></c><c r="F1"><v>7</v></c></row></sheetData><hyperlinks><hyperlink ref="A1" r:id="rId1"/><hyperlink ref="C1" location="Sheet2!A1" display="Go"/><hyperlink ref="D2" location="Sheet2!B2"/><hyperlink ref="E1" location="Sheet2!C3" display="&#1054;&#1090;&#1095;&#1105;&#1090;"/><hyperlink ref="F1" location="Sheet2!D4" display="7"/><hyperlink ref="H1" location="_x0053_heet2!E5" display="_x0041_"/></hyperlinks></worksheet>"#,
            ),
        ]);
        let dir = tempfile::tempdir().expect("tempdir");
        let DocOutcome::Text { text, notes, .. } =
            convert_xlsx(&bytes, dir.path(), &crate::FormulaInput::default())
        else {
            panic!("expected Text outcome for a well-formed xlsx");
        };
        // A caption is named in front of the target where it is not what the cell's
        // own value already says (E1), and left out where it is (F1). A link no cell
        // line covers — one over empty cells — follows every cell line.
        assert_eq!(
            text,
            "Sheet \"Data\":\n  A1: Site (link external: https://example.com/a)\n  B1: 2\n  \
             E1: Report (link location: Отчёт -> Sheet2!C3)\n  F1: 7 (link location: Sheet2!D4)\n  \
             C1: Go (link location: Sheet2!A1)\n  D2: (link location: Sheet2!B2)\n  \
             H1: A (link location: Sheet2!E5)"
        );
        assert!(notes.is_empty(), "nothing was skipped: {notes:?}");
    }

    /// A sheet's pane, worksheet filter and table filter stand before its cells, its links name
    /// where they go and their tooltips follow them, and a table filter reads the table part its
    /// relationship names.
    #[test]
    fn xlsx_states_panes_filters_table_filters_and_link_kinds() {
        let bytes = zip_fixture(&[
            ("xl/workbook.xml", WORKBOOK),
            ("xl/_rels/workbook.xml.rels", WORKBOOK_RELS),
            (
                "xl/worksheets/sheet1.xml",
                br##"<worksheet xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main" xmlns:r="http://schemas.openxmlformats.org/officeDocument/2006/relationships"><sheetViews><sheetView><pane xSplit="1" ySplit="1" state="frozen"/></sheetView></sheetViews><sheetData><row r="1"><c r="A1" t="inlineStr"><is><t>Link</t></is></c></row></sheetData><autoFilter ref="B1:C5"><filterColumn colId="0"><filters><filter val="x"/></filters></filterColumn></autoFilter><hyperlinks><hyperlink ref="A1" r:id="rId1" tooltip="Go there"/><hyperlink ref="D1" location="#Sheet2!A1"/><hyperlink ref="E1" r:id="rId3"/></hyperlinks><tableParts count="1"><tablePart r:id="rId2"/></tableParts></worksheet>"##,
            ),
            (
                "xl/worksheets/_rels/sheet1.xml.rels",
                br#"<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships"><Relationship Id="rId1" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/hyperlink" Target="https://example.com" TargetMode="External"/><Relationship Id="rId3" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/hyperlink" Target="/tmp/x" TargetMode="External"/><Relationship Id="rId2" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/table" Target="../tables/table1.xml"/></Relationships>"#,
            ),
            (
                "xl/tables/table1.xml",
                br#"<table xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main" id="1" name="Sales" displayName="Sales" ref="B1:C5"><autoFilter ref="B1:C5"><filterColumn colId="1"><top10 val="5"/></filterColumn></autoFilter></table>"#,
            ),
            (
                "xl/worksheets/sheet2.xml",
                b"<worksheet xmlns=\"http://schemas.openxmlformats.org/spreadsheetml/2006/main\"><sheetData/></worksheet>",
            ),
        ]);
        let dir = tempfile::tempdir().expect("tempdir");
        let DocOutcome::Text { text, notes, .. } =
            convert_xlsx(&bytes, dir.path(), &crate::FormulaInput::default())
        else {
            panic!("expected Text outcome for a well-formed xlsx");
        };
        assert_eq!(
            text,
            "Sheet \"Data\":\n  (frozen pane: 1 rows, 1 columns, top-left B2)\n  \
             (filter on B1:C5: column B: values \"x\")\n  \
             (table Sales filter on B1:C5: column C: top 5)\n  \
             A1: Link (link external: https://example.com) (tooltip: Go there)\n  \
             D1: (link location: Sheet2!A1)\n  E1: (link file: /tmp/x)\n\n\
             Sheet \"More\": (no values)"
        );
        assert!(notes.is_empty(), "nothing was skipped: {notes:?}");
    }

    #[test]
    fn xlsx_keeps_a_hyperlink_location_beside_its_relationship_target() {
        let bytes = zip_fixture(&[
            ("xl/workbook.xml", WORKBOOK),
            ("xl/_rels/workbook.xml.rels", WORKBOOK_RELS),
            (
                "xl/worksheets/sheet1.xml",
                br#"<worksheet xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main" xmlns:r="http://schemas.openxmlformats.org/officeDocument/2006/relationships"><sheetData><row r="1"><c r="A1" t="inlineStr"><is><t>Link</t></is></c></row></sheetData><hyperlinks><hyperlink ref="A1" r:id="rId1" location="Sheet2!A1"/></hyperlinks></worksheet>"#,
            ),
            (
                "xl/worksheets/_rels/sheet1.xml.rels",
                br#"<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships"><Relationship Id="rId1" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/hyperlink" Target="https://example.com" TargetMode="External"/></Relationships>"#,
            ),
            (
                "xl/worksheets/sheet2.xml",
                b"<worksheet xmlns=\"http://schemas.openxmlformats.org/spreadsheetml/2006/main\"><sheetData/></worksheet>",
            ),
        ]);
        let dir = tempfile::tempdir().expect("tempdir");
        let DocOutcome::Text { text, notes, .. } =
            convert_xlsx(&bytes, dir.path(), &crate::FormulaInput::default())
        else {
            panic!("expected Text outcome for a well-formed xlsx");
        };
        assert!(
            text.contains("A1: Link (link external: https://example.com#Sheet2!A1)"),
            "{text}"
        );
        assert!(notes.is_empty(), "nothing was skipped: {notes:?}");
    }

    /// A hyperlink location that is an error literal keeps its leading `#`: the format spells the
    /// error with it, and stripping it would print a target the note around it contradicts.
    #[test]
    fn xlsx_keeps_an_error_literal_hyperlink_target() {
        let bytes = zip_fixture(&[
            ("xl/workbook.xml", WORKBOOK),
            ("xl/_rels/workbook.xml.rels", WORKBOOK_RELS),
            (
                "xl/worksheets/sheet1.xml",
                br##"<worksheet xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main"><sheetData><row r="1"><c r="A1" t="inlineStr"><is><t>Link</t></is></c></row></sheetData><hyperlinks><hyperlink ref="A1" location="#REF!"/></hyperlinks></worksheet>"##,
            ),
            (
                "xl/worksheets/sheet2.xml",
                b"<worksheet xmlns=\"http://schemas.openxmlformats.org/spreadsheetml/2006/main\"><sheetData/></worksheet>",
            ),
        ]);
        let dir = tempfile::tempdir().expect("tempdir");
        let DocOutcome::Text { text, notes, .. } =
            convert_xlsx(&bytes, dir.path(), &crate::FormulaInput::default())
        else {
            panic!("expected Text outcome for a well-formed xlsx");
        };
        assert_eq!(
            text,
            "Sheet \"Data\":\n  A1: Link (link location: #REF!)\n\nSheet \"More\": (no values)"
        );
        assert!(notes.is_empty(), "nothing was skipped: {notes:?}");
    }

    /// A value written with a line break in it is shown as one line, so no value can break the
    /// one-line-per-cell shape: `\n` and `\r\n` and the Unicode breaks are all collapsed — and so
    /// is a break in a hyperlink's caption, a comment's author, a defined name, a sheet name, a
    /// formula and a number-format display.
    #[test]
    fn xlsx_shows_a_break_in_a_value_or_a_document_text_as_one_line() {
        let wrapped: &[u8] = br#"<worksheet xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main" xmlns:r="http://schemas.openxmlformats.org/officeDocument/2006/relationships"><sheetData><row r="1"><c r="A1" t="s"><v>0</v></c><c r="B1" t="inlineStr"><is><t>one
two</t></is></c><c r="C1" t="inlineStr"><is><t>cr&#13;&#10;lf</t></is></c><c r="D1" t="inlineStr"><is><t>nel&#x85;sep&#x2028;para</t></is></c></row></sheetData></worksheet>"#;
        let cases = [
            (
                "breaks in cell values",
                vec![
                    ("xl/workbook.xml", WORKBOOK),
                    ("xl/_rels/workbook.xml.rels", WORKBOOK_RELS),
                    (
                        "xl/sharedStrings.xml",
                        br#"<sst xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main"><si><t>two&#10;lines</t></si></sst>"#.as_slice(),
                    ),
                    ("xl/worksheets/sheet1.xml", wrapped),
                    (
                        "xl/worksheets/sheet2.xml",
                        br#"<worksheet xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main" xmlns:r="http://schemas.openxmlformats.org/officeDocument/2006/relationships"><sheetData><row r="1"><c r="A1"><v>1</v></c></row></sheetData></worksheet>"#.as_slice(),
                    ),
                ],
                "Sheet \"Data\":\n  A1: two\\nlines\n  B1: one\\ntwo\n  C1: cr\\nlf\n  \
                 D1: nel\\nsep\\npara\n\nSheet \"More\":\n  A1: 1",
            ),
            (
                "breaks in the texts around the values",
                vec![
                    (
                        "xl/workbook.xml",
                        br#"<workbook xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main" xmlns:r="http://schemas.openxmlformats.org/officeDocument/2006/relationships"><sheets><sheet name="Data&#10;Set" sheetId="1" r:id="rId1"/></sheets><definedNames><definedName name="Ra&#10;te" localSheetId="0">Data&#10;Set!$B$1</definedName></definedNames></workbook>"#.as_slice(),
                    ),
                    (
                        "xl/_rels/workbook.xml.rels",
                        br#"<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships"><Relationship Id="rId1" Target="worksheets/sheet1.xml"/><Relationship Id="rId2" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/styles" Target="styles.xml"/></Relationships>"#.as_slice(),
                    ),
                    (
                        "xl/styles.xml",
                        br#"<styleSheet xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main"><numFmts><numFmt numFmtId="164" formatCode="0&quot;a&#10;b&quot;"/></numFmts><cellXfs count="2"><xf numFmtId="0"/><xf numFmtId="164"/></cellXfs></styleSheet>"#.as_slice(),
                    ),
                    (
                        "xl/worksheets/sheet1.xml",
                        br#"<worksheet xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main" xmlns:r="http://schemas.openxmlformats.org/officeDocument/2006/relationships"><sheetData><row r="1"><c r="A1" t="inlineStr"><is><t>x</t></is></c><c r="B1"><v>1</v><f>SUM(A1,&#10;B1)</f></c><c r="C1" s="1"><v>1</v></c></row></sheetData><hyperlinks><hyperlink ref="A1" location="Sheet2!A1" display="Cap&#10;tion"/></hyperlinks></worksheet>"#.as_slice(),
                    ),
                    (
                        "xl/worksheets/_rels/sheet1.xml.rels",
                        br#"<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships"><Relationship Id="rId2" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/comments" Target="../comments1.xml"/></Relationships>"#.as_slice(),
                    ),
                    (
                        "xl/comments1.xml",
                        br#"<comments><authors><author>Ivan&#10;Petrov</author></authors><commentList><comment ref="A1" authorId="0"><text>note</text></comment></commentList></comments>"#.as_slice(),
                    ),
                ],
                "Sheet \"Data\\nSet\":\n  A1: x (link location: Cap\\ntion -> Sheet2!A1)\n  \
                 B1: 1 (=SUM(A1,\\nB1)) (the file's stored value) (not computed: a circular \
                 reference and the workbook does not iterate)\n  \
                 C1: 1 (1a\\nb)\n  \
                 A1 comment (Ivan\\nPetrov): note\n\n\
                 Defined names:\n  Ra\\nte (sheet \"Data\\nSet\"): Data\\nSet!$B$1",
            ),
        ];
        for (label, parts, expected_text) in cases {
            let bytes = zip_fixture(&parts);
            let dir = tempfile::tempdir().expect("tempdir");
            let DocOutcome::Text { text, notes, .. } =
                convert_xlsx(&bytes, dir.path(), &crate::FormulaInput::default())
            else {
                panic!("expected Text outcome for a well-formed xlsx: {label}");
            };
            assert_eq!(text, expected_text, "{label}");
            assert!(notes.is_empty(), "nothing was skipped ({label}): {notes:?}");
        }
    }

    /// A hyperlink the sheet cannot resolve — its `r:id` undeclared, or its range with the
    /// minimum past the maximum (`C3:A1`) — is dropped rather than rendered pointing nowhere, and
    /// the loss counted.
    #[test]
    fn xlsx_reports_links_it_cannot_resolve() {
        let declared: &[u8] = br#"<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships"><Relationship Id="rId1" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/hyperlink" Target="https://example.com/a"/></Relationships>"#;
        let cases = [
            (
                "a target the sheet does not declare",
                declared,
                br#"<worksheet xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main" xmlns:r="http://schemas.openxmlformats.org/officeDocument/2006/relationships"><sheetData><row r="1"><c r="A1"><v>1</v></c></row></sheetData><hyperlinks><hyperlink ref="A1" r:id="rId1"/><hyperlink ref="B1" r:id="rId7"/></hyperlinks></worksheet>"#.as_slice(),
                "Sheet \"Data\":\n  A1: 1 (link external: https://example.com/a)",
            ),
            (
                "a range whose minimum is past its maximum",
                b"".as_slice(),
                br#"<worksheet xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main" xmlns:r="http://schemas.openxmlformats.org/officeDocument/2006/relationships"><sheetData><row r="1"><c r="A1"><v>1</v></c></row></sheetData><hyperlinks><hyperlink ref="C3:A1" location="Sheet2!A1"/></hyperlinks></worksheet>"#.as_slice(),
                "Sheet \"Data\":\n  A1: 1",
            ),
        ];
        for (label, sheet_rels, sheet, expected_text) in cases {
            let bytes = zip_fixture(&[
                (
                    "xl/workbook.xml",
                    br#"<workbook xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main" xmlns:r="http://schemas.openxmlformats.org/officeDocument/2006/relationships"><sheets><sheet name="Data" r:id="rId1"/></sheets></workbook>"#,
                ),
                (
                    "xl/_rels/workbook.xml.rels",
                    br#"<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships"><Relationship Id="rId1" Target="worksheets/sheet1.xml"/></Relationships>"#,
                ),
                ("xl/worksheets/_rels/sheet1.xml.rels", sheet_rels),
                ("xl/worksheets/sheet1.xml", sheet),
            ]);
            let dir = tempfile::tempdir().expect("tempdir");
            let DocOutcome::Text { text, notes, .. } =
                convert_xlsx(&bytes, dir.path(), &crate::FormulaInput::default())
            else {
                panic!("expected Text outcome for a well-formed xlsx: {label}");
            };
            assert_eq!(text, expected_text, "{label}");
            assert_eq!(
                notes,
                [
                    "sheet \"Data\": 1 link(s) left out: the target or the cell range it names is not one this reader can resolve"
                ],
                "{label}"
            );
        }
    }

    /// Defined names follow the last sheet: a workbook-level one is bare, a sheet-local one names
    /// the sheet its `localSheetId` indexes, and Excel's own `_xlnm.` names are left out.
    #[test]
    fn xlsx_surfaces_defined_names_with_their_sheet() {
        let bytes = zip_fixture(&[
            (
                "xl/workbook.xml",
                br#"<workbook xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main" xmlns:r="http://schemas.openxmlformats.org/officeDocument/2006/relationships"><sheets><sheet name="Data" r:id="rId1"/><sheet name="More" r:id="rId2"/></sheets><definedNames><definedName name="Rate"><![CDATA[Data!$B$1]]></definedName><definedName name="Tax" localSheetId="0" hidden="1">Data!$B$2</definedName><definedName name="Local" localSheetId="1">More!$A$1</definedName><definedName name="NoText"/><definedName name="_x0052_ate_x0032_">Data_x0021_!$B$3</definedName><definedName name="_xlnm.print_area" localSheetId="0">Data!$A$1:$C$9</definedName></definedNames></workbook>"#,
            ),
            (
                "xl/_rels/workbook.xml.rels",
                br#"<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships"><Relationship Id="rId1" Target="worksheets/sheet1.xml"/><Relationship Id="rId2" Target="worksheets/sheet2.xml"/></Relationships>"#,
            ),
            (
                "xl/worksheets/sheet1.xml",
                b"<worksheet xmlns=\"http://schemas.openxmlformats.org/spreadsheetml/2006/main\"><sheetData/></worksheet>",
            ),
            (
                "xl/worksheets/sheet2.xml",
                b"<worksheet xmlns=\"http://schemas.openxmlformats.org/spreadsheetml/2006/main\"><sheetData/></worksheet>",
            ),
        ]);
        let dir = tempfile::tempdir().expect("tempdir");
        let DocOutcome::Text { text, notes, .. } =
            convert_xlsx(&bytes, dir.path(), &crate::FormulaInput::default())
        else {
            panic!("expected Text outcome for a well-formed xlsx");
        };
        // A name and the text it stands for are printed as the characters the part states, their
        // escapes undone: `_x0052_ate_x0032_` is `Rate2` and `Data_x0021_` is `Data!`.
        assert_eq!(
            text,
            "Sheet \"Data\": (no values)\n\nSheet \"More\": (no values)\n\n\
             Defined names:\n  Rate: Data!$B$1\n  Tax (sheet \"Data\"): Data!$B$2\n  \
             Local (sheet \"More\"): More!$A$1\n  Rate2: Data!!$B$3"
        );
        assert!(notes.is_empty(), "nothing was skipped: {notes:?}");
    }

    /// A working book with the pieces together — a date, a percentage, a currency, a merged
    /// heading, a hidden column, a comment, a link and a named range — every value shown the way
    /// Excel shows it and every piece of structure marked.
    #[test]
    fn xlsx_reads_a_working_book_end_to_end() {
        let bytes = zip_fixture(&[
            (
                "xl/workbook.xml",
                "<workbook xmlns=\"http://schemas.openxmlformats.org/spreadsheetml/2006/main\"><workbookPr date1904=\"0\"/><sheets>\
                 <sheet name=\"Отчёт\" sheetId=\"1\" r:id=\"rId1\"/>\
                 <sheet name=\"Служебный\" sheetId=\"2\" state=\"hidden\" r:id=\"rId2\"/>\
                 </sheets><definedNames>\
                 <definedName name=\"Ставка\">Отчёт!$B$2</definedName>\
                 <definedName name=\"_xlnm.Print_Area\" localSheetId=\"0\">Отчёт!$A$1:$C$3</definedName>\
                 <definedName name=\"Порог\" localSheetId=\"1\">Служебный!$B$1</definedName>\
                 </definedNames></workbook>"
                    .as_bytes(),
            ),
            (
                "xl/_rels/workbook.xml.rels",
                br#"<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships"><Relationship Id="rId1" Target="worksheets/sheet1.xml"/><Relationship Id="rId2" Target="worksheets/sheet2.xml"/><Relationship Id="rId3" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/styles" Target="styles.xml"/></Relationships>"#,
            ),
            (
                "xl/styles.xml",
                br##"<styleSheet xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main"><numFmts><numFmt numFmtId="164" formatCode="#,##0.00&quot; &#8381;&quot;"/></numFmts><cellXfs count="4"><xf numFmtId="0"/><xf numFmtId="14"/><xf numFmtId="10"/><xf numFmtId="164"/></cellXfs></styleSheet>"##,
            ),
            (
                "xl/sharedStrings.xml",
                "<sst xmlns=\"http://schemas.openxmlformats.org/spreadsheetml/2006/main\"><si><t>Итого</t></si><si><t>Ставка</t></si><si><t>Сайт</t></si></sst>".as_bytes(),
            ),
            (
                "xl/worksheets/sheet1.xml",
                br#"<worksheet xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main" xmlns:r="http://schemas.openxmlformats.org/officeDocument/2006/relationships"><cols><col min="3" max="3" hidden="1"/></cols><sheetData><row r="1"><c r="A1" t="s"><v>0</v></c><c r="C1" s="1"><v>46300</v></c></row><row r="2"><c r="A2" t="s"><v>1</v></c><c r="B2" s="2"><v>0.125</v></c><c r="C2" s="3"><v>1234.5</v></c></row><row r="4"><c r="A4" t="s"><v>2</v></c><c r="B4" t="d" s="1"><v>2024-02-29T13:45:07Z</v></c></row></sheetData><mergeCells count="1"><mergeCell ref="A1:B1"/></mergeCells><hyperlinks><hyperlink ref="A4" r:id="rId1"/></hyperlinks></worksheet>"#,
            ),
            (
                "xl/worksheets/_rels/sheet1.xml.rels",
                br#"<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships"><Relationship Id="rId1" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/hyperlink" Target="https://example.com" TargetMode="External"/><Relationship Id="rId2" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/comments" Target="../comments1.xml"/></Relationships>"#,
            ),
            (
                "xl/comments1.xml",
                "<comments><authors><author>Иван Петров</author></authors><commentList>\
                 <comment ref=\"B2\" authorId=\"0\"><text>Проверить ставку</text></comment>\
                 </commentList></comments>"
                    .as_bytes(),
            ),
            (
                "xl/worksheets/sheet2.xml",
                br#"<worksheet xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main" xmlns:r="http://schemas.openxmlformats.org/officeDocument/2006/relationships"><sheetData><row r="1"><c r="B1"><v>1</v></c></row></sheetData></worksheet>"#,
            ),
        ]);
        let dir = tempfile::tempdir().expect("tempdir");
        let DocOutcome::Text { text, notes, .. } =
            convert_xlsx(&bytes, dir.path(), &crate::FormulaInput::default())
        else {
            panic!("expected Text outcome for a well-formed xlsx");
        };
        assert_eq!(
            text,
            "Sheet \"Отчёт\":\n  (hidden columns: C)\n  A1: Итого (merged A1:B1)\n  \
             C1: 46300 (10-05-26)\n  A2: Ставка\n  B2: 0.125 (12.50%)\n  C2: 1234.5 (1,234.50 ₽)\n  \
             A4: Сайт (link external: https://example.com)\n  B4: 2024-02-29T13:45:07Z\n  \
             B2 comment (Иван Петров): Проверить ставку\n\n\
             Sheet \"Служебный\" (hidden):\n  B1: 1\n\n\
             Defined names:\n  Ставка: Отчёт!$B$2\n  Порог (sheet \"Служебный\"): Служебный!$B$1"
        );
        assert!(notes.is_empty(), "nothing was skipped: {notes:?}");
    }

    /// A one-sheet workbook whose sheet part is `sheet`: what every formula test starts from.
    fn formula_workbook(sheet: &[u8]) -> Vec<u8> {
        zip_fixture(&[
            (
                "xl/workbook.xml",
                br#"<workbook xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main" xmlns:r="http://schemas.openxmlformats.org/officeDocument/2006/relationships"><sheets><sheet name="Data" r:id="rId1"/></sheets></workbook>"#,
            ),
            (
                "xl/_rels/workbook.xml.rels",
                br#"<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships"><Relationship Id="rId1" Target="worksheets/sheet1.xml"/></Relationships>"#,
            ),
            ("xl/worksheets/sheet1.xml", sheet),
        ])
    }

    /// The reading of `sheet` as a workbook's one sheet, with no moment and no seed stated.
    fn read_sheet(sheet: &[u8]) -> (String, Vec<String>) {
        let bytes = formula_workbook(sheet);
        let dir = tempfile::tempdir().expect("tempdir");
        let DocOutcome::Text { text, notes, .. } =
            convert_xlsx(&bytes, dir.path(), &crate::FormulaInput::default())
        else {
            panic!("expected Text outcome for a well-formed xlsx");
        };
        (text, notes)
    }

    /// A formula the file caches nothing for shows the value the engine computed, marked as
    /// computed rather than as the file's.
    #[test]
    fn xlsx_reads_a_formula_with_no_cached_value_as_the_value_it_computes() {
        let (text, notes) = read_sheet(
            br#"<worksheet xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main" xmlns:r="http://schemas.openxmlformats.org/officeDocument/2006/relationships"><sheetData><row r="1"><c r="A1"><f>1+1</f></c></row></sheetData></worksheet>"#,
        );
        assert_eq!(text, "Sheet \"Data\":\n  A1: 2 (=1+1) (computed)");
        assert!(notes.is_empty(), "nothing was skipped: {notes:?}");
    }

    /// A cache the file wrote and never recalculated is not the value: the engine's is shown, and
    /// the file's own is named beside it.
    #[test]
    fn xlsx_reads_a_stale_cache_as_the_computed_value_and_names_the_files() {
        let (text, notes) = read_sheet(
            br#"<worksheet xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main" xmlns:r="http://schemas.openxmlformats.org/officeDocument/2006/relationships"><sheetData><row r="1"><c r="A1"><f>1+1</f><v>3</v></c></row></sheetData></worksheet>"#,
        );
        assert_eq!(text, "Sheet \"Data\":\n  A1: 2 (=1+1) (the file states 3)");
        assert!(notes.is_empty(), "nothing was skipped: {notes:?}");
    }

    /// A cache that agrees with the computation is not mentioned: the line carries the value and
    /// the formula and nothing else.
    #[test]
    fn xlsx_says_nothing_when_the_file_agrees_with_the_computation() {
        let (text, notes) = read_sheet(
            br#"<worksheet xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main" xmlns:r="http://schemas.openxmlformats.org/officeDocument/2006/relationships"><sheetData><row r="1"><c r="A1"><f>1+1</f><v>2</v></c></row></sheetData></worksheet>"#,
        );
        assert_eq!(text, "Sheet \"Data\":\n  A1: 2 (=1+1)");
        assert!(notes.is_empty(), "nothing was skipped: {notes:?}");
    }

    /// A function the format defines and this engine does not is uncomputed: the line keeps the
    /// formula and says which function, with no value slot to pass off as one.
    #[test]
    fn xlsx_names_the_function_it_cannot_compute() {
        let (text, notes) = read_sheet(
            br#"<worksheet xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main" xmlns:r="http://schemas.openxmlformats.org/officeDocument/2006/relationships"><sheetData><row r="1"><c r="A1"><f>CONVERT(1,2,3)</f></c></row></sheetData></worksheet>"#,
        );
        assert_eq!(
            text,
            "Sheet \"Data\":\n  A1: =CONVERT(1,2,3) (not computed: CONVERT is not implemented)"
        );
        assert!(notes.is_empty(), "nothing was skipped: {notes:?}");
    }

    /// A `SUM` over the cells it names is computed from them, so the reading carries the total the
    /// cells add up to rather than whatever the file last stored.
    #[test]
    fn xlsx_computes_a_sum_over_the_cells_it_names() {
        let (text, notes) = read_sheet(
            br#"<worksheet xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main" xmlns:r="http://schemas.openxmlformats.org/officeDocument/2006/relationships"><sheetData><row r="1"><c r="A1"><v>1</v></c><c r="B1"><v>2</v></c><c r="C1"><f>SUM(A1:B1)</f></c></row></sheetData></worksheet>"#,
        );
        assert_eq!(
            text,
            "Sheet \"Data\":\n  A1: 1\n  B1: 2\n  C1: 3 (=SUM(A1:B1)) (computed)"
        );
        assert!(notes.is_empty(), "nothing was skipped: {notes:?}");
    }

    /// A shared formula's follower reads the expression translated to its own cell, and computes
    /// from the cells that expression names — not the master's text and not the master's value.
    #[test]
    fn xlsx_reads_a_shared_formulas_follower_as_its_translated_expression() {
        let (text, notes) = read_sheet(
            br#"<worksheet xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main" xmlns:r="http://schemas.openxmlformats.org/officeDocument/2006/relationships"><sheetData><row r="1"><c r="A1"><f t="shared" ref="A1:A2" si="0">B1*2</f></c><c r="B1"><v>2</v></c></row><row r="2"><c r="A2"><f t="shared" si="0"/></c><c r="B2"><v>5</v></c></row></sheetData></worksheet>"#,
        );
        assert_eq!(
            text,
            "Sheet \"Data\":\n  A1: 4 (=B1*2) (computed)\n  B1: 2\n  \
             A2: 10 (=B2*2) (computed)\n  B2: 5"
        );
        assert!(notes.is_empty(), "nothing was skipped: {notes:?}");
    }

    /// A date function with no moment stated is uncomputed, and the value the file stores is
    /// what the cell shows — marked as the file's own.
    #[test]
    fn xlsx_leaves_a_volatile_formula_uncomputed_with_no_moment_stated() {
        let (text, notes) = read_sheet(
            br#"<worksheet xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main" xmlns:r="http://schemas.openxmlformats.org/officeDocument/2006/relationships"><sheetData><row r="1"><c r="A1"><f>TODAY()</f></c><c r="B1"><f>TODAY()</f><v>45000</v></c></row></sheetData></worksheet>"#,
        );
        assert_eq!(
            text,
            "Sheet \"Data\":\n  \
             A1: =TODAY() (not computed: a volatile function with no instant stated)\n  \
             B1: 45000 (=TODAY()) (the file's stored value) \
             (not computed: a volatile function with no instant stated)"
        );
        assert!(notes.is_empty(), "nothing was skipped: {notes:?}");
    }

    /// An array formula's anchor names the range it spills into; the cells it fills that the file
    /// states nothing for have no line of their own, because the anchor's names the range.
    #[test]
    fn xlsx_names_the_range_an_array_formula_spills_into() {
        let (text, notes) = read_sheet(
            br#"<worksheet xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main" xmlns:r="http://schemas.openxmlformats.org/officeDocument/2006/relationships"><sheetData><row r="1"><c r="A1"><f t="array" ref="A1:A2">SEQUENCE(2)</f></c></row></sheetData></worksheet>"#,
        );
        assert_eq!(
            text,
            "Sheet \"Data\":\n  A1: 1 (=SEQUENCE(2)) (computed) (spills A1:A2)"
        );
        assert!(notes.is_empty(), "nothing was skipped: {notes:?}");
    }

    /// A legacy array's result that is shorter than the rectangle it was entered over leaves `#N/A`
    /// in the surplus, which is a real error cell: a cell of it the file states a value for names
    /// that value beside the error, and the array's own line names the whole rectangle.
    #[test]
    fn xlsx_marks_a_surplus_cell_na_beside_the_value_the_file_states() {
        let (text, notes) = read_sheet(
            br#"<worksheet xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main" xmlns:r="http://schemas.openxmlformats.org/officeDocument/2006/relationships"><sheetData><row r="1"><c r="A1"><v>1</v></c><c r="B1"><f t="array" ref="B1:B3">{1;2}</f></c></row><row r="3"><c r="B3"><v>7</v></c></row></sheetData></worksheet>"#,
        );
        assert_eq!(
            text,
            "Sheet \"Data\":\n  A1: 1\n  B1: 1 (={1;2}) (computed) (spills B1:B3)\n  \
             B3: #N/A (the file states 7)"
        );
        assert!(notes.is_empty(), "nothing was skipped: {notes:?}");
    }

    /// A cell of an array's rectangle whose array the engine could not compute keeps the value the
    /// file states, named as the file's with the reason the anchor has — never a bare `(=)`.
    #[test]
    fn xlsx_marks_a_surplus_cell_of_an_uncomputed_array() {
        let (text, notes) = read_sheet(
            br#"<worksheet xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main" xmlns:r="http://schemas.openxmlformats.org/officeDocument/2006/relationships"><sheetData><row r="1"><c r="A1"><f t="array" ref="A1:A2">CONVERT(1,2,3)</f></c></row><row r="2"><c r="A2"><v>5</v></c></row></sheetData></worksheet>"#,
        );
        assert_eq!(
            text,
            "Sheet \"Data\":\n  A1: =CONVERT(1,2,3) (not computed: CONVERT is not implemented) \
             (the file declares A1:A2)\n  \
             A2: 5 (the file's stored value) (not computed: CONVERT is not implemented)"
        );
        assert!(notes.is_empty(), "nothing was skipped: {notes:?}");
    }

    /// A text a part states as `_xHHHH_` reads as the character itself — the format's own way of
    /// stating a character XML cannot hold — and a text that spells the escape reads as itself.
    #[test]
    fn xlsx_reads_an_escaped_character_as_the_character_it_states() {
        let (text, notes) = read_sheet(
            br#"<worksheet xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main" xmlns:r="http://schemas.openxmlformats.org/officeDocument/2006/relationships"><sheetData><row r="1"><c r="A1" t="str"><v>a_x0001_b</v></c><c r="B1" t="str"><v>_x005F_x0001_</v></c></row></sheetData></worksheet>"#,
        );
        assert_eq!(text, "Sheet \"Data\":\n  A1: a\u{1}b\n  B1: _x0001_");
        assert!(notes.is_empty(), "nothing was skipped: {notes:?}");
    }

    /// A sheet's file spelling is decoded before its computed cells are looked up: a name stating
    /// `_x000A_` finds the computation under the name it decodes to, while the header prints that
    /// name folded to one line.
    #[test]
    fn xlsx_finds_a_sheets_computed_cells_by_its_decoded_name() {
        let bytes = zip_fixture(&[
            (
                "xl/workbook.xml",
                br#"<workbook xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main" xmlns:r="http://schemas.openxmlformats.org/officeDocument/2006/relationships"><sheets><sheet name="Data_x000A_Sheet" r:id="rId1"/></sheets></workbook>"#,
            ),
            (
                "xl/_rels/workbook.xml.rels",
                br#"<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships"><Relationship Id="rId1" Target="worksheets/sheet1.xml"/></Relationships>"#,
            ),
            (
                "xl/worksheets/sheet1.xml",
                br#"<worksheet xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main" xmlns:r="http://schemas.openxmlformats.org/officeDocument/2006/relationships"><sheetData><row r="1"><c r="A1"><f>1+1</f><v>3</v></c></row></sheetData></worksheet>"#,
            ),
        ]);
        let dir = tempfile::tempdir().expect("tempdir");
        let DocOutcome::Text { text, notes, .. } =
            convert_xlsx(&bytes, dir.path(), &crate::FormulaInput::default())
        else {
            panic!("expected Text outcome for a well-formed xlsx");
        };
        assert_eq!(
            text,
            "Sheet \"Data\\nSheet\":\n  A1: 2 (=1+1) (the file states 3)"
        );
        assert!(notes.is_empty(), "nothing was skipped: {notes:?}");
    }

    /// A legacy array formula's result of one value repeats across the whole rectangle it was entered
    /// over: a cell of the rectangle the file states only a value for reads as the computed value,
    /// and the range filled is the whole rectangle.
    #[test]
    fn xlsx_repeats_a_legacy_arrays_one_answer_across_its_rectangle() {
        let (text, notes) = read_sheet(
            br#"<worksheet xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main" xmlns:r="http://schemas.openxmlformats.org/officeDocument/2006/relationships"><sheetData><row r="1"><c r="A1"><v>1</v></c><c r="B1"><f t="array" ref="B1:B2">A1*5</f></c></row><row r="2"><c r="B2"><f t="array" ref="B1:B2"/><v>0</v></c></row></sheetData></worksheet>"#,
        );
        assert_eq!(
            text,
            "Sheet \"Data\":\n  A1: 1\n  B1: 5 (=A1*5) (computed) (spills B1:B2)\n  B2: 5 (the file states 0)"
        );
        assert!(notes.is_empty(), "nothing was skipped: {notes:?}");
    }

    /// A legacy array's rectangle may start before the cell that states its formula: every cell of
    /// it, the anchor included, reads as the element at its own position in the rectangle, so no
    /// element is read twice and none is lost.
    #[test]
    fn xlsx_reads_each_cell_of_a_legacy_array_at_its_own_position() {
        let (text, notes) = read_sheet(
            br#"<worksheet xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main" xmlns:r="http://schemas.openxmlformats.org/officeDocument/2006/relationships"><sheetData><row r="1"><c r="A1"><v>0</v></c><c r="B1"><v>0</v></c></row><row r="2"><c r="A2"><v>0</v></c><c r="B2"><f t="array" ref="A1:B2">{1,2;3,4}</f></c></row></sheetData></worksheet>"#,
        );
        assert_eq!(
            text,
            "Sheet \"Data\":\n  A1: 1 (the file states 0)\n  B1: 2 (the file states 0)\n  \
             A2: 3 (the file states 0)\n  B2: 4 (={1,2;3,4}) (computed) (spills A1:B2)"
        );
        assert!(notes.is_empty(), "nothing was skipped: {notes:?}");
    }

    /// A cell whose `<f>` states an array's rectangle and no formula states no formula of its own:
    /// its line is the value it holds, never an empty `(=)`, whether or not the rectangle's
    /// top-left anchors a formula.
    #[test]
    fn xlsx_reads_an_array_declaration_with_no_formula_as_the_value_it_holds() {
        let (text, notes) = read_sheet(
            br#"<worksheet xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main" xmlns:r="http://schemas.openxmlformats.org/officeDocument/2006/relationships"><sheetData><row r="1"><c r="B1"><f t="array" ref="B1:B2"/><v>2</v></c></row></sheetData></worksheet>"#,
        );
        assert_eq!(text, "Sheet \"Data\":\n  B1: 2");
        assert!(notes.is_empty(), "nothing was skipped: {notes:?}");
    }

    /// A computation that produces no value leaves the value slot out and says so, so the line is
    /// never read as a cell that holds nothing.
    #[test]
    fn xlsx_marks_a_computation_that_produces_nothing() {
        let (text, notes) = read_sheet(
            br#"<worksheet xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main" xmlns:r="http://schemas.openxmlformats.org/officeDocument/2006/relationships"><sheetData><row r="1"><c r="A1"><f>""</f></c></row></sheetData></worksheet>"#,
        );
        assert_eq!(text, "Sheet \"Data\":\n  A1: =\"\" (computed: nothing)");
        assert!(notes.is_empty(), "nothing was skipped: {notes:?}");
    }

    /// A computed error shows its literal in the value slot, as Excel shows it.
    #[test]
    fn xlsx_shows_a_computed_error_as_its_literal() {
        let (text, notes) = read_sheet(
            br#"<worksheet xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main" xmlns:r="http://schemas.openxmlformats.org/officeDocument/2006/relationships"><sheetData><row r="1"><c r="A1"><f>1/0</f></c></row></sheetData></worksheet>"#,
        );
        assert_eq!(text, "Sheet \"Data\":\n  A1: #DIV/0! (=1/0) (computed)");
        assert!(notes.is_empty(), "nothing was skipped: {notes:?}");
    }

    /// A random function with no seed stated derives one from the document, and the reading says
    /// so once rather than leaving a value that changes between readings unexplained.
    #[test]
    fn xlsx_says_once_that_a_derived_seed_was_used() {
        let (text, notes) = read_sheet(
            br#"<worksheet xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main" xmlns:r="http://schemas.openxmlformats.org/officeDocument/2006/relationships"><sheetData><row r="1"><c r="A1"><f>RAND()</f></c><c r="B1"><f>RAND()</f></c></row></sheetData></worksheet>"#,
        );
        assert!(
            text.starts_with("Sheet \"Data\":\n  A1: 0.") && text.contains(" (=RAND()) (computed)"),
            "both random cells show a computed value: {text}"
        );
        assert_eq!(
            notes,
            ["the random functions used a seed derived from the shape of the document's formulas"]
        );
    }

    /// A comments part holding one chunk that is not valid UTF-8 costs the comment it sits in and no
    /// other: the walk goes on past the hole, and the answer says the part was holed rather than cut.
    #[test]
    fn xlsx_reads_a_comments_part_around_a_chunk_that_is_not_valid_utf8() {
        let comments = legacy_comments(
            b"<comments><authors><author>Ann</author></authors><commentList>\
              <comment ref=\"A1\" authorId=\"0\"><text><t>Kept</t></text></comment>\
              <comment ref=\"A2\" authorId=\"0\"><text><t>bad \xff</t></text></comment>\
              <comment ref=\"A3\" authorId=\"0\"><text><t>words</t></text></comment>\
              </commentList></comments>",
        )
        .expect("a readable part")
        .expect("a comments part");
        assert!(comments.lost_chunk, "the part names its hole");
        assert!(!comments.cut, "a hole is not a cut");
        let shown: Vec<(&str, &str)> = comments
            .entries
            .iter()
            .map(|comment| (comment.reference.as_str(), comment.text.as_str()))
            .collect();
        assert_eq!(
            shown,
            [("A1", "Kept"), ("A3", "words")],
            "the comments around the hole"
        );
    }

    /// A person list holding one chunk that is not valid UTF-8 still resolves the names around it,
    /// and the part is named with the hole rather than every author of the workbook left unresolved
    /// in silence.
    #[test]
    fn xlsx_reads_a_person_list_around_a_chunk_that_is_not_valid_utf8() {
        let bytes = zip_fixture(&[(
            "xl/persons/person.xml",
            b"<personList><person id=\"1\" displayName=\"Ann\"/><person id=\"2\" displayName=\"bad \xff\"/></personList>"
                as &[u8],
        )]);
        let mut archive = Package::open(&bytes).expect("a package");
        let rels = [Relationship {
            id: "rId1".to_owned(),
            kind: "http://schemas.openxmlformats.org/officeDocument/2017/10/relationships/person"
                .to_owned(),
            target: "persons/person.xml".to_owned(),
            external: false,
        }];
        let mut notes = Vec::new();
        let persons = read_persons(&mut archive, &rels, &mut notes);
        assert_eq!(persons.get("1").map(String::as_str), Some("Ann"));
        assert!(
            notes.contains(&part_lost_chunk_note("xl/persons/person.xml")),
            "the part names its hole: {notes:?}"
        );
    }

    #[test]
    fn a_cell_position_keeps_its_own_acceptance() {
        assert_eq!(cell_position("A1"), Some((0, 1)));
        assert_eq!(cell_position("b12"), Some((1, 12)));
        assert_eq!(cell_position("$A$1"), None, "a pin is not read here");
        assert_eq!(cell_position("ZZZZ1"), Some((475_253, 1)), "no grid bound");
        assert_eq!(
            cell_position("A0"),
            Some((0, 0)),
            "a row is parsed as a u32"
        );
        assert_eq!(cell_position("A4294967296"), None);
        assert_eq!(cell_position("A1B2"), None);
        assert_eq!(cell_position("A+1"), Some((0, 1)));
    }
}
