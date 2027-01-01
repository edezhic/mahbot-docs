//! A workbook's formula caches, refreshed from one computation of the whole package.
//!
//! This pass owns a workbook's formula caches. [`refresh`] computes the whole workbook once,
//! through [`formula::compute`], and then writes what that computation decided; every other part
//! is carried or rewritten by the pass that owns it.
//!
//! - **A formula's value is written from the computation; its text is not this pass's.** A `<c>`
//!   with an `<f>` child gets the value the engine computed as its `<v>`, with the `t` attribute
//!   the value's kind states, without the `vm` value metadata that named the old value and with the
//!   `cm` cell metadata kept: that record is what marks a dynamic array, and it is not the pass's to
//!   drop. The refresh computes the value the reference text evaluates to and leaves a value it
//!   cannot compute as the file cached it.
//! - **A cell the model computed without a formula is refreshed only when its cache is stale.** A
//!   spill target and a data-table body cell hold no `<f>` of their own, so the value the engine
//!   computed for them is written only when it differs from the value the file states; a cell that
//!   already states the model's value — a shared-string text cell included — is left exactly as it
//!   stands, so its `t="s"` is never rewritten to `t="str"`.
//! - **An uncomputed value keeps the file's own.** A formula the engine cannot compute leaves the
//!   file's cached `<v>` exactly as it stands, whether or not the model can read it, and a formula
//!   the file states no value for is left without one: the pass never invents a value and never
//!   drops one the file states. The one value it drops is whatever the file cached for a cell whose
//!   formula computed `#SPILL!`, which the rule below states.
//! - **An array is materialised.** A legacy array's anchor keeps the `ref` it was entered over and
//!   the cells of that rectangle carry the computed values — the `#N/A` its surplus holds included —
//!   and a dynamic array's anchor states the range its result reaches (`<f t="array" ref="A1:A3">`)
//!   with every cell it spills into getting a `<c>` of its own, in its row's own order, in the
//!   anchor's own format, with the sheet's `<dimension>` widened to cover it. An array that filled
//!   nothing ([`Spill::filled`]) rewrites no `ref`: the declaration stands. The marker that makes a
//!   dynamic array one is the package's own cell metadata: the pass keeps it and never writes one,
//!   so an array the engine itself created reads as a legacy array to every reader — its rectangle
//!   is the range its result filled, which is the same picture.
//! - **A blocked spill asks for a recalculation.** Every error a formula answers is a literal a
//!   cell holds and this reader parses back, so a computed error is written as itself — except
//!   `#SPILL!`, which is a state of an array's placement rather than a value the formula produced:
//!   a well-formed file states it as the anchor's cached `<v>`, so the pass drops that value with
//!   its `t` and its `vm` — the cell then carries no value, no type and no value-metadata index —
//!   while a cell that states no `<v>` is left as it stands, its attributes untouched: either way
//!   the workbook asks for a recalculation. A computed text is written as the format's own
//!   `ST_Xstring` spells it, so one holding a character XML cannot carry still leaves a part
//!   another program opens.
//! - **A stale calculation chain is dropped.** `xl/calcChain.xml` names the order a workbook's
//!   formulas were last calculated in, which is wrong as soon as any value is rewritten, so the
//!   part goes together with its `<Override>` and the workbook relationship that named it: all
//!   three or none, because a package that keeps one of them is one a reader offers to repair.
//! - **A needed recalculation is added, never taken away.** This bullet is the one statement of the
//!   cases in which the pass asks a reader to recalculate — a formula the engine could not compute, a
//!   computed value it could not write (a blocked spill, a part it could not read, or a cell it
//!   could not read where it would write), or a computation that could not run at all — and every
//!   other place names the rule and points here.
//!   `xl/workbook.xml` then carries `<calcPr fullCalcOnLoad="1"/>` and a `calcMode="manual"` becomes
//!   `auto`, which is what makes a spreadsheet calculate on open. A flag the file states itself is
//!   never removed when every formula computed: the pass only adds.
//!
//! Nothing else is touched: a sheet part that holds no `<f>` is answered exactly as it stands
//! without its cells being parsed, and the workbook, content-type and relationship parts are written only
//! when one of the rules above changes them. A sheet part that cannot be read is left exactly as it
//! was, and because none of the values computed for it could be written the workbook asks for a
//! recalculation — the pass still answers; a sheet part nested past the vocabulary's element-depth
//! bound is refused instead, with the part and the bound. A cell the pass would change whose own value
//! [`readable_value`] cannot read — two of them, one nested in another, one opened and never closed,
//! one with a close it does not need, a close with no value at all — or that spells a comment or a
//! CDATA section anywhere, is left as it stands, and the workbook asks for a recalculation; a cell
//! the pass would not change is answered as it stands, whatever it spells.
//!
//! # What the pass is held to
//!
//! The pass is an edit's last walk, so it is charged against the call's edit-work budget as it
//! goes, exactly as every other walk in the writer is: every part it reads and every cell and row
//! it writes is counted in UTF-16 code units, and a pass whose work passes the budget it was given
//! stops writing further parts and answers what it did, so the caller's own charge refuses the
//! call instead of the whole package having been walked first. A rewritten sheet's rule markup is
//! normalized under that same budget, and markup that is opened and never closed, nests past the
//! element-depth bound, or whose normalization passes the budget refuses the call.
//!
//! The computation the values come from is not an edit at all: [`formula::compute`] answers under
//! the formula engine's own bounds (`engine.formula_work_max` and its siblings), which is what
//! bounds a workbook whose formulas are expensive rather than one whose parts are large. So the
//! two costs are each held to the bound that is about them, and this paragraph is the one
//! statement of it.

use std::collections::{BTreeMap, HashMap, HashSet};

#[cfg(test)]
use super::super::code_units;
use super::super::package::CONTENT_TYPES;
use super::super::{opc, over_budget, work_units};
use super::part_too_deep;
use super::{
    SheetCell, WORKBOOK, WORKBOOK_RELS, insert_cells, insert_rows, row_cells, sheet_rows,
    widen_dimension,
};
use crate::formula::{self, CellComputed, Error, SheetComputed, Spill, Value as FormulaValue};
use crate::number::js_number;
use crate::operation::Failure;
use crate::package::family::{XLSX_BASE, XLSX_CALC_CHAIN_PART};
use crate::support::{column_letters, escaped_x_string, plural, resolve_part};
use crate::vocabulary::vocabulary;
use crate::writing::xml;

/// The `CT_Workbook` order a `<calcPr>` is written in, so an element the pass adds lands where the
/// schema puts it: after `definedNames` and before `oleSize`, `customWorkbookViews`, `pivotCaches`
/// and `extLst`.
pub(super) const WORKBOOK_ORDER: &[&str] = &[
    "fileVersion",
    "fileSharing",
    "workbookPr",
    "workbookProtection",
    "bookViews",
    "sheets",
    "functionGroups",
    "externalReferences",
    "definedNames",
    "calcPr",
    "oleSize",
    "customWorkbookViews",
    "pivotCaches",
    "smartTagPr",
    "smartTagTypes",
    "webPublishing",
    "fileRecoveryPr",
    "webPublishObjects",
    "extLst",
];

/// What one refresh did: the count an answer reports, the seed the random functions used, whether
/// any part's bytes changed, and the work the pass walked.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct Refreshed {
    /// The formula cells the engine could not compute.
    pub(crate) uncomputed: usize,
    /// Whether the computation could not run at all, so no computed value was written.
    pub(crate) failed: bool,
    /// Whether a computed value could not be written, so the workbook asks for a recalculation
    /// rather than leaving a reader to trust a cache the pass did not refresh; this module's doc
    /// names the cases.
    pub(crate) unwritable: bool,
    /// The seed the random functions used, when the engine derived it from the shape of the
    /// workbook's formulas.
    pub(crate) seed_derived: Option<u64>,
    /// Whether any part's bytes changed.
    pub(crate) changed: bool,
    /// The work the pass walked, in UTF-16 code units: every part it read plus every cell and row
    /// it wrote.
    pub(crate) work: u64,
    /// The parts the formula reader could not read, as the vocabulary names them.
    pub(crate) part_notes: Vec<String>,
}

impl Refreshed {
    /// Whether the workbook asks a reader to recalculate, which the rule in this module's doc
    /// decides.
    #[must_use]
    fn needs_recalculation(&self) -> bool {
        self.uncomputed > 0 || self.unwritable || self.failed
    }

    /// The notes one refresh raises, in the order it raises them: the count of formula values the
    /// engine could not compute, one naming a value the pass could not write, then the pass's own
    /// marks.
    #[must_use]
    pub(crate) fn notes(&self) -> Vec<String> {
        let marks = &vocabulary().marks;
        let mut notes = Vec::new();
        if self.uncomputed > 0 {
            notes.push(marks.format(
                "edit_formula_uncomputed",
                &[
                    ("count", &self.uncomputed.to_string()),
                    ("s", plural(self.uncomputed)),
                ],
            ));
        }
        if self.unwritable {
            notes.push(marks.get("edit_formula_unwritten").to_string());
        }
        notes.extend(formula::pass_notes(self.failed, self.seed_derived));
        notes.extend(self.part_notes.iter().cloned());
        notes
    }
}

