//! The SpreadsheetML half of the writer: the edit port `xlsx_edit`, one sub-operation at a time,
//! and `create`'s workbook family in [`create()`].
//!
//! This is the `xlsx_edit` arm: [`edit`] is its entry point; this module holds the
//! sheet/address/value reading, the cells a call writes and the worksheet structure an edit needs,
//! and the OPC plumbing every arm shares lives in [`super::opc`].
//!
//! [`styles`] carries the whole styles-part engine and `format_cells`; [`shift`] the row and
//! column operations; [`sheets`] merges, the sheet add/rename/delete/move and a picture; [`refs`]
//! the reference rewriting every shift, rename and delete does across the workbook's parts;
//! [`names`] defined-name creation, change, removal and rename; [`comments`] cell comments in the
//! legacy and threaded encodings, their persons registry and the sheet's VML drawing; [`refresh`]
//! the formula caches every produced workbook carries, computed once over the whole package.
//!
//! # Invariants
//!
//! - A part a call does not change keeps its exact content; a part it changes is rewritten with
//!   string surgery, so the elements, their order and their identifiers are the ones the edit
//!   writes, except the comment, persons and VML parts, which [`comments`] re-serializes from its
//!   models. [`refs`] states which carriers a shift, rename or delete rewrites; [`refresh`] states
//!   the formula-cache pass that follows.
//! - Every walk over a part's text is charged against the call's budget, through
//!   [`Editor::read`], [`Editor::part_edit`] and [`Editor::part_edit_guarded`]; a helper here never
//!   reads a part on its own. The refresh is the exception and not an edit: what it reads, what it
//!   writes and what each of the two is held to is stated once, in `refresh`'s module doc.
//! - Every bound is read through the vocabulary's typed rule views (`rule_view!`), and every
//!   printed sentence from `vocabulary()`. Lengths are counted in characters, one per code point.
//! - No part of a malformed package makes this module panic: a part whose rows, cells or root
//!   cannot be read is refused with the vocabulary's own sentence.
//!
mod cell;
mod chart;
mod comments;
mod conditional;
mod create;
mod hyperlink;
mod names;
mod page;
mod pivot;
mod refresh;
mod refs;
mod rules;
mod sheets;
mod shift;
mod styles;
mod validation;
mod view;

pub(crate) use create::create;
pub(crate) use refresh::{Refreshed, refresh, refresh_from, refresh_within_budget};

use std::collections::{BTreeSet, HashMap, VecDeque};
use std::sync::LazyLock;

use regex::Regex;
use serde_json::Value;

use super::opc::{is_digits, relationships};
use super::{
    Editor, code_units, code_units_of, edit_text, interpolated, js_number, number_text,
    over_budget, quoted, quoted_name, stringified,
};
use crate::formula::{is_word_character, stored_prefix, verbatim};
use crate::operation::Failure;
use crate::package::address::{Accept, column_value, parse_cell};
use crate::support::{
    column_letters, escaped_x_string, escaped_x_string_attribute, is_true, resolve_part,
    too_deep_note,
};
use crate::vocabulary::{
    format_cells_max, sheet_column_max as sheet_column_limit, sheet_name_forbidden, sheet_name_max,
    sheet_row_max as sheet_row_limit, vocabulary,
};
use crate::writing::xml;

use crate::package::family::{
    DRAWING_CONTENT_TYPE, DRAWING_REL_TYPE, REL_CHARTSHEET, REL_WORKSHEET,
    WORKBOOK_PART as WORKBOOK, WORKBOOK_RELS_PART as WORKBOOK_RELS, XLSX_BASE, XLSX_CHARTS_PREFIX,
    XLSX_CHARTSHEETS_PREFIX as CHARTSHEETS_DIRECTORY,
    XLSX_DRAWINGS_DIRECTORY as DRAWINGS_DIRECTORY, XLSX_MEDIA_PREFIX as MEDIA_DIRECTORY,
    XLSX_PIVOT_CACHE_PREFIX, XLSX_PIVOT_TABLES_PREFIX,
    XLSX_SHEET_CONTENT_TYPE as WORKSHEET_CONTENT_TYPE,
    XLSX_STYLES_CONTENT_TYPE as STYLES_CONTENT_TYPE, XLSX_STYLES_PART as STYLES,
    XLSX_STYLES_REL_TYPE as STYLES_REL_TYPE, XLSX_TABLES_PREFIX,
    XLSX_WORKSHEET_REL_TYPE as WORKSHEET_REL_TYPE, XLSX_WORKSHEETS_PREFIX,
};

/// The workbook-only computation, content and recompute schedule a workbook edit carries.
#[derive(Default)]
pub(super) struct WorkbookState {
    /// The whole-workbook computation last made or reused for this call, with the generation it
    /// stands for and the formula input; `refresh_formulas` reuses it while that generation stands.
    computed: Option<(u64, crate::FormulaInput, crate::formula::Computed)>,
    /// The chart parts scheduled for a cache recompute once the call's edits land.
    charts: HashMap<String, ChartSchedule>,
    /// The pivot table parts scheduled for a recompute, with the generation they were scheduled at.
    pivots: HashMap<String, u64>,
    /// Bumped by every content change, so a chart schedule sees cell edits rather than any write.
    content_generation: u64,
    /// Whether the call changed the package's content rather than only the markup around it.
    touched: bool,
    /// Whether the call changed cell values, which a stale-chart or stale-pivot note states.
    cells: bool,
}

/// One chart part's pending cache recompute.
struct ChartSchedule {
    /// The chart was written from the current sheet values.
    fresh: bool,
    /// The chart's cache must be refreshed whatever the call changed.
    force: bool,
    /// The content generation when the chart was written.
    content_at: u64,
}

impl Editor {
    /// The whole-workbook computation over the package's parts as they stand, with `input`,
    /// reusing a computation already held for this generation and charging the walk to the call's
    /// budget.
    ///
    /// # Errors
    ///
    /// The walk takes the call past the vocabulary's edit-work bound.
    pub(crate) fn computed(
        &mut self,
        input: &crate::FormulaInput,
    ) -> Result<crate::formula::Computed, Failure> {
        let cached = self
            .state
            .computed
            .as_ref()
            .filter(|(generation, saved_input, _)| {
                *generation == self.generation && saved_input == input
            })
            .map(|(_, _, computed)| computed.clone());
        if let Some(computed) = cached {
            return Ok(computed);
        }
        let work = self.parts.iter().fold(0u64, |sum, (_, bytes)| {
            sum.saturating_add(u64::try_from(code_units_of(bytes)).unwrap_or(u64::MAX))
        });
        self.work = self.work.saturating_add(work);
        if self.work > vocabulary().limits.edit_work_max_code_units {
            return Err(over_budget(self.work));
        }
        let mut package = crate::formula::MemoryPackage::new(self.parts.as_slice());
        let computed = crate::formula::compute(&mut package, input);
        let generation = self.generation;
        self.state.computed = Some((generation, *input, computed.clone()));
        Ok(computed)
    }

    /// Record the computation already held as valid for the parts as they now stand, for a caller
    /// whose writes since were formula-neutral.
    pub(crate) fn mark_computed_current(&mut self) {
        let current = self.generation;
        if let Some((generation, _, _)) = &mut self.state.computed {
            *generation = current;
        }
    }

    /// Take the computation already held when it matches `input` and the parts as they now stand.
    pub(crate) fn take_current_computed(
        &mut self,
        input: &crate::FormulaInput,
    ) -> Option<crate::formula::Computed> {
        let generation = self.generation;
        let state = &mut self.state;
        match state.computed.take() {
            Some((saved, saved_input, computed))
                if saved == generation && saved_input == *input =>
            {
                Some(computed)
            }
            other => {
                state.computed = other;
                None
            }
        }
    }

    /// Mark `part` as a chart part whose cache the call recomputes when the call leaves the sheet
    /// values different from what the chart was written with.
    pub(crate) fn schedule_chart_cache(&mut self, part: &str, fresh: bool, force: bool) {
        let state = &mut self.state;
        let content_at = state.content_generation;
        state.charts.insert(
            part.to_string(),
            ChartSchedule {
                fresh,
                force,
                content_at,
            },
        );
    }

    /// Take the chart parts scheduled for a cache recompute: every scheduled part, for the notes,
    /// and those whose cache the call left stale.
    pub(crate) fn take_chart_caches(&mut self) -> (Vec<String>, Vec<String>) {
        let state = &mut self.state;
        let content_generation = state.content_generation;
        let touched = state.touched;
        let mut all: Vec<String> = Vec::new();
        let mut stale_parts: Vec<String> = Vec::new();
        for (part, schedule) in state.charts.drain() {
            let needs = schedule.force
                || if schedule.fresh {
                    schedule.content_at != content_generation
                } else {
                    touched
                };
            if needs {
                stale_parts.push(part.clone());
            }
            all.push(part);
        }
        all.sort();
        stale_parts.sort();
        (all, stale_parts)
    }

    /// Mark `part` as a pivot table part whose display and cache the call recomputes after its last
    /// edit; its schedule is fresh while no part has been written since.
    pub(crate) fn schedule_pivot_recompute(&mut self, part: &str) {
        let generation = self.generation;
        self.state.pivots.insert(part.to_string(), generation);
    }

    /// Take the pivot table parts scheduled for a recompute: every scheduled part, for the notes,
    /// and those whose schedule a later write made stale.
    pub(crate) fn take_pivot_recomputes(&mut self) -> (Vec<String>, Vec<String>) {
        let generation = self.generation;
        let state = &mut self.state;
        let mut all: Vec<String> = Vec::new();
        let mut stale_parts: Vec<String> = Vec::new();
        for (part, at) in state.pivots.drain() {
            if at != generation {
                stale_parts.push(part.clone());
            }
            all.push(part);
        }
        all.sort();
        stale_parts.sort();
        (all, stale_parts)
    }

    /// Record a change of the package's content — a value written or an address moved — rather than
    /// only the markup around it.
    pub(crate) fn mark_content(&mut self) {
        let state = &mut self.state;
        state.touched = true;
        state.content_generation = state.content_generation.wrapping_add(1);
    }

    /// Record a change of the workbook's cells that schedules stale recomputes without making the
    /// call read as a cell edit to the stale-cache notes.
    pub(crate) fn mark_display_changed(&mut self) {
        let state = &mut self.state;
        state.content_generation = state.content_generation.wrapping_add(1);
    }

    /// Record a change to the workbook's cell values.
    pub(crate) fn mark_cells(&mut self) {
        self.mark_content();
        self.state.cells = true;
    }

    /// Whether the call changed cell values.
    pub(crate) fn cells_changed(&self) -> bool {
        self.state.cells
    }
}

/// The spreadsheet drawing's own namespace, from the vocabulary, and the directories a workbook
/// keeps a picture's bytes and the drawing that anchors it in. Word and PowerPoint spell the
/// namespace differently, so it is named here rather than in the shared packaging module.
fn xdr_ns() -> &'static str {
    vocabulary().namespaces.uri("xdr", 0)
}

/// The target part a workbook relationship whose type ends with `suffix` names, resolved against
/// the workbook's directory, or `conventional` when none does.
pub(super) fn workbook_related_target(rels: &str, suffix: &str, conventional: &str) -> String {
    relationships(rels)
        .into_iter()
        .find(|rel| !rel.external && rel.kind.ends_with(suffix))
        .map_or_else(
            || conventional.to_string(),
            |rel| resolve_part(XLSX_BASE, &rel.target),
        )
}

/// A chart, as the format names its part: a chart's colour or style sidecar
/// (`xl/charts/colors1.xml`) is not one, and raises no caveat of its own.
static CHART_PART: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(&format!(r"^{XLSX_CHARTS_PREFIX}chart[^/]*\.xml$"))
        .expect("the chart part's own name must be a pattern")
});

/// A table part, whose range, filter and sort state move with the sheet.
static TABLE_PART: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(&format!(r"^{XLSX_TABLES_PREFIX}[^/]*\.xml$"))
        .expect("a table part's own name must be a pattern")
});

/// The pivot table and pivot cache parts a workbook may carry: a pivot's cached values are as
/// stale as a chart's after a value or an address moves.
static PIVOT_TABLE_PART: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(&format!(
        r"^{XLSX_PIVOT_TABLES_PREFIX}pivotTable[^/]*\.xml$"
    ))
    .expect("a pivot table's own part name must be a pattern")
});
/// The pivot cache definition, the only cache part a reference edit reads.
static PIVOT_CACHE_DEFINITION_PART: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(&format!(
        r"^{XLSX_PIVOT_CACHE_PREFIX}pivotCacheDefinition[^/]*\.xml$"
    ))
    .expect("a pivot cache definition's own part name must be a pattern")
});

/// The sheet element's own name.
const ROW: &str = "row";

/// The cell element's own name.
const CELL: &str = "c";
/// The column element's own name.
const COL: &str = "col";

/// The shift's two axes, and the `format_cells` target that names a cell range.
const COLUMN: &str = "column";
const RANGE: &str = "range";

/// The most letters a column address's letter part holds: `A` through `XFD`.
const COLUMN_LETTERS_MAX: usize = 3;

/// The `number_format` a `set_cell` may carry alongside its value, and the `underline` toggle a
/// format names.
const NUMBER_FORMAT: &str = "number_format";
const UNDERLINE: &str = "underline";

// ── the rules ─────────────────────────────────────────────────────────────────────────────────

/// The most rows a sheet holds.
fn sheet_row_max() -> u64 {
    *sheet_row_limit()
}

/// The most columns a sheet holds.
fn sheet_column_max() -> usize {
    usize::try_from(*sheet_column_limit()).unwrap_or(usize::MAX)
}

/// The last column a sheet holds, in the letters a refusal names it by.
fn last_column_name() -> String {
    column_letters(sheet_column_max().saturating_sub(1))
}

// ── the entry point ───────────────────────────────────────────────────────────────────────────
/// The keys one workbook edit operation reads, beside `op`.
fn allowed_keys(op: &str) -> Option<Vec<&'static str>> {
    Some(match op {
        "set_cell" => vec!["sheet", "cell", "value", "number_format", "hyperlink"],
        "clear_cell" => vec!["sheet", "cell"],
        "format_cells" => vec![
            "sheet",
            "range",
            "column",
            "row",
            "width_chars",
            "height_points",
        ],
        "insert_row" | "delete_row" => vec!["sheet", "row"],
        "insert_column" | "delete_column" => vec!["sheet", "column"],
        "merge_cells" | "unmerge_cells" => vec!["sheet", "range"],
        "add_sheet" => vec!["name"],
        "rename_sheet" => vec!["sheet", "name"],
        "delete_sheet" => vec!["sheet"],
        "move_sheet" => vec!["sheet", "to"],
        "add_image" => vec!["sheet", "cell", "image", "width", "height"],
        "define_name" => vec!["name", "reference", "sheet"],
        "rename_name" => vec!["name", "to", "sheet"],
        "delete_name" => vec!["name", "sheet", "force"],
        "add_comment" => vec![
            "sheet", "cell", "text", "author", "initials", "date", "reply_to",
        ],
        "edit_comment" => vec![
            "sheet", "cell", "comment", "text", "author", "initials", "date",
        ],
        "remove_comment" => vec!["sheet", "cell", "comment"],
        "set_page_setup" => vec![
            "sheet",
            "paper_size",
            "orientation",
            "scale",
            "fit_to_page",
            "fit_to_width",
            "fit_to_height",
            "margins",
        ],
        "set_print_area" => vec!["sheet", "print_area"],
        "add_conditional_format" => conditional::add_rule_keys(),
        "edit_conditional_format" => conditional::rule_keys(),
        "remove_conditional_format" => vec!["sheet", "range", "position"],
        "add_validation" => validation::add_validation_keys(),
        "edit_validation" => validation::validation_keys(),
        "remove_validation" => vec!["sheet", "range", "index"],
        "set_freeze" => vec![
            "sheet",
            "cell",
            "rows",
            "columns",
            "x_split",
            "y_split",
            "top_left_cell",
        ],
        "set_filter" => vec!["sheet", "range", "table", "criteria", "apply"],
        "remove_filter" => vec!["sheet", "table"],
        "set_hidden" => vec!["sheet", "rows", "columns", "hidden"],
        "add_chart" => vec![
            "sheet",
            "cell",
            "width",
            "height",
            "kind",
            "grouping",
            "title",
            "legend",
            "name",
            "range",
            "header_row",
            "header_column",
            "categories",
            "series",
        ],
        "edit_chart" => vec![
            "sheet",
            "chart",
            "kind",
            "grouping",
            "title",
            "legend",
            "range",
            "header_row",
            "header_column",
            "categories",
            "series",
        ],
        "remove_chart" => vec!["sheet", "chart"],
        "add_pivot" => vec![
            "sheet", "cell", "name", "source", "rows", "columns", "values", "filters",
        ],
        "edit_pivot" => vec!["sheet", "pivot", "rows", "columns", "values", "filters"],
        "remove_pivot" => vec!["sheet", "pivot"],
        _ => return None,
    })
}

/// The refusal a walk over a spreadsheet part answers when that part nests past the element-depth
/// bound: the part is well-formed, so the engine's own bound stopped the walk rather than a fault
/// in the document.
pub(super) fn part_too_deep(part: &str) -> Failure {
    Failure::internal(too_deep_note(part))
}

/// Carry out the workbook edits, in the order the call states them, and raise the two notes a
/// workbook with a chart or a pivot owes when the call changed the sheet's content.
///
/// # Errors
///
/// An edit the package cannot carry out: a sheet it does not hold, a cell outside the grid, a
/// part it cannot write into, a part nested past the element-depth bound, or a walk past the work
/// budget. The refusal is the vocabulary's own sentence.
#[cfg(test)]
pub(super) fn edit(editor: &mut Editor, edits: &[Value]) -> Result<(), Failure> {
    edit_with(editor, edits, &crate::FormulaInput::default())
}

pub(super) fn edit_with(
    editor: &mut Editor,
    edits: &[Value],
    formula: &crate::FormulaInput,
) -> Result<(), Failure> {
    // The styles part is taken into hand only by the edits that write a style: the part the
    // workbook's own relationships name, a root a child can be written into, and a part the
    // workbook does not name yet (best effort here, while a styles-writing edit refuses a workbook
    // whose relationships cannot name one — see [`styles::commit_styles`]).
    let mut styles_name: Option<String> = None;
    for edit in edits {
        let operation = edit.get("op").and_then(Value::as_str).unwrap_or_default();
        let extra: &[&str] = if operation == "format_cells" {
            styles::STYLE_PROPERTIES
        } else {
            &[]
        };
        let keys = allowed_keys(operation);
        super::refuse_edit_properties(edit, keys.as_deref(), extra)?;
        if let Some(sheet) = edit.get("sheet").and_then(Value::as_str) {
            pivot::refuse_edit_inside_display(editor, sheet, operation, edit)?;
        }
        match operation {
            "set_cell" => set_cell(editor, edit, &mut styles_name)?,
            "clear_cell" => clear_cell(editor, edit)?,
            "format_cells" => styles::format_cells_edit(editor, edit, &mut styles_name)?,
            "insert_row" => shift::insert_row(editor, edit)?,
            "delete_row" => shift::delete_row(editor, edit)?,
            "insert_column" => shift::insert_column(editor, edit)?,
            "delete_column" => shift::delete_column(editor, edit)?,
            "merge_cells" => sheets::merge_cells(editor, edit)?,
            "unmerge_cells" => sheets::unmerge_cells(editor, edit)?,
            "add_sheet" => sheets::add_sheet(editor, edit)?,
            "rename_sheet" => sheets::rename_sheet(editor, edit)?,
            "delete_sheet" => sheets::delete_sheet(editor, edit)?,
            "move_sheet" => sheets::move_sheet(editor, edit)?,
            "add_image" => sheets::add_image(editor, edit)?,
            "add_comment" => comments::add_comment(editor, edit)?,
            "edit_comment" => comments::edit_comment(editor, edit)?,
            "remove_comment" => comments::remove_comment(editor, edit)?,
            "define_name" => names::define_name(editor, edit)?,
            "rename_name" => names::rename_name(editor, edit)?,
            "delete_name" => names::delete_name(editor, edit)?,
            "set_page_setup" => page::set_page_setup(editor, edit)?,
            "set_print_area" => page::set_print_area(editor, edit)?,
            "add_conditional_format" => {
                conditional::add_conditional_format(editor, edit, &mut styles_name)?;
            }
            "edit_conditional_format" => {
                conditional::edit_conditional_format(editor, edit, &mut styles_name)?;
            }
            "remove_conditional_format" => {
                conditional::remove_conditional_format(editor, edit)?;
            }
            "add_validation" => validation::add_validation(editor, edit)?,
            "edit_validation" => validation::edit_validation(editor, edit)?,
            "remove_validation" => validation::remove_validation(editor, edit)?,
            "set_freeze" => view::set_freeze(editor, edit)?,
            "set_filter" => view::set_filter(editor, edit, formula)?,
            "remove_filter" => view::remove_filter(editor, edit)?,
            "set_hidden" => view::set_hidden(editor, edit)?,
            "add_chart" => chart::add_chart(editor, edit, formula)?,
            "edit_chart" => chart::edit_chart(editor, edit, formula)?,
            "remove_chart" => chart::remove_chart(editor, edit)?,
            "add_pivot" => pivot::add_pivot(editor, edit, formula)?,
            "edit_pivot" => pivot::edit_pivot(editor, edit, formula)?,
            "remove_pivot" => pivot::remove_pivot(editor, edit)?,
            _ => {
                // The operation surface refuses an unknown edit name before dispatch, so reaching
                // this is an engine defect.
                return Err(Failure::engine());
            }
        }
    }
    // The charts and pivots this call changed read the sheets as the whole call leaves them: their
    // caches and displayed cells are computed now, after the last edit has landed.
    let (pending_charts, stale_charts) = editor.take_chart_caches();
    if !stale_charts.is_empty() {
        chart::recompute_caches(editor, formula, &stale_charts)?;
    }
    let (pending_pivots, stale_pivots) = editor.take_pivot_recomputes();
    if !stale_pivots.is_empty() {
        pivot::recompute(editor, formula, &stale_pivots)?;
    }
    // A chart or a pivot that reads the edited cells keeps the cached values it was written with:
    // its references move, but nothing recomputes its cache. Informational rather than a loss — the
    // condition only knows the sheet's content changed, not that a chart reads those cells. A
    // chart or pivot this call itself changed is recomputed above, and is not noted.
    if editor.cells_changed() {
        let names = editor.part_names();
        let marks = &vocabulary().marks;
        let stale_chart = names
            .iter()
            .any(|name| CHART_PART.is_match(name) && !pending_charts.contains(name));
        if stale_chart {
            editor.note(marks.get("edit_chart_note").to_string(), false);
        }
        let stale_pivot = names
            .iter()
            .any(|name| PIVOT_TABLE_PART.is_match(name) && !pending_pivots.contains(name));
        if stale_pivot {
            editor.note(marks.get("edit_pivot_note").to_string(), false);
        }
    }
    Ok(())
}

// ── the sheet's rows and cells ────────────────────────────────────────────────────────────────

