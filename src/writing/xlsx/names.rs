//! Defined names: reading the workbook's own names, creating, changing, removing and renaming
//! them, and moving every formula reference that names a renamed one.
//!
//! A name is unique per scope ignoring case, and a sheet-scoped name shadows a workbook-scoped one
//! of the same spelling. Renaming is the only verb with reference propagation: it rewrites every
//! identifier that resolves to the renamed name, never a string literal, a function call, a cell
//! reference, a structured reference or an external-workbook reference.

use std::collections::HashMap;

use serde_json::Value;

use super::super::refuse_unknown_properties;
use super::{
    Editor, SheetList, TABLE_PART, WORKBOOK, WorkbookSheet, listed_sheet_names, quoted,
    quoted_name, refs, workbook_sheet_list,
};
use crate::formula::refs::parse_area;
use crate::formula::{is_defined, is_word_character, lexer, parser};
use crate::operation::Failure;
use crate::support::{escaped_x_string, escaped_x_string_attribute};
use crate::vocabulary::vocabulary;
use crate::writing::xml;

/// One `<definedName>` the workbook states.
#[derive(Clone, Debug)]
pub(super) struct Entry {
    pub(super) name: String,
    pub(super) scope: Option<usize>,
    pub(super) element: String,
    pub(super) start: usize,
    pub(super) end: usize,
}

/// The sheet scope a `<definedName>` open tag states.
pub(super) fn defined_name_scope(open: &str) -> Option<usize> {
    xml::attribute_value(open, "localSheetId")
        .filter(|value| !value.is_empty() && value.bytes().all(|b| b.is_ascii_digit()))
        .and_then(|value| value.parse().ok())
}

/// One name a created workbook is given.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct NewName {
    pub(super) name: String,
    pub(super) reference: String,
    pub(super) scope: Option<usize>,
}

/// The workbook's defined names in document order, including the service names the reading hides.
pub(super) fn entries(workbook: &str) -> Vec<Entry> {
    xml::element_pattern("definedName")
        .find_iter(workbook)
        .map(|found| {
            let element = found.as_str();
            let open = xml::open_tag_of(element, "definedName");
            Entry {
                name: xml::x_string_attribute(open, "name").unwrap_or_default(),
                scope: defined_name_scope(open),
                element: element.to_string(),
                start: found.start(),
                end: found.end(),
            }
        })
        .collect()
}

/// One `<definedName>` element a rewrite may change: its new decoded body and/or name attribute.
#[derive(Default)]
pub(super) struct DefinedNameEdit {
    pub(super) body: Option<String>,
    pub(super) name: Option<String>,
}

/// Visit each parsed defined-name element's decoded body in document order.
fn for_each_defined_name(
    entries: &[Entry],
    mut visit: impl FnMut(usize, &Entry, &xml::ElementParts, &str),
) {
    for (index, entry) in entries.iter().enumerate() {
        let Some(parts) = xml::element_parts(&entry.element, "definedName") else {
            continue;
        };
        let body = xml::element_text(&parts.body);
        visit(index, entry, &parts, body.as_ref());
    }
}

/// One `<definedName>` element rebuilt with the change's body and/or name.
fn rebuilt_element(
    entry: &Entry,
    parts: &xml::ElementParts,
    body: &str,
    change: DefinedNameEdit,
) -> String {
    let mut rebuilt = match change.body {
        Some(next) if next != body => {
            format!("{}{}</definedName>", parts.open, escaped_x_string(&next))
        }
        _ => entry.element.clone(),
    };
    if let Some(name) = change.name {
        rebuilt =
            xml::set_xml_attribute(&rebuilt, "name", Some(&escaped_x_string_attribute(&name)));
    }
    rebuilt
}

/// Rewrite each defined-name element in `workbook` through `edit`, which answers the element's
/// replacement body and name, each `None` when unchanged.
pub(super) fn rewrite_elements(
    workbook: &str,
    entries: &[Entry],
    mut edit: impl FnMut(usize, &Entry, &str) -> DefinedNameEdit,
) -> String {
    let mut out = String::with_capacity(workbook.len());
    let mut cursor = 0usize;
    for_each_defined_name(entries, |index, entry, parts, body| {
        out.push_str(&workbook[cursor..entry.start]);
        let change = edit(index, entry, body);
        out.push_str(&rebuilt_element(entry, parts, body, change));
        cursor = entry.end;
    });
    out.push_str(&workbook[cursor..]);
    out
}

/// The workbook's names indexed for resolution the way the formula evaluator resolves them.
struct BookNames {
    global: HashMap<String, usize>,
    scoped: HashMap<usize, HashMap<String, usize>>,
}

impl BookNames {
    fn new(entries: &[Entry]) -> Self {
        let mut global = HashMap::new();
        let mut scoped: HashMap<usize, HashMap<String, usize>> = HashMap::new();
        for (index, entry) in entries.iter().enumerate() {
            let folded = entry.name.to_lowercase();
            match entry.scope {
                Some(sheet) => {
                    scoped
                        .entry(sheet)
                        .or_default()
                        .entry(folded)
                        .or_insert(index);
                }
                None => {
                    global.entry(folded).or_insert(index);
                }
            }
        }
        Self { global, scoped }
    }

    fn resolve(
        &self,
        word: &str,
        qualifier: Option<usize>,
        context: Option<usize>,
    ) -> Option<usize> {
        let folded = word.to_lowercase();
        if let Some(sheet) = qualifier {
            return self
                .scoped
                .get(&sheet)
                .and_then(|names| names.get(&folded))
                .or_else(|| self.global.get(&folded))
                .copied();
        }
        context
            .and_then(|sheet| self.scoped.get(&sheet).and_then(|names| names.get(&folded)))
            .or_else(|| self.global.get(&folded))
            .copied()
    }
}