/// The workbook's formula caches, refreshed from one computation of the whole package, answering
/// what the computation and the writes it made came to.
///
/// `limit` is the work the call has left. The pass charges what it reads and what it writes as it
/// goes — see this module's doc — and writes no further part once its work has passed the limit,
/// so the answer's [`Refreshed::work`] is past the limit exactly when the pass was cut short.
///
/// # Errors
///
/// As [`refresh_from`] states them.
pub(crate) fn refresh(
    parts: &mut Vec<(String, Vec<u8>)>,
    input: &crate::FormulaInput,
    limit: u64,
) -> Result<Refreshed, Failure> {
    let computed = formula::compute(&mut formula::MemoryPackage::new(parts.as_slice()), input);
    refresh_from(parts, &computed, limit)
}
/// [`refresh`] with the computation already made: every cache the model computed is written into
/// the parts, and the answer states what the writes and the computation came to.
///
/// # Errors
///
/// A sheet part nests past the vocabulary's element-depth bound, a rewritten sheet's rule markup
/// is opened and never closed or nests past that bound, or its normalization passes the work left
/// in `limit`.
pub(crate) fn refresh_from(
    parts: &mut Vec<(String, Vec<u8>)>,
    computed: &formula::Computed,
    limit: u64,
) -> Result<Refreshed, Failure> {
    let mut refreshed = Refreshed {
        uncomputed: computed.uncomputed,
        failed: computed.failed,
        seed_derived: computed.seed_derived,
        part_notes: computed.part_notes().to_vec(),
        ..Refreshed::default()
    };
    // The part a sheet lives in is the one its own relationship names, which the computation has
    // already resolved: the mapping has one home, `formula::book`.
    for sheet in &computed.sheets {
        if refreshed.work > limit {
            return Ok(refreshed);
        }
        let Some(text) = part_text(parts, &sheet.part, &mut refreshed.work) else {
            continue;
        };
        if refreshed.work > limit {
            return Ok(refreshed);
        }
        if xml::nests_too_deep(&text) {
            return Err(part_too_deep(&sheet.part));
        }
        // A part with no `<f>` holds no formula, and therefore no spill target and no data-table
        // body either: it is answered exactly as it stands without its cells being parsed.
        if !formula::holds_formula(text.as_bytes()) {
            continue;
        }
        let (written, unwritable) = refresh_sheet(&text, sheet, &mut refreshed.work, &sheet.part)?;
        refreshed.unwritable |= unwritable;
        if written != text {
            let next = if super::sheet_is_protected(&written) {
                written
            } else {
                let remaining = limit.saturating_sub(refreshed.work);
                let (normalized, work) =
                    super::rules::normalize_sheet_work(&written, &sheet.part, remaining)?;
                refreshed.work = refreshed.work.saturating_add(work);
                normalized
            };
            store(parts, &sheet.part, next);
            refreshed.changed = true;
        }
    }
    if refreshed.work > limit {
        return Ok(refreshed);
    }
    if drop_calc_chain(parts, &mut refreshed.work) {
        refreshed.changed = true;
    }
    if refreshed.work > limit {
        return Ok(refreshed);
    }
    if refreshed.needs_recalculation()
        && let Some(text) = part_text(parts, WORKBOOK, &mut refreshed.work)
        && state_recalculation(parts, &text)
    {
        refreshed.changed = true;
    }
    Ok(refreshed)
}

/// [`refresh`] held to the whole edit-work budget, for a path that walks no part of its own: a pass
/// that would go past the budget is refused with the vocabulary's own work sentence rather than
/// leaving a package whose caches were only partly refreshed.
///
/// # Errors
///
/// The refresh's work passes the vocabulary's edit-work bound, a sheet part nests past the
/// element-depth bound, or a rewritten sheet's rule markup cannot be rewritten safely.
pub(crate) fn refresh_within_budget(
    parts: &mut Vec<(String, Vec<u8>)>,
    input: &crate::FormulaInput,
) -> Result<Refreshed, Failure> {
    let limit = vocabulary().limits.edit_work_max_code_units;
    let refreshed = refresh(parts, input, limit)?;
    if refreshed.work > limit {
        return Err(over_budget(refreshed.work));
    }
    Ok(refreshed)
}

// ── the workbook's sheets and their parts ────────────────────────────────────────────────────

/// Charge one element or row the pass appended against its work.
fn charge(work: &mut u64, text: &str) {
    *work = work.saturating_add(work_units(text));
}

/// A part's text, charging what reading it costs against the pass's work, or `None` when the
/// package does not hold it.
fn part_text(parts: &[(String, Vec<u8>)], name: &str, work: &mut u64) -> Option<String> {
    let (_, bytes) = parts.iter().find(|(part, _)| part == name)?;
    let text = String::from_utf8_lossy(bytes).into_owned();
    charge(work, &text);
    Some(text)
}

/// Replace a part's bytes, or append the part when the package does not hold it.
fn store(parts: &mut Vec<(String, Vec<u8>)>, name: &str, text: String) {
    match parts.iter_mut().find(|(part, _)| part == name) {
        Some((_, bytes)) => *bytes = text.into_bytes(),
        None => parts.push((name.to_string(), text.into_bytes())),
    }
}

// ── one sheet ────────────────────────────────────────────────────────────────────────────────

/// The sheet part with every formula cell's value refreshed and every cell an array spills into
/// materialised, and whether the pass must ask for a recalculation (this module's doc names the
/// cases). A part it cannot read is answered exactly as it was handed; a cell it cannot read is left
/// as it stands while the rest of its part is still written.
fn refresh_sheet(
    sheet: &str,
    computed: &SheetComputed,
    work: &mut u64,
    part: &str,
) -> Result<(String, bool), Failure> {
    let mut unwritable = false;
    let cells = rewrite_cells(sheet, computed, work, &mut unwritable, part)?;
    Ok((
        insert_spills(&cells, computed, work, &mut unwritable, part)?,
        unwritable,
    ))
}

/// The sheet with the value of every formula cell it holds written from `computed`.
fn rewrite_cells(
    sheet: &str,
    computed: &SheetComputed,
    work: &mut u64,
    unwritable: &mut bool,
    part: &str,
) -> Result<String, Failure> {
    let rows = match sheet_rows(sheet, part) {
        Ok(rows) => rows,
        Err(failure) if failure.is_usage() => {
            // A part this pass cannot read is left as it stands, and the workbook asks a reader to
            // recalculate what the computation had: the values it computed are not written anywhere.
            *unwritable = true;
            return Ok(sheet.to_string());
        }
        Err(failure) => return Err(failure),
    };
    let prefix = xml::root_prefix(sheet);
    let mut out = String::with_capacity(sheet.len());
    let mut copied = 0usize;
    for row in &rows {
        let cells = match row_cells(row, part) {
            Ok(cells) => cells,
            Err(failure) if failure.is_usage() => {
                *unwritable = true;
                return Ok(sheet.to_string());
            }
            Err(failure) => return Err(failure),
        };
        out.push_str(&sheet[copied..row.start]);
        let mut written = String::with_capacity(row.xml.len());
        let mut at = 0usize;
        for cell in &cells {
            written.push_str(&row.xml[at..cell.start]);
            let position = (
                u32::try_from(cell.column.saturating_add(1)).unwrap_or(u32::MAX),
                u32::try_from(row.number).unwrap_or(u32::MAX),
            );
            match computed.cell(position.0, position.1) {
                Some(value) => {
                    let element = refreshed_cell(
                        &cell.xml,
                        &cell.scope,
                        value,
                        computed.spill(position.0, position.1),
                        unwritable,
                        &prefix,
                        part,
                    )?;
                    charge(work, &element);
                    written.push_str(&element);
                }
                None => written.push_str(&cell.xml),
            }
            at = cell.end;
        }
        written.push_str(&row.xml[at..]);
        out.push_str(&written);
        copied = row.end;
    }
    out.push_str(&sheet[copied..]);
    Ok(out)
}

/// One cell's `<c>` element with the value the computation decided for it. `spill` is the array the
/// cell anchors, when it anchors one.
fn refreshed_cell(
    cell: &str,
    outer_layers: &xml::ScopeChain,
    computed: &CellComputed,
    spill: Option<&Spill>,
    unwritable: &mut bool,
    prefix: &str,
    part: &str,
) -> Result<String, Failure> {
    if xml::first_main_element_in(cell, "f", outer_layers, prefix)
        .map_err(|_| part_too_deep(part))?
        .is_none()
    {
        // A cell the model computed without a formula of its own — a spill target or a data-table
        // body — keeps its own cache when that cache already states the model's value; only a
        // stale one is rewritten. A shared-string text cell whose stated value matches therefore
        // keeps its `t="s"` rather than becoming a `t="str"` literal.
        if computed.value == computed.stated {
            return Ok(cell.to_string());
        }
        let Some(value) = &computed.value else {
            // Nothing was computed, so there is no value to write over the file's own.
            return Ok(cell.to_string());
        };
        let Some((kind, body)) = serialized(value) else {
            *unwritable = true;
            return Ok(cell.to_string());
        };
        return edited(cell, unwritable, |cell| {
            with_value(cell, kind, &body, prefix, outer_layers, part)
        });
    }
    let Some(value) = &computed.value else {
        // The engine computed nothing: the file's own value stands.
        return Ok(cell.to_string());
    };
    // An array's anchor writes the element at its own position in the rectangle the result filled
    // ([`Spill::element`]), so the file carries every element of the rectangle exactly once.
    let value = Spill::shown(spill, value);
    let Some((kind, body)) = serialized(value) else {
        // The file has no literal for this value, so the cache it states for the cell is dropped and
        // the workbook asks for a recalculation: a value another program cannot read is worse than
        // one it computes.
        *unwritable = true;
        return edited(cell, unwritable, |cell| {
            without_value(cell, outer_layers, prefix, part)
        });
    };
    edited(cell, unwritable, |cell| {
        let anchored = anchored(cell, spill, outer_layers, prefix, part)?;
        with_value(&anchored, kind, &body, prefix, outer_layers, part)
    })
}

/// The cell with an array's `<f>` stating the range its result fills, which is what a spreadsheet
/// writes beside a dynamic array; the cells beside it are materialised by [`insert_spills`]. A legacy
/// array's `ref` is the rectangle it was entered over, which is the range this refresh filled, so it
/// is left exactly as it stands; one the file states differently is held to the range filled. An
/// array that filled nothing has no range to write: its declaration stands.
fn anchored(
    cell: &str,
    spill: Option<&Spill>,
    outer_layers: &xml::ScopeChain,
    prefix: &str,
    part: &str,
) -> Result<String, Failure> {
    let Some(range) = spill.and_then(Spill::range) else {
        return Ok(cell.to_string());
    };
    let Some(formula) = xml::first_main_element_in(cell, "f", outer_layers, prefix)
        .map_err(|_| part_too_deep(part))?
    else {
        return Ok(cell.to_string());
    };
    let stated = xml::attribute_value(xml::open_of_local(&formula.text, "f"), "ref");
    if names(stated, &range) {
        return Ok(cell.to_string());
    }
    let element = if states_array(&formula.text) {
        formula.text.clone()
    } else {
        xml::set_xml_attribute(&formula.text, "t", Some("array"))
    };
    let element = xml::set_xml_attribute(&element, "ref", Some(&range));
    Ok(format!(
        "{}{element}{}",
        &cell[..formula.start],
        &cell[formula.end..]
    ))
}