/// One `<row>` of a sheet: where it sits in the part, the number it addresses, whether it states
/// that number itself and its own text.
#[derive(Clone, Debug)]
struct SheetRow {
    start: usize,
    end: usize,
    number: u64,
    stated: bool,
    xml: String,
    scope: xml::ScopeChain,
}

/// One `<c>` of a row: where it sits in the row, the zero-based column it addresses, whether it
/// states that address itself, its own text and the scope enclosing it.
#[derive(Clone, Debug)]
struct SheetCell {
    start: usize,
    end: usize,
    column: usize,
    stated: bool,
    xml: String,
    scope: xml::ScopeChain,
}

/// The `<row>` elements of a sheet, each with the number it holds: a row that left `r` out stands
/// for the one after its predecessor.
///
/// # Errors
///
/// The part opens a `<row>` and never closes it, so its rows cannot be read, or nests past the
/// element-depth bound.
fn sheet_rows(xml_text: &str, part: &str) -> Result<Vec<SheetRow>, Failure> {
    if xml::local_opened_not_closed(xml_text, ROW) {
        return Err(Failure::usage(
            vocabulary().marks.get("edit_rows_unclosed").to_string(),
        ));
    }
    let root_prefix = xml::root_prefix(xml_text);
    let mut number = 0u64;
    Ok(xml::scoped_named_elements(
        xml_text,
        ROW,
        "spreadsheetml",
        &root_prefix,
        &xml::ScopeChain::default(),
    )
    .map_err(|_| part_too_deep(part))?
    .into_iter()
    .map(|element| {
        let text = &xml_text[element.start..element.end];
        let open = xml::open_of_local(text, ROW);
        let stated = xml::attribute_value(open, "r").filter(|value| is_digits(value));
        number = stated
            .and_then(|value| value.parse().ok())
            .unwrap_or_else(|| number.saturating_add(1));
        SheetRow {
            start: element.start,
            end: element.end,
            number,
            stated: stated.is_some(),
            xml: text.to_string(),
            scope: element.scope,
        }
    })
    .collect())
}

/// The `<c>` elements of one row, each with the zero-based column it addresses: a cell that left
/// `r` out stands for the position it sits in.
///
/// # Errors
///
/// The row opens a `<c>` and never closes it, so its cells cannot be read, or nests past the
/// element-depth bound.
fn row_cells(row: &SheetRow, part: &str) -> Result<Vec<SheetCell>, Failure> {
    row_cells_in(&row.xml, &row.scope, part)
}

fn row_cells_in(
    row_xml: &str,
    scope: &xml::ScopeChain,
    part: &str,
) -> Result<Vec<SheetCell>, Failure> {
    if xml::local_opened_not_closed(row_xml, CELL) {
        return Err(Failure::usage(
            vocabulary().marks.get("edit_cells_unclosed").to_string(),
        ));
    }
    let root_prefix = xml::root_prefix(row_xml);
    let mut column = 0usize;
    Ok(
        xml::scoped_named_elements(row_xml, CELL, "spreadsheetml", &root_prefix, scope)
            .map_err(|_| part_too_deep(part))?
            .into_iter()
            .map(|element| {
                let text = &row_xml[element.start..element.end];
                let open = xml::open_of_local(text, CELL);
                let address = xml::attribute_value(open, "r")
                    .and_then(|value| parse_cell(value, Accept::EDIT));
                let index = address
                    .as_ref()
                    .and_then(|address| column_value(address.column.as_ref()?.text))
                    .unwrap_or(column);
                column = index.saturating_add(1);
                SheetCell {
                    start: element.start,
                    end: element.end,
                    column: index,
                    stated: address.is_some(),
                    xml: text.to_string(),
                    scope: element.scope,
                }
            })
            .collect(),
    )
}

/// The largest row number and column the sheet's cells use, for the reach of a row or column
/// operation.
///
/// # Errors
///
/// The part's rows or cells cannot be read.
fn used_range(sheet: &str, part: &str) -> Result<(u64, usize), Failure> {
    let mut row_max = 0u64;
    let mut column_max = 0usize;
    for row in sheet_rows(sheet, part)? {
        row_max = row_max.max(row.number);
        for cell in row_cells(&row, part)? {
            column_max = column_max.max(cell.column.saturating_add(1));
        }
    }
    Ok((row_max, column_max))
}

// ── the duplicate-address check ────────────────────────────────────────────────────────────────

/// Rewrite a sheet part: [`Editor::part_edit_guarded`] with this family's own guard — the written
/// part must not hold two elements at an address the part arrived as holding fewer of. A reader
/// offers to repair such a part, and the reply would pass it off as a success.
///
/// # Errors
///
/// The part nests past the element-depth bound, the walk takes the call past its work budget, the
/// change itself refuses, or the written part states an address twice.
pub(super) fn sheet_edit(
    editor: &mut Editor,
    part: &str,
    name: &str,
    change: impl FnOnce(&str, &mut Editor) -> Result<String, Failure>,
) -> Result<(), Failure> {
    sheet_part_edit(editor, part, name, true, true, change)
}

/// Rewrite a sheet part for a rule edit, whose own emit already normalizes the rules.
pub(super) fn sheet_rule_edit(
    editor: &mut Editor,
    part: &str,
    name: &str,
    change: impl FnOnce(&str, &mut Editor) -> Result<String, Failure>,
) -> Result<(), Failure> {
    sheet_part_edit(editor, part, name, true, false, change)
}

/// Rewrite a sheet part for a view-only edit — freeze, filter, hidden rows and columns — which a
/// protected sheet allows.
pub(super) fn sheet_view_edit(
    editor: &mut Editor,
    part: &str,
    change: impl FnOnce(&str, &mut Editor) -> Result<String, Failure>,
) -> Result<(), Failure> {
    sheet_part_edit(editor, part, "", false, false, change)
}

fn sheet_part_edit(
    editor: &mut Editor,
    part: &str,
    name: &str,
    check_protected: bool,
    normalize: bool,
    change: impl FnOnce(&str, &mut Editor) -> Result<String, Failure>,
) -> Result<(), Failure> {
    editor.part_edit_guarded(
        part,
        |text, editor| {
            ensure_worksheet_root(text)?;
            if check_protected {
                ensure_unprotected(text, name)?;
            }
            if xml::nests_too_deep(text) {
                return Err(part_too_deep(part));
            }
            let changed = change(text, editor)?;
            if changed == text {
                return Ok(changed);
            }
            Ok(if normalize {
                rules::normalize_sheet_charged(editor, &changed, part)?
            } else {
                changed
            })
        },
        |before, after| check_repeat(before, after, part),
    )
}

/// Refuse a sheet part whose root is not a `<worksheet>` element in the spreadsheetml namespace.
///
/// # Errors
///
/// The part has no root or opens another element as its root.
pub(super) fn ensure_worksheet_root(sheet: &str) -> Result<(), Failure> {
    if xml::root_element(sheet).is_some_and(|root| xml::local_of(root.name) == "worksheet")
        && xml::root_namespace_prefix(sheet, "spreadsheetml").is_some()
    {
        return Ok(());
    }
    Err(Failure::usage(
        vocabulary().marks.get("edit_worksheet_root").to_string(),
    ))
}

/// Refuse a protected sheet for an edit that changes something beside the sheet part itself.
pub(super) fn ensure_sheet_unprotected(
    editor: &mut Editor,
    part: &str,
    name: &str,
) -> Result<(), Failure> {
    if let Some(text) = editor.read(part)? {
        ensure_unprotected(&text, name)?;
    }
    Ok(())
}

/// Whether a sheet's `<sheetProtection>` protects its content: only its own `sheet` flag counts,
/// and an element that states it is off is not protected.
pub(super) fn sheet_is_protected(sheet: &str) -> bool {
    let Some(protection) = xml::root_child_in_scope(
        sheet,
        "sheetProtection",
        "spreadsheetml",
        &xml::root_prefix(sheet),
    ) else {
        return false;
    };
    let open = xml::open_of_local(&protection.text, "sheetProtection");
    xml::attribute_value(open, "sheet").is_some_and(|value| is_true(value.trim()))
}

/// Refuse a sheet whose `<sheetProtection>` protects its content: an edit that changes what the
/// sheet states, rather than what a cell shows, does not run on a protected sheet.
///
/// # Errors
///
/// The sheet states `<sheetProtection sheet="1">` or `sheet="true"`; an absent `sheet` is the
/// format's own unprotected default.
pub(super) fn ensure_unprotected(sheet: &str, name: &str) -> Result<(), Failure> {
    if !sheet_is_protected(sheet) {
        return Ok(());
    }
    Err(Failure::usage(vocabulary().marks.format(
        "edit_sheet_protected",
        &[("name", &quoted_name(name))],
    )))
}

/// How many elements a sheet part holds at each address, in the order the addresses were first
/// met. An address is a row as `#3` or a cell by its reference folded to upper case, so two
/// spellings of one address are one key; an element that states no `r` of its own counts at the
/// position the format's inference gives it.
#[derive(Default)]
struct AddressCounts {
    order: Vec<String>,
    counts: HashMap<String, usize>,
}

impl AddressCounts {
    /// Count one more element at `address`.
    fn bump(&mut self, address: String) {
        if let Some(count) = self.counts.get_mut(&address) {
            *count += 1;
        } else {
            self.order.push(address.clone());
            self.counts.insert(address, 1);
        }
    }

    /// How many elements the part holds at `address`.
    fn count(&self, address: &str) -> usize {
        self.counts.get(address).copied().unwrap_or(0)
    }
}

/// The first address `after` holds more elements at than `before` did, or `None` when there is
/// none to tell. A repeat counts only where the part the edit was built from held fewer there, so
/// a repeat that part arrived with is passed over where it stands; a part whose rows cannot be read
/// is not refused for the check's own sake.
fn added_repeat(before: &str, after: &str, part: &str) -> Option<String> {
    let was = address_counts(before, part)?;
    let now = address_counts(after, part)?;
    now.order
        .iter()
        .find(|address| now.count(address) > 1 && now.count(address) > was.count(address))
        .cloned()
}

/// The counts of a sheet part's rows and cells, or `None` for a part whose rows or cells a reader
/// refuses because one is opened and never closed.
fn address_counts(sheet: &str, part: &str) -> Option<AddressCounts> {
    let mut counts = AddressCounts::default();
    for row in sheet_rows(sheet, part).ok()? {
        counts.bump(format!("#{}", row.number));
        for cell in row_cells(&row, part).ok()? {
            counts.bump(
                xml::attribute_value(xml::open_of_local(&cell.xml, CELL), "r")
                    .filter(|value| parse_cell(value, Accept::EDIT).is_some())
                    .map_or_else(
                        || format!("{}{}", column_letters(cell.column), row.number),
                        str::to_uppercase,
                    ),
            );
        }
    }
    Some(counts)
}

/// The check [`sheet_edit`] runs before storing a sheet: refuse a written part that states an
/// address twice where the part it was built from held fewer.
fn check_repeat(before: &str, after: &str, part: &str) -> Result<(), Failure> {
    if let Some(repeated) = added_repeat(before, after, part) {
        let address = address_label(&repeated);
        return Err(Failure::usage(
            vocabulary()
                .marks
                .format("edit_sheet_repeat_address", &[("address", &address)]),
        ));
    }
    Ok(())
}

/// The words an answer names one of those addresses by.
fn address_label(address: &str) -> String {
    let marks = &vocabulary().marks;
    address.strip_prefix('#').map_or_else(
        || marks.format("edit_cell_address", &[("reference", address)]),
        |number| marks.format("edit_row_address", &[("number", number)]),
    )
}

/// The `<col>` entries of a sheet's block: the text each is spelled with, its 1-based `min`/`max`
/// span (`None` for one a reader cannot place, which therefore covers no column) and the `style`
/// it states. The entries are kept as text, so a block rewritten from them keeps every entry it
/// does not name byte for byte.
#[derive(Clone, Debug)]
pub(super) struct ColEntry {
    text: String,
    min: Option<u64>,
    max: Option<u64>,
    style: Option<String>,
}

/// A sheet's `<col>` entries in the file's own order, `[]` for a sheet with no block at all. Stops
/// silently at the part's element-depth bound.
fn col_entries(sheet: &str) -> Vec<ColEntry> {
    let root_prefix = xml::root_prefix(sheet);
    let Some(block) = xml::root_child_in_scope(sheet, "cols", "spreadsheetml", &root_prefix) else {
        return Vec::new();
    };
    let Ok(outer) = xml::namespace_layers_at(sheet, block.start) else {
        return Vec::new();
    };
    xml::child_elements_in_scope(
        &block.text,
        "cols",
        COL,
        &outer,
        "spreadsheetml",
        &root_prefix,
    )
    .into_iter()
    .map(|text| {
        let open = xml::open_of_local(text, COL);
        let min = xml::attribute_value(open, "min")
            .filter(|value| is_digits(value))
            .and_then(|value| value.parse().ok());
        let max = xml::attribute_value(open, "max")
            .filter(|value| is_digits(value))
            .and_then(|value| value.parse().ok())
            .or(min);
        ColEntry {
            text: text.to_string(),
            min,
            max,
            style: xml::attribute_value(open, "style")
                .filter(|value| is_digits(value))
                .map(str::to_string),
        }
    })
    .collect()
}

/// One contiguous segment of a `<cols>` block, carrying the source entry's index so a block
/// keeps an unplaceable entry's position relative to the entries around it.
#[derive(Clone)]
pub(super) struct ColSegment {
    pub(super) min: u64,
    pub(super) max: u64,
    pub(super) text: String,
    pub(super) source: usize,
}

/// The placeable segments of a `<cols>` block split at boundaries, and the texts of entries a
/// reader cannot place with their source index.
pub(super) type ColSplit = (Vec<ColSegment>, Vec<(usize, String)>);

/// The placeable span of `entry` split at the boundaries of ascending `ordered`: its low and high
/// column and the slice of `ordered` that falls inside the span.
fn entry_span(entry: &ColEntry, ordered: &[u64]) -> Option<(u64, u64, std::ops::Range<usize>)> {
    let min = entry.min?;
    let max = entry.max?.max(min);
    let from = ordered.partition_point(|&boundary| boundary <= min);
    let to = ordered.partition_point(|&boundary| boundary <= max);
    Some((min, max, from..to))
}

/// Split the sheet's `<col>` entries at every boundary in `bounds`: the placeable segments and the
/// texts of entries a reader cannot place with their source index, which cover no column and are
/// carried through verbatim.
pub(super) fn split_cols(entries: &[ColEntry], bounds: &BTreeSet<u64>) -> ColSplit {
    let ordered: Vec<u64> = bounds.iter().copied().collect();
    let mut segments = Vec::new();
    let mut unplaceable = Vec::new();
    for (source, entry) in entries.iter().enumerate() {
        let Some((min, max, span)) = entry_span(entry, &ordered) else {
            unplaceable.push((source, entry.text.clone()));
            continue;
        };
        let mut starts: Vec<u64> = vec![min];
        starts.extend_from_slice(&ordered[span]);
        for (index, start) in starts.iter().enumerate() {
            let end = starts
                .get(index.saturating_add(1))
                .map_or(max, |next| next.saturating_sub(1));
            let text = if entry.min == Some(*start) && entry.max == Some(end) {
                entry.text.clone()
            } else {
                xml::set_xml_attribute(
                    &xml::set_xml_attribute(&entry.text, "min", Some(&start.to_string())),
                    "max",
                    Some(&end.to_string()),
                )
            };
            segments.push(ColSegment {
                min: *start,
                max: end,
                text,
                source,
            });
        }
    }
    (segments, unplaceable)
}

/// [`split_cols`] charging the output it will build against `editor`'s work budget before
/// allocating it; a crafted sheet with many entries and many boundaries cannot expand past the
/// budget.
///
/// # Errors
///
/// The projected walk takes the call past the vocabulary's edit-work bound.
pub(super) fn split_cols_charged(
    editor: &mut Editor,
    entries: &[ColEntry],
    bounds: &BTreeSet<u64>,
) -> Result<ColSplit, Failure> {
    if bounds.is_empty() {
        return Ok(split_cols(entries, bounds));
    }
    let ordered: Vec<u64> = bounds.iter().copied().collect();
    let mut work = 0usize;
    for entry in entries {
        let segments = entry_span(entry, &ordered).map_or(1, |(_, _, span)| span.len() + 1);
        work = work
            .saturating_add(segments.saturating_mul(code_units(&entry.text).saturating_add(64)));
    }
    editor.charge(work)?;
    Ok(split_cols(entries, bounds))
}

/// The order a column without an entry of its own takes among the block's existing entries.
pub(super) fn col_insertion_source(entries: &[ColEntry], column: u64) -> usize {
    entries
        .iter()
        .position(|entry| entry.min.is_some_and(|min| min > column))
        .unwrap_or(entries.len())
}

/// One entry of a written `<cols>` block: a placeable segment or an unplaceable entry carried
/// verbatim.
enum ColItem {
    Segment(ColSegment),
    Preserved(String),
}

/// Write the `<cols>` block back, merging adjacent segments with identical attributes when `merge`;
/// the block's own open tag is carried through, and each unplaceable entry keeps its position among
/// the entries its source index puts it between.
pub(super) fn write_cols(
    sheet: &str,
    segments: &[ColSegment],
    preserved: &[(usize, String)],
    merge: bool,
) -> Result<String, Failure> {
    let mut items: Vec<(usize, u64, ColItem)> = segments
        .iter()
        .map(|segment| {
            (
                segment.source,
                segment.min,
                ColItem::Segment(segment.clone()),
            )
        })
        .chain(
            preserved
                .iter()
                .map(|(source, text)| (*source, 0, ColItem::Preserved(text.clone()))),
        )
        .collect();
    items.sort_by_key(|(source, order, _)| (*source, *order));
    let signature = |text: &str| -> String {
        let open = xml::open_of_local(text, COL);
        xml::set_xml_attribute(
            &xml::set_xml_attribute(open, "min", Some("0")),
            "max",
            Some("0"),
        )
    };
    let mut ordered: Vec<ColItem> = Vec::new();
    for (_, _, item) in items {
        let ColItem::Segment(segment) = item else {
            ordered.push(item);
            continue;
        };
        if merge
            && let Some(ColItem::Segment(last)) = ordered.last_mut()
            && last.max.saturating_add(1) == segment.min
            && signature(&last.text) == signature(&segment.text)
        {
            last.max = segment.max;
            last.text = xml::set_xml_attribute(&last.text, "max", Some(&last.max.to_string()));
            continue;
        }
        ordered.push(ColItem::Segment(segment));
    }
    let prefix = xml::root_prefix(sheet);
    let block = xml::writable_root_child_in_scope(
        sheet,
        "cols",
        "spreadsheetml",
        &prefix,
        "the sheet part",
    )?;
    if ordered.is_empty() {
        if let Some(block) = block {
            return Ok(format!("{}{}", &sheet[..block.start], &sheet[block.end..]));
        }
        return Ok(sheet.to_string());
    }
    let existing = block
        .as_ref()
        .map(|block| xml::open_of_local(&block.text, "cols"));
    let (open, name) = existing.map_or_else(
        || {
            let name = xml::qualified_local(&prefix, "cols");
            (format!("<{name}>"), name)
        },
        |open| {
            let name = xml::first_tag_name(open)
                .map_or_else(|| xml::qualified_local(&prefix, "cols"), str::to_string);
            (xml::open_to_paired(open), name)
        },
    );
    let mut children = String::new();
    for item in ordered {
        match item {
            ColItem::Segment(segment) => children.push_str(&segment.text),
            ColItem::Preserved(text) => children.push_str(&text),
        }
    }
    let rebuilt = format!("{open}{children}</{name}>");
    if let Some(block) = block {
        return Ok(format!(
            "{}{rebuilt}{}",
            &sheet[..block.start],
            &sheet[block.end..]
        ));
    }
    insert_worksheet_child(sheet, "cols", &rebuilt)
}

/// A `<c>`'s own `s=` index, or `None` when it states none.
pub(super) fn style_of(cell: &str) -> Option<String> {
    style_in_open(xml::open_of_local(cell, CELL))
}

/// The `s=` index an open tag states, or `None` when it states none.
fn style_in_open(open: &str) -> Option<String> {
    xml::attribute_value(open, "s")
        .filter(|value| is_digits(value))
        .map(str::to_string)
}

// ── the workbook's sheet list ────────────────────────────────────────────────────────────────

/// One `<sheet>` of the workbook's own list: its name, the `state` it declares (absent for a
/// visible sheet), its `sheetId` and `r:id`, the part it addresses, whether a relationship named
/// that part, and the element's own text and span in the workbook.
#[derive(Clone, Debug)]
struct WorkbookSheet {
    name: String,
    state: Option<String>,
    sheet_id: Option<u64>,
    id: Option<String>,
    rel_type: Option<String>,
    part: String,
    named: bool,
    text: String,
    start: usize,
    end: usize,
}

/// The workbook's sheet list, with the workbook text it was read from (`None` for a package whose
/// workbook part is missing).
struct SheetList {
    workbook: Option<String>,
    sheets: Vec<WorkbookSheet>,
}

/// The workbook's sheets in its own order: each `<sheet>`'s name, state, ids and the part it
/// addresses, resolved through the workbook's relationships by the one OPC resolver, with the
/// conventional part name for that position as the fallback a package that names no relationship
/// gets.
///
/// # Errors
///
/// A walk over the workbook or its relationships takes the call past its work budget.
fn workbook_sheet_list(editor: &mut Editor) -> Result<SheetList, Failure> {
    let Some(workbook) = editor.read(WORKBOOK)? else {
        return Ok(SheetList {
            workbook: None,
            sheets: Vec::new(),
        });
    };
    let relations = relationships(&editor.read(WORKBOOK_RELS)?.unwrap_or_default());
    let sheets = xml::element_pattern("sheet")
        .find_iter(&workbook)
        .enumerate()
        .map(|(index, found)| {
            let text = found.as_str();
            let open = xml::open_tag_of(text, "sheet");
            let id = xml::attribute_value(open, "r:id");
            let relation = id.and_then(|id| relations.iter().find(|entry| entry.id == id));
            let target = relation.map(|entry| entry.target.as_str());
            WorkbookSheet {
                name: xml::x_string_attribute(open, "name").unwrap_or_default(),
                state: xml::attribute_value(open, "state").map(str::to_string),
                sheet_id: xml::attribute_value(open, "sheetId")
                    .filter(|value| is_digits(value))
                    .and_then(|value| value.parse().ok()),
                id: id.map(str::to_string),
                rel_type: relation.map(|entry| entry.kind.clone()),
                part: target.map_or_else(
                    || {
                        format!(
                            "{XLSX_WORKSHEETS_PREFIX}sheet{}.xml",
                            index.saturating_add(1)
                        )
                    },
                    |target| resolve_part(XLSX_BASE, target),
                ),
                named: target.is_some(),
                text: text.to_string(),
                start: found.start(),
                end: found.end(),
            }
        })
        .collect();
    Ok(SheetList {
        workbook: Some(workbook),
        sheets,
    })
}

/// The part a sheet NAME addresses, through the workbook and its relationships, together with the
/// workbook text and the entries the name was found among.
struct SheetRef {
    part: String,
    name: String,
    index: usize,
    sheets: Vec<WorkbookSheet>,
    workbook: String,
}