/// A sheet name matched the way a workbook matches one.
fn sheet_index(sheets: &[String], name: &str) -> Option<usize> {
    let wanted = name.to_lowercase();
    sheets
        .iter()
        .position(|sheet| sheet.to_lowercase() == wanted)
}

/// The workbook's names as the answer lists them, each sheet-scoped one naming its sheet.
fn names_list(entries: &[Entry], sheets: &[String]) -> String {
    let marks = &vocabulary().marks;
    let listed: Vec<String> = entries
        .iter()
        .map(
            |entry| match entry.scope.and_then(|index| sheets.get(index)) {
                Some(sheet) => marks.format(
                    "edit_name_scoped",
                    &[("name", &entry.name), ("sheet", sheet)],
                ),
                None => entry.name.clone(),
            },
        )
        .collect();
    if listed.is_empty() {
        marks.get("edit_name_none").to_string()
    } else {
        xml::listed(&listed, "or")
    }
}

/// The refusal for a name the workbook does not hold in `scope`.
fn missing_name(name: &str, scope: Option<usize>, entries: &[Entry], sheets: &[String]) -> Failure {
    let marks = &vocabulary().marks;
    let scope_label = scope
        .and_then(|index| sheets.get(index))
        .map_or_else(String::new, |sheet| {
            marks.format("edit_name_in_scope", &[("sheet", &quoted_name(sheet))])
        });
    Failure::usage(marks.format(
        "edit_name_missing",
        &[
            ("name", &quoted_name(name)),
            ("scope", &scope_label),
            ("names", &names_list(entries, sheets)),
        ],
    ))
}

/// The scope a name operation names: absent or null for the workbook, or an existing sheet.
fn scope_of(edit: &Value, sheets: &[String]) -> Result<Option<usize>, Failure> {
    scope_from(edit.get("sheet"), sheets)
}

/// The scope a `sheet` value names: absent or null for the workbook, or an existing sheet.
fn scope_from(value: Option<&Value>, sheets: &[String]) -> Result<Option<usize>, Failure> {
    match value {
        None | Some(Value::Null) => Ok(None),
        Some(value) => {
            let name = value.as_str().ok_or_else(|| {
                Failure::usage(
                    vocabulary()
                        .marks
                        .format("edit_text_not_text", &[("what", "a defined name's sheet")]),
                )
            })?;
            let index = sheet_index(sheets, name).ok_or_else(|| {
                Failure::usage(vocabulary().marks.format(
                    "edit_sheet_missing",
                    &[
                        ("name", &quoted_name(name)),
                        (
                            "sheets",
                            &listed_sheet_names(sheets.iter().map(String::as_str)),
                        ),
                    ],
                ))
            })?;
            Ok(Some(index))
        }
    }
}

/// A defined name as the format's own grammar states it: text, within the name-length bound, a
/// legal word and not a cell reference or a reserved name.
fn checked_name(value: Option<&Value>) -> Result<String, Failure> {
    let marks = &vocabulary().marks;
    let name = value.and_then(Value::as_str).ok_or_else(|| {
        Failure::usage(marks.format("edit_text_not_text", &[("what", "a defined name")]))
    })?;
    let max = vocabulary().engine.formula_name_length_max;
    if name.chars().count() > max {
        return Err(Failure::usage(marks.format(
            "edit_text_too_long",
            &[("what", "a defined name"), ("max", &max.to_string())],
        )));
    }
    let mut characters = name.chars();
    let legal = characters
        .next()
        .is_some_and(|first| first.is_alphabetic() || matches!(first, '_' | '\\'))
        && characters
            .all(|character| character.is_alphanumeric() || matches!(character, '_' | '.'))
        && !name.eq_ignore_ascii_case("R")
        && !name.eq_ignore_ascii_case("C")
        && !name.eq_ignore_ascii_case("TRUE")
        && !name.eq_ignore_ascii_case("FALSE")
        && parse_area(name).is_none()
        && !r1c1(name);
    if !legal {
        return Err(Failure::usage(
            marks.format("edit_name_shape", &[("name", &quoted_name(name))]),
        ));
    }
    Ok(name.to_string())
}

/// Whether `name` is spelled like an R1C1 reference.
fn r1c1(name: &str) -> bool {
    let bytes = name.as_bytes();
    if !bytes.first().is_some_and(|b| matches!(b, b'R' | b'r')) {
        return false;
    }
    let mut at = 1usize;
    let row_start = at;
    while bytes.get(at).is_some_and(u8::is_ascii_digit) {
        at += 1;
    }
    if at == row_start {
        return false;
    }
    if !bytes.get(at).is_some_and(|b| matches!(b, b'C' | b'c')) {
        return false;
    }
    at += 1;
    let column_start = at;
    while bytes.get(at).is_some_and(u8::is_ascii_digit) {
        at += 1;
    }
    at == bytes.len() && at > column_start
}

/// A defined name's reference: formula text, with or without the leading `=`, stored without it.
fn checked_reference(value: Option<&Value>) -> Result<String, Failure> {
    let marks = &vocabulary().marks;
    let raw = value.and_then(Value::as_str).ok_or_else(|| {
        Failure::usage(marks.format(
            "edit_text_not_text",
            &[("what", "a defined name's reference")],
        ))
    })?;
    let trimmed = raw.trim();
    let text = trimmed.strip_prefix('=').map_or(trimmed, str::trim);
    if text.is_empty() || parser::parse(text).is_err() {
        return Err(Failure::usage(
            marks.format("edit_name_reference", &[("reference", &quoted(raw))]),
        ));
    }
    Ok(text.to_string())
}

/// The target name an edit states.
fn name_of(edit: &Value) -> Result<String, Failure> {
    checked_name(edit.get("name"))
}