/// The cell with `write` applied, or as it stands with the workbook asking for a recalculation when
/// the write would change a cell whose own value the pass cannot read ([`readable_value`]). A write
/// that changes nothing is answered as the cell stands, whatever the cell spells.
fn edited(
    cell: &str,
    unwritable: &mut bool,
    write: impl FnOnce(&str) -> Result<String, Failure>,
) -> Result<String, Failure> {
    let written = write(cell)?;
    if written == cell || readable_value(cell) {
        return Ok(written);
    }
    *unwritable = true;
    Ok(cell.to_string())
}

/// Whether the `ref` a file states names the range the result fills. The two spellings differ only
/// in the dollar marks and the case of the letters, so a `ref` that already names the range — a
/// legacy array's own, written by the program that made the file — is not rewritten.
fn names(stated: Option<&str>, range: &str) -> bool {
    stated.is_some_and(|stated| stated.replace('$', "").eq_ignore_ascii_case(range))
}

/// The cell with `<v>body</v>` written as its value and `kind` as its `t` attribute — replacing the
/// value the cell held, writing one directly after its `<f>`, or giving one to a cell that states
/// neither. The value goes where `CT_Cell` puts it: after a formula, and in place of an inline
/// string, since a cell that states both a value and an inline string is one no reader accepts. A
/// cell already stating the same value in the same kind is answered exactly as it stands, so a
/// refresh that changed nothing rewrites nothing.
fn with_value(
    cell: &str,
    kind: Option<&str>,
    body: &str,
    prefix: &str,
    outer_layers: &xml::ScopeChain,
    part: &str,
) -> Result<String, Failure> {
    let value_name = xml::qualified_local(prefix, "v");
    let element = format!("<{value_name}>{body}</{value_name}>");
    let existing = xml::first_main_element_in(cell, "v", outer_layers, prefix)
        .map_err(|_| part_too_deep(part))?;
    if existing.as_ref().is_some_and(|found| found.text == element) && cell_kind(cell) == kind {
        return Ok(cell.to_string());
    }
    let mut text = if let Some(found) = &existing {
        format!("{}{element}{}", &cell[..found.start], &cell[found.end..])
    } else if let Some(formula) = xml::first_main_element_in(cell, "f", outer_layers, prefix)
        .map_err(|_| part_too_deep(part))?
    {
        format!("{}{element}{}", &cell[..formula.end], &cell[formula.end..])
    } else {
        // A cell with neither a formula nor a value is opened to hold the value the model computed
        // for it — a spill target the file states but left without a cache.
        let Some(parts) = xml::element_parts_local(cell, "c") else {
            return Ok(cell.to_string());
        };
        let body_start = parts.open.len();
        let (start, end) = xml::first_main_element_in(cell, "is", outer_layers, prefix)
            .map_err(|_| part_too_deep(part))?
            .map_or((0, 0), |inline| {
                (
                    inline.start.saturating_sub(body_start),
                    inline.end.saturating_sub(body_start),
                )
            });
        let held = format!("{}{element}{}", &parts.body[..start], &parts.body[end..]);
        let name = xml::first_tag_name(&parts.open)
            .map_or_else(|| xml::qualified_local(prefix, "c"), str::to_string);
        format!("{}{held}</{name}>", parts.open)
    };
    // The value metadata names the value the cell no longer holds, so it goes with it. The cell
    // metadata is kept: the record it names is what marks a dynamic array, and a refresh that
    // dropped it would turn one into a legacy array for every program that opens the file.
    text = xml::set_xml_attribute(&text, "t", kind);
    Ok(xml::set_xml_attribute(&text, "vm", None))
}

/// Whether the cell's own value is one this pass can rewrite: no comment and no CDATA section
/// anywhere in it, and then either no `<v>` — and no close of one — or exactly one, written
/// self-closing with no close of its own or opened and closed exactly once. The check reads
/// spellings rather than elements, because it runs only where a write would change a cell and must
/// take no pattern-cache lock and allocate nothing; it therefore refuses a cell that states two
/// values, nests one in another, leaves one open, closes one twice or closes one it did not open —
/// shapes the element patterns cannot see, where a value written beside the one they find would be a
/// part a reader offers to repair.
fn readable_value(cell: &str) -> bool {
    if cell.contains("<!--") || cell.contains("<![CDATA[") {
        return false;
    }
    let mut seen = 0usize;
    let mut opened = 0usize;
    let mut closes = 0usize;
    for token in xml::tag_token_iter(cell) {
        if xml::local_of(token.name) != "v" {
            continue;
        }
        match token.kind {
            xml::TagKind::Empty => seen += 1,
            xml::TagKind::Open => {
                seen += 1;
                opened += 1;
            }
            xml::TagKind::Close => closes += 1,
        }
    }
    if seen == 0 {
        return closes == 0;
    }
    if seen > 1 {
        return false;
    }
    if opened == 1 {
        closes == 1
    } else {
        closes == 0
    }
}

/// The cell with its `<v>` child taken out, and with the `t` and `vm` attributes that described that
/// value: the rewritten cell states no value, and therefore no kind and no value metadata either,
/// and the `cm` cell metadata that marks a dynamic array is not the value's. A cell with no `<v>` is
/// answered as it stands: there is no value to take out, and its attributes are not this pass's.
fn without_value(
    cell: &str,
    outer_layers: &xml::ScopeChain,
    prefix: &str,
    part: &str,
) -> Result<String, Failure> {
    let Some(found) = xml::first_main_element_in(cell, "v", outer_layers, prefix)
        .map_err(|_| part_too_deep(part))?
    else {
        return Ok(cell.to_string());
    };
    let text = format!("{}{}", &cell[..found.start], &cell[found.end..]);
    let text = xml::set_xml_attribute(&text, "t", None);
    Ok(xml::set_xml_attribute(&text, "vm", None))
}

/// The `t` attribute the cell's own open tag states, if it states one.
fn cell_kind(cell: &str) -> Option<&str> {
    xml::attribute_value(xml::open_of_local(cell, "c"), "t")
}

/// Whether an `<f>` element already states that its formula is an array.
fn states_array(formula: &str) -> bool {
    xml::attribute_value(xml::open_of_local(formula, "f"), "t") == Some("array")
}

/// A value as a cell's `<v>` states it: the `t` attribute its kind needs, and the text itself.
/// `None` for `#SPILL!`, the one value the writer states no literal for: it is a state of an array's
/// placement rather than a value its formula produced, so a blocked anchor's stated cache is dropped
/// and the workbook asks for a recalculation. Every other error is a literal a cell holds — the file
/// states `<v>#CALC!</v>` for one, and this reader parses it back (`Error::from_literal`) — so it is
/// written as itself. A text goes out as a spreadsheet's `ST_Xstring` states it, so one holding a
/// character XML cannot carry is still a part another program opens.
fn serialized(value: &FormulaValue) -> Option<(Option<&'static str>, String)> {
    Some(match scalar(value) {
        FormulaValue::Number(number) => (None, js_number(*number)),
        FormulaValue::Text(text) => (Some("str"), escaped_x_string(text)),
        FormulaValue::Bool(flag) => (Some("b"), u8::from(*flag).to_string()),
        FormulaValue::Error(error) => {
            if matches!(error, Error::Spill) {
                return None;
            }
            (Some("e"), error.literal().to_string())
        }
        // An empty cell states an empty string; an array is taken apart by [`scalar`] before this
        // point, so the array arm is one no value reaches.
        FormulaValue::Empty | FormulaValue::Array(_) => (Some("str"), String::new()),
    })
}

/// A value reduced to the one element a cell's `<v>` states: an array is taken apart to its first
/// element, again until no array is left, and anything else is itself. A cell of an array shows the
/// element at its own position, which every caller states through [`Spill::shown`] before this
/// point; this is the reduction for a value that is an array with no cell to stand on.
fn scalar(value: &FormulaValue) -> &FormulaValue {
    let mut value = value;
    while let FormulaValue::Array(array) = value {
        value = array.get(1, 1);
    }
    value
}

// ── the cells an array spills into ───────────────────────────────────────────────────────────

/// Every cell a spill fills that the sheet does not state, by row, each written in its anchor's
/// own style index so the file carries the picture the page draws.
///
/// The walk goes spill by spill over the rectangle the model recorded, so an anchor's style is read
/// once and a cell two spills cover is written once.
fn spilled_cells(
    computed: &SheetComputed,
    stated: &HashSet<(u32, u32)>,
    styles: &HashMap<(u32, u32), String>,
    unwritable: &mut bool,
    prefix: &str,
) -> BTreeMap<u64, Vec<(u32, String)>> {
    let cell_name = xml::qualified_local(prefix, "c");
    let value_name = xml::qualified_local(prefix, "v");
    let mut missing: BTreeMap<u64, Vec<(u32, String)>> = BTreeMap::new();
    for spill in &computed.spills {
        let Some((first_column, first_row, last_column, last_row)) = spill.filled else {
            continue;
        };
        let style = styles
            .get(&spill.anchor)
            .map_or_else(String::new, |style| format!(" s=\"{style}\""));
        for row in first_row..=last_row {
            for column in first_column..=last_column {
                if (column, row) == spill.anchor || stated.contains(&(column, row)) {
                    continue;
                }
                let Some(cell) = computed.cell(column, row) else {
                    continue;
                };
                if !cell.spill {
                    continue;
                }
                let Some(value) = &cell.value else {
                    continue;
                };
                let Some((kind, body)) = serialized(value) else {
                    *unwritable = true;
                    continue;
                };
                let reference = format!(
                    "{}{row}",
                    column_letters(usize::try_from(column.saturating_sub(1)).unwrap_or(0))
                );
                let attribute = kind.map_or_else(String::new, |kind| format!(" t=\"{kind}\""));
                let element = format!(
                    "<{cell_name} r=\"{reference}\"{style}{attribute}><{value_name}>{body}</{value_name}></{cell_name}>"
                );
                let cells = missing.entry(u64::from(row)).or_default();
                if let Err(at) = cells.binary_search_by_key(&column, |(held, _)| *held) {
                    cells.insert(at, (column, element));
                }
            }
        }
    }
    missing
}