/// The sheet names listed the way a missing-sheet refusal names them.
fn listed_sheet_names<'a>(names: impl IntoIterator<Item = &'a str>) -> String {
    let marks = &vocabulary().marks;
    let names: Vec<&str> = names.into_iter().collect();
    let listed = xml::listed(&names, "or");
    if listed.is_empty() {
        marks.get("edit_sheet_none").to_string()
    } else {
        listed
    }
}

/// The part a sheet name addresses. The name is matched the way Excel matches one — ignoring case,
/// in the workbook's own order — while a refusal keeps the file's spelling. A chart sheet is a
/// `<sheet>` in the same list and not a worksheet, so naming one is refused with that reason.
///
/// # Errors
///
/// The workbook has no sheet of that name, the sheet is not a worksheet, or the part it names is
/// not in the package.
fn sheet_part(editor: &mut Editor, name: Option<&str>) -> Result<SheetRef, Failure> {
    let marks = &vocabulary().marks;
    let SheetList { workbook, sheets } = workbook_sheet_list(editor)?;
    let wanted = name.map(str::to_lowercase);
    let index = wanted.and_then(|wanted| {
        sheets
            .iter()
            .position(|sheet| sheet.name.to_lowercase() == wanted)
    });
    let Some(index) = index else {
        let has = listed_sheet_names(sheets.iter().map(|sheet| sheet.name.as_str()));
        let shown_name =
            name.map_or_else(|| marks.get("edit_absent_value").to_string(), quoted_name);
        return Err(Failure::usage(marks.format(
            "edit_sheet_missing",
            &[("name", &shown_name), ("sheets", &has)],
        )));
    };
    let entry = sheets[index].clone();
    let sheet_name = entry.name.clone();
    let chart = entry.part.starts_with(CHARTSHEETS_DIRECTORY)
        || entry
            .rel_type
            .as_ref()
            .is_some_and(|kind| kind.ends_with(REL_CHARTSHEET));
    if chart
        || entry
            .rel_type
            .as_ref()
            .is_some_and(|kind| !kind.ends_with(REL_WORKSHEET))
    {
        return Err(Failure::usage(marks.format(
            if chart {
                "edit_sheet_is_chart"
            } else {
                "edit_sheet_not_worksheet"
            },
            &[("name", &quoted_name(&sheet_name))],
        )));
    }
    if !editor.holds(&entry.part) {
        return Err(Failure::usage(if entry.named {
            marks.format(
                "edit_sheet_part_missing",
                &[("name", &quoted_name(&sheet_name)), ("part", &entry.part)],
            )
        } else {
            marks.format(
                "edit_sheet_no_part",
                &[("name", &quoted_name(&sheet_name)), ("part", &entry.part)],
            )
        }));
    }
    Ok(SheetRef {
        part: entry.part,
        name: sheet_name,
        index,
        sheets,
        workbook: workbook.unwrap_or_default(),
    })
}

// ── addresses ────────────────────────────────────────────────────────────────────────────────

/// The row and zero-based column an A1 address names.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Address {
    row: u64,
    column: usize,
}

/// The row and zero-based column an A1 address names, refusing a reference to a cell no
/// workbook's grid holds.
///
/// # Errors
///
/// The value is not an A1 address, or the cell it names is outside the grid.
fn cell_address(value: Option<&Value>, what: &str) -> Result<Address, Failure> {
    let marks = &vocabulary().marks;
    let text = value.and_then(Value::as_str);
    let matched = text.and_then(split_address);
    let Some((letters, digits)) = matched else {
        return Err(Failure::usage(marks.format(
            "edit_address_shape",
            &[("what", what), ("value", &stringified(value))],
        )));
    };
    let row_max = sheet_row_max();
    let row = digits.parse::<u64>().unwrap_or(u64::MAX);
    if row < 1 || row > row_max {
        return Err(Failure::usage(marks.format(
            "edit_address_row",
            &[
                ("what", what),
                ("value", text.unwrap_or_default()),
                ("max", &row_max.to_string()),
            ],
        )));
    }
    let Some(column) = column_value(letters) else {
        return Err(Failure::usage(marks.format(
            "edit_address_column",
            &[
                ("what", what),
                ("value", text.unwrap_or_default()),
                ("last", &last_column_name()),
            ],
        )));
    };
    if column.saturating_add(1) > sheet_column_max() {
        return Err(Failure::usage(marks.format(
            "edit_address_column",
            &[
                ("what", what),
                ("value", text.unwrap_or_default()),
                ("last", &last_column_name()),
            ],
        )));
    }
    Ok(Address { row, column })
}

/// The letters and digits of an A1 reference, `None` for a value in another shape.
fn split_address(value: &str) -> Option<(&str, &str)> {
    let address = parse_cell(value, Accept::EDIT)?;
    Some((address.column?.text, address.row?.text))
}

/// The row a caller's own `row` field names.
///
/// # Errors
///
/// The value is not a whole number inside the sheet's grid.
fn row_number(value: Option<&Value>) -> Result<u64, Failure> {
    let max = sheet_row_max();
    let whole = value
        .and_then(Value::as_number)
        .and_then(serde_json::Number::as_u64)
        .filter(|whole| (1..=max).contains(whole));
    whole.ok_or_else(|| {
        Failure::usage(vocabulary().marks.format(
            "edit_row_number",
            &[("max", &max.to_string()), ("value", &stringified(value))],
        ))
    })
}

/// The 1-based column a caller's own `column` field names: one to three UPPERCASE letters.
///
/// # Errors
///
/// The value is not such a spelling, or it names a column outside the grid.
fn column_number(value: Option<&Value>) -> Result<u64, Failure> {
    let text = value.and_then(Value::as_str);
    let shape = text.is_some_and(|text| {
        (1..=COLUMN_LETTERS_MAX).contains(&text.chars().count())
            && text.chars().all(|character| character.is_ascii_uppercase())
    });
    let column = text.filter(|_| shape).and_then(column_value);
    match column {
        Some(column) if column.saturating_add(1) <= sheet_column_max() => {
            Ok(u64::try_from(column.saturating_add(1)).unwrap_or(u64::MAX))
        }
        _ => Err(Failure::usage(vocabulary().marks.format(
            "edit_column_letters",
            &[
                ("last", &last_column_name()),
                ("value", &stringified(value)),
            ],
        ))),
    }
}

/// A name written into the workbook, refused when ECMA-376 would not accept it: an office
/// application offers to repair a workbook whose sheet name it refuses, while the call would
/// report success. Length is counted in characters, the unit the rule states.
///
/// # Errors
///
/// The name is not text, is outside the length the rule states, or holds a forbidden character.
pub(super) fn check_sheet_name(value: Option<&Value>, where_: &str) -> Result<String, Failure> {
    let marks = &vocabulary().marks;
    let Some(name) = value.and_then(Value::as_str) else {
        return Err(Failure::usage(marks.format(
            "edit_sheet_name_text",
            &[("where", where_), ("value", &interpolated(value))],
        )));
    };
    let max = *sheet_name_max();
    let length = u64::try_from(name.chars().count()).unwrap_or(u64::MAX);
    if length < 1 || length > max {
        return Err(Failure::usage(marks.format(
            "edit_sheet_name_length",
            &[("where", where_), ("max", &max.to_string()), ("name", name)],
        )));
    }
    let forbidden = sheet_name_forbidden();
    if name.chars().any(|character| forbidden.contains(character)) {
        return Err(Failure::usage(marks.format(
            "edit_sheet_name_forbidden",
            &[
                ("where", where_),
                ("forbidden", &quoted(forbidden)),
                ("name", name),
            ],
        )));
    }
    Ok(name.to_string())
}

// ── the cells a value makes ──────────────────────────────────────────────────────────────────

/// The formula a `{"formula": …}` cell holds: the object names `formula` alone, and the text —
/// with its one optional leading `=` and the spacing removed — is a formula.
///
/// # Errors
///
/// The object names another key too, holds no formula, or holds one that is itself an `=`.
fn formula_of(reference: &str, value: &Value) -> Result<String, Failure> {
    let text = value
        .get("formula")
        .and_then(Value::as_str)
        .unwrap_or_default();
    let trimmed = text.trim();
    let formula = trimmed.strip_prefix('=').map_or(trimmed, str::trim);
    let keys = value.as_object().map_or(0, |object| {
        object.values().filter(|value| !value.is_null()).count()
    });
    if keys == 1 && !formula.is_empty() && !formula.starts_with('=') {
        return Ok(formula.to_string());
    }
    Err(Failure::usage(
        vocabulary()
            .marks
            .format("edit_formula_shape", &[("reference", reference)]),
    ))
}

/// A formula as a file stores it.
///
/// Excel writes a function it added after the format's first edition behind `_xlfn.` — or
/// `_xlfn._xlws.` for the two the worksheet-function library owns — the implicit-intersection `@`
/// as `_xlfn.SINGLE(…)` and the spill `#` as `_xlfn.ANCHORARRAY(…)`. A file that states the
/// function-bar spelling instead is one another program reads as `#NAME?` the moment it
/// recalculates, so the text a caller states is translated here, once, before it is written.
///
/// A `#` or `@` inside a table's brackets is the table's own, and the formula lexer is what says
/// so: the spans it marks are copied as the caller wrote them. A formula the lexer cannot read is
/// written as it stands.
pub(crate) fn stored_formula(formula: &str) -> String {
    let Some(spans) = verbatim(formula) else {
        return formula.to_owned();
    };
    let characters: Vec<char> = formula.chars().collect();
    // The lexer's spans are byte offsets and this scan counts characters, so each byte offset is
    // read as the character that stands at it.
    let mut characters_at = Vec::with_capacity(formula.len() + 1);
    let mut count = 0usize;
    for character in &characters {
        for _ in 0..character.len_utf8() {
            characters_at.push(count);
        }
        count += 1;
    }
    characters_at.push(count);
    let mut verbatim: VecDeque<(usize, usize)> = spans
        .into_iter()
        .map(|(start, end)| (characters_at[start], characters_at[end]))
        .collect();
    let mut out = String::with_capacity(formula.len());
    // Where in `out` the primary expression that just ended began, so a `#` can wrap it.
    let mut primary: Option<usize> = None;
    // Each open bracket's own offset and the primary it sits inside, and how many `@`s wait for
    // their operand to end.
    let mut brackets: Vec<(usize, Option<usize>)> = Vec::new();
    let mut singles = 0usize;
    let mut index = 0;
    while index < characters.len() {
        // A span the scan has passed is dropped, so one it entered part-way cannot block the next.
        while verbatim.front().is_some_and(|&(_, end)| end <= index) {
            verbatim.pop_front();
        }
        if let Some(&(start, end)) = verbatim.front()
            && start <= index
        {
            let at = out.len();
            out.extend(&characters[index..end]);
            primary.get_or_insert(at);
            index = end;
            continue;
        }
        let character = characters[index];
        match character {
            '"' | '\'' => {
                let start = out.len();
                index = copy_quoted(&characters, index, &mut out);
                primary.get_or_insert(start);
            }
            '@' => {
                out.push_str("_xlfn.SINGLE(");
                singles += 1;
                index += 1;
            }
            '#' => {
                match primary.take() {
                    Some(start) => {
                        out.insert_str(start, "_xlfn.ANCHORARRAY(");
                        out.push(')');
                    }
                    None => out.push('#'),
                }
                index += 1;
            }
            '(' => {
                brackets.push((out.len(), primary));
                out.push('(');
                primary = None;
                index += 1;
            }
            ')' => {
                close_singles(&mut out, &mut singles);
                out.push(')');
                // A call's primary is the name it started with; a bracketed expression's is the
                // bracket itself.
                if let Some((start, outer)) = brackets.pop() {
                    primary = outer.or(Some(start));
                }
                index += 1;
            }
            character if is_reference_character(character) => {
                let start = out.len();
                let mut end = index;
                while end < characters.len() && is_reference_character(characters[end]) {
                    end += 1;
                }
                let word: String = characters[index..end].iter().collect();
                if characters.get(end) == Some(&'(')
                    && let Some(prefix) = stored_prefix(&word)
                {
                    out.push_str(prefix);
                }
                out.push_str(&word);
                // A word that follows a reference's own punctuation extends the same primary, so
                // `Data!A1` and `A1:B2` are one primary and a `#` wraps all of it.
                primary.get_or_insert(start);
                index = end;
            }
            other => {
                close_singles(&mut out, &mut singles);
                primary = None;
                out.push(other);
                index += 1;
            }
        }
    }
    close_singles(&mut out, &mut singles);
    out
}

/// Close the `_xlfn.SINGLE(` calls an `@` opened, which end with the primary they prefix.
fn close_singles(out: &mut String, singles: &mut usize) {
    while *singles > 0 {
        out.push(')');
        *singles -= 1;
    }
}

/// Whether `character` continues the run a `#` or `@` wraps: a name's own characters, which the
/// formula lexer states, and the punctuation that joins names into one reference (`Data!A1`,
/// `A1:B2`, `[Book1.xlsx]Sheet1!A1`). A name may be written in any script, so the range of
/// characters is the lexer's to decide and not the ASCII one's.
fn is_reference_character(character: char) -> bool {
    is_word_character(character) || matches!(character, ':' | '!' | '[' | ']')
}

/// Copy the quoted run that starts at `index` — a text literal or a quoted sheet name, with its
/// doubled quote — and answer the index past it.
fn copy_quoted(characters: &[char], index: usize, out: &mut String) -> usize {
    let quote = characters[index];
    out.push(quote);
    let mut index = index + 1;
    while index < characters.len() {
        out.push(characters[index]);
        if characters[index] == quote {
            if characters.get(index + 1) == Some(&quote) {
                out.push(quote);
                index += 2;
                continue;
            }
            return index + 1;
        }
        index += 1;
    }
    index
}