/// Refuse a workbook that opens a `<definedName>` element and never closes it.
pub(super) fn ensure_defined_names_closed(workbook: &str) -> Result<(), Failure> {
    if xml::opened_not_closed(workbook, "definedName") {
        return Err(Failure::usage(vocabulary().marks.format(
            "edit_element_unclosed",
            &[("what", "the workbook part"), ("name", "definedName")],
        )));
    }
    Ok(())
}

/// The workbook, its sheets and their names, or an engine defect when the package has no workbook
/// part.
fn book(editor: &mut Editor) -> Result<(String, Vec<WorkbookSheet>, Vec<String>), Failure> {
    let SheetList { workbook, sheets } = workbook_sheet_list(editor)?;
    let Some(workbook) = workbook else {
        return Err(Failure::engine());
    };
    ensure_defined_names_closed(&workbook)?;
    let names = sheets.iter().map(|sheet| sheet.name.clone()).collect();
    Ok((workbook, sheets, names))
}

/// The name matching `name` and `scope`, ignoring case.
fn find(entries: &[Entry], name: &str, scope: Option<usize>) -> Option<usize> {
    let folded = name.to_lowercase();
    entries
        .iter()
        .position(|entry| entry.scope == scope && entry.name.to_lowercase() == folded)
}

/// Whether a collision check is creating a name or renaming one to a new spelling.
#[derive(Clone, Copy)]
enum NameCollision {
    Create,
    Rename { target: usize, case_only: bool },
}

/// Refuse a name that would collide with a sheet, another defined name, a table or column, or a
/// function name in a formula.
fn check_collision(
    name: &str,
    scope: Option<usize>,
    entries: &[Entry],
    sheet_names: &[String],
    editor: Option<&mut Editor>,
    mode: NameCollision,
) -> Result<(), Failure> {
    let marks = &vocabulary().marks;
    if sheet_names
        .iter()
        .any(|sheet| sheet.to_lowercase() == name.to_lowercase())
    {
        return Err(collision(name, marks.get("edit_name_sheet")));
    }
    if let NameCollision::Rename { target, .. } = mode
        && let Some((_, other)) = entries.iter().enumerate().find(|(index, other)| {
            *index != target && other.name.to_lowercase() == name.to_lowercase()
        })
    {
        let what = if other.scope == scope {
            marks.get("edit_name_same_scope")
        } else {
            marks.get("edit_name_scope")
        };
        return Err(collision(name, what));
    }
    let case_only = matches!(
        mode,
        NameCollision::Rename {
            case_only: true,
            ..
        }
    );
    if !case_only && is_defined(name) {
        return Err(collision(name, marks.get("edit_name_function")));
    }
    if let Some(editor) = editor {
        let tables = table_names(editor)?;
        if tables
            .columns
            .iter()
            .any(|column| column.to_lowercase() == name.to_lowercase())
        {
            return Err(collision(name, marks.get("edit_name_column")));
        }
        if tables
            .tables
            .iter()
            .any(|table| table.to_lowercase() == name.to_lowercase())
        {
            return Err(collision(name, marks.get("edit_name_table")));
        }
    }
    Ok(())
}

/// The refusal for a defined name colliding with `what`.
fn collision(name: &str, what: &str) -> Failure {
    Failure::usage(vocabulary().marks.format(
        "edit_name_collision",
        &[("name", &quoted_name(name)), ("what", what)],
    ))
}

/// The workbook with the element at `entry` replaced by `replacement`.
fn replace_element(workbook: &str, entry: &Entry, replacement: &str) -> String {
    format!(
        "{}{replacement}{}",
        &workbook[..entry.start],
        &workbook[entry.end..]
    )
}

/// One `<definedName>` element rebuilt with `body` as its text.
fn with_body(element: &str, body: &str) -> String {
    let Some(parts) = xml::element_parts(element, "definedName") else {
        return element.to_string();
    };
    format!(
        "{}{}{}",
        parts.open,
        escaped_x_string(body),
        "</definedName>"
    )
}

/// The workbook with a new `<definedName>` element inserted in its schema place.
fn insert_name(workbook: &str, element: &str) -> Result<String, Failure> {
    if let Some(block) = xml::writable_element(workbook, "definedNames", "the workbook part")? {
        let Some(parts) = xml::element_parts(&block.text, "definedNames") else {
            return Err(Failure::engine());
        };
        let rebuilt = format!("{}{}{element}</definedNames>", parts.open, parts.body);
        let rebuilt =
            xml::counted_container(&rebuilt, &xml::element_pattern("definedName"), |entry| {
                Some(entry.to_string())
            });
        return Ok(format!(
            "{}{rebuilt}{}",
            &workbook[..block.start],
            &workbook[block.end..]
        ));
    }
    let Some(found) = xml::first_element(workbook, "workbook") else {
        return Err(Failure::engine());
    };
    let Some(edges) = xml::element_edges(&found.text, "workbook") else {
        return Err(Failure::engine());
    };
    if edges.self_closing {
        return Err(Failure::engine());
    }
    let close = edges.close.ok_or_else(Failure::engine)?;
    let body = &found.text[edges.body_start..close];
    let written = xml::insert_ordered_child(
        body,
        "definedNames",
        &format!("<definedNames>{element}</definedNames>"),
        super::refresh::WORKBOOK_ORDER,
    );
    Ok(format!(
        "{}{}{written}{}{}",
        &workbook[..found.start],
        &found.text[..edges.body_start],
        &found.text[close..],
        &workbook[found.end..]
    ))
}