/// The sheet with a `<c>` written for every cell an array spilled into that the sheet does not
/// already state, its `<dimension>` widened once to cover them all.
fn insert_spills(
    sheet: &str,
    computed: &SheetComputed,
    work: &mut u64,
    unwritable: &mut bool,
    part: &str,
) -> Result<String, Failure> {
    if !computed.cells.values().any(|cell| cell.spill) {
        return Ok(sheet.to_string());
    }
    let rows = match sheet_rows(sheet, part) {
        Ok(rows) => rows,
        Err(failure) if failure.is_usage() => {
            *unwritable = true;
            return Ok(sheet.to_string());
        }
        Err(failure) => return Err(failure),
    };
    let prefix = xml::root_prefix(sheet);
    // Every row's cells are parsed once, and the addresses the sheet states are collected so a
    // spill target the sheet already holds is left to [`rewrite_cells`]. An anchor's own `s` is
    // kept as well, for the cell written for the spill.
    let mut parsed: Vec<Vec<SheetCell>> = Vec::with_capacity(rows.len());
    let mut stated: HashSet<(u32, u32)> = HashSet::new();
    let mut styles: HashMap<(u32, u32), String> = HashMap::new();
    for row in &rows {
        let cells = match row_cells(row, part) {
            Ok(cells) => cells,
            Err(failure) if failure.is_usage() => {
                *unwritable = true;
                return Ok(sheet.to_string());
            }
            Err(failure) => return Err(failure),
        };
        for cell in &cells {
            let address = (
                u32::try_from(cell.column.saturating_add(1)).unwrap_or(u32::MAX),
                u32::try_from(row.number).unwrap_or(u32::MAX),
            );
            stated.insert(address);
            if computed.spill(address.0, address.1).is_some()
                && let Some(style) = xml::attribute_value(xml::open_of_local(&cell.xml, "c"), "s")
            {
                styles.insert(address, style.to_string());
            }
        }
        parsed.push(cells);
    }
    let mut missing = spilled_cells(computed, &stated, &styles, unwritable, &prefix);
    if missing.is_empty() {
        return Ok(sheet.to_string());
    }
    let last_row = missing.keys().next_back().copied().unwrap_or(0);
    let last_column = missing
        .values()
        .flatten()
        .map(|(column, _)| *column)
        .max()
        .unwrap_or(0);
    // One walk over the rows writes each stated row back once, with its missing cells inserted.
    let mut out = String::with_capacity(sheet.len());
    let mut copied = 0usize;
    for (row, cells) in rows.iter().zip(&parsed) {
        out.push_str(&sheet[copied..row.start]);
        match missing.remove(&row.number) {
            Some(additions) => {
                let (written, added) = insert_cells(&row.xml, cells, &additions);
                out.push_str(&written);
                *work = work.saturating_add(added);
            }
            None => out.push_str(&row.xml),
        }
        copied = row.end;
    }
    out.push_str(&sheet[copied..]);
    let mut text = out;
    // A row the sheet does not state is inserted once, with every cell it holds.
    let mut unstated: Vec<(u64, String)> = Vec::with_capacity(missing.len());
    let row_name = xml::qualified_local(&prefix, super::ROW);
    for (row, cells) in missing {
        let mut element = format!("<{row_name} r=\"{row}\">");
        for (_, cell) in cells {
            element.push_str(&cell);
        }
        element.push_str("</");
        element.push_str(&row_name);
        element.push('>');
        charge(work, &element);
        unstated.push((row, element));
    }
    if !unstated.is_empty() {
        // A sheet that cannot hold a row is answered with the cells it did gain, as it stands.
        text = match insert_rows(&text, &unstated, part) {
            Ok(next) => next,
            Err(failure) if failure.is_usage() => text,
            Err(failure) => return Err(failure),
        };
    }
    match widen_dimension(
        &text,
        last_row,
        usize::try_from(last_column.saturating_sub(1)).unwrap_or(0),
        part,
    ) {
        Ok(widened) => Ok(widened),
        Err(failure) if failure.is_usage() => Ok(text),
        Err(failure) => Err(failure),
    }
}

// ── the calculation chain and the recalculation flag ─────────────────────────────────────────

/// Drop `xl/calcChain.xml` together with its `<Override>` and the workbook relationship that named
/// it, answering whether the package changed. Each of the three goes on its own: a package that
/// states one without the others keeps none of them, because a reader offered a repair for a
/// dangling part is what the pass is here to prevent. The parts it reads are charged against the
/// pass's work like every other read.
fn drop_calc_chain(parts: &mut Vec<(String, Vec<u8>)>, work: &mut u64) -> bool {
    let mut changed = false;
    if let Some(index) = parts
        .iter()
        .position(|(name, _)| name.eq_ignore_ascii_case(XLSX_CALC_CHAIN_PART))
    {
        parts.remove(index);
        changed = true;
    }
    if let Some(text) = part_text(parts, CONTENT_TYPES, work) {
        let stripped = opc::without_override(&text, XLSX_CALC_CHAIN_PART);
        if stripped != text {
            store(parts, CONTENT_TYPES, stripped);
            changed = true;
        }
    }
    if let Some(text) = part_text(parts, WORKBOOK_RELS, work) {
        let id = opc::relationships(&text)
            .into_iter()
            .find(|entry| {
                resolve_part(XLSX_BASE, &entry.target).eq_ignore_ascii_case(XLSX_CALC_CHAIN_PART)
            })
            .map(|entry| entry.id);
        if let Some(id) = id {
            let stripped = opc::without_relationship(&text, &id);
            if stripped != text {
                store(parts, WORKBOOK_RELS, stripped);
                changed = true;
            }
        }
    }
    changed
}

/// State the recalculation a pass that needs one asks for — this module's doc names the cases —
/// answering whether `xl/workbook.xml` changed.
fn state_recalculation(parts: &mut Vec<(String, Vec<u8>)>, workbook: &str) -> bool {
    let Some(written) = with_recalculation(workbook) else {
        return false;
    };
    if written == workbook {
        return false;
    }
    store(parts, WORKBOOK, written);
    true
}

/// The workbook part asking for a recalculation. `None` when the part states the flag already, or
/// has no `<calcPr>` place to write one into.
fn with_recalculation(workbook: &str) -> Option<String> {
    // A `<calcPr>` opened and never closed has no place to write a second one beside it, so the
    // part is left exactly as it is.
    let Ok(existing) = xml::writable_element(workbook, "calcPr", "the workbook part") else {
        return None;
    };
    let Some(found) = existing else {
        return insert_calc_pr(workbook);
    };
    let mut element = xml::set_xml_attribute(&found.text, "fullCalcOnLoad", Some("1"));
    // A manual mode suppresses the flag, so the mode changes with it.
    if xml::attribute_value(xml::open_tag_of(&found.text, "calcPr"), "calcMode") == Some("manual") {
        element = xml::set_xml_attribute(&element, "calcMode", Some("auto"));
    }
    (element != found.text).then(|| {
        format!(
            "{}{element}{}",
            &workbook[..found.start],
            &workbook[found.end..]
        )
    })
}