/// One scalar cell's value, as the `<c>` markup states it.
pub(super) enum CellScalar<'a> {
    Number(String),
    Bool(bool),
    Text(&'a str),
    Error(&'a str),
}

/// The `<c>` markup for one scalar value at `reference`, with its style attribute `attribute`.
pub(super) fn scalar_cell_xml(reference: &str, attribute: &str, value: &CellScalar<'_>) -> String {
    match value {
        CellScalar::Number(number) => {
            format!("<c r=\"{reference}\"{attribute}><v>{number}</v></c>")
        }
        CellScalar::Bool(flag) => format!(
            "<c r=\"{reference}\"{attribute} t=\"b\"><v>{}</v></c>",
            u8::from(*flag)
        ),
        CellScalar::Text(text) => format!(
            "<c r=\"{reference}\"{attribute} t=\"inlineStr\"><is><t xml:space=\"preserve\">{}</t></is></c>",
            escaped_x_string(text)
        ),
        CellScalar::Error(error) => {
            format!("<c r=\"{reference}\"{attribute} t=\"e\"><v>{error}</v></c>")
        }
    }
}

/// The `<c>` a value makes at `reference`, with the style a `number_format` chose or the cell's
/// own. Every attribute but the style is dropped: a `cm`/`vm` metadata reference names a value the
/// cell no longer holds. (A refresh, which rewrites a value in place rather than making a new cell,
/// keeps the `cm` record: it is what marks a dynamic array.)
///
/// `omit_empty` is the only difference between the two writers that share this routine: a created
/// sheet leaves an empty text cell out of its row, while an edit writes one — that is how
/// `set_cell` empties a cell — so the two serialisers cannot drift apart.
///
/// # Errors
///
/// The value is a structure that is not a formula cell, or a `null`, which is neither a scalar nor
/// a formula.
pub(super) fn value_cell(
    reference: &str,
    value: &Value,
    style: Option<&str>,
    omit_empty: bool,
) -> Result<String, Failure> {
    let attribute = style.map_or_else(String::new, |style| format!(" s=\"{style}\""));
    if matches!(value, Value::Object(_) | Value::Array(_)) {
        let stated = formula_of(reference, value)?;
        // The format's `<f>` is an `ST_Xstring`, so a character the part cannot hold is written as
        // the format's own `_xHHHH_` escape and a spelling of that escape as `_x005F_`: the text is
        // carried the way a text cell's is, so the escape reads back as the character it stands for.
        return Ok(format!(
            "<c r=\"{reference}\"{attribute}><f>{}</f></c>",
            escaped_x_string(&stored_formula(&stated))
        ));
    }
    match value {
        Value::Number(number) => Ok(scalar_cell_xml(
            reference,
            &attribute,
            &CellScalar::Number(number_text(number)),
        )),
        Value::Bool(flag) => Ok(scalar_cell_xml(
            reference,
            &attribute,
            &CellScalar::Bool(*flag),
        )),
        Value::String(text) if omit_empty && text.is_empty() => Ok(String::new()),
        Value::String(text) => Ok(scalar_cell_xml(
            reference,
            &attribute,
            &CellScalar::Text(text),
        )),
        _ => Err(Failure::usage(vocabulary().marks.format(
            "edit_value_kind",
            &[("what", &format!("cell {reference}"))],
        ))),
    }
}

/// The rectangle a `cell` field names: one A1 cell or an `A1:B2` range.
fn edit_cell_rect(value: Option<&Value>) -> Result<Rect, Failure> {
    if value
        .and_then(Value::as_str)
        .is_some_and(|text| text.contains(':'))
    {
        return grid_rect(value).map_err(Failure::usage);
    }
    let address = cell_address(value, "cell")?;
    Ok(Rect {
        first_row: address.row,
        last_row: address.row,
        first_column: address.column,
        last_column: address.column,
    })
}

fn set_cell(
    editor: &mut Editor,
    edit: &Value,
    styles_name: &mut Option<String>,
) -> Result<(), Failure> {
    let sheet = sheet_part(editor, edit.get("sheet").and_then(Value::as_str))?;
    let rect = edit_cell_rect(edit.get("cell"))?;
    let label = edit.get("cell").and_then(Value::as_str).unwrap_or_default();
    require_range_cap(&rect, label).map_err(Failure::usage)?;
    let link_change = hyperlink::read_change(edit)?;
    let removing = matches!(link_change, Some(hyperlink::LinkChange::Remove));
    // A `set_cell` writes a value; changing a cell's formatting without writing one is
    // `format_cells`' job, so writing through the value path with no value would answer such a
    // request by emptying the cell it was given. An explicit null hyperlink is a removal on its
    // own: it clears only the link and keeps the cell's value.
    let value = match edit.get("value").filter(|value| !value.is_null()) {
        Some(value) => Some(value.clone()),
        None if !removing => {
            return Err(Failure::usage(
                vocabulary().marks.get("edit_set_cell_no_value").to_string(),
            ));
        }
        None => None,
    };
    let format = match edit.get(NUMBER_FORMAT).filter(|value| !value.is_null()) {
        None => None,
        Some(code) => {
            if value.is_none() {
                return Err(Failure::usage(
                    vocabulary().marks.get("edit_set_cell_no_value").to_string(),
                ));
            }
            Some(styles::number_format_only(&edit_text(
                Some(code),
                NUMBER_FORMAT,
            )?))
        }
    };
    let single_cell = rect.first_row == rect.last_row && rect.first_column == rect.last_column;
    let link_range = link_change.is_some();
    if let (false, false) = (single_cell, link_range) {
        return Err(Failure::usage(vocabulary().marks.format(
            "edit_set_cell_range",
            &[("cell", &interpolated(edit.get("cell")))],
        )));
    }
    let part = sheet.part;
    let name = sheet.name;
    let mut resolved: Option<String> = None;
    let mut styles_before: Option<String> = None;
    let mut grown_styles: Option<String> = None;
    let mut rels_before: Option<String> = None;
    let mut rels: Option<String> = None;
    let mut rels_read = false;
    sheet_edit(editor, &part, &name, |sheet_text, editor| {
        let styles = if format.is_some() {
            let (styles_name, styles) = styles::styles_source(editor, styles_name)?;
            resolved = Some(styles_name);
            styles_before = Some(styles.clone());
            Some(styles)
        } else {
            None
        };
        if link_change.is_some() {
            let before = hyperlink::read_rels(editor, &part)?;
            rels.clone_from(&before);
            rels_before = before;
            rels_read = true;
        }
        let (written, grown) = {
            let mut writer = match (&format, styles) {
                (Some(format), Some(styles)) => Some(styles::StyleWriter::new(
                    editor,
                    styles,
                    format,
                    column_style_entries(sheet_text),
                )),
                _ => None,
            };
            let written = match &value {
                Some(value) => write_value_cells(sheet_text, value, &rect, writer.as_mut(), &part)?,
                None => sheet_text.to_string(),
            };
            let grown = writer.map(styles::StyleWriter::into_styles);
            (written, grown)
        };
        grown_styles = grown;
        // A write that landed on the value the cell already held changed no content.
        if written != sheet_text {
            editor.mark_cells();
        }
        let Some(change) = &link_change else {
            return Ok(written);
        };
        let linked = hyperlink::apply_change(editor, &written, &rect, change, &mut rels, &part)?;
        if linked != written {
            editor.mark_cells();
        }
        Ok(linked)
    })?;
    if rels_read {
        hyperlink::commit_rels(editor, &part, rels_before.as_deref(), rels.as_deref())?;
    }
    if let (Some(name), Some(before), Some(after)) = (&resolved, &styles_before, &grown_styles) {
        styles::commit_styles(editor, name, before, after)?;
    }
    Ok(())
}

/// Write one value into every cell of `rect`, applying the format held by `writer` to each cell
/// from the style it already renders as. The sheet is copied once and its rows rewritten in place;
/// rows the sheet states none of are inserted in one pass afterwards.
fn write_value_cells(
    sheet: &str,
    value: &Value,
    rect: &Rect,
    mut writer: Option<&mut styles::StyleWriter<'_>>,
    part: &str,
) -> Result<String, Failure> {
    let rows = sheet_rows(sheet, part)?;
    let prefix = xml::root_prefix(sheet);
    let row_name = xml::qualified_local(&prefix, ROW);
    let mut present = BTreeSet::new();
    let mut out = String::with_capacity(sheet.len());
    let mut copied = 0usize;
    for row in &rows {
        present.insert(row.number);
        if row.number < rect.first_row || row.number > rect.last_row {
            continue;
        }
        let cells = row_cells(row, part)?;
        let row_style = row_style_of(Some(&row.xml));
        let built = write_value_row(
            row,
            &cells,
            row_style.as_deref(),
            rect,
            value,
            &mut writer,
            &prefix,
        )?;
        out.push_str(&sheet[copied..row.start]);
        out.push_str(&built);
        copied = row.end;
    }
    out.push_str(&sheet[copied..]);
    let mut missing: Vec<(u64, String)> = Vec::new();
    for number in rect.first_row..=rect.last_row {
        if present.contains(&number) {
            continue;
        }
        let mut cells = String::new();
        for column in rect.first_column..=rect.last_column {
            let style = value_cell_style(&mut writer, None, None, column)?;
            let reference = format!("{}{number}", column_letters(column));
            let cell = value_cell(&reference, value, style.as_deref(), false)?;
            cells.push_str(&xml::qualify_elements(&prefix, &cell));
        }
        missing.push((
            number,
            format!("<{row_name} r=\"{number}\">{cells}</{row_name}>"),
        ));
    }
    let next = if missing.is_empty() {
        out
    } else {
        insert_rows(&out, &missing, part)?
    };
    Ok(widen_dimension_rect(&next, rect, part)?.unwrap_or(next))
}

/// The row's cells inside `rect` rewritten to `value`: existing cells replaced where they sit,
/// missing columns inserted in address order, cells outside the rectangle untouched.
fn write_value_row(
    row: &SheetRow,
    cells: &[SheetCell],
    row_style: Option<&str>,
    rect: &Rect,
    value: &Value,
    writer: &mut Option<&mut styles::StyleWriter<'_>>,
    prefix: &str,
) -> Result<String, Failure> {
    let in_rect = |column: usize| column >= rect.first_column && column <= rect.last_column;
    let cell = |column: usize,
                existing: Option<&str>,
                writer: &mut Option<&mut styles::StyleWriter<'_>>|
     -> Result<String, Failure> {
        let style = value_cell_style(writer, existing, row_style, column)?;
        let reference = format!("{}{}", column_letters(column), row.number);
        let cell = value_cell(&reference, value, style.as_deref(), false)?;
        Ok(xml::qualify_elements(prefix, &cell))
    };
    if cells.is_empty() {
        let mut added = String::new();
        for column in rect.first_column..=rect.last_column {
            added.push_str(&cell(column, None, writer)?);
        }
        let parts = xml::element_parts_local(&row.xml, ROW);
        let name = xml::first_tag_name(&row.xml)
            .map_or_else(|| xml::qualified_local(prefix, ROW), str::to_string);
        return Ok(match parts {
            Some(parts) => format!("{}{}{added}</{name}>", parts.open, parts.body),
            None => format!("{added}</{name}>"),
        });
    }
    let first = cells.first().map_or(0, |cell| cell.start);
    let last = cells.last().map_or(row.xml.len(), |cell| cell.end);
    let mut out = String::new();
    let mut column = rect.first_column;
    for found in cells {
        while column <= rect.last_column && column < found.column {
            out.push_str(&cell(column, None, writer)?);
            column = column.saturating_add(1);
        }
        if in_rect(found.column) {
            let existing = style_of(&found.xml);
            out.push_str(&cell(found.column, existing.as_deref(), writer)?);
        } else {
            out.push_str(&found.xml);
        }
        column = column.max(found.column.saturating_add(1));
    }
    while column <= rect.last_column {
        out.push_str(&cell(column, None, writer)?);
        column = column.saturating_add(1);
    }
    Ok(format!("{}{out}{}", &row.xml[..first], &row.xml[last..]))
}

/// The style index a written cell takes: the style it already holds, changed by the writer's format.
fn value_cell_style(
    writer: &mut Option<&mut styles::StyleWriter<'_>>,
    existing: Option<&str>,
    row_style: Option<&str>,
    column: usize,
) -> Result<Option<String>, Failure> {
    match writer.as_mut() {
        Some(writer) => Ok(Some((**writer).style_for(existing, row_style, column)?)),
        None => Ok(existing.map(str::to_string)),
    }
}

/// `clear_cell`: the cell's content taken out, its address and style kept.
///
/// # Errors
///
/// The sheet cannot be read, or the cell is not in it.
fn clear_cell(editor: &mut Editor, edit: &Value) -> Result<(), Failure> {
    let sheet = sheet_part(editor, edit.get("sheet").and_then(Value::as_str))?;
    let rect = edit_cell_rect(edit.get("cell"))?;
    let name = sheet.name;
    let cell_text = interpolated(edit.get("cell"));
    let reference = rect_label(&rect);
    let part = sheet.part;
    let mut rels_before: Option<String> = None;
    let mut rels: Option<String> = None;
    let mut rels_read = false;
    let mut split = None;
    sheet_edit(editor, &part, &name, |xml_text, editor| {
        let rows = sheet_rows(xml_text, &part)?;
        let (cleared, cleared_any) = clear_cells_in_rect(xml_text, &rows, &rect, &part)?;
        let linked = hyperlink::covers_rect(&cleared, &rect, &part)?;
        if !cleared_any && !linked {
            return Err(Failure::usage(vocabulary().marks.format(
                "edit_cell_not_in_sheet",
                &[("cell", &cell_text), ("sheet", &quoted_name(&name))],
            )));
        }
        if cleared_any {
            editor.mark_cells();
        }
        if !linked {
            return Ok(cleared);
        }
        rels_before = hyperlink::read_rels(editor, &part)?;
        rels.clone_from(&rels_before);
        rels_read = true;
        let (updated, note) = hyperlink::clear_link(&cleared, &rect, &mut rels, &part)?;
        if updated != cleared {
            editor.mark_cells();
        }
        split = note;
        Ok(updated)
    })?;
    if rels_read {
        hyperlink::commit_rels(editor, &part, rels_before.as_deref(), rels.as_deref())?;
    }
    if let Some(split) = split {
        editor.note(
            vocabulary().marks.format(
                "edit_hyperlink_split",
                &[
                    ("cell", &reference),
                    ("range", &split.range),
                    ("count", &split.count.to_string()),
                    ("ranges", &split.ranges),
                ],
            ),
            false,
        );
    }
    Ok(())
}

/// The sheet with every cell inside `rect` emptied, and whether any cell was emptied.
fn clear_cells_in_rect(
    sheet: &str,
    rows: &[SheetRow],
    rect: &Rect,
    part: &str,
) -> Result<(String, bool), Failure> {
    let mut out = String::with_capacity(sheet.len());
    let mut copied = 0usize;
    let mut any = false;
    for row in rows
        .iter()
        .filter(|row| (rect.first_row..=rect.last_row).contains(&row.number))
    {
        let cells = row_cells(row, part)?;
        let mut row_out = String::with_capacity(row.xml.len());
        let mut row_copied = 0usize;
        let mut changed = false;
        for cell in cells
            .into_iter()
            .filter(|cell| (rect.first_column..=rect.last_column).contains(&cell.column))
        {
            row_out.push_str(&row.xml[row_copied..cell.start]);
            row_out.push_str(&emptied_cell(&cell.xml));
            row_copied = cell.end;
            changed = true;
            any = true;
        }
        if changed {
            row_out.push_str(&row.xml[row_copied..]);
            out.push_str(&sheet[copied..row.start]);
            out.push_str(&row_out);
            copied = row.end;
        }
    }
    out.push_str(&sheet[copied..]);
    Ok((out, any))
}

/// The `<c>` element an emptied cell leaves: its address and its style index, in that order and
/// with double quotes — the two attributes a cell keeps when its content is taken out.
fn emptied_cell(cell: &str) -> String {
    let open = xml::open_of_local(cell, CELL);
    let name = xml::first_tag_name(cell).unwrap_or(CELL);
    let mut kept = String::new();
    for attribute in ["r", "s"] {
        if let Some(held) = attribute_spelling(open, attribute) {
            kept.push_str(&held);
        }
    }
    format!("<{name}{kept}/>")
}

/// The `name="value"` spelling of one attribute of a tag, with the whitespace before it, or
/// `None` when the tag states none.
fn attribute_spelling(tag: &str, name: &str) -> Option<String> {
    xml::attribute_value(tag, name).map(|value| {
        let value = xml::decoded_x_string(value);
        format!(" {name}=\"{}\"", escaped_x_string_attribute(&value))
    })
}

// ── the worksheet's own structure ────────────────────────────────────────────────────────────

/// `CT_Worksheet`'s children from `<sheetData>` on, in the sequence ISO/IEC 29500 states: a child
/// written out of it is one a reader may drop, so every block an edit adds goes at its own place.
const WORKSHEET_ORDER: [&str; 39] = [
    "sheetPr",
    "dimension",
    "sheetViews",
    "sheetFormatPr",
    "cols",
    "sheetData",
    "sheetCalcPr",
    "sheetProtection",
    "protectedRanges",
    "scenarios",
    "autoFilter",
    "sortState",
    "dataConsolidate",
    "customSheetViews",
    "mergeCells",
    "phoneticPr",
    "conditionalFormatting",
    "dataValidations",
    "hyperlinks",
    "printOptions",
    "pageMargins",
    "pageSetup",
    "headerFooter",
    "rowBreaks",
    "colBreaks",
    "customProperties",
    "cellWatches",
    "ignoredErrors",
    "smartTags",
    "drawing",
    "legacyDrawing",
    "legacyDrawingHF",
    "drawingHF",
    "picture",
    "oleObjects",
    "controls",
    "webPublishItems",
    "tableParts",
    "extLst",
];

/// The `<sheetData>` a row- or cell-writing edit works in: the index its open tag starts at, the
/// tag it is spelled with, where its body ends and whether it is self-closing.
struct SheetBody {
    index: usize,
    open: String,
    self_closing: bool,
    body_start: usize,
    body_end: usize,
}

/// The `<sheetData>` a row- or cell-writing edit works in, `None` for a part that states none.
///
/// A worksheet holds its rows in ONE `<sheetData>`, so a part that states a second, or a `<row>`
/// outside this one, is a shape no writer produces and one no edit can write into without guessing
/// which body is the sheet's.
///
/// # Errors
///
/// The part opens `<sheetData>` and never closes it, its rows stand outside it, or it states a
/// second one.
fn sheet_body(sheet: &str, part: &str) -> Result<Option<SheetBody>, Failure> {
    xml::ensure_local_closed(sheet, "sheetData", "the sheet part")?;
    let root_prefix = xml::root_prefix(sheet);
    let Some(found) = xml::root_child_in_scope(sheet, "sheetData", "spreadsheetml", &root_prefix)
    else {
        return Ok(None);
    };
    let edges = xml::element_edges_local(&found.text, "sheetData").ok_or_else(|| {
        Failure::usage(
            vocabulary()
                .marks
                .format("edit_worksheet_no_close", &[("name", "sheetData")]),
        )
    })?;
    let body_start = found.start.saturating_add(edges.body_start);
    let body_end = found
        .start
        .saturating_add(edges.close.unwrap_or(found.text.len()));
    let outside = sheet_rows(sheet, part)?
        .iter()
        .any(|row| row.start < body_start || row.end > body_end);
    let blocks = xml::scoped_element_spans(sheet, "sheetData", "spreadsheetml", &root_prefix);
    if outside || blocks.len() > 1 {
        return Err(Failure::usage(
            vocabulary()
                .marks
                .get("edit_sheet_rows_outside")
                .to_string(),
        ));
    }
    Ok(Some(SheetBody {
        index: found.start,
        open: edges.open.to_string(),
        self_closing: edges.self_closing,
        body_start,
        body_end,
    }))
}

/// The sheet part with a `<sheetData/>` written at its `CT_Worksheet` place when it states none: an
/// edit that brings a value or formatting to such a sheet writes the element it needs rather than
/// refusing a legal part.
///
/// # Errors
///
/// The part leaves `<sheetData>` open rather than stating it, or its root has no place to write
/// one into.
fn ensure_sheet_data(sheet: &str) -> Result<String, Failure> {
    xml::ensure_local_closed(sheet, "sheetData", "the sheet part")?;
    let root_prefix = xml::root_prefix(sheet);
    if xml::root_child_in_scope(sheet, "sheetData", "spreadsheetml", &root_prefix).is_some() {
        return Ok(sheet.to_string());
    }
    insert_worksheet_child(sheet, "sheetData", "<sheetData/>")
}

/// `sheet` with `element` written at `name`'s own `CT_Worksheet` place: before the first child the
/// sequence puts after it, else before the worksheet's close.
///
/// # Errors
///
/// The part has no close to write into, or the sequence does not list the name — a defect in this
/// module, since every caller passes one it does.
pub(super) fn insert_worksheet_child(
    sheet: &str,
    name: &str,
    element: &str,
) -> Result<String, Failure> {
    let marks = &vocabulary().marks;
    let Some(root) = xml::root_element(sheet) else {
        return Err(Failure::usage(
            marks.format("edit_worksheet_no_close", &[("name", name)]),
        ));
    };
    if xml::local_of(root.name) != "worksheet"
        || xml::root_namespace_prefix(sheet, "spreadsheetml").is_none()
    {
        return Err(Failure::usage(
            marks.format("edit_worksheet_no_close", &[("name", name)]),
        ));
    }
    let Some(at) = WORKSHEET_ORDER
        .iter()
        .position(|candidate| *candidate == name)
    else {
        return Err(Failure::internal(
            marks.format("edit_worksheet_order", &[("name", name)]),
        ));
    };
    // A worksheet that binds spreadsheetml under a prefix spells every new element under that
    // prefix too, so the element lands in the same namespace as the rest of the part.
    let prefix = xml::root_prefix(sheet);
    let element = xml::qualify_elements(&prefix, element);
    for later in &WORKSHEET_ORDER[at.saturating_add(1)..] {
        if let Some(found) =
            xml::root_child_in_scope(sheet, later, "spreadsheetml", &xml::root_prefix(sheet))
        {
            return Ok(format!(
                "{}{element}{}",
                &sheet[..found.start],
                &sheet[found.start..]
            ));
        }
    }
    let Some(close) = root.edges.close else {
        return Err(Failure::usage(
            marks.format("edit_worksheet_no_close", &[("name", name)]),
        ));
    };
    if root.edges.self_closing {
        let start = root.edges.body_start.saturating_sub(root.edges.open.len());
        let opened = xml::open_to_paired(root.edges.open);
        return Ok(format!(
            "{}{opened}{element}</{}>{}",
            &sheet[..start],
            root.name,
            &sheet[close..]
        ));
    }
    Ok(format!("{}{element}{}", &sheet[..close], &sheet[close..]))
}

/// A sheet with every row it does not state inserted once, at its row-ordered place, assembled in
/// one pass: the rows the sheet states and the rows the edit adds are walked together, so a sheet
/// that gains many rows is copied once rather than once per row. A missing row is written before
/// the first stated row that addresses a later number and the rest at the end of the body; a
/// `<sheetData/>` is opened to hold them. The rows are read from the text handed in, so an
/// insertion point is always that text's own.
///
/// # Errors
///
/// The sheet part cannot hold a row — see [`sheet_body`].
pub(super) fn insert_rows(
    sheet: &str,
    missing: &[(u64, String)],
    part: &str,
) -> Result<String, Failure> {
    let source = ensure_sheet_data(sheet)?;
    let rows = sheet_rows(&source, part)?;
    let Some(body) = sheet_body(&source, part)? else {
        return Ok(source);
    };
    let mut out = String::with_capacity(source.len());
    let mut copied = 0usize;
    let mut next = 0usize;
    if body.self_closing {
        // A `<sheetData/>` is opened to hold the rows it gains.
        out.push_str(&source[..body.index]);
        out.push_str(
            body.open
                .get(..body.open.len().saturating_sub(2))
                .unwrap_or_default(),
        );
        out.push('>');
        for (_, element) in missing {
            out.push_str(element);
        }
        let close = xml::first_tag_name(&body.open).unwrap_or("sheetData");
        out.push_str("</");
        out.push_str(close);
        out.push('>');
        copied = body.body_start;
    } else {
        for row in &rows {
            while let Some((number, element)) = missing.get(next) {
                if *number >= row.number {
                    break;
                }
                out.push_str(&source[copied..row.start]);
                out.push_str(element);
                copied = row.start;
                next += 1;
            }
        }
        out.push_str(&source[copied..body.body_end]);
        copied = body.body_end;
        for (_, element) in missing.iter().skip(next) {
            out.push_str(element);
        }
    }
    out.push_str(&source[copied..]);
    Ok(out)
}

/// One row with every missing cell inserted at its address-ordered place, assembled in one pass:
/// the row's own cells and the cells the edit adds are walked together, so the row's text is copied
/// once however many cells it gains. A missing cell is written before the first stated cell that
/// addresses a later column, and every one of them is written at the end of the row's body; a
/// self-closing `<row r="1"/>` is opened to hold what it gains. The `u64` is what the added cells
/// cost, in the writer's UTF-16 code units, for a caller that charges it against its own work.
fn insert_cells(row_xml: &str, cells: &[SheetCell], missing: &[(u32, String)]) -> (String, u64) {
    let mut out = String::with_capacity(row_xml.len());
    let mut copied = 0usize;
    let mut next = 0usize;
    let mut added = 0usize;
    // Where the row's body ends — the close tag it states, or the whole element when it states
    // none — and whether the row had to be opened to hold what it gains.
    let mut close = row_xml.len();
    let mut opened = false;
    if let Some(edges) = xml::element_edges_local(row_xml, ROW) {
        if edges.self_closing {
            out.push_str(
                edges
                    .open
                    .get(..edges.open.len().saturating_sub(2))
                    .unwrap_or_default(),
            );
            out.push('>');
            opened = true;
            copied = row_xml.len();
        } else {
            close = edges.close.unwrap_or(row_xml.len());
            for cell in cells {
                while let Some((column, element)) = missing.get(next) {
                    let index = usize::try_from(column.saturating_sub(1)).unwrap_or(usize::MAX);
                    if index >= cell.column {
                        break;
                    }
                    out.push_str(&row_xml[copied..cell.start]);
                    out.push_str(element);
                    added = added.saturating_add(code_units(element));
                    copied = cell.start;
                    next += 1;
                }
            }
        }
    }
    out.push_str(&row_xml[copied..close]);
    for (_, element) in missing.iter().skip(next) {
        out.push_str(element);
        added = added.saturating_add(code_units(element));
    }
    if opened {
        let name = xml::first_tag_name(row_xml).unwrap_or(ROW);
        out.push_str("</");
        out.push_str(name);
        out.push('>');
    } else {
        out.push_str(&row_xml[close..]);
    }
    (out, u64::try_from(added).unwrap_or(u64::MAX))
}

/// The cells a deleted column held, removed from their rows — the row itself stays, so the sheet
/// keeps a body to address. The caller materializes the addresses first, so every cell here
/// carries the `r` it sits at.
///
/// # Errors
///
/// A row's cells cannot be read.
fn remove_column(sheet: &str, column: u64, part: &str) -> Result<String, Failure> {
    let rows = sheet_rows(sheet, part)?;
    let mut out = String::with_capacity(sheet.len());
    let mut copied = 0usize;
    for row in &rows {
        let row_xml = &row.xml;
        let doomed: Vec<SheetCell> = row_cells(row, part)?
            .into_iter()
            .filter(|cell| {
                u64::try_from(cell.column.saturating_add(1)).unwrap_or(u64::MAX) == column
            })
            .collect();
        out.push_str(&sheet[copied..row.start]);
        let mut written = String::with_capacity(row_xml.len());
        let mut at = 0usize;
        for cell in &doomed {
            written.push_str(&row_xml[at..cell.start]);
            at = cell.end;
        }
        written.push_str(&row_xml[at..]);
        out.push_str(&written);
        copied = row.end;
    }
    out.push_str(&sheet[copied..]);
    Ok(out)
}

/// Whether an element's own open tag states an `r` at all: an address this crate's reader can place
/// (`A1`) and one it cannot (`$A$1`) are both addresses the element names, and writing a second `r`
/// beside either would state the attribute twice.
fn states_address(element: &str, name: &str) -> bool {
    xml::attribute_value(xml::open_of_local(element, name), "r").is_some()
}

/// The sheet part with the addresses its writer left implicit made explicit: each `<row>` gets the
/// computed `r` it stands for, each addressless `<c>` its computed `r`. A shift that moved only
/// written addresses would otherwise move the wrong cells, or none.
///
/// # Errors
///
/// A row's cells cannot be read.
fn materialize_addresses(sheet: &str, part: &str) -> Result<String, Failure> {
    let rows = sheet_rows(sheet, part)?;
    let mut out = String::with_capacity(sheet.len());
    let mut copied = 0usize;
    for row in &rows {
        let row_xml = &row.xml;
        let number = row.number;
        let written_row = if row.stated {
            row_xml.clone()
        } else {
            match xml::first_tag_name(row_xml) {
                Some(name) => match row_xml.strip_prefix(&format!("<{name}")) {
                    Some(rest) => format!("<{name} r=\"{number}\"{rest}"),
                    None => row_xml.clone(),
                },
                None => row_xml.clone(),
            }
        };
        // The addresses are read off the row as it now stands, so a cell's own span is an offset
        // into the text the row is written from.
        let cells = row_cells_in(&written_row, &row.scope, part)?;
        let mut written = written_row.clone();
        for cell in cells.iter().rev() {
            if states_address(&cell.xml, CELL) {
                continue;
            }
            let Some(name) = xml::first_tag_name(&cell.xml) else {
                continue;
            };
            let Some(rest) = cell.xml.strip_prefix(&format!("<{name}")) else {
                continue;
            };
            let reference = format!("{}{number}", column_letters(cell.column));
            let addressed = format!("<{name} r=\"{reference}\"{rest}");
            written = format!(
                "{}{addressed}{}",
                &written[..cell.start],
                &written[cell.end..]
            );
        }
        out.push_str(&sheet[copied..row.start]);
        out.push_str(&written);
        copied = row.end;
    }
    out.push_str(&sheet[copied..]);
    Ok(out)
}

/// The sheet's own rows and cells, with every address the shift moved. The caller materializes the
/// addresses first, so a cell or row with no `r` moves by the position that addresses it. Stops
/// silently at the part's element-depth bound, answering the part as it stands.
fn shift_sheet_data(sheet: &str, kind: &str, at: u64, delta: i64, part: &str) -> String {
    let Ok(rows) = sheet_rows(sheet, part) else {
        return sheet.to_string();
    };
    let mut out = String::with_capacity(sheet.len());
    let mut copied = 0usize;
    for row in &rows {
        let Ok(cells) = row_cells(row, part) else {
            out.push_str(&sheet[copied..row.end]);
            copied = row.end;
            continue;
        };
        let mut shifted = String::with_capacity(row.xml.len());
        let mut cell_copied = 0usize;
        for cell in &cells {
            shifted.push_str(&row.xml[cell_copied..cell.start]);
            let cell_open = xml::open_of_local(&cell.xml, CELL);
            if let Some(reference) = xml::attribute_value(cell_open, "r")
                .filter(|value| parse_cell(value, Accept::EDIT).is_some())
            {
                let moved = shift::shift_token(reference, kind, at, delta);
                shifted.push_str(&xml::set_xml_attribute(&cell.xml, "r", Some(&moved)));
            } else {
                shifted.push_str(&cell.xml);
            }
            cell_copied = cell.end;
        }
        shifted.push_str(&row.xml[cell_copied..]);
        if kind == ROW {
            let open = xml::open_of_local(&shifted, ROW);
            if let Some(value) = xml::attribute_value(open, "r")
                .filter(|value| is_digits(value))
                .and_then(|value| value.parse::<u64>().ok())
            {
                let moved = shift::shift_number(value, at, delta, sheet_row_max());
                shifted = xml::set_xml_attribute(&shifted, "r", Some(&moved.to_string()));
            }
        }
        out.push_str(&sheet[copied..row.start]);
        out.push_str(&shifted);
        copied = row.end;
    }
    out.push_str(&sheet[copied..]);
    out
}

/// The `<dimension ref>` a sheet that states none gets, so a write into it can extend a declared
/// reach it did not have: the smallest rectangle covering every cell the part holds AND the
/// address a write names.
///
/// # Errors
///
/// A row's cells cannot be read.
fn dimension_ref(
    sheet: &str,
    first_row: u64,
    first_column: usize,
    last_row: u64,
    last_column: usize,
    part: &str,
) -> Result<String, Failure> {
    let mut first_row = first_row;
    let mut last_row = last_row;
    let mut first_column = first_column;
    let mut last_column = last_column;
    for entry in sheet_rows(sheet, part)? {
        for cell in row_cells(&entry, part)? {
            first_row = first_row.min(entry.number);
            last_row = last_row.max(entry.number);
            first_column = first_column.min(cell.column);
            last_column = last_column.max(cell.column);
        }
    }
    let low = format!("{}{first_row}", column_letters(first_column));
    let high = format!("{}{last_row}", column_letters(last_column));
    Ok(if low == high {
        low
    } else {
        format!("{low}:{high}")
    })
}

/// `sheet` with a `<dimension>` added for a workbook that states none, at `CT_Worksheet`'s own
/// place for it: directly after `<sheetPr>` when the sheet has one, else as the worksheet's first
/// child.
///
/// # Errors
///
/// The sheet's rows cannot be read, or the part has no place to write a child.
fn insert_dimension(sheet: &str, reference: &str) -> Result<String, Failure> {
    let element = format!("<dimension ref=\"{reference}\"/>");
    insert_worksheet_child(sheet, "dimension", &element)
}

/// A worksheet's `<dimension ref>` widened so it covers a rectangle, or `None` when the stated
/// dimension already covers it.
///
/// # Errors
///
/// The sheet's rows cannot be read, or the part leaves `<dimension>` open.
fn widen_dimension_to(
    sheet: &str,
    first_row: u64,
    first_column: usize,
    last_row: u64,
    last_column: usize,
    part: &str,
) -> Result<Option<String>, Failure> {
    let dimension = xml::writable_root_child_in_scope(
        sheet,
        "dimension",
        "spreadsheetml",
        &xml::root_prefix(sheet),
        "the sheet part",
    )?;
    let Some(dimension) = dimension else {
        let reference = dimension_ref(sheet, first_row, first_column, last_row, last_column, part)?;
        return insert_dimension(sheet, &reference).map(Some);
    };
    let open = xml::open_of_local(&dimension.text, "dimension");
    let Some(raw) = xml::attribute_value(open, "ref") else {
        // `set_xml_attribute` keeps a self-closing tag self-closing, so `<dimension/>` becomes
        // `<dimension ref="A1:B2"/>` rather than gaining a second element.
        let reference = dimension_ref(sheet, first_row, first_column, last_row, last_column, part)?;
        let covering = xml::set_xml_attribute(&dimension.text, "ref", Some(&reference));
        return Ok(Some(format!(
            "{}{covering}{}",
            &sheet[..dimension.start],
            &sheet[dimension.end..]
        )));
    };
    let value = xml::decoded_x_string(raw);
    let cleaned = value.replace('$', "");
    let cells: Vec<Option<(&str, &str)>> = cleaned.split(':').map(split_address).collect();
    if cells.len() > 2 || cells.iter().any(Option::is_none) {
        return Ok(None);
    }
    let mut columns = vec![
        first_column.saturating_add(1),
        last_column.saturating_add(1),
    ];
    let mut rows = vec![first_row, last_row];
    for cell in cells.into_iter().flatten() {
        columns.push(column_value(cell.0).unwrap_or_default().saturating_add(1));
        rows.push(cell.1.parse().unwrap_or_default());
    }
    let low = format!(
        "{}{}",
        column_letters(
            columns
                .iter()
                .copied()
                .min()
                .unwrap_or_default()
                .saturating_sub(1)
        ),
        rows.iter().copied().min().unwrap_or_default()
    );
    let high = format!(
        "{}{}",
        column_letters(
            columns
                .iter()
                .copied()
                .max()
                .unwrap_or_default()
                .saturating_sub(1)
        ),
        rows.iter().copied().max().unwrap_or_default()
    );
    let covered = if low == high {
        low
    } else {
        format!("{low}:{high}")
    };
    let covering = xml::set_xml_attribute(&dimension.text, "ref", Some(&covered));
    if covering == dimension.text {
        return Ok(None);
    }
    Ok(Some(format!(
        "{}{covering}{}",
        &sheet[..dimension.start],
        &sheet[dimension.end..]
    )))
}

/// A worksheet's `<dimension ref>` widened so it covers a cell a `set_cell` wrote.
///
/// # Errors
///
/// The sheet's rows cannot be read, or the part leaves `<dimension>` open.
fn widen_dimension(sheet: &str, row: u64, column: usize, part: &str) -> Result<String, Failure> {
    Ok(widen_dimension_to(sheet, row, column, row, column, part)?
        .unwrap_or_else(|| sheet.to_string()))
}

/// A worksheet's `<dimension ref>` widened so it covers `rect`, or `None` when it already does.
///
/// # Errors
///
/// The sheet's rows cannot be read, or the part leaves `<dimension>` open.
pub(super) fn widen_dimension_rect(
    sheet: &str,
    rect: &Rect,
    part: &str,
) -> Result<Option<String>, Failure> {
    widen_dimension_to(
        sheet,
        rect.first_row,
        rect.first_column,
        rect.last_row,
        rect.last_column,
        part,
    )
}

// ── rectangles, merges and the sheet's own merge list ─────────────────────────────────────────

/// A rectangle of cells, its endpoints normalized so `first_row`/`first_column` is the top-left.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct Rect {
    pub(super) first_row: u64,
    pub(super) last_row: u64,
    pub(super) first_column: usize,
    pub(super) last_column: usize,
}