/// The workbook with the sheet's `_xlnm.Print_Area` defined name set to `formula`, replacing the
/// name that sheet already states and writing the container at its schema place when it has none.
pub(super) fn set_print_area_name(
    workbook: &str,
    local: usize,
    formula: &str,
) -> Result<String, Failure> {
    let max = vocabulary().engine.formula_text_chars_max;
    if formula.chars().count() > max {
        return Err(Failure::usage(vocabulary().marks.format(
            "edit_text_too_long",
            &[("what", "a print area"), ("max", &max.to_string())],
        )));
    }
    ensure_defined_names_closed(workbook)?;
    let entries = entries(workbook);
    let name = "_xlnm.Print_Area";
    if let Some(index) = find(&entries, name, Some(local)) {
        let updated = with_body(&entries[index].element, formula);
        return Ok(replace_element(workbook, &entries[index], &updated));
    }
    insert_name(workbook, &element_for(name, formula, Some(local)))
}

/// The workbook with the sheet's `_xlnm._FilterDatabase` defined name set to `formula`, or
/// removed when `formula` is `None`.
pub(super) fn set_filter_database_name(
    workbook: &str,
    local: usize,
    formula: Option<&str>,
) -> Result<String, Failure> {
    ensure_defined_names_closed(workbook)?;
    let entries = entries(workbook);
    let name = "_xlnm._FilterDatabase";
    let existing = find(&entries, name, Some(local));
    match formula {
        Some(formula) => {
            if let Some(index) = existing {
                let body = with_body(&entries[index].element, formula);
                let updated = xml::set_xml_attribute(&body, "hidden", Some("1"));
                return Ok(replace_element(workbook, &entries[index], &updated));
            }
            let element = format!(
                "<definedName name=\"{name}\" localSheetId=\"{local}\" hidden=\"1\">{}</definedName>",
                escaped_x_string(formula)
            );
            insert_name(workbook, &element)
        }
        None => match existing {
            Some(index) => remove_name(workbook, &entries[index]),
            None => Ok(workbook.to_string()),
        },
    }
}

/// The workbook with the matching `<definedName>` element removed, and its container when empty.
fn remove_name(workbook: &str, entry: &Entry) -> Result<String, Failure> {
    let removed = format!("{}{}", &workbook[..entry.start], &workbook[entry.end..]);
    let Some(block) = xml::writable_element(&removed, "definedNames", "the workbook part")? else {
        return Ok(removed);
    };
    if !xml::element_pattern("definedName").is_match(&block.text) {
        return Ok(format!(
            "{}{}",
            &removed[..block.start],
            &removed[block.end..]
        ));
    }
    let rebuilt =
        xml::counted_container(&block.text, &xml::element_pattern("definedName"), |entry| {
            Some(entry.to_string())
        });
    Ok(format!(
        "{}{rebuilt}{}",
        &removed[..block.start],
        &removed[block.end..]
    ))
}

/// The new element for a name that did not exist.
fn element_for(name: &str, reference: &str, scope: Option<usize>) -> String {
    let scope = scope.map_or_else(String::new, |index| format!(" localSheetId=\"{index}\""));
    format!(
        "<definedName name=\"{}\"{scope}>{}</definedName>",
        escaped_x_string_attribute(name),
        escaped_x_string(reference)
    )
}

/// Whether an unreadable formula holds `name` as a whole identifier rather than as a substring.
fn contains_identifier(text: &str, name: &str) -> bool {
    let target = name.to_lowercase();
    let mut run = String::new();
    for character in text.chars() {
        if is_word_character(character) {
            run.extend(character.to_lowercase());
        } else if !run.is_empty() {
            if run == target {
                return true;
            }
            run.clear();
        }
    }
    run == target
}

/// The name a scan looks for, what it becomes, and the sheets its qualifiers resolve against.
#[derive(Clone, Copy)]
struct NameContext<'a> {
    names: &'a BookNames,
    target: usize,
    target_name: &'a str,
    replacement: Option<&'a str>,
    sheets: &'a [String],
}

impl<'a> NameContext<'a> {
    fn new(
        names: &'a BookNames,
        target: usize,
        target_name: &'a str,
        replacement: Option<&'a str>,
        sheets: &'a [String],
    ) -> Self {
        Self {
            names,
            target,
            target_name,
            replacement,
            sheets,
        }
    }

    fn scan(&self, text: &str, context: Option<usize>) -> refs::ScanOutcome {
        scan_formula(text, self, context)
    }
}

/// The formula text with every reference that resolves to `target` renamed, or a flag whether one
/// was found when `replacement` is `None`.
fn scan_formula(
    text: &str,
    name_context: &NameContext<'_>,
    context_sheet: Option<usize>,
) -> refs::ScanOutcome {
    let names = name_context.names;
    let target = name_context.target;
    let target_name = name_context.target_name;
    let replacement = name_context.replacement;
    let sheets = name_context.sheets;
    let Some(tokens) = lexer::lex(text) else {
        return refs::ScanOutcome::new(
            text.to_string(),
            false,
            contains_identifier(text, target_name),
        );
    };
    let mut out = String::with_capacity(text.len());
    let mut copied = 0usize;
    let mut used = false;
    let mut consider = |start: usize, end: usize, resolves: bool| {
        if !resolves {
            return;
        }
        used = true;
        if let Some(new_name) = replacement {
            out.push_str(&text[copied..start]);
            out.push_str(new_name);
            copied = end;
        }
    };
    for item in refs::formula_refs(&tokens, text) {
        match item {
            refs::FormulaRef::Qualified {
                qualifier, body, ..
            } => {
                let Some(body) = body else {
                    continue;
                };
                if !matches!(body.kind, refs::BodyKind::Name) {
                    continue;
                }
                let resolves = match qualifier {
                    refs::Qualifier::Single {
                        name,
                        external: false,
                        ..
                    } => sheet_index(sheets, &name).is_some_and(|sheet| {
                        names.resolve(&body.reference, Some(sheet), context_sheet) == Some(target)
                    }),
                    refs::Qualifier::Span {
                        first,
                        second,
                        external: false,
                        ..
                    } => sheet_index(sheets, &first)
                        .zip(sheet_index(sheets, &second))
                        .is_some_and(|(a, b)| {
                            let (low, high) = (a.min(b), a.max(b));
                            (low..=high).any(|sheet| {
                                names.resolve(&body.reference, Some(sheet), context_sheet)
                                    == Some(target)
                            })
                        }),
                    _ => false,
                };
                consider(body.start, body.end, resolves);
            }
            refs::FormulaRef::Unqualified { body, .. } => {
                if matches!(body.kind, refs::BodyKind::Name) {
                    let resolves =
                        names.resolve(&body.reference, None, context_sheet) == Some(target);
                    consider(body.start, body.end, resolves);
                }
            }
        }
    }
    if replacement.is_some() && used {
        out.push_str(&text[copied.min(text.len())..]);
        refs::ScanOutcome::new(out, true, false)
    } else {
        refs::ScanOutcome::new(text.to_string(), used, false)
    }
}