/// The workbook part with a `<calcPr>` stating the recalculation written at its `CT_Workbook`
/// place, or `None` when the part has no body to write one into.
fn insert_calc_pr(workbook: &str) -> Option<String> {
    let found = xml::first_element(workbook, "workbook")?;
    let edges = xml::element_edges(&found.text, "workbook")?;
    if edges.self_closing {
        return None;
    }
    let close = edges.close?;
    let body = &found.text[edges.body_start..close];
    let written = xml::insert_ordered_child(
        body,
        "calcPr",
        "<calcPr calcId=\"191029\" fullCalcOnLoad=\"1\"/>",
        WORKBOOK_ORDER,
    );
    Some(format!(
        "{}{}{written}{}{}",
        &workbook[..found.start],
        &found.text[..edges.body_start],
        &found.text[close..],
        &workbook[found.end..]
    ))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::support::too_deep_note;

    /// The declaration every part a test builds opens with.
    const DECLARATION: &str = "<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?>";

    /// The cell metadata part a test that needs a dynamic array carries: one record, of the
    /// dynamic-array type, which is the mark of the kind.
    const METADATA: &str = concat!(
        r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>"#,
        r#"<metadata xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main">"#,
        r#"<metadataTypes count="1"><metadataType name="XLDAPR"/></metadataTypes>"#,
        r#"<futureMetadata name="XLDAPR" count="1"><bk/></futureMetadata>"#,
        r#"<cellMetadata count="1"><bk><rc t="1" v="0"/></bk></cellMetadata>"#,
        r#"</metadata>"#,
    );

    /// A one-sheet workbook named `Data`, its sheet holding `rows` as its `<sheetData>` body.
    fn book(rows: &str) -> Vec<(String, Vec<u8>)> {
        vec![
            (CONTENT_TYPES.to_string(), content_types().into_bytes()),
            ("_rels/.rels".to_string(), root_rels().into_bytes()),
            (WORKBOOK.to_string(), workbook_part().into_bytes()),
            (WORKBOOK_RELS.to_string(), workbook_rels().into_bytes()),
            (
                "xl/worksheets/sheet1.xml".to_string(),
                sheet(rows).into_bytes(),
            ),
        ]
    }

    fn content_types() -> String {
        format!(
            "{DECLARATION}<Types xmlns=\"http://schemas.openxmlformats.org/package/2006/content-types\">\
             <Default Extension=\"rels\" ContentType=\"application/vnd.openxmlformats-package.relationships+xml\"/>\
             <Default Extension=\"xml\" ContentType=\"application/xml\"/>\
             <Override PartName=\"/xl/workbook.xml\" ContentType=\"application/vnd.openxmlformats-officedocument.spreadsheetml.sheet.main+xml\"/>\
             <Override PartName=\"/xl/worksheets/sheet1.xml\" ContentType=\"application/vnd.openxmlformats-officedocument.spreadsheetml.worksheet+xml\"/>\
             </Types>"
        )
    }

    fn root_rels() -> String {
        format!(
            "{DECLARATION}<Relationships xmlns=\"http://schemas.openxmlformats.org/package/2006/relationships\">\
             <Relationship Id=\"rId1\" Type=\"http://schemas.openxmlformats.org/officeDocument/2006/relationships/officeDocument\" Target=\"xl/workbook.xml\"/>\
             </Relationships>"
        )
    }

    fn workbook_part() -> String {
        format!(
            "{DECLARATION}<workbook xmlns=\"http://schemas.openxmlformats.org/spreadsheetml/2006/main\" \
             xmlns:r=\"http://schemas.openxmlformats.org/officeDocument/2006/relationships\">\
             <sheets><sheet name=\"Data\" sheetId=\"1\" r:id=\"rId1\"/></sheets></workbook>"
        )
    }

    fn workbook_rels() -> String {
        format!(
            "{DECLARATION}<Relationships xmlns=\"http://schemas.openxmlformats.org/package/2006/relationships\">\
             <Relationship Id=\"rId1\" Type=\"http://schemas.openxmlformats.org/officeDocument/2006/relationships/worksheet\" Target=\"worksheets/sheet1.xml\"/>\
             </Relationships>"
        )
    }

    fn sheet(rows: &str) -> String {
        format!(
            "{DECLARATION}<worksheet xmlns=\"http://schemas.openxmlformats.org/spreadsheetml/2006/main\">\
             <sheetData>{rows}</sheetData></worksheet>"
        )
    }

    /// One part's text, as a test reads it.
    fn part(parts: &[(String, Vec<u8>)], name: &str) -> String {
        let (_, bytes) = parts
            .iter()
            .find(|(part, _)| part == name)
            .unwrap_or_else(|| panic!("the package holds no {name}"));
        String::from_utf8_lossy(bytes).into_owned()
    }

    /// `parts` with `name`'s text replaced by `change`'s answer.
    fn edit(parts: &mut [(String, Vec<u8>)], name: &str, change: impl FnOnce(&str) -> String) {
        let (_, bytes) = parts
            .iter_mut()
            .find(|(part, _)| part == name)
            .unwrap_or_else(|| panic!("the package holds no {name}"));
        let text = String::from_utf8_lossy(bytes).into_owned();
        *bytes = change(&text).into_bytes();
    }

    /// The package refreshed with no moment and no stated seed, held to a budget it never reaches.
    fn refreshed(parts: &mut Vec<(String, Vec<u8>)>) -> Refreshed {
        refresh(parts, &crate::FormulaInput::default(), u64::MAX).expect("a refresh")
    }

    /// A computation that could not run leaves every cache as the file states it, asks for a
    /// recalculation, and says so: the answer names the pass, so a caller is not left to trust a
    /// cache the pass never refreshed.
    #[test]
    fn a_computation_that_could_not_run_asks_for_a_recalculation_and_says_so() {
        let mut parts = book("<row r=\"1\"><c r=\"A1\"><f>1+1</f></c></row>");
        let answer =
            refresh_from(&mut parts, &formula::Computed::failed(), u64::MAX).expect("a refresh");
        assert!(answer.failed);
        assert!(answer.needs_recalculation());
        assert_eq!(
            answer.notes(),
            [vocabulary().marks.get("formula_not_computed").to_string()]
        );
        assert!(
            part(&parts, "xl/worksheets/sheet1.xml").contains("<c r=\"A1\"><f>1+1</f></c>"),
            "the cache is left as the file states it"
        );
        assert!(
            part(&parts, WORKBOOK).contains("fullCalcOnLoad=\"1\""),
            "the workbook asks for a recalculation"
        );
    }

    #[test]
    fn a_formula_cell_carries_the_value_the_workbook_computes() {
        let mut parts =
            book("<row r=\"1\"><c r=\"A1\"><f>1+1</f></c><c r=\"B1\"><f>2+2</f><v/></c></row>");
        let answer = refreshed(&mut parts);
        assert_eq!(answer.uncomputed, 0);
        assert!(answer.changed);
        let sheet = part(&parts, "xl/worksheets/sheet1.xml");
        assert!(
            sheet.contains("<c r=\"A1\"><f>1+1</f><v>2</v></c>"),
            "a cell with no value gains the computed one: {sheet}"
        );
        assert!(
            sheet.contains("<c r=\"B1\"><f>2+2</f><v>4</v></c>"),
            "a lone self-closing value is replaced by the computed one: {sheet}"
        );
        // Every formula computed, so nothing asks for a recalculation.
        assert!(!part(&parts, WORKBOOK).contains("calcPr"));
    }

    /// A sheet part the pass cannot read — here a `<row>` a comment mentions, which the writer's own
    /// tag count does not close — keeps its bytes, and because none of the values computed for it
    /// were written the workbook asks a reader to recalculate.
    #[test]
    fn a_sheet_part_the_pass_cannot_read_asks_for_a_recalculation() {
        let mut parts = book("<row r=\"1\"><c r=\"A1\"><f>1+1</f></c></row><row r=\"9\">");
        let answer = refreshed(&mut parts);
        assert!(answer.unwritable);
        assert!(
            part(&parts, "xl/worksheets/sheet1.xml").contains("<c r=\"A1\"><f>1+1</f></c>"),
            "{}",
            part(&parts, "xl/worksheets/sheet1.xml")
        );
        assert!(part(&parts, WORKBOOK).contains("fullCalcOnLoad=\"1\""));
    }

    /// A sheet the package names but does not carry is skipped: nothing was computed for it, so
    /// there is no cache the pass could leave stale and no reason to ask for a recalculation.
    #[test]
    fn a_sheet_part_the_package_does_not_carry_is_left_alone() {
        let mut parts = book("<row r=\"1\"><c r=\"A1\"><f>1+1</f></c></row>");
        parts.retain(|(name, _)| name != "xl/worksheets/sheet1.xml");
        let answer = refreshed(&mut parts);
        assert!(!answer.unwritable);
        assert!(!part(&parts, WORKBOOK).contains("fullCalcOnLoad"));
    }

    /// A calculation chain stated by its `<Override>` and its relationship alone — the part itself
    /// already gone — is dropped whole, so the output states none of the three and no reader is
    /// offered a repair for a dangling part.
    #[test]
    fn a_calculation_chain_stated_without_its_part_is_dropped_whole() {
        let mut parts = book("<row r=\"1\"><c r=\"A1\"><f>1+1</f></c></row>");
        edit(&mut parts, CONTENT_TYPES, |text| {
            text.replace(
                "</Types>",
                "<Override PartName=\"/xl/calcChain.xml\" ContentType=\"application/vnd.openxmlformats-officedocument.spreadsheetml.calcChain+xml\"/></Types>",
            )
        });
        edit(&mut parts, WORKBOOK_RELS, |text| {
            text.replace(
                "</Relationships>",
                "<Relationship Id=\"rId9\" Type=\"http://schemas.openxmlformats.org/officeDocument/2006/relationships/calcChain\" Target=\"calcChain.xml\"/></Relationships>",
            )
        });
        let answer = refreshed(&mut parts);
        assert!(answer.changed);
        assert!(!part(&parts, CONTENT_TYPES).contains("calcChain"));
        assert!(!part(&parts, WORKBOOK_RELS).contains("rId9"));
    }

    /// A computed text holding a character XML cannot carry goes out as the format's own escape, so
    /// the sheet stays a part another program opens and the character is still the text. A carriage
    /// return is escaped with them: XML would read a raw one back as a line feed.
    #[test]
    fn a_computed_text_a_part_cannot_carry_goes_out_as_the_formats_own_escape() {
        let mut parts = book(
            "<row r=\"1\"><c r=\"A1\"><f>CHAR(1)</f></c><c r=\"B1\"><f>CHAR(13)</f></c></row>",
        );
        let answer = refreshed(&mut parts);
        assert_eq!(answer.uncomputed, 0);
        let sheet = part(&parts, "xl/worksheets/sheet1.xml");
        assert!(sheet.contains("<v>_x0001_</v>"), "{sheet}");
        assert!(sheet.contains("<v>_x000D_</v>"), "{sheet}");
        assert!(
            !sheet.contains(['\u{1}', '\r']),
            "no raw control character: {sheet}"
        );
    }

    #[test]
    fn a_formula_the_engine_cannot_compute_keeps_no_value_and_asks_for_a_recalculation() {
        let mut parts = book("<row r=\"1\"><c r=\"A1\"><f>CONVERT(1,2,3)</f></c></row>");
        let answer = refreshed(&mut parts);
        assert_eq!(answer.uncomputed, 1);
        assert!(
            part(&parts, "xl/worksheets/sheet1.xml")
                .contains("<c r=\"A1\"><f>CONVERT(1,2,3)</f></c>"),
            "{}",
            part(&parts, "xl/worksheets/sheet1.xml")
        );
        let workbook = part(&parts, WORKBOOK);
        assert!(
            workbook.contains("<calcPr calcId=\"191029\" fullCalcOnLoad=\"1\"/>"),
            "{workbook}"
        );
        assert_eq!(
            answer.notes(),
            vec!["1 formula value could not be computed; the workbook asks for a recalculation"]
        );
    }

    #[test]
    fn a_stated_full_calc_on_load_is_kept_when_every_formula_computes() {
        let mut parts = book("<row r=\"1\"><c r=\"A1\"><f>1+1</f></c></row>");
        edit(&mut parts, WORKBOOK, |text| {
            text.replace(
                "</sheets>",
                "</sheets><calcPr calcId=\"191029\" fullCalcOnLoad=\"1\" calcMode=\"auto\"/>",
            )
        });
        let answer = refreshed(&mut parts);
        assert_eq!(answer.uncomputed, 0);
        let workbook = part(&parts, WORKBOOK);
        assert!(
            workbook.contains("<calcPr calcId=\"191029\" fullCalcOnLoad=\"1\" calcMode=\"auto\"/>"),
            "a flag the file states is never taken back: {workbook}"
        );
    }

    #[test]
    fn a_calc_pr_without_the_flag_gains_it_and_a_manual_mode_becomes_auto() {
        let mut parts = book("<row r=\"1\"><c r=\"A1\"><f>CONVERT(1,2,3)</f></c></row>");
        edit(&mut parts, WORKBOOK, |text| {
            text.replace(
                "</sheets>",
                "</sheets><calcPr calcId=\"191029\" calcMode=\"manual\"/>",
            )
        });
        refreshed(&mut parts);
        let workbook = part(&parts, WORKBOOK);
        assert!(workbook.contains("fullCalcOnLoad=\"1\""), "{workbook}");
        assert!(workbook.contains("calcMode=\"auto\""), "{workbook}");
        assert!(!workbook.contains("calcMode=\"manual\""), "{workbook}");
    }

    #[test]
    fn single_quoted_attributes_are_read_like_double_quoted_ones() {
        let mut parts = book("<row r='1'><c r='A1'><f>CONVERT(1,2,3)</f></c></row>");
        edit(&mut parts, WORKBOOK, |text| {
            text.replace(
                "</sheets>",
                "</sheets><calcPr calcId='191029' calcMode='manual'/>",
            )
        });
        refreshed(&mut parts);
        let workbook = part(&parts, WORKBOOK);
        assert!(workbook.contains("fullCalcOnLoad=\"1\""), "{workbook}");
        assert!(workbook.contains("calcMode=\"auto\""), "{workbook}");
        assert!(!workbook.contains("calcMode='manual'"), "{workbook}");
        assert_eq!(cell_kind("<c r='A1' t='str'>"), Some("str"));
        assert!(states_array("<f t='array'>"));
    }

    #[test]
    fn a_stale_calculation_chain_is_dropped_with_its_override_and_its_relationship() {
        let mut parts = book("<row r=\"1\"><c r=\"A1\"><f>1+1</f></c></row>");
        parts.push(("xl/calcChain.xml".to_string(), b"<calcChain/>".to_vec()));
        edit(&mut parts, CONTENT_TYPES, |text| {
            text.replace(
                "</Types>",
                "<Override PartName=\"/xl/calcChain.xml\" ContentType=\"application/vnd.openxmlformats-officedocument.spreadsheetml.calcChain+xml\"/></Types>",
            )
        });
        edit(&mut parts, WORKBOOK_RELS, |text| {
            text.replace(
                "</Relationships>",
                "<Relationship Id=\"rId9\" Type=\"http://schemas.openxmlformats.org/officeDocument/2006/relationships/calcChain\" Target=\"calcChain.xml\"/></Relationships>",
            )
        });
        let answer = refreshed(&mut parts);
        assert!(answer.changed);
        assert!(
            parts.iter().all(|(name, _)| name != "xl/calcChain.xml"),
            "the chain part stays: {:?}",
            parts.iter().map(|(name, _)| name).collect::<Vec<_>>()
        );
        assert!(
            !part(&parts, CONTENT_TYPES).contains("calcChain"),
            "{}",
            part(&parts, CONTENT_TYPES)
        );
        assert!(
            !part(&parts, WORKBOOK_RELS).contains("rId9"),
            "{}",
            part(&parts, WORKBOOK_RELS)
        );
    }

    #[test]
    fn a_value_states_the_kind_it_holds() {
        let mut parts = book(concat!(
            "<row r=\"1\"><c r=\"A1\"><f>\"a\"&amp;\"b\"</f></c></row>",
            "<row r=\"2\"><c r=\"A2\"><f>1=1</f></c></row>",
            "<row r=\"3\"><c r=\"A3\"><f>1/0</f></c></row>",
        ));
        refreshed(&mut parts);
        let sheet = part(&parts, "xl/worksheets/sheet1.xml");
        assert!(
            sheet.contains("<c r=\"A1\" t=\"str\"><f>\"a\"&amp;\"b\"</f><v>ab</v></c>"),
            "{sheet}"
        );
        assert!(
            sheet.contains("<c r=\"A2\" t=\"b\"><f>1=1</f><v>1</v></c>"),
            "{sheet}"
        );
        assert!(
            sheet.contains("<c r=\"A3\" t=\"e\"><f>1/0</f><v>#DIV/0!</v></c>"),
            "{sheet}"
        );
    }

    #[test]
    fn an_array_states_its_range_and_spills_into_the_cells_beside_it() {
        let mut parts = book("<row r=\"1\"><c r=\"A1\"><f>SEQUENCE(3)</f></c></row>");
        refreshed(&mut parts);
        let sheet = part(&parts, "xl/worksheets/sheet1.xml");
        assert!(
            sheet.contains("<c r=\"A1\"><f t=\"array\" ref=\"A1:A3\">SEQUENCE(3)</f><v>1</v></c>"),
            "{sheet}"
        );
        assert!(
            sheet.contains("<row r=\"2\"><c r=\"A2\"><v>2</v></c></row>"),
            "{sheet}"
        );
        assert!(
            sheet.contains("<row r=\"3\"><c r=\"A3\"><v>3</v></c></row>"),
            "{sheet}"
        );
        assert!(sheet.contains("<dimension ref=\"A1:A3\"/>"), "{sheet}");
    }

    /// A legacy array's `ref` is the rectangle it was entered over, and the refresh fills that whole
    /// rectangle: the anchor keeps its range, the cells of it carry the values the array computed,
    /// and a surplus carries `#N/A` as an error cell rather than the value the file stated there.
    #[test]
    fn a_legacy_arrays_ref_stands_and_its_rectangle_carries_the_values() {
        let mut parts = book(concat!(
            "<row r=\"1\"><c r=\"A1\"><f t=\"array\" ref=\"A1:A5\">{1;2}</f></c></row>",
            "<row r=\"3\"><c r=\"A3\"><v>77</v></c></row>",
        ));
        refreshed(&mut parts);
        let sheet = part(&parts, "xl/worksheets/sheet1.xml");
        assert!(
            sheet.contains("<c r=\"A1\"><f t=\"array\" ref=\"A1:A5\">{1;2}</f><v>1</v></c>"),
            "the rectangle the file declares stands: {sheet}"
        );
        assert!(sheet.contains("<c r=\"A2\"><v>2</v></c>"), "{sheet}");
        // The surplus cell is the array's, and it carries `#N/A` as the error cell a file can hold.
        for row in 3..=5 {
            assert!(
                sheet.contains(&format!("<c r=\"A{row}\" t=\"e\"><v>#N/A</v></c>")),
                "row {row}: {sheet}"
            );
        }

        // A `ref` that names the rectangle the array fills is the file's own and is left as it is.
        let mut parts =
            book("<row r=\"1\"><c r=\"A1\"><f t=\"array\" ref=\"$A$1:$A$2\">{1;2}</f></c></row>");
        refreshed(&mut parts);
        let sheet = part(&parts, "xl/worksheets/sheet1.xml");
        assert!(
            sheet.contains("<f t=\"array\" ref=\"$A$1:$A$2\">{1;2}</f>"),
            "a `ref` that names the range is the file's own: {sheet}"
        );

        // A result of one value repeats across the rectangle, and the range the file declares is the
        // range the refresh fills, so it stands.
        let mut parts = book(
            "<row r=\"1\"><c r=\"A1\"><v>1</v></c><c r=\"B1\"><f t=\"array\" ref=\"B1:B5\">SUM(A1:A3)</f></c></row>",
        );
        refreshed(&mut parts);
        let sheet = part(&parts, "xl/worksheets/sheet1.xml");
        assert!(
            sheet.contains("<c r=\"B1\"><f t=\"array\" ref=\"B1:B5\">SUM(A1:A3)</f><v>1</v></c>"),
            "{sheet}"
        );
        for row in 2..=5 {
            assert!(
                sheet.contains(&format!("<c r=\"B{row}\"><v>1</v></c>")),
                "row {row}: {sheet}"
            );
        }

        // A `ref` that starts before its anchor still states the cells the array owns: the rectangle
        // is filled where the file puts it, the `ref` is never moved to the anchor, and every cell of
        // the rectangle — the anchor included — carries the element at its own position in it.
        let mut parts = book(concat!(
            "<row r=\"1\"><c r=\"A1\"><v>0</v></c></row>",
            "<row r=\"2\"><c r=\"B2\"><f t=\"array\" ref=\"A1:B2\">{1,2;3,4}</f></c></row>",
        ));
        refreshed(&mut parts);
        let sheet = part(&parts, "xl/worksheets/sheet1.xml");
        assert!(
            sheet.contains("<c r=\"B2\"><f t=\"array\" ref=\"A1:B2\">{1,2;3,4}</f><v>4</v></c>"),
            "the declaration is not moved to the anchor: {sheet}"
        );
        for (cell, value) in [("A1", 1), ("B1", 2), ("A2", 3)] {
            assert!(
                sheet.contains(&format!("<c r=\"{cell}\"><v>{value}</v></c>")),
                "{cell}: {sheet}"
            );
        }

        // A dynamic array's `ref` states where its result last stood, so it is held to the range the
        // refresh filled — wider here than the file's own claim.
        let mut parts = book(
            "<row r=\"1\"><c r=\"A1\" cm=\"1\"><f t=\"array\" ref=\"A1\">SEQUENCE(3)</f></c></row>",
        );
        parts.push(("xl/metadata.xml".to_string(), METADATA.as_bytes().to_vec()));
        refreshed(&mut parts);
        let sheet = part(&parts, "xl/worksheets/sheet1.xml");
        assert!(
            sheet.contains(
                "<c r=\"A1\" cm=\"1\"><f t=\"array\" ref=\"A1:A3\">SEQUENCE(3)</f><v>1</v></c>"
            ),
            "{sheet}"
        );
    }

    /// A legacy array formula states its rectangle on every cell of it, and the refresh fills them
    /// all: the `ref` names the range the array owns, so it stands, and the follower's stale cache
    /// is refreshed beside the anchor's.
    #[test]
    fn a_legacy_arrays_followers_are_refreshed_and_its_ref_stands() {
        let mut parts = book(concat!(
            "<row r=\"1\"><c r=\"A1\"><v>1</v></c>",
            "<c r=\"B1\"><f t=\"array\" ref=\"B1:B2\">A1:A2*2</f><v>0</v></c>",
            "<c r=\"C1\"><f t=\"array\" ref=\"C1:C2\">A1*5</f><v>0</v></c></row>",
            "<row r=\"2\"><c r=\"A2\"><v>2</v></c>",
            "<c r=\"B2\"><f t=\"array\" ref=\"B1:B2\"/><v>0</v></c>",
            "<c r=\"C2\"><f t=\"array\" ref=\"C1:C2\"/><v>0</v></c></row>",
        ));
        refreshed(&mut parts);
        let sheet = part(&parts, "xl/worksheets/sheet1.xml");
        assert!(
            sheet.contains("<c r=\"B1\"><f t=\"array\" ref=\"B1:B2\">A1:A2*2</f><v>2</v></c>"),
            "{sheet}"
        );
        assert!(
            sheet.contains("<c r=\"B2\"><f t=\"array\" ref=\"B1:B2\"/><v>4</v></c>"),
            "{sheet}"
        );
        // A result that fills one cell repeats across the rectangle: the follower holds the anchor's
        // answer, not the value the file cached.
        assert!(
            sheet.contains("<c r=\"C1\"><f t=\"array\" ref=\"C1:C2\">A1*5</f><v>5</v></c>"),
            "{sheet}"
        );
        assert!(
            sheet.contains("<c r=\"C2\"><f t=\"array\" ref=\"C1:C2\"/><v>5</v></c>"),
            "{sheet}"
        );
    }

    #[test]
    fn a_spill_lands_in_address_order_across_stated_and_unstated_rows() {
        // Rows 1 and 3 state cells and row 2 states none, so SEQUENCE(3,2) — which covers A1:B3 —
        // spills into a stated row beside a cell that sorts after it, into a row the sheet does not
        // state at all, and past the stated cells of the last row: every interleaving at once.
        let mut parts = book(concat!(
            "<row r=\"1\"><c r=\"A1\"><f>SEQUENCE(3,2)</f></c><c r=\"C1\"><v>7</v></c></row>",
            "<row r=\"3\"><c r=\"C3\"><v>9</v></c></row>",
        ));
        refreshed(&mut parts);
        let sheet = part(&parts, "xl/worksheets/sheet1.xml");
        assert!(
            sheet.contains(
                "<row r=\"1\"><c r=\"A1\"><f t=\"array\" ref=\"A1:B3\">SEQUENCE(3,2)</f><v>1</v></c>\
                 <c r=\"B1\"><v>2</v></c><c r=\"C1\"><v>7</v></c></row>"
            ),
            "{sheet}"
        );
        assert!(
            sheet.contains("<row r=\"2\"><c r=\"A2\"><v>3</v></c><c r=\"B2\"><v>4</v></c></row>"),
            "{sheet}"
        );
        assert!(
            sheet.contains(
                "<row r=\"3\"><c r=\"A3\"><v>5</v></c><c r=\"B3\"><v>6</v></c><c r=\"C3\"><v>9</v></c></row>"
            ),
            "{sheet}"
        );
        assert!(sheet.contains("<dimension ref=\"A1:C3\"/>"), "{sheet}");
    }

    #[test]
    fn a_self_closing_row_is_opened_to_hold_the_cell_a_spill_writes() {
        let mut parts = book(concat!(
            "<row r=\"1\"><c r=\"A1\"><f>SEQUENCE(2)</f></c></row>",
            "<row r=\"2\"/>",
        ));
        refreshed(&mut parts);
        let sheet = part(&parts, "xl/worksheets/sheet1.xml");
        assert!(
            sheet.contains("<row r=\"2\"><c r=\"A2\"><v>2</v></c></row>"),
            "{sheet}"
        );
    }

    #[test]
    fn a_spilled_cell_states_the_anchor_s_own_style() {
        // The page draws a spill target in the anchor's format, so the cell written for it states
        // the anchor's own `s`.
        let mut parts = book("<row r=\"1\"><c r=\"A1\" s=\"1\"><f>SEQUENCE(2)</f></c></row>");
        refreshed(&mut parts);
        let sheet = part(&parts, "xl/worksheets/sheet1.xml");
        assert!(
            sheet.contains("<c r=\"A2\" s=\"1\"><v>2</v></c>"),
            "{sheet}"
        );
    }

    #[test]
    fn a_stated_spill_target_has_its_stale_cache_refreshed() {
        let mut parts = book(concat!(
            "<row r=\"1\"><c r=\"A1\"><f t=\"array\" ref=\"A1:A3\">SEQUENCE(3)</f><v>1</v></c></row>",
            "<row r=\"2\"><c r=\"A2\"><v>99</v></c></row>",
            "<row r=\"3\"><c r=\"A3\"><v>99</v></c></row>",
        ));
        refreshed(&mut parts);
        let sheet = part(&parts, "xl/worksheets/sheet1.xml");
        assert!(
            sheet.contains("<c r=\"A2\"><v>2</v></c>"),
            "a fresh anchor leaves no stale neighbour: {sheet}"
        );
        assert!(
            sheet.contains("<c r=\"A3\"><v>3</v></c>"),
            "a fresh anchor leaves no stale neighbour: {sheet}"
        );
    }

    /// A spill target the file states as an inline string gets the value the array computed, in the
    /// place `CT_Cell` puts a value — in place of the inline string rather than beside it, where no
    /// reader accepts two values in one cell.
    #[test]
    fn a_spill_target_stated_as_an_inline_string_states_the_computed_value_alone() {
        let mut parts = book(concat!(
            "<row r=\"1\"><c r=\"A1\"><f t=\"array\" ref=\"A1:A2\">SEQUENCE(2)</f><v>1</v></c></row>",
            "<row r=\"2\"><c r=\"A2\" t=\"inlineStr\"><is><t>x</t></is></c></row>",
        ));
        refreshed(&mut parts);
        let sheet = part(&parts, "xl/worksheets/sheet1.xml");
        assert!(
            sheet.contains("<c r=\"A2\"><v>2</v></c>"),
            "the value stands where the inline string did, and nothing else: {sheet}"
        );
    }

    #[test]
    fn a_refreshed_spill_reads_back_as_its_values() {
        // The pass writes the anchor's `ref` and materialises the targets, so the package it
        // produces reads back as the array's values rather than as a blocked spill.
        let mut parts = book("<row r=\"1\"><c r=\"A1\"><f>SEQUENCE(3)</f></c></row>");
        refreshed(&mut parts);
        let sheet = part(&parts, "xl/worksheets/sheet1.xml");
        assert!(sheet.contains("t=\"array\""), "{sheet}");
        assert!(sheet.contains("<c r=\"A2\"><v>2</v></c>"), "{sheet}");
        let computed = formula::compute(
            &mut formula::MemoryPackage::new(parts.as_slice()),
            &crate::FormulaInput::default(),
        );
        let read = &computed.sheets[0];
        assert_eq!(read.spills.len(), 1);
        assert_eq!(
            read.cell(1, 2).and_then(|cell| cell.value.clone()),
            Some(FormulaValue::Number(2.0))
        );
        assert_eq!(
            read.cell(1, 3).and_then(|cell| cell.value.clone()),
            Some(FormulaValue::Number(3.0))
        );
    }

    /// The work a refresh is charged for reading the sheet part and the content-type and
    /// relationship parts, which the pass reads whether or not the package states a calculation
    /// chain.
    fn read_work(parts: &[(String, Vec<u8>)], sheet_part: &str) -> u64 {
        work_units(&part(parts, sheet_part))
            + work_units(&part(parts, CONTENT_TYPES))
            + work_units(&part(parts, WORKBOOK_RELS))
    }

    #[test]
    fn a_part_with_no_formula_is_returned_unchanged() {
        let mut parts = book("<row r=\"1\"><c r=\"A1\"><v>1</v></c></row>");
        let before = part(&parts, "xl/worksheets/sheet1.xml");
        let read = read_work(&parts, "xl/worksheets/sheet1.xml");
        let answer = refreshed(&mut parts);
        assert!(!answer.changed);
        assert_eq!(part(&parts, "xl/worksheets/sheet1.xml"), before);
        assert_eq!(answer.work, read);
    }

    #[test]
    fn the_work_counts_the_parts_the_pass_read() {
        let mut parts = book("<row r=\"1\"><c r=\"A1\"><f>1+1</f></c></row>");
        let read = read_work(&parts, "xl/worksheets/sheet1.xml");
        let answer = refreshed(&mut parts);
        // Every formula computed, so the workbook part was never read; the cell the pass wrote is
        // charged on top of the parts it read.
        assert!(answer.work > read);
        assert_eq!(
            answer.work,
            read + work_units("<c r=\"A1\"><f>1+1</f><v>2</v></c>")
        );
    }

    #[test]
    fn the_work_counts_code_units_rather_than_bytes() {
        // A part holding a character outside ASCII costs one unit for that character, not one for
        // each byte of its UTF-8 encoding.
        let mut parts = book("<row r=\"1\"><c r=\"A1\"><v>é</v></c></row>");
        let before = part(&parts, "xl/worksheets/sheet1.xml");
        assert!(before.len() > code_units(&before), "{before}");
        let read = read_work(&parts, "xl/worksheets/sheet1.xml");
        let answer = refreshed(&mut parts);
        assert_eq!(answer.work, read);
    }

    #[test]
    fn a_refresh_past_its_limit_stops_before_it_writes() {
        let mut parts = book("<row r=\"1\"><c r=\"A1\"><f>1+1</f></c></row>");
        let before = part(&parts, "xl/worksheets/sheet1.xml");
        let answer = refresh(&mut parts, &crate::FormulaInput::default(), 1).expect("a refresh");
        assert!(
            answer.work > 1,
            "the pass reports the work it walked: {}",
            answer.work
        );
        assert!(!answer.changed);
        assert_eq!(
            part(&parts, "xl/worksheets/sheet1.xml"),
            before,
            "a part past the limit is left as it stands"
        );
    }

    #[test]
    fn a_stale_cache_is_replaced_by_the_value_the_workbook_computes() {
        let mut parts = book(
            "<row r=\"1\"><c r=\"A1\"><v>1</v></c>\
             <c r=\"B1\" cm=\"1\" vm=\"2\"><f>A1+1</f><v>99</v></c></row>",
        );
        refreshed(&mut parts);
        let sheet = part(&parts, "xl/worksheets/sheet1.xml");
        assert!(
            sheet.contains("<c r=\"B1\" cm=\"1\"><f>A1+1</f><v>2</v></c>"),
            "the value is fresh, the value metadata that named the old one is gone, and the cell \
             metadata that marks a dynamic array is kept: {sheet}"
        );
    }

    /// An array the engine cannot compute rewrites no `ref` and materialises no cell: the
    /// declaration stands exactly as the file states it, which is what an array that answered an
    /// error does too.
    #[test]
    fn an_uncomputed_arrays_declaration_stands() {
        let mut parts = book(
            "<row r=\"1\"><c r=\"A1\"><f t=\"array\" ref=\"A1:A3\">CONVERT(1,2,3)</f></c></row>",
        );
        let before = part(&parts, "xl/worksheets/sheet1.xml");
        refreshed(&mut parts);
        assert_eq!(
            part(&parts, "xl/worksheets/sheet1.xml"),
            before,
            "an array the engine could not compute leaves its own declaration as it stands"
        );
    }

    /// A blocked spill is a state of an array's placement rather than a value its formula produced,
    /// so a well-formed anchor states no value, no kind and no value metadata — and keeps the cell
    /// metadata that marks a dynamic array — while an anchor that states no `<v>` is left as it
    /// stands, its `t` and `vm` included. Either way the workbook asks for a recalculation rather
    /// than carrying a token another program would read as a permanent block.
    #[test]
    fn a_blocked_spill_asks_for_a_recalculation() {
        for (anchor, written) in [
            (
                "<c r=\"A1\" t=\"e\" vm=\"1\" cm=\"1\"><f>SEQUENCE(3)</f><v>#SPILL!</v></c>",
                "<c r=\"A1\" cm=\"1\"><f>SEQUENCE(3)</f></c>",
            ),
            (
                "<c r=\"A1\" t=\"e\" vm=\"1\" cm=\"1\"><f>SEQUENCE(3)</f></c>",
                "<c r=\"A1\" t=\"e\" vm=\"1\" cm=\"1\"><f>SEQUENCE(3)</f></c>",
            ),
        ] {
            let mut parts = book(&format!(
                "<row r=\"1\">{anchor}</row><row r=\"2\"><c r=\"A2\"><v>7</v></c></row>"
            ));
            let answer = refreshed(&mut parts);
            assert!(
                answer.unwritable,
                "the pass reports the value it could not write"
            );
            let sheet = part(&parts, "xl/worksheets/sheet1.xml");
            assert!(
                sheet.contains(written),
                "the blocked anchor is written as {written}: {sheet}"
            );
            assert!(
                !sheet.contains("#SPILL!"),
                "the file states no such literal: {sheet}"
            );
            assert!(
                part(&parts, WORKBOOK).contains("fullCalcOnLoad=\"1\""),
                "the workbook asks for a recalculation"
            );
        }
    }

    /// A cell that states two values cannot be read, so the pass leaves that cell as it stands
    /// rather than writing a third, still writes the rest of its part, and the workbook asks for a
    /// recalculation.
    #[test]
    fn a_value_the_pass_cannot_read_is_left_as_it_stands() {
        let mut parts = book(
            "<row r=\"1\"><c r=\"A1\"><f>1+1</f><v>99</v><v>88</v></c></row>\
             <row r=\"2\"><c r=\"A2\"><f>2+2</f><v>99</v></c></row>",
        );
        let answer = refreshed(&mut parts);
        assert!(
            answer.unwritable,
            "the pass reports the cell it cannot read"
        );
        let sheet = part(&parts, "xl/worksheets/sheet1.xml");
        assert!(
            sheet.contains("<c r=\"A1\"><f>1+1</f><v>99</v><v>88</v></c>"),
            "the cell is left exactly as the file states it: {sheet}"
        );
        assert!(
            sheet.contains("<c r=\"A2\"><f>2+2</f><v>4</v></c>"),
            "the rest of the part is still written: {sheet}"
        );
        assert!(
            part(&parts, WORKBOOK).contains("fullCalcOnLoad=\"1\""),
            "the workbook asks for a recalculation"
        );
    }

    /// The value shapes [`readable_value`] refuses: a value opened and never closed, one nested in
    /// another, and any shape whose closes do not match its one value — a self-closing value with a
    /// close beside it, a closed value with a second close, or a close before the value. A lone
    /// self-closing value is readable. The two-value shape is pinned end to end by
    /// `a_value_the_pass_cannot_read_is_left_as_it_stands`.
    #[test]
    fn a_value_that_is_not_exactly_one_closed_element_cannot_be_read() {
        assert!(readable_value("<c r=\"A1\"><f>1+1</f></c>"));
        assert!(readable_value("<c r=\"A1\"><f>1+1</f><v>2</v></c>"));
        assert!(readable_value("<c r=\"A1\"><f>1+1</f><v/></c>"));
        assert!(!readable_value("<c r=\"A1\"><f>1+1</f><v>99</c>"));
        assert!(!readable_value(
            "<c r=\"A1\"><f>1+1</f><v>99<v>88</v></v></c>"
        ));
        assert!(!readable_value("<c r=\"A1\"><f>1+1</f><v>99</v></v></c>"));
        assert!(!readable_value("<c r=\"A1\"><f>1+1</f><v/></v></c>"));
        assert!(!readable_value("<c r=\"A1\"><f>1+1</f></v></c>"));
        assert!(!readable_value("<c r=\"A1\"><f>1+1</f></v><v>99</v></c>"));
    }

    /// A comment or a CDATA section makes a cell unreadable whether or not it spells a value: the
    /// element patterns model neither, so the pass cannot tell what it would be rewriting.
    #[test]
    fn a_comment_or_a_cdata_section_makes_a_cell_unreadable() {
        assert!(!readable_value(
            "<c r=\"A1\"><f>1+1</f><!-- <v>9</v> --></c>"
        ));
        assert!(!readable_value("<c r=\"A1\"><!-- note --></c>"));
        assert!(!readable_value(
            "<c r=\"A1\"><f>1+1</f><v><![CDATA[9]]></v></c>"
        ));
    }

    /// A cell the pass cannot read is left as it stands, its array's `ref` included: the write the
    /// guard protects is the whole cell, not only the value it would put in it.
    #[test]
    fn an_unreadable_anchors_ref_is_not_rewritten() {
        let mut parts = book(
            "<row r=\"1\"><c r=\"A1\"><f t=\"array\" ref=\"A1:A9\">SEQUENCE(2)</f><v>99</v><v>88</v></c></row>",
        );
        let answer = refreshed(&mut parts);
        assert!(
            answer.unwritable,
            "the pass reports the cell it cannot read"
        );
        let sheet = part(&parts, "xl/worksheets/sheet1.xml");
        assert!(
            sheet.contains(
                "<c r=\"A1\"><f t=\"array\" ref=\"A1:A9\">SEQUENCE(2)</f><v>99</v><v>88</v></c>"
            ),
            "the anchor is left exactly as the file states it: {sheet}"
        );
    }

    /// A cell the pass would not change is not a cell it cannot read: a comment beside a value the
    /// model already states leaves nothing to write, so no note and no recalculation flag.
    #[test]
    fn a_cell_the_pass_leaves_alone_is_not_a_cell_it_cannot_read() {
        let mut parts = book("<row r=\"1\"><c r=\"A1\"><!-- note --><f>1+1</f><v>2</v></c></row>");
        let before = part(&parts, "xl/worksheets/sheet1.xml");
        let answer = refreshed(&mut parts);
        assert!(
            !answer.unwritable,
            "nothing was written, so nothing was refused"
        );
        assert_eq!(part(&parts, "xl/worksheets/sheet1.xml"), before);
        assert!(!part(&parts, WORKBOOK).contains("fullCalcOnLoad"));
    }

    /// An error a cell holds is written as itself: an array whose result is empty states `#CALC!`,
    /// which a cell carries, and the workbook needs no recalculation to read it. `#SPILL!` is not
    /// written for another reason — it states a placement rather than a value — and is the case
    /// above.
    #[test]
    fn an_error_a_cell_holds_is_written_as_itself() {
        let mut parts = book(
            "<row r=\"1\"><c r=\"A1\"><f>FILTER(B1:B3,B1:B3&gt;9)</f></c></row>\
             <row r=\"2\"><c r=\"A2\"><v>7</v></c></row>",
        );
        let answer = refreshed(&mut parts);
        assert!(!answer.unwritable, "the value is one the file can state");
        let sheet = part(&parts, "xl/worksheets/sheet1.xml");
        assert!(
            sheet.contains(r#"<c r="A1" t="e"><f>FILTER(B1:B3,B1:B3&gt;9)</f><v>#CALC!</v></c>"#),
            "the empty-result anchor states the error it computed: {sheet}"
        );
        assert!(
            !part(&parts, WORKBOOK).contains("fullCalcOnLoad"),
            "nothing asks for a recalculation"
        );
    }

    /// A formula the engine cannot compute keeps the file's own cache, whether the model can read
    /// it or not: a stale value is left as it stands and an unreadable one is never dropped, and the
    /// workbook asks for a recalculation either way.
    #[test]
    fn a_stale_cache_survives_a_formula_the_engine_cannot_compute() {
        let mut parts = book(
            "<row r=\"1\"><c r=\"B1\"><f>CONVERT(1,2,3)</f><v>99</v></c>\
             <c r=\"C1\"><f>CONVERT(1,2,3)</f><v>not a number</v></c></row>",
        );
        let answer = refreshed(&mut parts);
        assert!(answer.uncomputed > 0);
        let sheet = part(&parts, "xl/worksheets/sheet1.xml");
        assert!(
            sheet.contains("<c r=\"B1\"><f>CONVERT(1,2,3)</f><v>99</v></c>"),
            "a cache the model can read stands: {sheet}"
        );
        assert!(
            sheet.contains("<c r=\"C1\"><f>CONVERT(1,2,3)</f><v>not a number</v></c>"),
            "a cache the model cannot read stands: {sheet}"
        );
        assert!(part(&parts, WORKBOOK).contains("fullCalcOnLoad=\"1\""));
    }

    #[test]
    fn a_sheet_with_no_formula_and_no_spill_is_not_rewritten() {
        let mut parts = book("<row r=\"1\"><c r=\"A1\"><v>1</v></c></row>");
        let before = parts.clone();
        let answer = refreshed(&mut parts);
        assert!(!answer.changed);
        assert_eq!(parts, before);
    }

    #[test]
    fn a_sheet_that_cannot_be_read_is_left_as_it_is() {
        let mut parts = book("<row r=\"1\"><c r=\"A1\"><f>1+1</f>");
        let before = part(&parts, "xl/worksheets/sheet1.xml");
        refreshed(&mut parts);
        assert_eq!(part(&parts, "xl/worksheets/sheet1.xml"), before);
    }

    #[test]
    fn a_workbook_whose_calc_pr_is_unclosed_is_left_as_it_is() {
        let mut parts = book("<row r=\"1\"><c r=\"A1\"><f>CONVERT(1,2,3)</f></c></row>");
        edit(&mut parts, WORKBOOK, |text| {
            text.replace("</sheets>", "</sheets><calcPr>")
        });
        let before = part(&parts, WORKBOOK);
        refreshed(&mut parts);
        assert_eq!(part(&parts, WORKBOOK), before);
    }

    #[test]
    fn a_calc_pr_is_written_where_ct_workbook_puts_it() {
        let written = insert_calc_pr("<workbook><sheets/><definedNames/><pivotCaches/></workbook>")
            .expect("a place for calcPr");
        assert!(
            written.contains(
                "<definedNames/><calcPr calcId=\"191029\" fullCalcOnLoad=\"1\"/><pivotCaches/>"
            ),
            "{written}"
        );
    }

    #[test]
    fn a_deeply_nested_formula_sheet_is_refused_rather_than_left_unrefreshed() {
        let depth = vocabulary().limits.xml_element_depth_max;
        let rows = format!(
            "<row r=\"1\"><c r=\"A1\"><f>{}<n>1</n>{}</f></c></row>",
            "<n>".repeat(depth),
            "</n>".repeat(depth)
        );
        let mut parts = book(&rows);
        let failure = refresh(&mut parts, &crate::FormulaInput::default(), u64::MAX)
            .expect_err("a too-deep sheet");
        assert_eq!(failure.reason, too_deep_note("xl/worksheets/sheet1.xml"));
    }
}