/// Parse a `ref` value, accepting the `$` markers an A1 reference may carry.
pub(super) fn reference_rect(reference: &str) -> Option<Rect> {
    let cleaned: String = reference.chars().filter(|c| *c != '$').collect();
    grid_rect(Some(&Value::String(cleaned))).ok()
}

/// The rectangle an A1 cell or `A1:B2` range covers, with the refusal it owes as a message so a
/// caller can prefix it with the place the range was written in.
///
/// # Errors
///
/// The value is not an A1 address or an `A1:B2` range, or an end is outside the grid.
pub(super) fn grid_rect(range: Option<&Value>) -> Result<Rect, String> {
    let marks = &vocabulary().marks;
    let parts: Vec<&str> = match range.and_then(Value::as_str) {
        Some(text) => text.split(':').collect(),
        None => Vec::new(),
    };
    if parts.is_empty() || parts.len() > 2 {
        return Err(marks.format("edit_range_shape", &[("range", &stringified(range))]));
    }
    let mut ends = Vec::with_capacity(parts.len());
    for part in &parts {
        ends.push(
            cell_address(Some(&Value::String((*part).to_string())), RANGE)
                .map_err(|failure| failure.reason)?,
        );
    }
    let (a, b) = if ends.len() == 1 {
        (ends[0], ends[0])
    } else {
        (ends[0], ends[1])
    };
    Ok(Rect {
        first_row: a.row.min(b.row),
        last_row: a.row.max(b.row),
        first_column: a.column.min(b.column),
        last_column: a.column.max(b.column),
    })
}

/// A worksheet's `<dimension>` widened to cover every range token the sqrefs name.
///
/// # Errors
///
/// The sheet's rows cannot be read, or the part leaves `<dimension>` open.
pub(super) fn widen_sheet_to_sqrefs<'a>(
    sheet: &str,
    sqrefs: impl IntoIterator<Item = &'a str>,
    part: &str,
) -> Result<Option<String>, Failure> {
    let mut first_row = u64::MAX;
    let mut first_column = usize::MAX;
    let mut last_row = 0u64;
    let mut last_column = 0usize;
    let mut any = false;
    for sqref in sqrefs {
        for token in sqref.split_whitespace() {
            let plain = token.replace('$', "");
            let Ok(rect) = grid_rect(Some(&Value::String(plain))) else {
                continue;
            };
            any = true;
            first_row = first_row.min(rect.first_row);
            first_column = first_column.min(rect.first_column);
            last_row = last_row.max(rect.last_row);
            last_column = last_column.max(rect.last_column);
        }
    }
    if !any {
        return Ok(None);
    }
    widen_dimension_to(sheet, first_row, first_column, last_row, last_column, part)
}

/// The caller's own range: [`grid_rect`] plus the one bound on how many cells a format may name.
///
/// # Errors
///
/// The range cannot be read, or it covers more cells than one format may name.
pub(super) fn range_rect(range: Option<&Value>) -> Result<Rect, Failure> {
    let rect = grid_rect(range).map_err(Failure::usage)?;
    // The cap's sentence names the range as the caller wrote it, not as JSON: the `range` string
    // is handed to the check, while a shape it cannot read is quoted.
    let label = range.and_then(Value::as_str).unwrap_or_default();
    require_range_cap(&rect, label).map_err(Failure::usage)?;
    Ok(rect)
}

/// The one bound that keeps a format from walking a rectangle no call could finish.
///
/// # Errors
///
/// The rectangle covers more cells than the rule allows.
pub(super) fn require_range_cap(rect: &Rect, label: &str) -> Result<(), String> {
    let rows = rect
        .last_row
        .saturating_sub(rect.first_row)
        .saturating_add(1);
    let columns = u64::try_from(
        rect.last_column
            .saturating_sub(rect.first_column)
            .saturating_add(1),
    )
    .unwrap_or(u64::MAX);
    let cells = rows.saturating_mul(columns);
    let max = *format_cells_max();
    if cells > max {
        return Err(vocabulary().marks.format(
            "edit_range_cap",
            &[
                ("label", label),
                ("cells", &cells.to_string()),
                ("max", &max.to_string()),
            ],
        ));
    }
    Ok(())
}

/// The `A1:C1` (or single `A1`) spelling a rectangle is named by.
pub(super) fn rect_label(rect: &Rect) -> String {
    let first = format!("{}{}", column_letters(rect.first_column), rect.first_row);
    let last = format!("{}{}", column_letters(rect.last_column), rect.last_row);
    if first == last {
        first
    } else {
        format!("{first}:{last}")
    }
}

/// `child`, a `<sqref>` element, with its text replaced by the canonical range `range`.
pub(super) fn rewrite_sqref_child(child: &str, range: &str) -> String {
    xml::rewrite_local_text(child, "sqref", &escaped_x_string_attribute(range))
}

/// Whether two rectangles share a cell.
pub(super) fn rects_overlap(a: &Rect, b: &Rect) -> bool {
    a.first_row <= b.last_row
        && b.first_row <= a.last_row
        && a.first_column <= b.last_column
        && b.first_column <= a.last_column
}

/// Whether `outer` covers every cell of `inner`.
pub(super) fn rects_contain(outer: &Rect, inner: &Rect) -> bool {
    outer.first_row <= inner.first_row
        && outer.last_row >= inner.last_row
        && outer.first_column <= inner.first_column
        && outer.last_column >= inner.last_column
}

/// Whether two rectangles name the same cells.
pub(super) fn same_rect(a: &Rect, b: &Rect) -> bool {
    a.first_row == b.first_row
        && a.last_row == b.last_row
        && a.first_column == b.first_column
        && a.last_column == b.last_column
}

/// The rectangle a merge's range names, refused when it covers a single cell: a merge joins at
/// least two. `where_` names the place the range was written in, which is prefixed to both
/// refusals; an edit passes `""`, because its refusal names no place.
///
/// # Errors
///
/// The range cannot be read, or it covers one cell.
pub(super) fn merge_rect(range: Option<&Value>, where_: &str) -> Result<Rect, Failure> {
    let rect = grid_rect(range).map_err(|reason| Failure::usage(format!("{where_}{reason}")))?;
    if rect.first_row == rect.last_row && rect.first_column == rect.last_column {
        let message = vocabulary()
            .marks
            .format("edit_merge_one_cell", &[("label", &rect_label(&rect))]);
        return Err(Failure::usage(format!("{where_}{message}")));
    }
    Ok(rect)
}

/// One `<mergeCell>` of a sheet: the ref as written, the rectangle it names (`None` for one no
/// reader can place) and the element's own text.
#[derive(Clone, Debug)]
pub(super) struct Merge {
    pub(super) reference: Option<String>,
    pub(super) rect: Option<Rect>,
    pub(super) text: String,
}

/// A sheet's own merges, the ONE reading of them.
pub(super) struct SheetMerges {
    pub(super) block: Option<xml::ElementSpan>,
    pub(super) merges: Vec<Merge>,
    pub(super) unreadable: usize,
}

/// A sheet's own merges: its `<mergeCells>` block, each `<mergeCell>`'s ref as written, the
/// rectangle it names and the element's own text, and how many refs no reader can place. Stops
/// silently at the part's element-depth bound, answering no block and no merges.
pub(super) fn sheet_merges(sheet: &str) -> SheetMerges {
    let root_prefix = xml::root_prefix(sheet);
    let block = xml::root_child_in_scope(sheet, "mergeCells", "spreadsheetml", &root_prefix);
    let mut merges = Vec::new();
    if let Some(block) = &block {
        let Ok(outer) = xml::namespace_layers_at(sheet, block.start) else {
            return SheetMerges {
                block: None,
                merges: Vec::new(),
                unreadable: 0,
            };
        };
        let children = xml::child_elements_in_scope(
            &block.text,
            "mergeCells",
            "mergeCell",
            &outer,
            "spreadsheetml",
            &root_prefix,
        );
        for text in children {
            let open = xml::open_of_local(text, "mergeCell");
            let reference = xml::attribute_value(open, "ref").map(str::to_string);
            let rect = reference
                .as_deref()
                .and_then(|reference| grid_rect(Some(&Value::String(reference.to_string()))).ok());
            merges.push(Merge {
                reference,
                rect,
                text: text.to_string(),
            });
        }
    }
    let unreadable = merges.iter().filter(|merge| merge.rect.is_none()).count();
    SheetMerges {
        block,
        merges,
        unreadable,
    }
}

// ── the style a cell inherits ────────────────────────────────────────────────────────────────

/// The style a `<row>` itself carries, which the cells that name none inherit: it is stated with
/// `customFormat="1"` — a bare `s=` a writer left on a row is not a style a reader applies — and a
/// `customFormat` row with no readable `s=` takes the schema default, entry 0, so the row still
/// wins over a covering `<col>`.
fn row_style_of(row_xml: Option<&str>) -> Option<String> {
    let open = xml::element_parts_local(row_xml?, ROW)?.open;
    if xml::attribute_value(&open, "customFormat").is_some_and(is_true) {
        Some(style_in_open(&open).unwrap_or_else(|| "0".to_string()))
    } else {
        None
    }
}

/// The `<col>` entries of a sheet that state a `style`, each with the span it covers: a cell that
/// names no style of its own takes the last entry covering its column. Stops silently at the part's
/// element-depth bound, as [`col_entries`] does.
fn column_style_entries(sheet: &str) -> Vec<ColEntry> {
    col_entries(sheet)
        .into_iter()
        .filter(|entry| entry.style.is_some() && entry.min.is_some() && entry.max.is_some())
        .collect()
}

/// The style a cell that names no `s=` of its own renders by: the row's when it has one — the row
/// wins, as a reader applies them — else the last `<col>` entry covering the column, else `None`,
/// which is entry 0.
fn inherited_style(row_style: Option<&str>, columns: &[ColEntry], column: usize) -> Option<String> {
    if let Some(style) = row_style {
        return Some(style.to_string());
    }
    let wanted = u64::try_from(column.saturating_add(1)).unwrap_or(u64::MAX);
    let mut found = None;
    for entry in columns {
        let (Some(min), Some(max)) = (entry.min, entry.max) else {
            continue;
        };
        if wanted >= min && wanted <= max {
            found.clone_from(&entry.style);
        }
    }
    found
}

#[cfg(test)]
pub(crate) mod test_helpers {
    use crate::operation::{Destination, Outcome, Request, execute};
    use crate::testing::scratch;
    use serde_json::Value;
    use std::path::Path;

    fn run(directory: &tempfile::TempDir, book: Vec<u8>, edits: Value) -> Outcome {
        let input = directory.path().join("book.xlsx");
        std::fs::write(&input, book).expect("a workbook");
        let mut values = serde_json::Map::new();
        values.insert(
            "input".to_string(),
            Value::String(input.to_string_lossy().into_owned()),
        );
        values.insert("edits".to_string(), edits);
        execute(&Request {
            operation: "xlsx_edit".to_string(),
            values,
            destination: Destination {
                directory: directory.path().to_path_buf(),
                base_name: "edited".to_string(),
            },
        })
    }

    pub(super) fn produced(book: Vec<u8>, edits: Value) -> (Outcome, tempfile::TempDir) {
        let directory = scratch();
        let outcome = run(&directory, book, edits);
        (outcome, directory)
    }

    pub(super) fn produced_with(
        book: Vec<u8>,
        edits: impl FnOnce(&Path) -> Value,
    ) -> (Outcome, tempfile::TempDir) {
        let directory = scratch();
        let edits = edits(directory.path());
        let outcome = run(&directory, book, edits);
        (outcome, directory)
    }

    pub(super) fn read_text(directory: &tempfile::TempDir) -> String {
        let path = directory.path().join("edited.xlsx");
        let crate::reading::Reading::Text { text, .. } =
            crate::reading::read(&path, "edited.xlsx", directory.path())
        else {
            panic!("the produced workbook reads as text");
        };
        text
    }

    pub(super) fn part(directory: &tempfile::TempDir, name: &str) -> String {
        crate::test_support::part(&directory.path().join("edited.xlsx"), name)
    }

    pub(super) fn refused(outcome: &Outcome) -> String {
        outcome
            .failure
            .as_ref()
            .map(|failure| failure.reason.clone())
            .unwrap_or_default()
    }

    pub(super) fn refused_by(edit: &Value, needle: &str) {
        refused_on(&crate::test_support::build::xlsx_basic(), edit, needle);
    }

    pub(super) fn refused_on(book: &[u8], edit: &Value, needle: &str) {
        let (outcome, _) = produced(book.to_vec(), serde_json::json!([edit]));
        assert!(refused(&outcome).contains(needle), "{:?}", outcome.failure);
    }

    pub(super) const SHEET_OPEN: &str = concat!(
        r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>"#,
        r#"<worksheet xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main">"#,
    );

    pub(super) const SHEET_OPEN_RELS: &str = concat!(
        r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>"#,
        r#"<worksheet xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main" "#,
        r#"xmlns:r="http://schemas.openxmlformats.org/officeDocument/2006/relationships">"#,
    );

    pub(super) const SHEET_HEAD: &str = concat!(
        r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>"#,
        r#"<worksheet xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main" "#,
        r#"xmlns:r="http://schemas.openxmlformats.org/officeDocument/2006/relationships">"#,
        r#"<dimension ref="A1:C3"/><sheetData><row r="1"><c r="A1"><v>1</v></c></row></sheetData>"#,
    );

    pub(super) const EXT_OPEN: &str = r#"<extLst><ext uri="x" xmlns:x14="http://schemas.microsoft.com/office/spreadsheetml/2009/9/main" xmlns:xm="http://schemas.microsoft.com/office/excel/2006/main">"#;

    pub(super) const ROWS_SHEET_HEAD: &str = concat!(
        r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>"#,
        r#"<worksheet xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main">"#,
        r#"<sheetData>"#,
        r#"<row r="1"><c r="A1" t="inlineStr"><is><t>Head</t></is></c></row>"#,
        r#"<row r="2"><c r="A2"><v>1</v></c></row>"#,
        r#"<row r="3"><c r="A3"><v>2</v></c></row>"#,
        r#"<row r="4"><c r="A4"><v>3</v></c></row>"#,
        r#"</sheetData></worksheet>"#,
    );

    pub(super) const PREFIXED_SHEET_HEAD: &str = concat!(
        r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>"#,
        r#"<x:worksheet xmlns:x="http://schemas.openxmlformats.org/spreadsheetml/2006/main" "#,
        r#"xmlns:r="http://schemas.openxmlformats.org/officeDocument/2006/relationships">"#,
        r#"<x:dimension ref="A1:C3"/><x:sheetData>"#,
        r#"<x:row r="1"><x:c r="A1"><x:v>1</x:v></x:c><x:c r="B1"><x:v>2</x:v></x:c></x:row>"#,
        r#"<x:row r="2"><x:c r="A2"><x:v>3</x:v></x:c></x:row>"#,
        r#"<x:row r="3"><x:c r="A3"><x:v>4</x:v></x:c></x:row>"#,
        r#"</x:sheetData></x:worksheet>"#,
    );

    pub(super) fn with_sheet(sheet: &str) -> Vec<u8> {
        with_parts(sheet, None)
    }

    pub(super) fn with_parts(sheet: &str, rels: Option<&str>) -> Vec<u8> {
        with_extra_parts(sheet, rels, &[])
    }

    pub(super) fn set_part(parts: &mut Vec<(String, Vec<u8>)>, name: &str, content: &str) {
        if let Some((_, bytes)) = parts.iter_mut().find(|(held, _)| held == name) {
            *bytes = content.as_bytes().to_vec();
        } else {
            parts.push((name.to_string(), content.as_bytes().to_vec()));
        }
    }

    pub(super) fn with_part(book: &[u8], name: &str, content: &str) -> Vec<u8> {
        crate::testing::edited_package(book, |parts| set_part(parts, name, content))
    }

    pub(super) fn with_extra_parts(
        sheet: &str,
        rels: Option<&str>,
        extra: &[(&str, &str)],
    ) -> Vec<u8> {
        crate::testing::edited_package(&crate::test_support::build::xlsx_basic(), |parts| {
            set_part(parts, "xl/worksheets/sheet1.xml", sheet);
            if let Some(rels) = rels {
                set_part(parts, "xl/worksheets/_rels/sheet1.xml.rels", rels);
            }
            for (name, text) in extra {
                set_part(parts, name, text);
            }
        })
    }
}

#[cfg(test)]
mod tests {
    use super::test_helpers::{
        PREFIXED_SHEET_HEAD, SHEET_OPEN, part, produced, produced_with, refused, set_part,
        with_extra_parts, with_sheet,
    };
    use super::*;
    use crate::support::{too_deep_note, xml_well_formed};
    use crate::testing::{edited_package, scratch};
    use serde_json::json;

    /// A `SHEET_OPEN` worksheet around `body`.
    fn sheet_with(body: &str) -> String {
        format!("{SHEET_OPEN}{body}</worksheet>")
    }

    /// A value as a request carries it.
    fn value(text: &str) -> Value {
        Value::String(text.to_string())
    }