/// One defined-name scan over a part: the name being renamed or observed, and what the scan found.
struct NameRewrite<'a> {
    context: NameContext<'a>,
    usage: refs::ReferenceKinds,
}

impl<'a> NameRewrite<'a> {
    fn new(context: NameContext<'a>) -> Self {
        Self {
            context,
            usage: refs::ReferenceKinds::default(),
        }
    }
}

impl refs::CarrierRewriter for NameRewrite<'_> {
    fn accepts(&self, kind: refs::CarrierKind) -> bool {
        matches!(
            kind,
            refs::CarrierKind::Sheet
                | refs::CarrierKind::SheetRels
                | refs::CarrierKind::Chart
                | refs::CarrierKind::Table
                | refs::CarrierKind::PivotCache
        )
    }

    fn formula(
        &mut self,
        text: &str,
        _context: Option<&str>,
        sheet: Option<usize>,
    ) -> refs::ScanOutcome {
        self.context.scan(text, sheet)
    }

    fn pivot_name(&mut self, name: &str, source_sheet: Option<&str>) -> refs::ScanOutcome {
        let sheet = source_sheet.and_then(|source| sheet_index(self.context.sheets, source));
        self.context.scan(name, sheet)
    }

    fn record(&mut self, report: &refs::FormulaTextReport) {
        self.usage.merge(&report.kinds);
    }
}

/// Whether any defined name uses `target`, and whether any body was unreadable.
fn scan_workbook_names(entries: &[Entry], context: &NameContext<'_>) -> (bool, bool) {
    let mut used = false;
    let mut unreadable = false;
    for_each_defined_name(entries, |index, entry, _, body| {
        let scan = context.scan(body, entry.scope);
        unreadable |= scan.unreadable;
        if index != context.target {
            used |= scan.hit;
        }
    });
    (used, unreadable)
}

/// The workbook's defined names with references to `target` rewritten, and whether any body was
/// unreadable.
fn rewrite_workbook_names(
    workbook: &str,
    entries: &[Entry],
    context: &NameContext<'_>,
) -> (String, bool) {
    let mut unreadable = false;
    let out = rewrite_elements(workbook, entries, |index, entry, body| {
        let scan = context.scan(body, entry.scope);
        unreadable |= scan.unreadable;
        DefinedNameEdit {
            body: (scan.text != body).then_some(scan.text),
            name: if index == context.target {
                context.replacement.map(str::to_string)
            } else {
                None
            },
        }
    });
    (out, unreadable)
}

/// Rewrite the formula-bearing carriers of `sheets` that can name a defined name. `replacement`
/// being `None` only observes usage and writes nothing.
fn rewrite_name_carriers(
    editor: &mut Editor,
    sheets: &[WorkbookSheet],
    context: &NameContext<'_>,
) -> Result<(bool, refs::ReferenceKinds), Failure> {
    let mut rewriter = NameRewrite::new(*context);
    let changed = refs::rewrite_carriers(
        editor,
        sheets,
        None,
        context.replacement.is_some(),
        &mut rewriter,
    )?;
    Ok((changed, rewriter.usage))
}

/// The kinds of carrier that name `target`, in the words an answer uses.
fn uses(
    editor: &mut Editor,
    sheets: &[WorkbookSheet],
    entries: &[Entry],
    context: &NameContext<'_>,
) -> Result<Vec<String>, Failure> {
    let (used, unreadable) = scan_workbook_names(entries, context);
    let mut usage = refs::ReferenceKinds {
        defined_names: used,
        unreadable,
        ..refs::ReferenceKinds::default()
    };
    let (_, carrier_usage) = rewrite_name_carriers(editor, sheets, context)?;
    usage.merge(&carrier_usage);
    Ok(usage.marks())
}

/// `define_name`: create a name, or change the reference of one that already exists in its scope.
///
/// # Errors
///
/// The name or its reference is not legal, the scope sheet does not exist, or a part cannot be
/// written.
pub(super) fn define_name(editor: &mut Editor, edit: &Value) -> Result<(), Failure> {
    let (workbook, _sheets, sheet_names) = book(editor)?;
    let name = name_of(edit)?;
    let reference = checked_reference(edit.get("reference"))?;
    let scope = scope_of(edit, &sheet_names)?;
    let entries = entries(&workbook);
    let written = if let Some(index) = find(&entries, &name, scope) {
        let entry = &entries[index];
        let updated = with_body(&entry.element, &reference);
        if updated == entry.element {
            return Ok(());
        }
        replace_element(&workbook, entry, &updated)
    } else {
        check_collision(
            &name,
            scope,
            &entries,
            &sheet_names,
            Some(editor),
            NameCollision::Create,
        )?;
        insert_name(&workbook, &element_for(&name, &reference, scope))?
    };
    if written != workbook {
        editor.rewrite(WORKBOOK, &workbook, &written);
        editor.mark_content();
    }
    Ok(())
}