    /// A formula is stored the way a file states it: a future function behind its prefix, and the
    /// two operators Excel keeps as calls behind theirs.
    #[test]
    fn a_written_formula_is_stored_the_way_a_file_states_it() {
        for (stated, stored) in [
            ("SUM(A1:A2)", "SUM(A1:A2)"),
            ("IF(A1>0,1,0)", "IF(A1>0,1,0)"),
            ("CEILING.MATH(2.5)", "_xlfn.CEILING.MATH(2.5)"),
            (
                "TEXTJOIN(\",\",TRUE,A1:A3)",
                "_xlfn.TEXTJOIN(\",\",TRUE,A1:A3)",
            ),
            ("FILTER(A1:B2,C1:C2)", "_xlfn._xlws.FILTER(A1:B2,C1:C2)"),
            ("SORT(A1:A3)", "_xlfn._xlws.SORT(A1:A3)"),
            ("SEQUENCE(3)", "_xlfn.SEQUENCE(3)"),
            ("XLOOKUP(2,A1:A3,B1:B3)", "_xlfn.XLOOKUP(2,A1:A3,B1:B3)"),
            // A string's own text and a quoted sheet's name are not function names.
            ("\"TEXTJOIN(\"&A1", "\"TEXTJOIN(\"&A1"),
            ("'TEXTJOIN'!A1", "'TEXTJOIN'!A1"),
            ("'It''s'!A1", "'It''s'!A1"),
            // The two operators Excel stores as calls.
            ("A1#", "_xlfn.ANCHORARRAY(A1)"),
            ("Data!A1#", "_xlfn.ANCHORARRAY(Data!A1)"),
            ("SUM(A1:A3)#", "_xlfn.ANCHORARRAY(SUM(A1:A3))"),
            ("@A1:A2", "_xlfn.SINGLE(A1:A2)"),
            ("@SUM(A1:A3)*2", "_xlfn.SINGLE(SUM(A1:A3))*2"),
            // A table's own brackets hold the table's own `#` and `@`, not the two operators.
            ("SUM(Table1[#Data])", "SUM(Table1[#Data])"),
            (
                "SUM(Table1[[#Data],[Amount]])",
                "SUM(Table1[[#Data],[Amount]])",
            ),
            ("Table1[@Amount]*2", "Table1[@Amount]*2"),
            (
                "SUM(Table1[#Data])#",
                "_xlfn.ANCHORARRAY(SUM(Table1[#Data]))",
            ),
            // An error literal starts with `#` and is not the spill operator.
            ("IF(A1=#N/A,0,1)", "IF(A1=#N/A,0,1)"),
            // A name that already carries its prefix is not given a second one.
            (
                "_xlfn.TEXTJOIN(\",\",TRUE,A1:A3)",
                "_xlfn.TEXTJOIN(\",\",TRUE,A1:A3)",
            ),
            (
                "_xlfn._xlws.FILTER(A1:B2,C1:C2)",
                "_xlfn._xlws.FILTER(A1:B2,C1:C2)",
            ),
            // A formula the lexer cannot read is written as the caller stated it.
            ("\"unterminated", "\"unterminated"),
            // A name may be written in any script, and `#`/`@` around one still name the operators.
            ("Данные!A1#", "_xlfn.ANCHORARRAY(Данные!A1)"),
            ("@Итог", "_xlfn.SINGLE(Итог)"),
            ("'Лист 1'!A1#", "_xlfn.ANCHORARRAY('Лист 1'!A1)"),
        ] {
            assert_eq!(stored_formula(stated), stored, "{stated}");
        }
    }

    /// A two-by-three PNG: the signature, a 13-byte IHDR, one image-data chunk and an IEND, which
    /// is the whole structure the picture reader walks.
    fn png() -> Vec<u8> {
        let mut bytes = vec![0x89, 0x50, 0x4e, 0x47, 0x0d, 0x0a, 0x1a, 0x0a];
        bytes.extend_from_slice(&[0, 0, 0, 13]);
        bytes.extend_from_slice(b"IHDR");
        bytes.extend_from_slice(&[0, 0, 0, 2, 0, 0, 0, 3, 8, 2, 0, 0, 0]);
        bytes.extend_from_slice(&[0, 0, 0, 0]);
        bytes.extend_from_slice(&[0, 0, 0, 1]);
        bytes.extend_from_slice(b"IDAT");
        bytes.push(0);
        bytes.extend_from_slice(&[0, 0, 0, 0]);
        bytes.extend_from_slice(&[0, 0, 0, 0]);
        bytes.extend_from_slice(b"IEND");
        bytes.extend_from_slice(&[0, 0, 0, 0]);
        bytes
    }

    #[test]
    fn an_a1_address_names_a_row_and_a_zero_based_column() {
        let address = cell_address(Some(&value("B7")), "cell").expect("an address");
        assert_eq!(address.row, 7);
        assert_eq!(address.column, 1);
        let last = cell_address(Some(&value("XFD1048576")), "cell").expect("the last cell");
        assert_eq!(last.row, 1_048_576);
        assert_eq!(last.column, 16_383);
    }

    #[test]
    fn an_address_in_another_shape_or_past_the_grid_is_refused() {
        for refused in ["A", "1", "A1B", "$A$1", "A0"] {
            let failure = cell_address(Some(&value(refused)), "cell").expect_err("a refusal");
            assert!(failure.is_usage(), "{refused}: {failure:?}");
        }
        let past_row = cell_address(Some(&value("A1048577")), "cell").expect_err("a row past");
        assert!(past_row.reason.contains("between 1 and"), "{past_row:?}");
        let past_column = cell_address(Some(&value("XFE1")), "cell").expect_err("a column past");
        assert!(
            past_column.reason.contains("between A and"),
            "{past_column:?}"
        );
    }

    #[test]
    fn a_row_is_a_whole_number_and_a_column_is_uppercase_letters() {
        assert_eq!(row_number(Some(&json!(3))).expect("a row"), 3);
        assert!(row_number(Some(&json!(0))).is_err());
        assert!(row_number(Some(&json!(1.5))).is_err());
        assert!(row_number(None).is_err());
        assert_eq!(column_number(Some(&value("B"))).expect("a column"), 2);
        assert!(column_number(Some(&value("b"))).is_err());
        assert!(column_number(Some(&value("ABCD"))).is_err());
    }

    #[test]
    fn a_column_name_and_its_index_are_one_reading_of_the_grid() {
        for (index, name) in [(0, "A"), (1, "B"), (25, "Z"), (26, "AA"), (701, "ZZ")] {
            assert_eq!(column_letters(index), name);
            assert_eq!(column_value(name), Some(index));
        }
    }

    #[test]
    fn a_range_normalizes_its_corners_and_a_single_cell_is_one_cell() {
        let rect = grid_rect(Some(&value("B3:A1"))).expect("a range");
        assert_eq!(rect.first_row, 1);
        assert_eq!(rect.last_row, 3);
        assert_eq!(rect.first_column, 0);
        assert_eq!(rect.last_column, 1);
        assert_eq!(rect_label(&rect), "A1:B3");
        let one = grid_rect(Some(&value("C4"))).expect("a cell");
        assert_eq!(rect_label(&one), "C4");
    }

    #[test]
    fn a_column_wide_range_is_refused_by_the_range_parser() {
        for refused in ["A:C", "3:7", "", "A1:B2:C3"] {
            let failure = grid_rect(Some(&value(refused))).expect_err("a refusal");
            assert!(failure.contains("A1 address"), "{refused}: {failure}");
        }
    }

    #[test]
    fn a_range_covering_more_cells_than_one_format_may_name_is_refused() {
        let rect = Rect {
            first_row: 1,
            last_row: 200,
            first_column: 0,
            last_column: 99,
        };
        let failure = require_range_cap(&rect, "A1:CV200").expect_err("a cap");
        assert!(failure.contains("more than"), "{failure}");
    }

    #[test]
    fn a_formula_cell_names_only_a_formula() {
        assert_eq!(
            formula_of("A1", &json!({ "formula": "=SUM(A1:A2)" })).expect("a formula"),
            "SUM(A1:A2)"
        );
        assert_eq!(
            formula_of("A1", &json!({ "formula": "=SUM(A1:A2)", "bold": null }))
                .expect("a null extra key is unstated"),
            "SUM(A1:A2)"
        );
        for refused in [
            json!({ "formula": "A1", "bold": true }),
            json!({ "formula": "" }),
            json!({ "formula": "==A1" }),
            json!({ "text": "A1" }),
        ] {
            assert!(formula_of("A1", &refused).is_err(), "{refused}");
        }
    }

    #[test]
    fn a_written_cell_carries_its_value_and_a_refused_one_is_not_written() {
        assert_eq!(
            value_cell("A1", &json!(3), None, false).expect("a number"),
            "<c r=\"A1\"><v>3</v></c>"
        );
        assert_eq!(
            value_cell("A1", &json!(true), Some("2"), false).expect("a boolean"),
            "<c r=\"A1\" s=\"2\" t=\"b\"><v>1</v></c>"
        );
        assert_eq!(
            value_cell("A1", &value("a & b"), None, false).expect("a text"),
            "<c r=\"A1\" t=\"inlineStr\"><is><t xml:space=\"preserve\">a &amp; b</t></is></c>"
        );
        // A text states a character the part cannot carry with the format's own escape, so the
        // sheet stays one another program opens.
        assert_eq!(
            value_cell("A1", &value("a\u{1}b"), None, false).expect("a text"),
            "<c r=\"A1\" t=\"inlineStr\"><is><t xml:space=\"preserve\">a_x0001_b</t></is></c>"
        );
        // A formula holding a character the part cannot carry is written with the format's own
        // escape, so the text reads back as the caller stated it.
        assert_eq!(
            value_cell("A1", &json!({ "formula": "=\"a&b\"" }), None, false).expect("a formula"),
            "<c r=\"A1\"><f>&quot;a&amp;b&quot;</f></c>"
        );
        assert_eq!(
            value_cell("A1", &json!({ "formula": "=\"a\u{1}b\"" }), None, false)
                .expect("a formula"),
            "<c r=\"A1\"><f>&quot;a_x0001_b&quot;</f></c>"
        );
        assert!(value_cell("A1", &Value::Null, None, false).is_err());
        assert!(value_cell("A1", &json!({ "x": 1 }), None, false).is_err());
    }

    /// A formula that spells the format's own escape is written with that spelling protected, so
    /// the text reads back as the caller stated it rather than as the character the escape names —
    /// a line break included, which the part carries as the escape rather than folded away.
    #[test]
    fn a_written_formula_protects_a_spelling_of_the_escape() {
        assert_eq!(
            value_cell("A1", &json!({ "formula": "=\"a_x0001_b\"" }), None, false)
                .expect("a formula"),
            "<c r=\"A1\"><f>&quot;a_x005F_x0001_b&quot;</f></c>"
        );
        assert_eq!(
            value_cell("A1", &json!({ "formula": "=\"a_x000A_b\"" }), None, false)
                .expect("a formula"),
            "<c r=\"A1\"><f>&quot;a_x005F_x000A_b&quot;</f></c>"
        );
    }

    /// A formula stating `_x0001_` reads back through the reading with that text unchanged, not as
    /// the character the escape names.
    #[test]
    fn a_written_formula_stating_the_escape_reads_back_unchanged() {
        let (outcome, directory) = produced(
            crate::test_support::build::xlsx_basic(),
            json!([{ "op": "set_cell", "sheet": "First", "cell": "C1", "value": { "formula": "=\"a_x0001_b\"" } }]),
        );
        assert!(outcome.failure.is_none(), "{:?}", outcome.failure);
        let path = directory.path().join("edited.xlsx");
        let crate::reading::Reading::Text { text, .. } =
            crate::reading::read(&path, "edited.xlsx", directory.path())
        else {
            panic!("the produced workbook reads as text");
        };
        assert!(text.contains("(=\"a_x0001_b\")"), "{text}");
    }

    #[test]
    fn an_emptied_cell_keeps_its_address_and_its_style() {
        assert_eq!(
            emptied_cell("<c r=\"B2\" s=\"3\" t=\"s\"><v>2</v></c>"),
            "<c r=\"B2\" s=\"3\"/>"
        );
        assert_eq!(emptied_cell("<c r=\"B2\"/>"), "<c r=\"B2\"/>");
        assert_eq!(
            emptied_cell("<c r='B2' s='1\" y=\"z'><v>2</v></c>"),
            "<c r=\"B2\" s=\"1&quot; y=&quot;z\"/>"
        );
    }

    #[test]
    fn set_cell_writes_the_value_into_the_sheet_the_call_names() {
        let (outcome, directory) = produced(
            crate::test_support::build::xlsx_basic(),
            json!([{ "op": "set_cell", "sheet": "First", "cell": "C1", "value": "Set" }]),
        );
        assert!(outcome.failure.is_none(), "{:?}", outcome.failure);
        let sheet = part(&directory, "xl/worksheets/sheet1.xml");
        assert!(
            sheet.contains(
                "<c r=\"C1\" t=\"inlineStr\"><is><t xml:space=\"preserve\">Set</t></is></c>"
            ),
            "{sheet}"
        );
        assert!(
            sheet.contains("<dimension ref=\"A1:C6\"/>"),
            "the extent covers the written cell: {sheet}"
        );
    }

    #[test]
    fn a_written_formula_cell_carries_the_value_the_workbook_computes() {
        let (outcome, directory) = produced(
            crate::test_support::build::xlsx_basic(),
            json!([{ "op": "set_cell", "sheet": "First", "cell": "C1", "value": { "formula": "=B2+B3" } }]),
        );
        assert!(outcome.failure.is_none(), "{:?}", outcome.failure);
        let sheet = part(&directory, "xl/worksheets/sheet1.xml");
        assert!(
            sheet.contains("<c r=\"C1\"><f>B2+B3</f><v>3</v></c>"),
            "the cell states its formula and the value the workbook computes: {sheet}"
        );
    }

    #[test]
    fn a_number_format_grows_the_styles_part_by_exactly_one_entry() {
        let (outcome, directory) = produced(
            crate::test_support::build::xlsx_basic(),
            json!([{
                "op": "set_cell",
                "sheet": "First",
                "cell": "B2",
                "value": 3,
                "number_format": "0.00"
            }]),
        );
        assert!(outcome.failure.is_none(), "{:?}", outcome.failure);
        let styles = part(&directory, "xl/styles.xml");
        assert!(styles.contains("<cellXfs count=\"3\">"), "{styles}");
        assert!(
            styles.contains("<numFmt numFmtId=\"164\" formatCode=\"0.00\"/>"),
            "{styles}"
        );
        assert!(
            styles.contains("<xf numFmtId=\"164\" fontId=\"0\" fillId=\"0\" borderId=\"0\" xfId=\"0\" applyNumberFormat=\"1\"/>"),
            "{styles}"
        );
        let sheet = part(&directory, "xl/worksheets/sheet1.xml");
        assert!(
            sheet.contains("<c r=\"B2\" s=\"2\"><v>3</v></c>"),
            "{sheet}"
        );
    }

    #[test]
    fn clear_cell_empties_the_cell_and_keeps_the_row() {
        let (outcome, directory) = produced(
            crate::test_support::build::xlsx_basic(),
            json!([{ "op": "clear_cell", "sheet": "First", "cell": "A2" }]),
        );
        assert!(outcome.failure.is_none(), "{:?}", outcome.failure);
        let sheet = part(&directory, "xl/worksheets/sheet1.xml");
        assert!(sheet.contains("<c r=\"A2\"/>"), "{sheet}");
        assert!(!sheet.contains("<v>2</v></c><c r=\"B2\">"), "{sheet}");
    }

    #[test]
    fn insert_row_moves_the_line_below_it_and_leaves_an_empty_one() {
        let (outcome, directory) = produced(
            crate::test_support::build::xlsx_basic(),
            json!([{ "op": "insert_row", "sheet": "First", "row": 2 }]),
        );
        assert!(outcome.failure.is_none(), "{:?}", outcome.failure);
        let sheet = part(&directory, "xl/worksheets/sheet1.xml");
        assert!(sheet.contains("<row r=\"2\"/>"), "{sheet}");
        assert!(
            sheet.contains("<row r=\"3\"><c r=\"A3\" t=\"s\"><v>2</v></c>"),
            "Alpha moved to row 3: {sheet}"
        );
        assert!(
            sheet.contains("<mergeCell ref=\"A6:B6\"/>"),
            "the merge moved with its cells: {sheet}"
        );
    }

    #[test]
    fn delete_row_takes_the_line_and_moves_the_one_below_up() {
        let (outcome, directory) = produced(
            crate::test_support::build::xlsx_basic(),
            json!([{ "op": "delete_row", "sheet": "First", "row": 2 }]),
        );
        assert!(outcome.failure.is_none(), "{:?}", outcome.failure);
        let sheet = part(&directory, "xl/worksheets/sheet1.xml");
        assert!(
            sheet.contains("<row r=\"2\"><c r=\"A2\" t=\"s\"><v>3</v></c>"),
            "Beta moved up into row 2: {sheet}"
        );
        assert!(!sheet.contains("r=\"3\""), "{sheet}");
    }

    #[test]
    fn insert_column_moves_the_column_right_of_it_and_leaves_an_empty_one() {
        let (outcome, directory) = produced(
            crate::test_support::build::xlsx_basic(),
            json!([{ "op": "insert_column", "sheet": "First", "column": "B" }]),
        );
        assert!(outcome.failure.is_none(), "{:?}", outcome.failure);
        let sheet = part(&directory, "xl/worksheets/sheet1.xml");
        assert!(
            sheet.contains("<c r=\"C1\" s=\"1\" t=\"s\"><v>1</v></c>"),
            "Value moved to column C: {sheet}"
        );
        assert!(!sheet.contains("r=\"B1\""), "{sheet}");
    }

    #[test]
    fn delete_column_takes_the_cells_it_held_and_moves_the_rest_left() {
        let (outcome, directory) = produced(
            crate::test_support::build::xlsx_basic(),
            json!([{ "op": "delete_column", "sheet": "First", "column": "B" }]),
        );
        assert!(outcome.failure.is_none(), "{:?}", outcome.failure);
        let sheet = part(&directory, "xl/worksheets/sheet1.xml");
        assert!(!sheet.contains("r=\"B2\""), "{sheet}");
        assert!(
            sheet.contains("<c r=\"A2\" t=\"s\"><v>2</v></c>"),
            "column A stays where it was: {sheet}"
        );
        assert!(
            sheet.contains("<row r=\"6\"><c r=\"A6\"><v>3</v></c></row>"),
            "the formula cell sat in the deleted column and went with it: {sheet}"
        );
    }

    #[test]
    fn delete_column_rewrites_the_text_of_a_formula_it_moves() {
        let (outcome, directory) = produced(
            crate::test_support::build::xlsx_rich(),
            json!([{ "op": "delete_column", "sheet": "Data", "column": "A" }]),
        );
        assert!(outcome.failure.is_none(), "{:?}", outcome.failure);
        let sheet = part(&directory, "xl/worksheets/sheet1.xml");
        assert!(
            sheet.contains("<c r=\"A2\"><f>SUM(A5:A6)</f><v>0</v></c>"),
            "the formula moved with its cell and its reference moved too: {sheet}"
        );
    }

    #[test]
    fn format_cells_grows_one_entry_and_points_the_rects_cells_at_it() {
        let (outcome, directory) = produced(
            crate::test_support::build::xlsx_basic(),
            json!([{ "op": "format_cells", "sheet": "First", "range": "A2:B2", "bold": true }]),
        );
        assert!(outcome.failure.is_none(), "{:?}", outcome.failure);
        let styles = part(&directory, "xl/styles.xml");
        assert!(styles.contains("<cellXfs count=\"3\">"), "{styles}");
        let sheet = part(&directory, "xl/worksheets/sheet1.xml");
        assert!(
            sheet.contains("<c r=\"A2\" t=\"s\" s=\"2\"><v>2</v></c>"),
            "{sheet}"
        );
        assert!(
            sheet.contains("<c r=\"B2\" s=\"2\"><v>1</v></c>"),
            "{sheet}"
        );
    }

    #[test]
    fn a_column_target_writes_a_width_entry_and_no_cell_format() {
        let (outcome, directory) = produced(
            crate::test_support::build::xlsx_basic(),
            json!([{ "op": "format_cells", "sheet": "First", "column": "B", "width_chars": 20 }]),
        );
        assert!(outcome.failure.is_none(), "{:?}", outcome.failure);
        let sheet = part(&directory, "xl/worksheets/sheet1.xml");
        assert!(
            sheet
                .contains("<cols><col min=\"2\" max=\"2\" width=\"20\" customWidth=\"1\"/></cols>"),
            "{sheet}"
        );
        assert!(!sheet.contains(" s=\"3\""), "no cell is restyled: {sheet}");
    }

    #[test]
    fn a_row_target_sets_the_height_of_the_row_it_names() {
        let (outcome, directory) = produced(
            crate::test_support::build::xlsx_basic(),
            json!([{ "op": "format_cells", "sheet": "First", "row": 2, "height_points": 30 }]),
        );
        assert!(outcome.failure.is_none(), "{:?}", outcome.failure);
        let sheet = part(&directory, "xl/worksheets/sheet1.xml");
        assert!(
            sheet.contains("<row r=\"2\" ht=\"30\" customHeight=\"1\">"),
            "{sheet}"
        );
    }

    #[test]
    fn merge_cells_adds_the_range_and_raises_the_count() {
        let (outcome, directory) = produced(
            crate::test_support::build::xlsx_basic(),
            json!([{ "op": "merge_cells", "sheet": "First", "range": "A7:B7" }]),
        );
        assert!(outcome.failure.is_none(), "{:?}", outcome.failure);
        let sheet = part(&directory, "xl/worksheets/sheet1.xml");
        assert!(
            sheet.contains("<mergeCells count=\"2\"><mergeCell ref=\"A5:B5\"/><mergeCell ref=\"A7:B7\"/></mergeCells>"),
            "{sheet}"
        );
        assert!(
            !sheet.contains("<c r=\"A7\""),
            "a merge never writes the cells it covers: {sheet}"
        );
    }

    #[test]
    fn unmerge_cells_drops_the_last_merge_and_the_block_with_it() {
        let (outcome, directory) = produced(
            crate::test_support::build::xlsx_basic(),
            json!([{ "op": "unmerge_cells", "sheet": "First", "range": "A5:B5" }]),
        );
        assert!(outcome.failure.is_none(), "{:?}", outcome.failure);
        let sheet = part(&directory, "xl/worksheets/sheet1.xml");
        assert!(!sheet.contains("mergeCell"), "{sheet}");
    }

    #[test]
    fn add_sheet_writes_the_part_the_declaration_and_the_relationship() {
        let (outcome, directory) = produced(
            crate::test_support::build::xlsx_basic(),
            json!([{ "op": "add_sheet", "name": "Third" }]),
        );
        assert!(outcome.failure.is_none(), "{:?}", outcome.failure);
        let workbook = part(&directory, "xl/workbook.xml");
        assert!(
            workbook.contains("<sheet name=\"Third\" sheetId=\"3\" r:id=\"rId5\"/>"),
            "{workbook}"
        );
        let types = part(&directory, "[Content_Types].xml");
        assert!(
            types.contains("<Override PartName=\"/xl/worksheets/sheet3.xml\""),
            "{types}"
        );
        assert_eq!(
            part(&directory, "xl/worksheets/sheet3.xml"),
            "<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?><worksheet xmlns=\"http://schemas.openxmlformats.org/spreadsheetml/2006/main\"><sheetData/></worksheet>"
        );
    }

    #[test]
    fn rename_sheet_changes_the_workbooks_own_name_attribute() {
        let (outcome, directory) = produced(
            crate::test_support::build::xlsx_basic(),
            json!([{ "op": "rename_sheet", "sheet": "Second", "name": "Renamed" }]),
        );
        assert!(outcome.failure.is_none(), "{:?}", outcome.failure);
        let workbook = part(&directory, "xl/workbook.xml");
        assert!(workbook.contains("name=\"Renamed\""), "{workbook}");
        assert!(!workbook.contains("name=\"Second\""), "{workbook}");
    }

    /// A sheet name is text a spreadsheet part carries, so a character the format cannot state as
    /// itself goes out with the format's own escape — and the engine reads the name back as it was
    /// stated, so a later edit of that sheet finds it.
    #[test]
    fn a_sheet_name_carries_a_character_the_part_cannot_hold() {
        let (outcome, directory) = produced(
            crate::test_support::build::xlsx_basic(),
            json!([
                { "op": "rename_sheet", "sheet": "Second", "name": "a\u{1}b" },
                { "op": "set_cell", "sheet": "a\u{1}b", "cell": "C1", "value": "Set" },
                { "op": "add_sheet", "name": "c\u{2}d" },
            ]),
        );
        assert!(outcome.failure.is_none(), "{:?}", outcome.failure);
        let workbook = part(&directory, "xl/workbook.xml");
        assert!(workbook.contains("name=\"a_x0001_b\""), "{workbook}");
        assert!(workbook.contains("name=\"c_x0002_d\""), "{workbook}");
        assert!(!workbook.contains(['\u{1}', '\u{2}']), "{workbook}");
        assert!(part(&directory, "xl/worksheets/sheet2.xml").contains(">Set<"));
    }

    #[test]
    fn delete_sheet_removes_the_part_its_relationship_and_its_declaration() {
        let (outcome, directory) = produced(
            crate::test_support::build::xlsx_basic(),
            json!([{ "op": "delete_sheet", "sheet": "Second" }]),
        );
        assert!(outcome.failure.is_none(), "{:?}", outcome.failure);
        let workbook = part(&directory, "xl/workbook.xml");
        assert!(!workbook.contains("name=\"Second\""), "{workbook}");
        let rels = part(&directory, "xl/_rels/workbook.xml.rels");
        assert!(!rels.contains("sheet2.xml"), "{rels}");
        let types = part(&directory, "[Content_Types].xml");
        assert!(!types.contains("sheet2.xml"), "{types}");
        let bytes = std::fs::read(directory.path().join("edited.xlsx")).expect("the output");
        let parts = crate::writing::read_package(&bytes).expect("a package");
        assert!(
            !parts
                .iter()
                .any(|(part, _)| part == "xl/worksheets/sheet2.xml"),
            "the worksheet part is gone"
        );
    }

    #[test]
    fn the_workbooks_only_sheet_is_never_removed() {
        let book = edited_package(&crate::test_support::build::xlsx_basic(), |parts| {
            parts.retain(|(part, _)| part != "xl/worksheets/sheet2.xml");
            let workbook = parts
                .iter()
                .find(|(part, _)| part == "xl/workbook.xml")
                .map(|(_, bytes)| String::from_utf8_lossy(bytes).into_owned())
                .expect("the workbook");
            let workbook =
                workbook.replace("<sheet name=\"Second\" sheetId=\"2\" r:id=\"rId2\"/>", "");
            set_part(parts, "xl/workbook.xml", &workbook);
        });
        let (outcome, directory) =
            produced(book, json!([{ "op": "delete_sheet", "sheet": "First" }]));
        assert!(refused(&outcome).contains("only sheet"), "{outcome:?}");
        assert!(!directory.path().join("edited.xlsx").exists());
    }

    #[test]
    fn move_sheet_reorders_the_list_and_nothing_else() {
        let (outcome, directory) = produced(
            crate::test_support::build::xlsx_basic(),
            json!([{ "op": "move_sheet", "sheet": "Second", "to": 1 }]),
        );
        assert!(outcome.failure.is_none(), "{:?}", outcome.failure);
        let workbook = part(&directory, "xl/workbook.xml");
        let second = workbook.find("name=\"Second\"").expect("the moved sheet");
        let first = workbook.find("name=\"First\"").expect("the other sheet");
        assert!(second < first, "{workbook}");
        assert!(
            workbook.contains("<sheet name=\"Second\" sheetId=\"2\" r:id=\"rId2\"/>"),
            "the identifiers are not renumbered: {workbook}"
        );
    }

    #[test]
    fn add_image_writes_the_media_the_drawing_and_their_declarations() {
        let (outcome, directory) = produced_with(crate::test_support::build::xlsx_basic(), |dir| {
            let picture = dir.join("picture.png");
            std::fs::write(&picture, png()).expect("a picture");
            json!([{
                "op": "add_image",
                "sheet": "First",
                "cell": "D8",
                "image": picture.to_string_lossy(),
                "width": 80,
                "height": 40
            }])
        });
        assert!(outcome.failure.is_none(), "{:?}", outcome.failure);
        let drawing = part(&directory, "xl/drawings/drawing1.xml");
        assert!(
            drawing.contains(
                "<xdr:from><xdr:col>3</xdr:col><xdr:colOff>0</xdr:colOff><xdr:row>7</xdr:row>"
            ),
            "{drawing}"
        );
        assert!(
            drawing.contains("<xdr:cNvPr id=\"2\" name=\"Picture 2\"/>"),
            "{drawing}"
        );
        let types = part(&directory, "[Content_Types].xml");
        assert!(
            types.contains("PartName=\"/xl/media/image1.png\""),
            "{types}"
        );
        let sheet = part(&directory, "xl/worksheets/sheet1.xml");
        assert!(sheet.contains("<drawing r:id=\"rId1\"/>"), "{sheet}");
        let rels = part(&directory, "xl/worksheets/_rels/sheet1.xml.rels");
        assert!(rels.contains("drawings/drawing1.xml"), "{rels}");
    }