/// `rename_name`: rename a name and move every reference that resolves to it.
///
/// # Errors
///
/// The old name does not exist, the new name is illegal or collides, or a part cannot be written.
pub(super) fn rename_name(editor: &mut Editor, edit: &Value) -> Result<(), Failure> {
    let marks = &vocabulary().marks;
    let (workbook, sheets, sheet_names) = book(editor)?;
    let old = checked_name(edit.get("name"))?;
    let new = checked_name(edit.get("to"))?;
    let scope = scope_of(edit, &sheet_names)?;
    let entries = entries(&workbook);
    let Some(target) = find(&entries, &old, scope) else {
        return Err(missing_name(&old, scope, &entries, &sheet_names));
    };
    if old == new {
        return Ok(());
    }
    let case_only = old.to_lowercase() == new.to_lowercase();
    check_collision(
        &new,
        scope,
        &entries,
        &sheet_names,
        Some(editor),
        NameCollision::Rename { target, case_only },
    )?;
    let names = BookNames::new(&entries);
    let target_name = entries[target].name.as_str();
    let context = NameContext::new(&names, target, target_name, Some(&new), &sheet_names);
    let (rewritten_workbook, workbook_unreadable) =
        rewrite_workbook_names(&workbook, &entries, &context);
    let (carriers_changed, usage) = rewrite_name_carriers(editor, &sheets, &context)?;
    if rewritten_workbook != workbook || carriers_changed {
        editor.rewrite(WORKBOOK, &workbook, &rewritten_workbook);
        editor.mark_content();
    }
    if workbook_unreadable || usage.unreadable {
        editor.note(
            marks.format(
                "edit_left_note",
                &[
                    ("what", "name rename"),
                    ("kinds", marks.get("edit_kind_unreadable_formulas")),
                ],
            ),
            true,
        );
    }
    Ok(())
}

/// `delete_name`: remove a name, refusing while anything uses it unless `force` is set.
///
/// # Errors
///
/// The name does not exist, or it is used and the caller did not insist.
pub(super) fn delete_name(editor: &mut Editor, edit: &Value) -> Result<(), Failure> {
    let marks = &vocabulary().marks;
    let (workbook, sheets, sheet_names) = book(editor)?;
    let name = name_of(edit)?;
    let scope = scope_of(edit, &sheet_names)?;
    let entries = entries(&workbook);
    let Some(target) = find(&entries, &name, scope) else {
        return Err(missing_name(&name, scope, &entries, &sheet_names));
    };
    let entry = entries[target].clone();
    let force = match edit.get("force").filter(|value| !value.is_null()) {
        None => false,
        Some(value) => value.as_bool().ok_or_else(|| {
            Failure::usage(marks.format("edit_toggle_boolean", &[("toggle", "force")]))
        })?,
    };
    let names = BookNames::new(&entries);
    let target_name = entries[target].name.as_str();
    let context = NameContext::new(&names, target, target_name, None, &sheet_names);
    let used = uses(editor, &sheets, &entries, &context)?;
    if !used.is_empty() && !force {
        return Err(Failure::usage(marks.format(
            "edit_name_in_use",
            &[
                ("name", &quoted_name(&entry.name)),
                ("kinds", &xml::listed(&used, "and")),
            ],
        )));
    }
    let removed = remove_name(&workbook, &entry)?;
    if removed != workbook {
        editor.rewrite(WORKBOOK, &workbook, &removed);
        editor.mark_content();
    }
    let shadowed = entry.scope.is_some()
        && entries.iter().any(|other| {
            other.scope.is_none() && other.name.to_lowercase() == entry.name.to_lowercase()
        });
    if !used.is_empty() && !shadowed {
        editor.note(
            marks.format(
                "edit_name_dangling",
                &[
                    ("name", &quoted_name(&entry.name)),
                    ("kinds", &xml::listed(&used, "and")),
                ],
            ),
            true,
        );
    }
    Ok(())
}

/// The table and column names a structured reference could name.
struct TableNames {
    tables: Vec<String>,
    columns: Vec<String>,
}

/// Every table and column name a structured reference could collide with.
fn table_names(editor: &mut Editor) -> Result<TableNames, Failure> {
    let mut tables = Vec::new();
    let mut columns = Vec::new();
    for part in editor.part_names() {
        if !TABLE_PART.is_match(&part) {
            continue;
        }
        let Some(text) = editor.read(&part)? else {
            continue;
        };
        xml::ensure_locals_closed(&text, &["table", "tableColumn"], "the table part")?;
        let Some(root) = xml::root_element(&text) else {
            continue;
        };
        if xml::local_of(root.name) != "table"
            || xml::root_namespace_prefix(&text, "spreadsheetml").is_none()
        {
            continue;
        }
        let open = root.edges.open;
        for attr in ["name", "displayName"] {
            if let Some(name) = xml::x_string_attribute(open, attr) {
                tables.push(name);
            }
        }
        for (start, end) in xml::scoped_element_spans(
            &text,
            "tableColumn",
            "spreadsheetml",
            &xml::root_prefix(&text),
        ) {
            let open = xml::open_of_local(&text[start..end], "tableColumn");
            if let Some(name) = xml::x_string_attribute(open, "name") {
                columns.push(name);
            }
        }
    }
    Ok(TableNames { tables, columns })
}

/// The names a created workbook is given, checked in the request's order.
///
/// # Errors
///
/// The list or an entry is not the shape the request states, a name or reference is illegal, or a
/// scope sheet is not one the workbook creates.
pub(super) fn create_names(
    request: &crate::operation::Request,
    sheet_names: &[String],
) -> Result<Vec<NewName>, Failure> {
    let marks = &vocabulary().marks;
    let Some(value) = request.values.get("names") else {
        return Ok(Vec::new());
    };
    let Value::Array(list) = value else {
        return Err(Failure::usage(marks.format(
            "create_names_list",
            &[("value", &super::stringified(Some(value)))],
        )));
    };
    let mut names: Vec<NewName> = Vec::new();
    for (index, item) in list.iter().enumerate() {
        let number = index.saturating_add(1);
        let Value::Object(object) = item else {
            return Err(Failure::usage(marks.format(
                "create_name_object",
                &[
                    ("index", &number.to_string()),
                    ("value", &super::stringified(Some(item))),
                ],
            )));
        };
        refuse_unknown_properties(
            object,
            &["name", "reference", "sheet"],
            &format!("name {number}"),
        )?;
        let name = checked_name(object.get("name"))?;
        let reference = checked_reference(object.get("reference"))?;
        let scope = scope_from(object.get("sheet"), sheet_names)?;
        check_collision(&name, scope, &[], sheet_names, None, NameCollision::Create)?;
        if let Some(existing) = names
            .iter_mut()
            .find(|entry| entry.scope == scope && entry.name.to_lowercase() == name.to_lowercase())
        {
            existing.reference = reference;
        } else {
            names.push(NewName {
                name,
                reference,
                scope,
            });
        }
    }
    Ok(names)
}