    #[test]
    fn add_image_avoids_a_foreign_relationship_prefix_on_the_sheet() {
        let sheet = concat!(
            r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>"#,
            r#"<worksheet xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main" "#,
            r#"xmlns:r="urn:other"><sheetData><row r="1"><c r="A1"><v>1</v></c></row></sheetData></worksheet>"#
        );
        let (outcome, directory) = produced_with(with_sheet(sheet), |dir| {
            let picture = dir.join("picture.png");
            std::fs::write(&picture, png()).expect("a picture");
            json!([{
                "op": "add_image",
                "sheet": "First",
                "cell": "B2",
                "image": picture.to_string_lossy(),
                "width": 80,
                "height": 40
            }])
        });
        assert!(outcome.failure.is_none(), "{:?}", outcome.failure);
        let sheet = part(&directory, "xl/worksheets/sheet1.xml");
        assert!(
            sheet.contains(&format!(
                r#"<drawing xmlns:r="{}" r:id="rId1"/>"#,
                vocabulary().namespaces.uri("r", 0)
            )),
            "{sheet}"
        );
        assert!(sheet.contains(r#"xmlns:r="urn:other""#), "{sheet}");
        let path = directory.path().join("edited.xlsx");
        assert!(
            matches!(
                crate::reading::read(&path, "edited.xlsx", directory.path()),
                crate::reading::Reading::Text { .. }
            ),
            "the produced workbook reads back"
        );
        let bytes = std::fs::read(&path).expect("output");
        let (second, _) = produced_with(bytes, |dir| {
            let picture = dir.join("picture.png");
            std::fs::write(&picture, png()).expect("a picture");
            json!([{
                "op": "add_image",
                "sheet": "First",
                "cell": "C3",
                "image": picture.to_string_lossy(),
                "width": 80,
                "height": 40
            }])
        });
        assert!(second.failure.is_none(), "{:?}", second.failure);
    }

    #[test]
    fn add_image_declares_locally_when_a_descendant_shadows_the_relationship_prefix() {
        let rel = vocabulary().namespaces.uri("r", 0);
        let sheet = format!(
            r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?><worksheet xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main" xmlns:r="{rel}"><sheetData><row r="1" xmlns:r="urn:other"><c r="A1"><v>1</v></c></row></sheetData></worksheet>"#
        );
        let (outcome, directory) = produced_with(with_sheet(&sheet), |dir| {
            let picture = dir.join("picture.png");
            std::fs::write(&picture, png()).expect("a picture");
            json!([{
                "op": "add_image",
                "sheet": "First",
                "cell": "B2",
                "image": picture.to_string_lossy(),
                "width": 80,
                "height": 40
            }])
        });
        assert!(outcome.failure.is_none(), "{:?}", outcome.failure);
        let written = part(&directory, "xl/worksheets/sheet1.xml");
        assert!(
            written.contains(&format!(r#"<drawing xmlns:r="{rel}" r:id="rId1"/>"#)),
            "{written}"
        );
        assert!(written.contains(r#"xmlns:r="urn:other""#), "{written}");
        let bytes = std::fs::read(directory.path().join("edited.xlsx")).expect("output");
        let (second, _) = produced_with(bytes, |dir| {
            let picture = dir.join("picture.png");
            std::fs::write(&picture, png()).expect("a picture");
            json!([{
                "op": "add_image",
                "sheet": "First",
                "cell": "C3",
                "image": picture.to_string_lossy(),
                "width": 80,
                "height": 40
            }])
        });
        assert!(second.failure.is_none(), "{:?}", second.failure);
    }

    #[test]
    fn add_image_avoids_foreign_drawing_and_relationship_prefixes() {
        let sheet_format = vocabulary().namespaces.uri("spreadsheetml", 0);
        let rel_format = vocabulary().namespaces.uri("r", 0);
        let rel_base = crate::package::family::REL_BASE;
        let drawing_rel = crate::package::family::REL_DRAWING;
        let package_rels = vocabulary().namespaces.uri("package-relationships", 0);
        let drawing_ns = vocabulary().namespaces.uri("a", 0);
        let sheet = format!(
            r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?><worksheet xmlns="{sheet_format}" xmlns:r="{rel_format}"><sheetData><row r="1"><c r="A1"><v>1</v></c></row></sheetData><drawing r:id="rId1"/></worksheet>"#
        );
        let rels = format!(
            r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?><Relationships xmlns="{package_rels}"><Relationship Id="rId1" Type="{rel_base}{drawing_rel}" Target="../drawings/drawing1.xml"/></Relationships>"#
        );
        let drawing = format!(
            r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?><xdr:wsDr xmlns:xdr="{}" xmlns:a="urn:other" xmlns:r="urn:other"></xdr:wsDr>"#,
            xdr_ns()
        );
        let book = with_extra_parts(
            &sheet,
            Some(&rels),
            &[("xl/drawings/drawing1.xml", &drawing)],
        );
        let (outcome, directory) = produced_with(book, |dir| {
            let picture = dir.join("picture.png");
            std::fs::write(&picture, png()).expect("a picture");
            json!([{
                "op": "add_image",
                "sheet": "First",
                "cell": "B2",
                "image": picture.to_string_lossy(),
                "width": 80,
                "height": 40
            }])
        });
        assert!(outcome.failure.is_none(), "{:?}", outcome.failure);
        let drawing = part(&directory, "xl/drawings/drawing1.xml");
        assert!(
            drawing.contains(&format!(r#"xmlns:a="{drawing_ns}""#)),
            "{drawing}"
        );
        assert!(
            drawing.contains(&format!(r#"xmlns:r="{rel_format}""#)),
            "{drawing}"
        );
        assert!(drawing.contains("a:blip"), "{drawing}");
        assert!(drawing.contains("r:embed="), "{drawing}");
        assert!(drawing.contains(r#"xmlns:a="urn:other""#), "{drawing}");
        assert!(drawing.contains(r#"xmlns:r="urn:other""#), "{drawing}");
        let bytes = std::fs::read(directory.path().join("edited.xlsx")).expect("output");
        let (second, _) = produced_with(bytes, |dir| {
            let picture = dir.join("picture.png");
            std::fs::write(&picture, png()).expect("a picture");
            json!([{
                "op": "add_image",
                "sheet": "First",
                "cell": "C3",
                "image": picture.to_string_lossy(),
                "width": 80,
                "height": 40
            }])
        });
        assert!(second.failure.is_none(), "{:?}", second.failure);
    }

    #[test]
    fn add_sheet_keeps_a_strict_workbooks_relationships_in_the_strict_dialect() {
        let strict_main = vocabulary().namespaces.uri("spreadsheetml", 1);
        let strict_rel = vocabulary().namespaces.uri("r", 1);
        let transitional_main = vocabulary().namespaces.uri("spreadsheetml", 0);
        let book =
            crate::testing::edited_package(&crate::test_support::build::xlsx_basic(), |parts| {
                for (name, bytes) in parts.iter_mut() {
                    if name == WORKBOOK {
                        let text = String::from_utf8(bytes.clone()).expect("utf8");
                        *bytes = text.replace(transitional_main, strict_main).into_bytes();
                    }
                }
            });
        let (outcome, directory) = produced(book, json!([{ "op": "add_sheet", "name": "Strict" }]));
        assert!(outcome.failure.is_none(), "{:?}", outcome.failure);
        let rels = part(&directory, "xl/_rels/workbook.xml.rels");
        assert!(
            rels.contains(&format!(r#"Type="{strict_rel}/worksheet""#)),
            "{rels}"
        );
        let sheet = part(&directory, "xl/worksheets/sheet3.xml");
        assert!(
            sheet.contains(&format!(r#"xmlns="{strict_main}""#)),
            "{sheet}"
        );
    }

    #[test]
    fn add_image_keeps_a_strict_sheet_and_drawing_in_the_strict_dialect() {
        let strict_sheet = vocabulary().namespaces.uri("spreadsheetml", 1);
        let strict_xdr = vocabulary().namespaces.uri("xdr", 1);
        let strict_drawing = vocabulary().namespaces.uri("a", 1);
        let strict_rel = vocabulary().namespaces.uri("r", 1);
        let sheet = format!(
            r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?><worksheet xmlns="{strict_sheet}"><sheetData><row r="1"><c r="A1"><v>1</v></c></row></sheetData></worksheet>"#
        );
        let (outcome, directory) = produced_with(with_sheet(&sheet), |dir| {
            let picture = dir.join("picture.png");
            std::fs::write(&picture, png()).expect("a picture");
            json!([{
                "op": "add_image",
                "sheet": "First",
                "cell": "B2",
                "image": picture.to_string_lossy(),
                "width": 80,
                "height": 40
            }])
        });
        assert!(outcome.failure.is_none(), "{:?}", outcome.failure);
        let written_sheet = part(&directory, "xl/worksheets/sheet1.xml");
        assert!(
            written_sheet.contains(&format!(r#"xmlns:r="{strict_rel}""#)),
            "{written_sheet}"
        );
        let drawing = part(&directory, "xl/drawings/drawing1.xml");
        for ns in [strict_xdr, strict_drawing, strict_rel] {
            assert!(drawing.contains(&format!(r#""{ns}""#)), "{drawing}");
        }
        assert!(
            !drawing.contains(&format!(r#""{}""#, xdr_ns())),
            "{drawing}"
        );
        let sheet_rels = part(&directory, "xl/worksheets/_rels/sheet1.xml.rels");
        assert!(
            sheet_rels.contains(&format!(r#"Type="{strict_rel}/drawing""#)),
            "{sheet_rels}"
        );
        let drawing_rels = part(&directory, "xl/drawings/_rels/drawing1.xml.rels");
        assert!(
            drawing_rels.contains(&format!(r#"Type="{strict_rel}/image""#)),
            "{drawing_rels}"
        );
    }

    #[test]
    fn a_sheet_part_that_states_an_address_twice_is_refused() {
        let before = "<sheetData><row r=\"1\"><c r=\"A1\"><v>1</v></c></row></sheetData>";
        let cell_repeat = "<sheetData><row r=\"1\"><c r=\"A1\"><v>1</v></c><c r=\"A1\"><v>2</v></c></row></sheetData>";
        assert_eq!(
            added_repeat(before, cell_repeat, "xl/worksheets/sheet1.xml"),
            Some("A1".to_string())
        );
        let row_repeat = "<sheetData><row r=\"1\"><c r=\"A1\"><v>1</v></c></row><row r=\"1\"><c r=\"A2\"><v>2</v></c></row></sheetData>";
        assert_eq!(
            added_repeat(before, row_repeat, "xl/worksheets/sheet1.xml"),
            Some("#1".to_string())
        );
        // The two shapes read apart: a self-closing element beside the one that repeats it is a
        // repeat, not one match that swallows both.
        let cell_shapes =
            "<sheetData><row r=\"1\"><c r=\"A1\"/><c r=\"A1\"><v>2</v></c></row></sheetData>";
        assert_eq!(
            added_repeat(before, cell_shapes, "xl/worksheets/sheet1.xml"),
            Some("A1".to_string())
        );
        let row_shapes =
            "<sheetData><row r=\"1\"/><row r=\"1\"><c r=\"A1\"><v>2</v></c></row></sheetData>";
        assert_eq!(
            added_repeat(before, row_shapes, "xl/worksheets/sheet1.xml"),
            Some("#1".to_string())
        );
        // A repeat the part arrived with is passed over where it stands.
        assert_eq!(
            added_repeat(cell_repeat, cell_repeat, "xl/worksheets/sheet1.xml"),
            None
        );
        assert_eq!(address_label("A1"), "the cell A1");
        assert_eq!(address_label("#7"), "the row 7");

        let (mut editor, _directory) =
            crate::testing::opened_workbook_bytes(crate::test_support::build::xlsx_basic());
        let failure = sheet_edit(
            &mut editor,
            "xl/worksheets/sheet2.xml",
            "Second",
            |xml, _| {
                Ok(xml.replace(
                    "</sheetData>",
                    "<row r=\"1\"><c r=\"A1\"><v>2</v></c></row></sheetData>",
                ))
            },
        )
        .expect_err("a repeated address");
        assert!(failure.is_usage());
        assert!(failure.reason.contains("the row 1"), "{failure:?}");
    }

    #[test]
    fn a_worksheet_child_the_sequence_does_not_list_is_not_the_callers_fault() {
        let failure = insert_worksheet_child("<worksheet/>", "notAChild", "<notAChild/>")
            .expect_err("the sequence does not list the name");
        assert!(!failure.is_usage(), "{failure:?}");
    }

    #[test]
    fn an_edit_address_keeps_its_own_acceptance() {
        assert_eq!(split_address("a1"), Some(("a", "1")));
        assert_eq!(split_address("$A1"), None);
        assert_eq!(split_address("A1B"), None);
        let shape = cell_address(Some(&json!("$A1")), "cell").expect_err("a pin is refused");
        assert_eq!(
            shape.reason,
            vocabulary().marks.format(
                "edit_address_shape",
                &[("what", "cell"), ("value", "\"$A1\"")]
            )
        );
        let column = cell_address(Some(&json!("XFE1")), "cell").expect_err("past the grid");
        assert!(column.reason.contains("XFD"), "{}", column.reason);
        let row = cell_address(Some(&json!("A1048577")), "cell").expect_err("past the grid");
        assert!(row.reason.contains("1048576"), "{}", row.reason);
        assert!(cell_address(Some(&json!("a1")), "cell").is_ok());
    }

    #[test]
    fn single_quoted_addresses_move_without_duplicating_them() {
        let sheet = r"<sheetData><row r='2'><c r='B2'><v>1</v></c></row></sheetData>";
        let rows = sheet_rows(sheet, "xl/worksheets/sheet1.xml").expect("rows");
        assert_eq!(rows[0].number, 2);
        assert_eq!(
            row_cells(&rows[0], "xl/worksheets/sheet1.xml").expect("cells")[0].column,
            1
        );
        let materialized =
            materialize_addresses(sheet, "xl/worksheets/sheet1.xml").expect("materialized");
        assert_eq!(materialized, sheet);
        let shifted = shift_sheet_data(sheet, ROW, 2, 1, "xl/worksheets/sheet1.xml");
        assert!(shifted.contains(r#"r="3""#), "{shifted}");
        assert!(shifted.contains(r#"r="B3""#), "{shifted}");
        assert_eq!(style_of("<c r='A1' s='4'/>").as_deref(), Some("4"));
        let widened = widen_dimension(
            "<worksheet><dimension ref='A1'/><sheetData/></worksheet>",
            2,
            1,
            "xl/worksheets/sheet1.xml",
        )
        .expect("widened");
        assert!(widened.contains(r#"ref="A1:B2""#), "{widened}");
        let dollar = widen_dimension(
            "<worksheet><dimension ref='$A$1'/><sheetData/></worksheet>",
            2,
            1,
            "xl/worksheets/sheet1.xml",
        )
        .expect("widened");
        assert!(dollar.contains(r#"ref="A1:B2""#), "{dollar}");
    }

    #[test]
    fn a_protection_element_without_its_sheet_flag_is_unprotected() {
        assert!(
            ensure_unprotected(
                r#"<worksheet><sheetProtection password="x"/></worksheet>"#,
                "First"
            )
            .is_ok()
        );
        assert!(
            ensure_unprotected(
                r#"<worksheet><sheetProtection sheet="1"/></worksheet>"#,
                "First"
            )
            .is_err()
        );
        assert!(
            ensure_unprotected(
                r#"<worksheet><sheetData><sheetProtection sheet="1"/></sheetData><sheetProtection sheet="0"/></worksheet>"#,
                "First"
            )
            .is_ok()
        );
    }

    fn assert_qualified_sheet(sheet: &str) {
        for tag in [
            "<row",
            "</row>",
            "<c ",
            "<c>",
            "</c>",
            "<col",
            "<cols",
            "<sheetData",
            "</sheetData>",
            "<dimension",
            "<sheetViews",
            "<sheetView",
            "<pane",
            "<autoFilter",
            "</autoFilter>",
            "<hyperlinks",
            "<mergeCells",
            "<mergeCell",
        ] {
            assert!(!sheet.contains(tag), "unprefixed {tag} in {sheet}");
        }
    }

    fn prefixed_editor() -> (Editor, tempfile::TempDir) {
        let (mut editor, directory) =
            crate::testing::opened_workbook_bytes(crate::test_support::build::xlsx_basic());
        editor
            .part_edit("xl/worksheets/sheet1.xml", |_| {
                Ok(PREFIXED_SHEET_HEAD.to_string())
            })
            .expect("a prefixed sheet");
        (editor, directory)
    }

    #[test]
    #[expect(
        clippy::too_many_lines,
        reason = "every prefixed worksheet operation is witnessed in one place"
    )]
    fn prefixed_worksheet_edits_write_qualified_elements_and_read_back() {
        let (mut editor, _directory) = prefixed_editor();
        super::edit(
            &mut editor,
            &[
                json!({ "op": "set_hidden", "sheet": "First", "rows": [2], "hidden": true }),
                json!({ "op": "set_hidden", "sheet": "First", "columns": ["B"], "hidden": true }),
            ],
        )
        .expect("hide rows and columns");
        let sheet = editor.peek("xl/worksheets/sheet1.xml").expect("the sheet");
        assert_qualified_sheet(&sheet);
        assert!(sheet.contains(r#"<x:row r="2" hidden="1""#), "{sheet}");
        assert!(
            sheet.contains(r#"<x:col min="2" max="2" hidden="1"/"#),
            "{sheet}"
        );
        super::edit(
            &mut editor,
            &[
                json!({ "op": "set_hidden", "sheet": "First", "rows": [2], "hidden": false }),
                json!({ "op": "set_hidden", "sheet": "First", "columns": ["B"], "hidden": false }),
            ],
        )
        .expect("show rows and columns");
        let sheet = editor.peek("xl/worksheets/sheet1.xml").expect("the sheet");
        assert_qualified_sheet(&sheet);
        assert!(!sheet.contains("hidden=\"1\""), "{sheet}");

        let (mut editor, _directory) = prefixed_editor();
        super::edit(
            &mut editor,
            &[json!({ "op": "insert_row", "sheet": "First", "row": 2 })],
        )
        .expect("insert a row");
        let sheet = editor.peek("xl/worksheets/sheet1.xml").expect("the sheet");
        assert_qualified_sheet(&sheet);
        assert!(sheet.contains(r#"<x:row r="2"/>"#), "{sheet}");

        let (mut editor, _directory) = prefixed_editor();
        super::edit(
            &mut editor,
            &[
                json!({ "op": "set_cell", "sheet": "First", "cell": "C1", "value": 5 }),
                json!({ "op": "set_cell", "sheet": "First", "cell": "B5", "value": 9 }),
                json!({ "op": "clear_cell", "sheet": "First", "cell": "A1" }),
            ],
        )
        .expect("write and clear cells");
        let sheet = editor.peek("xl/worksheets/sheet1.xml").expect("the sheet");
        assert_qualified_sheet(&sheet);
        assert!(
            sheet.contains(r#"<x:c r="C1"><x:v>5</x:v></x:c>"#),
            "{sheet}"
        );
        assert!(
            sheet.contains(r#"<x:c r="B5"><x:v>9</x:v></x:c>"#),
            "{sheet}"
        );
        assert!(sheet.contains(r#"<x:c r="A1"/>"#), "{sheet}");
        let finished = editor.finish().expect("the edited workbook");
        let out = scratch();
        let path = out.path().join("edited.xlsx");
        std::fs::write(&path, finished.bytes).expect("the workbook");
        let reading = crate::reading::read(&path, "edited.xlsx", out.path());
        let text = match reading {
            crate::reading::Reading::Text { text, .. } => text,
            other => panic!("expected text reading, got {other:?}"),
        };
        assert!(text.contains('5') && text.contains('9'), "{text}");

        let (mut editor, _directory) = prefixed_editor();
        super::edit(
            &mut editor,
            &[json!({ "op": "set_freeze", "sheet": "First", "cell": "B2" })],
        )
        .expect("freeze a pane");
        let sheet = editor.peek("xl/worksheets/sheet1.xml").expect("the sheet");
        assert_qualified_sheet(&sheet);
        assert!(sheet.contains(r"<x:pane "), "{sheet}");
        assert!(
            sheet.contains(r#"<x:sheetViews><x:sheetView workbookViewId="0">"#),
            "{sheet}"
        );

        let (mut editor, _directory) = prefixed_editor();
        super::edit(
            &mut editor,
            &[json!({
                "op": "set_filter",
                "sheet": "First",
                "range": "A1:A3",
                "criteria": [{ "column": "A", "values": ["3"] }],
                "apply": true
            })],
        )
        .expect("set a filter");
        let sheet = editor.peek("xl/worksheets/sheet1.xml").expect("the sheet");
        assert_qualified_sheet(&sheet);
        assert!(sheet.contains(r#"<x:autoFilter ref="A1:A3">"#), "{sheet}");
        super::edit(
            &mut editor,
            &[json!({ "op": "remove_filter", "sheet": "First" })],
        )
        .expect("remove the filter");
        let sheet = editor.peek("xl/worksheets/sheet1.xml").expect("the sheet");
        assert_qualified_sheet(&sheet);
        assert!(!sheet.contains("autoFilter"), "{sheet}");
        assert!(sheet.contains("hidden=\"1\""), "{sheet}");

        let (mut editor, _directory) = prefixed_editor();
        super::edit(
            &mut editor,
            &[
                json!({ "op": "format_cells", "sheet": "First", "row": 2, "bold": true }),
                json!({ "op": "format_cells", "sheet": "First", "column": "B", "width_chars": 12, "bold": true }),
                json!({ "op": "format_cells", "sheet": "First", "range": "B2", "bold": true }),
            ],
        )
        .expect("format a row, a column and a cell");
        let sheet = editor.peek("xl/worksheets/sheet1.xml").expect("the sheet");
        assert_qualified_sheet(&sheet);
        assert!(sheet.contains(r"<x:col "), "{sheet}");
        assert!(sheet.contains(r#"<x:row r="2""#), "{sheet}");
        assert!(sheet.contains(r#"<x:c r="B2""#), "{sheet}");
    }
    #[test]
    fn deleting_a_row_moves_extended_rule_ranges_and_keeps_their_survivors() {
        let sheet = sheet_with(
            "<sheetData><row r=\"1\"><c r=\"A1\"><v>1</v></c></row><row r=\"2\"><c r=\"A2\"><v>2</v></c></row><row r=\"3\"><c r=\"A3\"><v>3</v></c></row></sheetData><extLst><ext uri=\"x\" xmlns:x14=\"http://schemas.microsoft.com/office/spreadsheetml/2009/9/main\" xmlns:xm=\"http://schemas.microsoft.com/office/excel/2006/main\"><x14:conditionalFormattings><x14:conditionalFormatting><x14:cfRule type=\"expression\" priority=\"1\"><xm:f>1</xm:f><xm:sqref>A2</xm:sqref></x14:cfRule><x14:cfRule type=\"expression\" priority=\"2\"><xm:f>2</xm:f><xm:sqref>A3</xm:sqref></x14:cfRule></x14:conditionalFormatting></x14:conditionalFormattings></ext></extLst>",
        );
        let (outcome, directory) = produced(
            with_sheet(&sheet),
            json!([{ "op": "delete_row", "sheet": "First", "row": 2 }]),
        );
        assert!(outcome.failure.is_none(), "{}", refused(&outcome));
        let written = part(&directory, "xl/worksheets/sheet1.xml");
        assert!(!written.contains("<xm:f>1</xm:f>"), "{written}");
        assert!(written.contains("<xm:f>2</xm:f>"), "{written}");
        assert!(written.contains("<xm:sqref>A2</xm:sqref>"), "{written}");
        assert!(!written.contains("<xm:sqref>A3</xm:sqref>"), "{written}");
    }

    #[test]
    fn nested_base_conditional_ranges_move_and_drop_by_nearest_container() {
        let sheet = sheet_with(
            "<sheetData><row r=\"1\"><c r=\"A1\"><v>1</v></c></row><row r=\"2\"><c r=\"B2\"><v>2</v></c></row><row r=\"3\"><c r=\"A3\"><v>3</v></c></row></sheetData>\n             <conditionalFormatting sqref=\"A1:A4\"><conditionalFormatting sqref=\"B2\"><cfRule type=\"expression\" priority=\"2\"><formula>1</formula></cfRule></conditionalFormatting><cfRule type=\"expression\" priority=\"1\"><formula>2</formula></cfRule></conditionalFormatting>",
        );
        let (outcome, directory) = produced(
            with_sheet(&sheet),
            json!([{ "op": "insert_row", "sheet": "First", "row": 2 }]),
        );
        assert!(outcome.failure.is_none(), "{}", refused(&outcome));
        let written = part(&directory, "xl/worksheets/sheet1.xml");
        assert!(written.contains("sqref=\"A1:A5\""), "{written}");
        assert!(written.contains("sqref=\"B3\""), "{written}");
        assert!(written.contains("<formula>1</formula>"), "{written}");
        assert!(written.contains("<formula>2</formula>"), "{written}");
        let (outcome, directory) = produced(
            with_sheet(&sheet),
            json!([{ "op": "delete_row", "sheet": "First", "row": 2 }]),
        );
        assert!(outcome.failure.is_none(), "{}", refused(&outcome));
        let written = part(&directory, "xl/worksheets/sheet1.xml");
        assert!(written.contains("sqref=\"A1:A3\""), "{written}");
        assert!(!written.contains("sqref=\"B2\""), "{written}");
        assert!(!written.contains("<formula>1</formula>"), "{written}");
        assert!(written.contains("<formula>2</formula>"), "{written}");
    }

    #[test]
    fn a_deeply_nested_conditional_shift_is_refused_as_too_deep() {
        let max = vocabulary().limits.xml_element_depth_max;
        let mut markup = String::from(
            r#"<sheetData><row r="1"><c r="A1"><v>1</v></c></row><row r="2"><c r="A2"><v>2</v></c></row></sheetData>"#,
        );
        for _ in 0..=max {
            markup.push_str(r#"<conditionalFormatting sqref="A1:A2">"#);
        }
        markup.push_str(r#"<cfRule type="expression" priority="1"><formula>1</formula></cfRule>"#);
        for _ in 0..=max {
            markup.push_str("</conditionalFormatting>");
        }
        let sheet = sheet_with(&markup);
        let (outcome, _) = produced(
            with_sheet(&sheet),
            json!([{ "op": "insert_row", "sheet": "First", "row": 1 }]),
        );
        let failure = outcome.failure.expect("a too-deep refusal");
        assert_eq!(failure.reason, too_deep_note("xl/worksheets/sheet1.xml"));
    }

    #[test]
    fn a_sheet_at_the_depth_bound_is_edited_and_one_past_it_is_refused() {
        let max = vocabulary().limits.xml_element_depth_max;
        let deep_sheet = |wrappers: usize| {
            let body = format!(
                r#"<sheetData><row r="1"><c r="A1"><v>1</v></c></row></sheetData><extLst><ext uri="x">{}{}</ext></extLst>"#,
                "<x>".repeat(wrappers),
                "</x>".repeat(wrappers)
            );
            sheet_with(&body)
        };
        let sheet = deep_sheet(max - 3);
        let (outcome, directory) = produced(
            with_sheet(&sheet),
            json!([{ "op": "set_cell", "sheet": "First", "cell": "A2", "value": 2 }]),
        );
        assert!(outcome.failure.is_none(), "{}", refused(&outcome));
        assert!(part(&directory, "xl/worksheets/sheet1.xml").contains(r#"r="A2""#));
        let sheet = deep_sheet(max - 2);
        let (outcome, _) = produced(
            with_sheet(&sheet),
            json!([{ "op": "set_cell", "sheet": "First", "cell": "A2", "value": 2 }]),
        );
        let failure = outcome.failure.expect("a too-deep refusal");
        assert_eq!(failure.reason, too_deep_note("xl/worksheets/sheet1.xml"));
    }

    #[test]
    fn nested_base_conditional_inherits_a_stated_range_when_its_own_is_absent() {
        let sheet = sheet_with(
            "<sheetData><row r=\"1\"><c r=\"A1\"><v>1</v></c></row><row r=\"2\"><c r=\"A2\"><v>2</v></c></row></sheetData>\n             <conditionalFormatting sqref=\"A1\"><conditionalFormatting><cfRule type=\"expression\" priority=\"1\"><formula>1</formula></cfRule></conditionalFormatting></conditionalFormatting>",
        );
        let (outcome, directory) = produced(
            with_sheet(&sheet),
            json!([{ "op": "insert_row", "sheet": "First", "row": 1 }]),
        );
        assert!(outcome.failure.is_none(), "{}", refused(&outcome));
        let written = part(&directory, "xl/worksheets/sheet1.xml");
        assert!(written.contains("sqref=\"A2\""), "{written}");
        assert!(written.contains("<formula>1</formula>"), "{written}");
        let (outcome, directory) = produced(
            with_sheet(&sheet),
            json!([{ "op": "delete_row", "sheet": "First", "row": 1 }]),
        );
        assert!(outcome.failure.is_none(), "{}", refused(&outcome));
        let written = part(&directory, "xl/worksheets/sheet1.xml");
        assert!(!written.contains("conditionalFormatting"), "{written}");
    }

    #[test]
    fn nested_extended_conditional_ranges_move_and_drop_by_nearest_container() {
        let sheet = sheet_with(
            "<sheetData><row r=\"1\"><c r=\"A1\"><v>1</v></c></row><row r=\"2\"><c r=\"B2\"><v>2</v></c></row><row r=\"3\"><c r=\"A3\"><v>3</v></c></row></sheetData>\n             <extLst><ext uri=\"x\" xmlns:x14=\"http://schemas.microsoft.com/office/spreadsheetml/2009/9/main\" xmlns:xm=\"http://schemas.microsoft.com/office/excel/2006/main\"><x14:conditionalFormattings sqref=\"A1:A4\"><x14:conditionalFormattings sqref=\"B2\"><x14:conditionalFormatting><x14:cfRule type=\"expression\" priority=\"2\"><xm:f>1</xm:f></x14:cfRule></x14:conditionalFormatting></x14:conditionalFormattings><x14:conditionalFormatting><x14:cfRule type=\"expression\" priority=\"1\"><xm:f>2</xm:f></x14:cfRule></x14:conditionalFormatting></x14:conditionalFormattings></ext></extLst>",
        );
        let (outcome, directory) = produced(
            with_sheet(&sheet),
            json!([{ "op": "insert_row", "sheet": "First", "row": 2 }]),
        );
        assert!(outcome.failure.is_none(), "{}", refused(&outcome));
        let written = part(&directory, "xl/worksheets/sheet1.xml");
        assert!(written.contains("sqref=\"A1:A5\""), "{written}");
        assert!(written.contains("sqref=\"B3\""), "{written}");
        assert!(written.contains("<xm:f>1</xm:f>"), "{written}");
        assert!(written.contains("<xm:f>2</xm:f>"), "{written}");
        let (outcome, directory) = produced(
            with_sheet(&sheet),
            json!([{ "op": "delete_row", "sheet": "First", "row": 2 }]),
        );
        assert!(outcome.failure.is_none(), "{}", refused(&outcome));
        let written = part(&directory, "xl/worksheets/sheet1.xml");
        assert!(written.contains("sqref=\"A1:A3\""), "{written}");
        assert!(!written.contains("sqref=\"B2\""), "{written}");
        assert!(!written.contains("<xm:f>1</xm:f>"), "{written}");
        assert!(written.contains("<xm:f>2</xm:f>"), "{written}");
    }

    #[test]
    fn a_col_entry_with_no_minimum_covers_no_columns() {
        let sheet = r#"<worksheet><cols><col max="3" hidden="1"/><col min="2" max="2"/></cols></worksheet>"#;
        let entries = col_entries(sheet);
        let (segments, preserved) = split_cols(&entries, &BTreeSet::new());
        let spans: Vec<(u64, u64)> = segments
            .iter()
            .map(|segment| (segment.min, segment.max))
            .collect();
        assert_eq!(spans, [(2, 2)]);
        assert_eq!(preserved, [(0, r#"<col max="3" hidden="1"/>"#.to_string())]);
    }

    #[test]
    fn a_single_column_definition_is_unhidden_and_shifted() {
        let sheet = sheet_with(
            "<cols><col min=\"2\" hidden=\"1\"/></cols><sheetData><row r=\"1\"><c r=\"A1\"><v>1</v></c></row></sheetData>",
        );
        let (outcome, directory) = produced(
            with_sheet(&sheet),
            json!([{ "op": "set_hidden", "sheet": "First", "columns": ["B"], "hidden": false }]),
        );
        assert!(outcome.failure.is_none(), "{}", refused(&outcome));
        let written = part(&directory, "xl/worksheets/sheet1.xml");
        assert!(written.contains(r#"<col min="2"/>"#), "{written}");
        let (outcome, directory) = produced(
            with_sheet(&sheet),
            json!([{ "op": "insert_column", "sheet": "First", "column": "A" }]),
        );
        assert!(outcome.failure.is_none(), "{}", refused(&outcome));
        let written = part(&directory, "xl/worksheets/sheet1.xml");
        assert!(
            written.contains(r#"<col min="3" hidden="1" max="3"/>"#),
            "{written}"
        );
    }

    #[test]
    fn an_unplaceable_col_entry_keeps_its_place_between_columns() {
        let sheet = sheet_with(
            "<cols><col min=\"1\" max=\"1\"/><col max=\"5\" hidden=\"1\"/><col min=\"3\" max=\"3\"/></cols><sheetData><row r=\"1\"><c r=\"A1\"><v>1</v></c></row></sheetData>",
        );
        let (outcome, directory) = produced(
            with_sheet(&sheet),
            json!([{ "op": "set_hidden", "sheet": "First", "columns": ["A"], "hidden": true }]),
        );
        assert!(outcome.failure.is_none(), "{}", refused(&outcome));
        let written = part(&directory, "xl/worksheets/sheet1.xml");
        let first = written.find(r#"<col min="1""#).expect("the first entry");
        let preserved = written
            .find(r#"<col max="5" hidden="1"/>"#)
            .expect("the preserved entry");
        let third = written.find(r#"<col min="3""#).expect("the last entry");
        assert!(first < preserved && preserved < third, "{written}");
    }

    #[test]
    fn an_unplaceable_col_entry_keeps_its_place_between_unsorted_entries() {
        let sheet = sheet_with(
            "<cols><col min=\"5\" max=\"5\"/><col max=\"5\" hidden=\"1\"/><col min=\"1\" max=\"1\"/></cols><sheetData><row r=\"1\"><c r=\"A1\"><v>1</v></c></row></sheetData>",
        );
        let (outcome, directory) = produced(
            with_sheet(&sheet),
            json!([{ "op": "set_hidden", "sheet": "First", "columns": ["A"], "hidden": true }]),
        );
        assert!(outcome.failure.is_none(), "{}", refused(&outcome));
        let written = part(&directory, "xl/worksheets/sheet1.xml");
        let fifth = written.find(r#"<col min="5""#).expect("the fifth column");
        let preserved = written
            .find(r#"<col max="5" hidden="1"/>"#)
            .expect("the preserved entry");
        let first = written.find(r#"<col min="1""#).expect("the first column");
        assert!(fifth < preserved && preserved < first, "{written}");
    }

    #[test]
    fn merged_column_segments_do_not_cross_an_unplaceable_entry() {
        let sheet = sheet_with(
            "<cols><col min=\"1\" max=\"1\" style=\"1\"/><col max=\"5\" hidden=\"1\"/><col min=\"2\" max=\"2\" style=\"1\"/></cols><sheetData><row r=\"1\"><c r=\"A1\"><v>1</v></c></row></sheetData>",
        );
        let (outcome, directory) = produced(
            with_sheet(&sheet),
            json!([{ "op": "set_hidden", "sheet": "First", "columns": ["C"], "hidden": true }]),
        );
        assert!(outcome.failure.is_none(), "{}", refused(&outcome));
        let written = part(&directory, "xl/worksheets/sheet1.xml");
        let first = written
            .find(r#"<col min="1" max="1""#)
            .expect("the first column");
        let preserved = written
            .find(r#"<col max="5" hidden="1"/>"#)
            .expect("the preserved entry");
        let second = written.find(r#"<col min="2""#).expect("the second column");
        assert!(first < preserved && preserved < second, "{written}");
    }

    #[test]
    fn hiding_a_column_keeps_a_col_entry_without_its_range() {
        let sheet = sheet_with(
            "<cols><col max=\"5\" hidden=\"1\"/></cols><sheetData><row r=\"1\"><c r=\"A1\"><v>1</v></c></row></sheetData>",
        );
        let (outcome, directory) = produced(
            with_sheet(&sheet),
            json!([{ "op": "set_hidden", "sheet": "First", "columns": ["A"], "hidden": true }]),
        );
        assert!(outcome.failure.is_none(), "{}", refused(&outcome));
        let written = part(&directory, "xl/worksheets/sheet1.xml");
        assert!(
            written.contains(r#"<col max="5" hidden="1"/>"#),
            "{written}"
        );
        assert!(
            written.contains(r#"<col min="1" max="1" hidden="1"/>"#),
            "{written}"
        );
    }

    #[test]
    fn rebuilding_the_cols_block_keeps_its_open_tag_and_declarations() {
        let sheet = sheet_with(
            "<cols note=\"keep\" xmlns:u=\"urn:u\"><col min=\"1\" max=\"1\"/></cols><sheetData><row r=\"1\"><c r=\"A1\"><v>1</v></c></row></sheetData>",
        );
        let (outcome, directory) = produced(
            with_sheet(&sheet),
            json!([{ "op": "set_hidden", "sheet": "First", "columns": ["A"], "hidden": true }]),
        );
        assert!(outcome.failure.is_none(), "{}", refused(&outcome));
        let written = part(&directory, "xl/worksheets/sheet1.xml");
        assert!(
            written.contains(r#"<cols note="keep" xmlns:u="urn:u">"#),
            "{written}"
        );
    }

    #[test]
    fn inserting_a_child_opens_a_self_closing_worksheet_root() {
        let sheet =
            r#"<worksheet xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main"/>"#;
        let written = insert_worksheet_child(sheet, "dimension", "<dimension/>").expect("a child");
        assert_eq!(
            written,
            r#"<worksheet xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main"><dimension/></worksheet>"#
        );
        assert!(xml_well_formed(written.as_bytes()).is_ok());
    }

    #[test]
    fn a_prefixed_worksheet_with_a_default_namespace_shifts_its_breaks() {
        let sheet = concat!(
            r#"<x:worksheet xmlns:x="http://schemas.openxmlformats.org/spreadsheetml/2006/main" "#,
            r#"xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main">"#,
            r#"<x:sheetData><x:row r="1"><x:c r="A1"><v>1</v></x:c></x:row>"#,
            r#"<x:row r="2"><x:c r="A2"><v>2</v></x:c></x:row></x:sheetData>"#,
            r#"<rowBreaks><brk id="2"/></rowBreaks></x:worksheet>"#,
        );
        let (outcome, directory) = produced(
            with_sheet(sheet),
            json!([{ "op": "delete_row", "sheet": "First", "row": 1 }]),
        );
        assert!(outcome.failure.is_none(), "{}", refused(&outcome));
        let written = part(&directory, "xl/worksheets/sheet1.xml");
        assert!(written.contains(r#"<brk id="1"/>"#), "{written}");
    }

    #[test]
    fn deleting_a_row_drops_extended_rules_whose_own_range_is_gone() {
        let sheet = sheet_with(
            "<sheetData><row r=\"1\"><c r=\"A1\"><v>1</v></c></row><row r=\"2\"><c r=\"A2\"><v>2</v></c></row></sheetData><extLst><ext uri=\"x\" xmlns:x14=\"http://schemas.microsoft.com/office/spreadsheetml/2009/9/main\" xmlns:xm=\"http://schemas.microsoft.com/office/excel/2006/main\"><x14:conditionalFormattings><x14:conditionalFormatting sqref=\"A2\"><x14:cfRule type=\"expression\" priority=\"1\"><xm:f>1</xm:f></x14:cfRule></x14:conditionalFormatting></x14:conditionalFormattings></ext></extLst>",
        );
        let (outcome, directory) = produced(
            with_sheet(&sheet),
            json!([{ "op": "delete_row", "sheet": "First", "row": 2 }]),
        );
        assert!(outcome.failure.is_none(), "{}", refused(&outcome));
        let written = part(&directory, "xl/worksheets/sheet1.xml");
        assert!(!written.contains("<x14:cfRule"), "{written}");
        assert!(!written.contains("<xm:f>"), "{written}");
    }
}