/// The `<definedNames>` block a created workbook states, or the empty string when it has none.
pub(super) fn defined_names_xml(names: &[NewName]) -> String {
    if names.is_empty() {
        return String::new();
    }
    let mut out = String::from("<definedNames>");
    for name in names {
        out.push_str(&element_for(&name.name, &name.reference, name.scope));
    }
    out.push_str("</definedNames>");
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_unreadable_formula_is_reported_and_an_unresolved_qualifier_is_left_alone() {
        let entries = vec![Entry {
            name: "Rate".to_string(),
            scope: None,
            element: String::new(),
            start: 0,
            end: 0,
        }];
        let names = BookNames::new(&entries);
        let sheets = vec!["First".to_string()];
        let unreadable =
            NameContext::new(&names, 0, "Rate", None, &sheets).scan("\"unterminated Rate", None);
        assert!(unreadable.unreadable);
        assert!(!unreadable.hit);
        let substring =
            NameContext::new(&names, 0, "Rate", None, &sheets).scan("\"unterminated Rates", None);
        assert!(!substring.unreadable);
        let unresolved =
            NameContext::new(&names, 0, "Rate", Some("Tax"), &sheets).scan("Missing!Rate", None);
        assert_eq!(unresolved.text, "Missing!Rate");
    }

    #[test]
    fn a_rename_rewrites_a_three_dimensional_reference_to_a_name() {
        let entries = vec![Entry {
            name: "Rate".to_string(),
            scope: None,
            element: String::new(),
            start: 0,
            end: 0,
        }];
        let names = BookNames::new(&entries);
        let sheets = vec![
            "First".to_string(),
            "Second".to_string(),
            "Third".to_string(),
        ];
        let scan = NameContext::new(&names, 0, "Rate", Some("Tax"), &sheets)
            .scan("SUM(First:Third!Rate)", None);
        assert_eq!(scan.text, "SUM(First:Third!Tax)");
        assert!(scan.hit);
        let observer =
            NameContext::new(&names, 0, "Rate", None, &sheets).scan("SUM(First:Third!Rate)", None);
        assert!(observer.hit);
    }

    #[test]
    fn a_rename_scans_hyperlink_fragments_and_chart_ex_series() {
        let entries = vec![Entry {
            name: "Rate".to_string(),
            scope: None,
            element: String::new(),
            start: 0,
            end: 0,
        }];
        let names = BookNames::new(&entries);
        let sheets = vec!["First".to_string()];
        let mut rewriter =
            NameRewrite::new(NameContext::new(&names, 0, "Rate", Some("Tax"), &sheets));
        let target = refs::CarrierRewriter::formula(&mut rewriter, "#Rate", None, Some(0));
        assert_eq!(target.text, "#Tax");
        assert!(target.hit);
        let chart = refs::CarrierRewriter::formula(&mut rewriter, "Rate*2", None, Some(0));
        assert_eq!(chart.text, "Tax*2");
        assert!(chart.hit);
        let mut watcher = NameRewrite::new(NameContext::new(&names, 0, "Rate", None, &sheets));
        let observed = refs::CarrierRewriter::formula(&mut watcher, "Rate*2", None, Some(0));
        assert!(observed.hit);
        assert_eq!(observed.text, "Rate*2");
    }

    #[test]
    fn a_pivot_source_name_resolves_in_its_sheet_scope() {
        let entries = vec![Entry {
            name: "Rate".to_string(),
            scope: Some(0),
            element: String::new(),
            start: 0,
            end: 0,
        }];
        let names = BookNames::new(&entries);
        let sheets = vec!["First".to_string()];
        let mut rewriter =
            NameRewrite::new(NameContext::new(&names, 0, "Rate", Some("Tax"), &sheets));
        let found = refs::CarrierRewriter::pivot_name(&mut rewriter, "Rate", Some("First"));
        assert_eq!(found.text, "Tax");
        assert!(found.hit);
    }

    #[test]
    fn a_three_dimensional_reference_only_uses_a_name_in_its_span() {
        let entries = vec![Entry {
            name: "Rate".to_string(),
            scope: Some(2),
            element: String::new(),
            start: 0,
            end: 0,
        }];
        let names = BookNames::new(&entries);
        let sheets = vec![
            "First".to_string(),
            "Second".to_string(),
            "Third".to_string(),
        ];
        let inside = NameContext::new(&names, 0, "Rate", Some("Tax"), &sheets)
            .scan("SUM(First:Third!Rate)", None);
        assert_eq!(inside.text, "SUM(First:Third!Tax)");
        assert!(inside.hit);
        let outside = NameContext::new(&names, 0, "Rate", Some("Tax"), &sheets)
            .scan("SUM(First:Second!Rate)", None);
        assert_eq!(outside.text, "SUM(First:Second!Rate)");
        assert!(!outside.hit);
    }

    #[test]
    fn an_unclosed_defined_names_block_refuses_a_new_name() {
        let workbook = "<workbook><definedNames><definedName name=\"A\">1</definedName>";
        assert!(insert_name(workbook, "<definedName name=\"B\">2</definedName>").is_err());
        assert!(remove_name(workbook, &entries(workbook)[0]).is_err());
        let unclosed_name =
            "<workbook><definedNames><definedName name=\"A\">1</definedNames></workbook>";
        assert!(ensure_defined_names_closed(unclosed_name).is_err());
    }

    #[test]
    fn creating_and_defining_a_name_refuse_the_same_bad_field_first() {
        let (mut editor, _directory) =
            crate::testing::opened_workbook_bytes(crate::test_support::build::xlsx_edit());
        for (edit, expected) in [
            (
                serde_json::json!({
                    "name": "A1",
                    "reference": "First!$A$1",
                    "sheet": "Missing",
                }),
                "a defined name must start",
            ),
            (
                serde_json::json!({
                    "name": "Tax",
                    "reference": "SUM(",
                    "sheet": "Missing",
                }),
                "reference must be formula text",
            ),
            (
                serde_json::json!({ "name": "A1", "reference": "SUM(" }),
                "a defined name must start",
            ),
        ] {
            let request = crate::operation::Request {
                operation: "create".to_string(),
                values: serde_json::json!({ "names": [edit.clone()] })
                    .as_object()
                    .cloned()
                    .unwrap_or_default(),
                destination: crate::operation::Destination {
                    directory: std::path::PathBuf::new(),
                    base_name: "book".to_string(),
                },
            };
            let created =
                create_names(&request, &["First".to_string()]).expect_err("an invalid name entry");
            let defined = define_name(&mut editor, &edit).expect_err("an invalid name entry");
            assert!(created.is_usage());
            assert_eq!(created.reason, defined.reason);
            assert!(defined.reason.contains(expected), "{defined:?}");
        }
    }

    #[test]
    fn a_null_names_list_is_refused() {
        let request = crate::operation::Request {
            operation: "create".to_string(),
            values: serde_json::json!({ "names": null })
                .as_object()
                .cloned()
                .unwrap_or_default(),
            destination: crate::operation::Destination {
                directory: std::path::PathBuf::new(),
                base_name: "book".to_string(),
            },
        };
        assert!(create_names(&request, &["First".to_string()]).is_err());
    }

    #[test]
    fn a_name_collision_is_refused_before_an_unreadable_table_part() {
        use std::io::{Cursor, Read, Write};

        let source = crate::test_support::build::xlsx_edit();
        let mut archive = zip::ZipArchive::new(Cursor::new(source)).expect("a workbook archive");
        let mut writer = zip::ZipWriter::new(Cursor::new(Vec::new()));
        let options = zip::write::SimpleFileOptions::default();
        for index in 0..archive.len() {
            let mut entry = archive.by_index(index).expect("an archive entry");
            let name = entry.name().expect("an entry name").into_owned();
            let mut bytes = Vec::new();
            entry.read_to_end(&mut bytes).expect("entry bytes");
            if name == "xl/tables/table1.xml" {
                bytes = vec![0xFF];
            }
            writer.start_file(name, options).expect("a part name");
            writer.write_all(&bytes).expect("part bytes");
        }
        let bytes = writer
            .finish()
            .expect("a ZIP writer closes its archive")
            .into_inner();
        let (mut editor, _directory) = crate::testing::opened_workbook_bytes(bytes);
        let failure = define_name(
            &mut editor,
            &serde_json::json!({ "name": "First", "reference": "$A$1" }),
        )
        .expect_err("a sheet collision");
        assert!(failure.is_usage());
        assert!(failure.reason.contains("a sheet name"), "{failure:?}");
        let failure = define_name(
            &mut editor,
            &serde_json::json!({ "name": "SUM", "reference": "$A$1" }),
        )
        .expect_err("a function collision");
        assert!(failure.is_usage());
        assert!(failure.reason.contains("a function name"), "{failure:?}");
    }

    #[test]
    fn a_print_area_is_written_into_a_self_closing_or_existing_names_block() {
        fn print_areas(workbook: &str) -> Vec<(String, String)> {
            xml::element_pattern("definedName")
                .find_iter(workbook)
                .filter(|found| {
                    xml::attribute_value(found.as_str(), "name") == Some("_xlnm.Print_Area")
                })
                .filter_map(|found| {
                    let parts = xml::element_parts(found.as_str(), "definedName")?;
                    Some((
                        xml::attribute_value(found.as_str(), "localSheetId")
                            .unwrap_or_default()
                            .to_string(),
                        xml::element_text(&parts.body).into_owned(),
                    ))
                })
                .collect()
        }
        let written =
            set_print_area_name("<workbook><definedNames/></workbook>", 0, "First!$A$1:$B$2")
                .expect("a print area");
        assert_eq!(
            print_areas(&written),
            [("0".to_string(), "First!$A$1:$B$2".to_string())]
        );
        let replaced = set_print_area_name(&written, 0, "First!$C$3:$D$4").expect("a replacement");
        assert_eq!(
            print_areas(&replaced),
            [("0".to_string(), "First!$C$3:$D$4".to_string())]
        );
    }
}
