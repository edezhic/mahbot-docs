//! Shared worksheet rule rewriting for conditional formats and data validations: reading base
//! and extended rules, semantic deduplication, extended-rule removal and base-block replacement.

use std::collections::{BTreeSet, HashMap, VecDeque};
use std::fmt::Write as _;

use quick_xml::events::Event;
use serde_json::Value;

use super::super::{interpolated, over_budget, positive_integer, stringified, work_units};
use super::styles::{StyleChange, commit_styles};
use super::{
    Editor, Rect, grid_rect, insert_worksheet_child, part_too_deep, rect_label,
    rewrite_sqref_child, sheet_part, sheet_rule_edit, widen_sheet_to_sqrefs,
};
use crate::names::{Fault, Scopes, uri_in_namespace};
use crate::operation::Failure;
use crate::support::{
    Step, append_entity, attr, canonical_sqref, escaped_x_string_attribute, one_line,
    reader_position, sqref_first_token, step, tag_start,
};
use crate::vocabulary::{
    vocabulary, xlsx_comparison_operators, xlsx_conditional_ext_uri, xlsx_conditional_icon_sets,
    xlsx_conditional_icon_sets_extended, xlsx_phrase,
};
use crate::writing::xml;
use crate::xlsx_rule::{
    BaseAdmission, CfRule, ExtAdmission, ExtKind, ExtRole, ExtWalk, RuleFingerprint, RuleLedger,
    RuleNamespaces, ValidationRule, nearest_stated_sqref, resolve_sqref, rule_malformed,
    writer_namespace_uri,
};

/// Where one rule came from: a base rule or an extended rule by its index in the sheet's
/// extended walk.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Origin {
    Base,
    Extended(usize),
    NewExtended,
}

/// One rule operation's work tally, in UTF-16 code units, refused once it passes the remaining
/// budget a caller gave it. A pass is charged before it runs, so an oversized normalization stops
/// before walking instead of after; work a pass has already walked is charged as performed.
struct Walk {
    base: u64,
    spent: u64,
    limit: u64,
    refused: bool,
}

impl Walk {
    fn new(base: u64, limit: u64) -> Self {
        Self {
            base,
            spent: 0,
            limit,
            refused: false,
        }
    }

    fn from_editor(editor: &Editor) -> Self {
        Self::new(editor.work(), editor.remaining_work())
    }

    #[cfg(test)]
    fn unbounded() -> Self {
        Self::new(0, u64::MAX)
    }

    /// Charge `text` to this walk and answer whether the budget still holds.
    fn claim(&mut self, text: &str) -> bool {
        self.claim_units(work_units(text))
    }

    /// Charge `units` to this walk and answer whether the budget still holds; a refused claim adds
    /// nothing, so the failure names only the work performed.
    fn claim_units(&mut self, units: u64) -> bool {
        if self.refused || self.spent.saturating_add(units) > self.limit {
            self.refused = true;
            return false;
        }
        self.spent = self.spent.saturating_add(units);
        true
    }

    /// Charge work already performed: it is added whether or not the budget holds, so a refusal
    /// names the work that was walked.
    fn claim_performed(&mut self, units: u64) -> bool {
        self.spent = self.spent.saturating_add(units);
        if self.spent > self.limit {
            self.refused = true;
        }
        !self.refused
    }

    fn exceeded(&self) -> bool {
        self.refused
    }

    fn check(&self) -> Result<(), Failure> {
        if self.exceeded() {
            Err(self.failure())
        } else {
            Ok(())
        }
    }

    fn failure(&self) -> Failure {
        over_budget(self.base.saturating_add(self.spent))
    }
}

/// One rule in the sheet's document order.
#[derive(Clone, Debug)]
pub(super) struct Rule {
    sqref: String,
    raw: String,
    priority: Option<u64>,
    origin: Origin,
    key: RuleKey,
    bindings: RuleNamespaces,
}

impl Rule {
    fn new(
        sqref: &str,
        raw: &str,
        priority: Option<u64>,
        origin: Origin,
        key: RuleKey,
        bindings: RuleNamespaces,
    ) -> Self {
        Self {
            sqref: canonical_sqref(sqref),
            raw: raw.to_string(),
            priority,
            origin,
            key,
            bindings,
        }
    }
}

/// `raw` built with the vocabulary's `x14`/`xm` prefixes rewritten under `bindings`' own, so a
/// worksheet that uses other prefixes keeps its spelling and a colliding root prefix is avoided.
fn qualify_raw(raw: &str, bindings: &RuleNamespaces) -> String {
    let vocabulary = vocabulary();
    let x14 = vocabulary.namespaces.get("x14").prefix.as_str();
    let xm = vocabulary.namespaces.get("xm").prefix.as_str();
    let x14_target = bindings.x14_prefix();
    let xm_target = bindings.xm_prefix();
    let map = |name: &str| match name.rsplit_once(':') {
        Some((prefix, local)) if prefix == x14 => xml::qualified_local(x14_target, local),
        Some((prefix, local)) if prefix == xm => xml::qualified_local(xm_target, local),
        _ => name.to_string(),
    };
    xml::map_tags(raw, &mut |tag| {
        xml::map_tag_names_split(tag, &mut |name| map(name), &mut |name| map(name))
    })
}

/// The span of the worksheet's first spreadsheetml `<extLst>`, the one extended rules live in.
pub(super) fn ext_lst_span(sheet: &str, part: &str) -> Result<Option<(usize, usize)>, Failure> {
    let mut reader = quick_xml::Reader::from_reader(sheet.as_bytes());
    let mut buffer = Vec::new();
    let mut scopes = Scopes::new();
    let mut walk = ExtWalk::default();
    let root_prefix = xml::root_prefix(sheet);
    let mut start = 0usize;
    let mut previous = 0usize;
    let mut opened_ext = false;
    loop {
        let before = previous;
        let event = match step(&mut reader, &mut buffer) {
            Step::Event(event) => event,
            Step::LostChunk => {
                previous = reader_position(&reader);
                buffer.clear();
                continue;
            }
            Step::Cut | Step::Malformed(_) => {
                return Err(rule_malformed("extLst"));
            }
        };
        let after = reader_position(&reader);
        previous = after;
        if matches!(event, Event::Eof) {
            if opened_ext {
                return Err(rule_malformed("extLst"));
            }
            break;
        }
        if let Err(fault) = scopes.advance(&event) {
            return Err(match fault {
                Fault::TooDeep => part_too_deep(part),
                Fault::Malformed(_) => rule_malformed("extLst"),
            });
        }
        match &event {
            Event::Start(element) => {
                let local = element.local_name();
                let role = walk.enter(
                    writer_namespace_uri(&scopes, element.name().as_ref(), &root_prefix),
                    local.as_ref(),
                    false,
                );
                if role == Some(ExtRole::ExtLst) {
                    opened_ext = true;
                    start = tag_start(sheet, before, after);
                }
            }
            Event::Empty(element) => {
                let local = element.local_name();
                let role = walk.enter(
                    writer_namespace_uri(&scopes, element.name().as_ref(), &root_prefix),
                    local.as_ref(),
                    true,
                );
                if role == Some(ExtRole::ExtLst) {
                    return Ok(Some((tag_start(sheet, before, after), after)));
                }
            }
            Event::End(_) if walk.leave() == Some(ExtRole::ExtLst) => {
                return Ok(Some((start, after)));
            }
            _ => {}
        }
        buffer.clear();
    }
    Ok(None)
}

/// The worksheet shape a family's rules take.
#[derive(Clone, Copy, Debug)]
struct Shape {
    base_local: &'static str,
    rule_local: &'static str,
    entry_local: Option<&'static str>,
    container_local: &'static str,
    grouped_base: bool,
}

/// Which family of rules a sheet holds.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum FamilyKind {
    Conditional,
    Validation,
}

/// One rule family's shape, bounds and refusal vocabulary.
#[derive(Clone, Copy, Debug)]
pub(super) struct Family {
    shape: Shape,
    priorities: bool,
    kind: FamilyKind,
    criteria_mark: &'static str,
    subject_key: &'static str,
    operator_mark: &'static str,
}

pub(super) const CONDITIONAL: Family = Family {
    shape: Shape {
        base_local: "conditionalFormatting",
        rule_local: "cfRule",
        entry_local: Some("conditionalFormatting"),
        container_local: "conditionalFormattings",
        grouped_base: true,
    },
    priorities: true,
    kind: FamilyKind::Conditional,
    criteria_mark: "edit_conditional_format_criteria",
    subject_key: "kind",
    operator_mark: "edit_conditional_format_operator",
};

pub(super) const VALIDATION: Family = Family {
    shape: Shape {
        base_local: "dataValidations",
        rule_local: "dataValidation",
        entry_local: None,
        container_local: "dataValidations",
        grouped_base: false,
    },
    priorities: false,
    kind: FamilyKind::Validation,
    criteria_mark: "edit_validation_criteria",
    subject_key: "type",
    operator_mark: "edit_validation_operator",
};

impl Family {
    fn max(self) -> usize {
        let limits = &vocabulary().limits;
        match self.kind {
            FamilyKind::Conditional => limits.xlsx_conditional_formats_max,
            FamilyKind::Validation => limits.xlsx_validations_max,
        }
    }

    fn limit_mark(self) -> &'static str {
        match self.kind {
            FamilyKind::Conditional => "edit_conditional_format_limit",
            FamilyKind::Validation => "edit_validation_limit",
        }
    }

    fn position_key(self) -> &'static str {
        match self.kind {
            FamilyKind::Conditional => "position",
            FamilyKind::Validation => "index",
        }
    }

    fn position_mark(self) -> &'static str {
        match self.kind {
            FamilyKind::Conditional => "edit_conditional_format_position",
            FamilyKind::Validation => "edit_validation_index",
        }
    }

    pub(super) fn criteria(self, subject: &str, needs: &str) -> Failure {
        criteria_refusal(self.criteria_mark, self.subject_key, subject, needs)
    }

    pub(super) fn phrase(self, subject: &str, phrase_key: &str) -> Failure {
        phrase_refusal(self.criteria_mark, self.subject_key, subject, phrase_key)
    }

    pub(super) fn bool_phrase(self, subject: &str, name: &str) -> Failure {
        bool_phrase_refusal(self.criteria_mark, self.subject_key, subject, name)
    }

    pub(super) fn operator_refusal(self, value: Option<&Value>) -> Failure {
        operator_refusal(self.operator_mark, value, xlsx_comparison_operators())
    }
}

pub(super) fn scalar_text_value(value: &Value) -> Option<String> {
    match value {
        Value::String(text) => Some(text.clone()),
        Value::Number(number) => Some(super::number_text(number)),
        Value::Bool(flag) => Some(flag.to_string()),
        Value::Null | Value::Array(_) | Value::Object(_) => None,
    }
}

fn formula_from_text(text: &str) -> String {
    let stripped = text.strip_prefix('=').unwrap_or(text);
    super::stored_formula(stripped)
}
/// One or two operands a comparison-style rule names, each a formula text.
pub(super) fn rule_operands(
    edit: &Value,
    family: Family,
    subject: &str,
    phrase_key: &str,
) -> Result<Vec<String>, Failure> {
    let refusal = || family.phrase(subject, phrase_key);
    let Some(items) = edit
        .get("operands")
        .filter(|value| !value.is_null())
        .and_then(Value::as_array)
        .filter(|items| !items.is_empty() && items.len() <= 2)
    else {
        return Err(refusal());
    };
    let mut out = Vec::with_capacity(items.len());
    for item in items {
        let Some(text) = scalar_text_value(item) else {
            return Err(refusal());
        };
        out.push(formula_from_text(&text));
    }
    Ok(out)
}

fn parse_priority(raw: &str) -> Option<u64> {
    raw.trim().parse::<u64>().ok()
}

/// The spans of each `<name>` element of the sheet in the spreadsheetml namespace outside its
/// `<extLst>`; a nested same-name element is part of the enclosing span.
fn base_spans(
    sheet: &str,
    name: &str,
    root_prefix: &str,
    ext: Option<(usize, usize)>,
) -> Vec<(usize, usize)> {
    xml::scoped_element_spans(sheet, name, "spreadsheetml", root_prefix)
        .into_iter()
        .filter(|(start, _)| !ext.is_some_and(|(low, high)| *start >= low && *start < high))
        .collect()
}

// ── reading and writing the sheet's rules ────────────────────────────────────────────────────

fn rule_priority(family: Family, open: &str) -> Option<u64> {
    family
        .priorities
        .then(|| xml::attribute_value(open, "priority").and_then(parse_priority))
        .flatten()
}

fn first_sqref_child(
    element: &str,
    local: &str,
    outer_layers: &[Vec<(String, String)>],
    root_prefix: &str,
) -> Option<String> {
    xml::child_elements_in_scope(element, local, "sqref", outer_layers, "xm", root_prefix)
        .into_iter()
        .filter_map(|child| xml::element_body_text(child, "sqref"))
        .map(|text| text.trim().to_owned())
        .find(|text| !text.is_empty())
}

struct RuleScan {
    start: usize,
    end: usize,
    priority: Option<u64>,
    own_sqref: Option<String>,
    attr_sqref: Option<String>,
}

enum SqrefPlace {
    Entry,
    Rule,
}

fn sqref_attribute(scopes: &Scopes, event: &quick_xml::events::BytesStart<'_>) -> Option<String> {
    attr(scopes, event, "sqref").map(|value| one_line(value.trim().to_owned()))
}

fn extended_rule_priority(
    scopes: &Scopes,
    event: &quick_xml::events::BytesStart<'_>,
) -> Option<u64> {
    attr(scopes, event, "priority").and_then(|value| parse_priority(&value))
}

fn ext_kind(family: Family) -> ExtKind {
    match family.kind {
        FamilyKind::Conditional => ExtKind::Conditional,
        FamilyKind::Validation => ExtKind::Validation,
    }
}

fn emit_rule(
    sheet: &str,
    scan: &RuleScan,
    sqref: &str,
    bindings: &RuleNamespaces,
    index: &mut usize,
    visit: &mut impl FnMut(&str, &str, Option<u64>, usize, &RuleNamespaces) -> Result<bool, Failure>,
) -> Result<bool, Failure> {
    let raw = &sheet[scan.start..scan.end];
    let keep = visit(raw, sqref, scan.priority, *index, bindings)?;
    *index = index.saturating_add(1);
    Ok(keep)
}

/// The rule bindings of the current scope, rebuilt only when the declarations in scope change.
fn scoped_bindings<'a>(
    scopes: &Scopes,
    root_prefix: &str,
    cache: &'a mut Option<(u64, RuleNamespaces)>,
) -> &'a RuleNamespaces {
    if cache
        .as_ref()
        .is_none_or(|(version, _)| *version != scopes.version())
    {
        *cache = Some((
            scopes.version(),
            RuleNamespaces::new(root_prefix, &[scopes.bindings()]),
        ));
    }
    &cache.as_ref().expect("a rule binding is cached above").1
}

/// The range an extended rule resolves to: its own range, the entry's inherited child and
/// attribute ranges (when any), and the nearest enclosing container's stated range.
fn ext_rule_sqref(
    scan: &RuleScan,
    inherited: [Option<&str>; 2],
    container_sqrefs: &[Option<String>],
) -> String {
    let container_sqref =
        nearest_stated_sqref(container_sqrefs.iter().map(Option::as_deref)).map(canonical_sqref);
    resolve_sqref(&[
        scan.own_sqref.as_deref(),
        inherited[0],
        inherited[1],
        container_sqref.as_deref(),
    ])
}

/// Visit each extended rule of `family` in the sheet's document order, as the shared [`ExtWalk`]
/// sees them: the first main-namespace `extLst`'s direct `ext` children, each `ext`'s direct
/// container, its direct entries or rules, and each rule's direct range child.
#[expect(
    clippy::too_many_lines,
    reason = "the extended rules are read in one streaming walk"
)]
fn parse_ext_with(
    sheet: &str,
    ext: Option<(usize, usize)>,
    family: Family,
    root_prefix: &str,
    part: &str,
    mut visit: impl FnMut(&str, &str, Option<u64>, usize, &RuleNamespaces) -> Result<bool, Failure>,
) -> Result<(), Failure> {
    let Some((ext_start, ext_end)) = ext else {
        return Ok(());
    };
    let kind = ext_kind(family);
    let mut wrappers = String::new();
    let layers = xml::namespace_layers_at(sheet, ext_start).map_err(|_| part_too_deep(part))?;
    for (depth, layer) in layers.iter().enumerate() {
        let declarations: String = layer
            .iter()
            .map(|(prefix, uri)| {
                if prefix.is_empty() {
                    format!(" xmlns=\"{}\"", xml::xml_escape(uri))
                } else {
                    format!(" xmlns:{prefix}=\"{}\"", xml::xml_escape(uri))
                }
            })
            .collect();
        let _ = write!(wrappers, "<scope{depth}{declarations}>");
    }
    let prefix_len = wrappers.len();
    let slice = &sheet[ext_start..ext_end];
    let wrapped = format!("{wrappers}{slice}");
    let absolute = |position: usize| ext_start.saturating_add(position.saturating_sub(prefix_len));
    let mut reader = quick_xml::Reader::from_reader(wrapped.as_bytes());
    let mut buffer = Vec::new();
    let mut scopes = Scopes::new();
    let mut walk = ExtWalk::default();
    let mut index = 0usize;
    let mut container_sqrefs: Vec<Option<String>> = Vec::new();
    let mut entry: Option<(Option<String>, Option<String>, Vec<RuleScan>)> = None;
    let mut current_rule: Option<RuleScan> = None;
    let mut sqref_target: Option<SqrefPlace> = None;
    let mut sqref_buf = String::new();
    let mut previous = 0usize;
    let mut stop = false;
    let mut bindings_cache: Option<(u64, RuleNamespaces)> = None;
    loop {
        let before = previous;
        let event = match step(&mut reader, &mut buffer) {
            Step::Event(event) => event,
            Step::LostChunk => {
                previous = reader_position(&reader);
                buffer.clear();
                continue;
            }
            Step::Cut | Step::Malformed(_) => {
                return Err(rule_malformed("extLst"));
            }
        };
        let after = reader_position(&reader);
        previous = after;
        if matches!(event, Event::Eof) {
            break;
        }
        if let Err(fault) = scopes.advance(&event) {
            return Err(match fault {
                Fault::TooDeep => part_too_deep(part),
                Fault::Malformed(_) => rule_malformed("extLst"),
            });
        }
        match &event {
            Event::Start(element) | Event::Empty(element) => {
                let empty = matches!(event, Event::Empty(_));
                let local = element.local_name();
                let local = local.as_ref();
                let role = walk.enter(
                    writer_namespace_uri(&scopes, element.name().as_ref(), root_prefix),
                    local,
                    empty,
                );
                match role {
                    Some(ExtRole::Container(container)) if container == kind && !empty => {
                        container_sqrefs.push(sqref_attribute(&scopes, element));
                    }
                    Some(ExtRole::Entry) if !empty => {
                        entry = Some((sqref_attribute(&scopes, element), None, Vec::new()));
                    }
                    Some(ExtRole::Rule(rule_kind)) if rule_kind == kind => {
                        let scan = RuleScan {
                            start: absolute(tag_start(&wrapped, before, after)),
                            end: absolute(after),
                            priority: extended_rule_priority(&scopes, element),
                            own_sqref: None,
                            attr_sqref: (kind == ExtKind::Validation)
                                .then(|| sqref_attribute(&scopes, element))
                                .flatten(),
                        };
                        if empty {
                            if kind == ExtKind::Conditional {
                                if let Some(entry) = entry.as_mut() {
                                    entry.2.push(scan);
                                }
                            } else {
                                let sqref = ext_rule_sqref(
                                    &scan,
                                    [None, scan.attr_sqref.as_deref()],
                                    &container_sqrefs,
                                );
                                let bindings =
                                    scoped_bindings(&scopes, root_prefix, &mut bindings_cache);
                                if !emit_rule(
                                    sheet, &scan, &sqref, bindings, &mut index, &mut visit,
                                )? {
                                    stop = true;
                                }
                            }
                        } else {
                            current_rule = Some(scan);
                        }
                    }
                    Some(ExtRole::EntrySqref) if !empty => {
                        sqref_buf.clear();
                        sqref_target = Some(SqrefPlace::Entry);
                    }
                    Some(ExtRole::RuleSqref) if !empty => {
                        sqref_buf.clear();
                        sqref_target = Some(SqrefPlace::Rule);
                    }
                    _ => {}
                }
            }
            Event::End(_) => match walk.leave() {
                Some(ExtRole::Container(container)) if container == kind => {
                    container_sqrefs.pop();
                }
                Some(ExtRole::EntrySqref) => {
                    let value = one_line(sqref_buf.trim().to_owned());
                    sqref_buf.clear();
                    sqref_target = None;
                    if !value.is_empty()
                        && let Some(entry) = entry.as_mut()
                        && entry.1.is_none()
                    {
                        entry.1 = Some(value);
                    }
                }
                Some(ExtRole::RuleSqref) => {
                    let value = one_line(sqref_buf.trim().to_owned());
                    sqref_buf.clear();
                    sqref_target = None;
                    if !value.is_empty()
                        && let Some(rule) = current_rule.as_mut()
                        && rule.own_sqref.is_none()
                    {
                        rule.own_sqref = Some(value);
                    }
                }
                Some(ExtRole::Rule(rule_kind)) if rule_kind == kind => {
                    if let Some(mut scan) = current_rule.take() {
                        scan.end = absolute(after);
                        if kind == ExtKind::Conditional {
                            if let Some(entry) = entry.as_mut() {
                                entry.2.push(scan);
                            }
                        } else {
                            let sqref = ext_rule_sqref(
                                &scan,
                                [None, scan.attr_sqref.as_deref()],
                                &container_sqrefs,
                            );
                            let bindings =
                                scoped_bindings(&scopes, root_prefix, &mut bindings_cache);
                            if !emit_rule(sheet, &scan, &sqref, bindings, &mut index, &mut visit)? {
                                stop = true;
                            }
                        }
                    }
                }
                Some(ExtRole::Entry) => {
                    if let Some((attr, child, rules)) = entry.take() {
                        let bindings = scoped_bindings(&scopes, root_prefix, &mut bindings_cache);
                        for scan in rules {
                            let inherited = [child.as_deref(), attr.as_deref()];
                            let sqref = ext_rule_sqref(&scan, inherited, &container_sqrefs);
                            if !emit_rule(sheet, &scan, &sqref, bindings, &mut index, &mut visit)? {
                                stop = true;
                                break;
                            }
                        }
                    }
                }
                _ => {}
            },
            Event::Text(text) => {
                if sqref_target.is_some() {
                    sqref_buf.push_str(&text.xml10_content());
                }
            }
            Event::GeneralRef(reference) if sqref_target.is_some() => {
                append_entity(&mut sqref_buf, reference);
            }
            _ => {}
        }
        buffer.clear();
        if stop {
            break;
        }
    }
    if !stop && (current_rule.is_some() || entry.is_some() || sqref_target.is_some()) {
        return Err(rule_malformed("extLst"));
    }
    Ok(())
}

type RuleKey = RuleFingerprint;

struct Collected {
    rules: Vec<Rule>,
    dropped: BTreeSet<usize>,
    deduplicated: bool,
    entries: usize,
    over_bound: bool,
}

fn rule_key_raw(
    raw: &str,
    sqref: &str,
    is_ext: bool,
    family: Family,
    bindings: &RuleNamespaces,
) -> Result<RuleKey, Failure> {
    match family.kind {
        FamilyKind::Conditional => Ok(CfRule::parse(raw, is_ext, sqref, bindings)?.fingerprint()),
        FamilyKind::Validation => Ok(ValidationRule::parse(raw, sqref, bindings)?.fingerprint()),
    }
}

enum Section {
    Base {
        start: usize,
        end: usize,
        scope: xml::ScopeChain,
    },
    Ext,
}

fn family_locals(family: Family) -> [&'static str; 6] {
    let shape = family.shape;
    [
        shape.base_local,
        shape.rule_local,
        shape.container_local,
        "ext",
        "extLst",
        "sqref",
    ]
}

/// One base container block: a family grouping rules by range gives each rule its nearest
/// enclosing container's stated range, and the block is walked once so nested containers are read
/// once rather than rescanning each enclosing block.
#[expect(
    clippy::too_many_lines,
    reason = "the base container block is streamed once with its container stack"
)]
fn collect_base_block(
    block: &str,
    outer: &xml::ScopeChain,
    shape: Shape,
    root_prefix: &str,
    part: &str,
    visit: &mut impl FnMut(&str, Option<&str>, &RuleNamespaces) -> Result<(), Failure>,
) -> Result<(), Failure> {
    struct Frame {
        depth: usize,
        sqref: Option<String>,
        bindings: RuleNamespaces,
    }
    struct Capture {
        start: usize,
        depth: usize,
        sqref: Option<String>,
        bindings: RuleNamespaces,
    }
    let mut walk = xml::ScopeWalk::of_chain(outer).map_err(|_| part_too_deep(part))?;
    let mut reader = quick_xml::Reader::from_reader(block.as_bytes());
    let mut buffer = Vec::new();
    let mut frames: Vec<Frame> = Vec::new();
    let mut capture: Option<Capture> = None;
    let mut depth = 0usize;
    let mut previous = 0usize;
    loop {
        let before = previous;
        let event = match step(&mut reader, &mut buffer) {
            Step::Event(event) => event,
            Step::LostChunk => {
                previous = reader_position(&reader);
                buffer.clear();
                continue;
            }
            Step::Cut | Step::Malformed(_) => return Err(rule_malformed(shape.base_local)),
        };
        let after = reader_position(&reader);
        previous = after;
        if matches!(event, Event::Eof) {
            break;
        }
        match &event {
            Event::Start(element) => {
                let open_start = tag_start(block, before, after);
                let open = &block[open_start..after];
                walk.enter(xml::namespace_layer(open))
                    .map_err(|_| part_too_deep(part))?;
                let local = element.local_name();
                let local = local.as_ref();
                let main = walk.matches(element.name().as_ref(), "spreadsheetml", root_prefix);
                if frames.is_empty()
                    && capture.is_none()
                    && depth == 0
                    && main
                    && local == shape.base_local
                {
                    let sqref = shape
                        .grouped_base
                        .then(|| xml::x_string_attribute(open, "sqref"))
                        .flatten()
                        .filter(|range| !range.trim().is_empty());
                    let bindings = scoped_rule_bindings(root_prefix, &walk);
                    frames.push(Frame {
                        depth: 0,
                        sqref,
                        bindings,
                    });
                    depth = 1;
                    continue;
                }
                let parent_direct = capture.is_none()
                    && frames
                        .last()
                        .is_some_and(|frame| frame.depth.saturating_add(1) == depth);
                if parent_direct && main && shape.grouped_base && local == shape.base_local {
                    let parent = frames.last().expect("a direct child has a container frame");
                    let sqref = xml::x_string_attribute(open, "sqref")
                        .filter(|range| !range.trim().is_empty())
                        .or_else(|| parent.sqref.clone());
                    let bindings = scoped_rule_bindings(root_prefix, &walk);
                    frames.push(Frame {
                        depth,
                        sqref,
                        bindings,
                    });
                    depth = depth.saturating_add(1);
                    continue;
                }
                if parent_direct && main && local == shape.rule_local {
                    let frame = frames.last().expect("a direct child has a container frame");
                    let sqref = shape.grouped_base.then(|| frame.sqref.clone()).flatten();
                    capture = Some(Capture {
                        start: open_start,
                        depth,
                        sqref,
                        bindings: frame.bindings.clone(),
                    });
                    depth = depth.saturating_add(1);
                    continue;
                }
                depth = depth.saturating_add(1);
            }
            Event::Empty(element) => {
                let open_start = tag_start(block, before, after);
                let open = &block[open_start..after];
                walk.enter(xml::namespace_layer(open))
                    .map_err(|_| part_too_deep(part))?;
                let local = element.local_name();
                let local = local.as_ref();
                let main = walk.matches(element.name().as_ref(), "spreadsheetml", root_prefix);
                let parent_direct = capture.is_none()
                    && frames
                        .last()
                        .is_some_and(|frame| frame.depth.saturating_add(1) == depth);
                walk.leave();
                if parent_direct && main && local == shape.rule_local {
                    let frame = frames.last().expect("a direct child has a container frame");
                    let sqref = shape.grouped_base.then(|| frame.sqref.clone()).flatten();
                    visit(&block[open_start..after], sqref.as_deref(), &frame.bindings)?;
                }
            }
            Event::End(_) => {
                walk.leave();
                depth = depth.saturating_sub(1);
                if let Some(cap) = capture.as_ref()
                    && cap.depth == depth
                {
                    let cap = capture.take().expect("a capture is open");
                    visit(
                        &block[cap.start..after],
                        cap.sqref.as_deref(),
                        &cap.bindings,
                    )?;
                } else if frames.last().is_some_and(|frame| frame.depth == depth) {
                    frames.pop();
                }
            }
            _ => {}
        }
    }
    if capture.is_some() || !frames.is_empty() {
        return Err(rule_malformed(shape.base_local));
    }
    Ok(())
}

/// The rule bindings in scope through `walk`.
fn scoped_rule_bindings(root_prefix: &str, walk: &xml::ScopeWalk) -> RuleNamespaces {
    let slices: Vec<&[(String, String)]> = walk.layers().iter().map(Vec::as_slice).collect();
    RuleNamespaces::from_slices(root_prefix, &slices)
}

/// The loaded rules in document order with duplicate copies dropped, with the entry count and
/// whether the sheet states more rules than one sheet may hold.
#[expect(
    clippy::too_many_lines,
    reason = "the sheet's base and extended rules are collected in document order in one pass"
)]
fn collect(
    sheet: &str,
    family: Family,
    root_prefix: &str,
    part: &str,
    walk: &mut Walk,
) -> Result<Option<Collected>, Failure> {
    let max = family.max();
    let shape = family.shape;
    let mut ledger = RuleLedger::new(max);
    let mut dropped = BTreeSet::new();
    let mut deduplicated = false;
    let mut entries = 0usize;
    let mut over_bound = false;
    if !walk.claim(sheet) {
        return Ok(None);
    }
    if xml::nests_too_deep(sheet) {
        return Err(part_too_deep(part));
    }
    let ext = ext_lst_span(sheet, part)?;
    let ext_start = ext.map(|(start, _)| start);
    if !walk.claim(sheet) {
        return Ok(None);
    }
    let spans = base_spans(sheet, shape.base_local, root_prefix, ext);
    let starts: Vec<usize> = spans.iter().map(|(start, _)| *start).collect();
    if !starts.is_empty() && !walk.claim(sheet) {
        return Ok(None);
    }
    let scopes =
        xml::namespace_scopes_at_starts(sheet, &starts).map_err(|_| part_too_deep(part))?;
    let mut sections: Vec<(usize, Section)> = spans
        .into_iter()
        .zip(scopes)
        .map(|((start, end), scope)| (start, Section::Base { start, end, scope }))
        .collect();
    if let Some(start) = ext_start {
        sections.push((start, Section::Ext));
    }
    sections.sort_by_key(|(position, _)| *position);
    for (_, section) in sections {
        match section {
            Section::Base { start, end, scope } => {
                let block = &sheet[start..end];
                if !walk.claim(block) {
                    return Ok(None);
                }
                collect_base_block(
                    block,
                    &scope,
                    shape,
                    root_prefix,
                    part,
                    &mut |raw, block_sqref, bindings| {
                        let open = xml::open_of_local(raw, shape.rule_local);
                        let raw_sqref = if shape.grouped_base {
                            block_sqref.map(str::to_owned)
                        } else {
                            xml::x_string_attribute(open, "sqref")
                        };
                        let sqref = resolve_sqref(&[raw_sqref.as_deref()]);
                        if sqref.is_empty() {
                            return Ok(());
                        }
                        entries = entries.saturating_add(1);
                        if over_bound {
                            return Ok(());
                        }
                        let priority = rule_priority(family, open);
                        let key = rule_key_raw(raw, &sqref, false, family, bindings)?;
                        match ledger.push_base_with(key, || {
                            Rule::new(&sqref, raw, priority, Origin::Base, key, bindings.clone())
                        }) {
                            BaseAdmission::Replaced(previous) => {
                                if let Origin::Extended(index) = previous.origin {
                                    dropped.insert(index);
                                }
                            }
                            BaseAdmission::Duplicate => deduplicated = true,
                            BaseAdmission::Kept => {}
                            BaseAdmission::LeftOut => over_bound = true,
                        }
                        Ok(())
                    },
                )?;
            }
            Section::Ext => {
                if let Some((start, end)) = ext
                    && (!walk.claim(&sheet[..start]) || !walk.claim(&sheet[start..end]))
                {
                    return Ok(None);
                }
                parse_ext_with(
                    sheet,
                    ext,
                    family,
                    root_prefix,
                    part,
                    |raw, sqref, priority, index, bindings| {
                        let sqref = canonical_sqref(sqref);
                        if sqref.is_empty() {
                            dropped.insert(index);
                            return Ok(true);
                        }
                        entries = entries.saturating_add(1);
                        if over_bound {
                            return Ok(true);
                        }
                        let key = rule_key_raw(raw, &sqref, true, family, bindings)?;
                        match ledger.push_extended_with(key, || {
                            Rule::new(
                                &sqref,
                                raw,
                                priority,
                                Origin::Extended(index),
                                key,
                                bindings.clone(),
                            )
                        }) {
                            ExtAdmission::Kept => {}
                            ExtAdmission::Duplicate => {
                                dropped.insert(index);
                            }
                            ExtAdmission::LeftOut => over_bound = true,
                        }
                        Ok(true)
                    },
                )?;
            }
        }
    }
    Ok(Some(Collected {
        rules: ledger.kept,
        dropped,
        deduplicated,
        entries,
        over_bound,
    }))
}

/// The loaded rules in canonical order with extended copies dropped.
fn load_with(
    sheet: &str,
    family: Family,
    root_prefix: &str,
    part: &str,
    walk: &mut Walk,
) -> Result<(Vec<Rule>, BTreeSet<usize>), Failure> {
    xml::ensure_locals_closed(sheet, &family_locals(family), "the sheet part")?;
    let max = family.max();
    let Some(collected) = collect(sheet, family, root_prefix, part, walk)? else {
        return Err(walk.failure());
    };
    if collected.over_bound {
        return Err(limit_failure(family, collected.entries, max));
    }
    Ok((collected.rules, collected.dropped))
}

/// The rules in the sheet's document order with duplicate copies dropped, alongside the extended
/// indices of the dropped copies.
fn settle(rules: Vec<Rule>) -> (Vec<Rule>, BTreeSet<usize>) {
    let mut ledger = RuleLedger::new(usize::MAX);
    let mut dropped = BTreeSet::new();
    for rule in rules {
        let origin = rule.origin;
        let key = rule.key;
        if matches!(origin, Origin::Base) {
            if let BaseAdmission::Replaced(previous) = ledger.push_base_with(key, || rule)
                && let Origin::Extended(index) = previous.origin
            {
                dropped.insert(index);
            }
        } else if matches!(
            ledger.push_extended_with(key, || rule),
            ExtAdmission::Duplicate
        ) && let Origin::Extended(index) = origin
        {
            dropped.insert(index);
        }
    }
    (ledger.kept, dropped)
}

fn priority_order(rules: &[Rule]) -> Vec<usize> {
    let mut previous = 0u64;
    let mut keys = Vec::with_capacity(rules.len());
    for (index, rule) in rules.iter().enumerate() {
        let effective = match rule.priority {
            Some(priority) => {
                previous = priority;
                priority
            }
            None => previous,
        };
        let extended = u8::from(!matches!(rule.origin, Origin::Base));
        keys.push((effective, extended, index));
    }
    keys.sort_unstable();
    keys.into_iter().map(|(_, _, index)| index).collect()
}

fn priorities_are_normalized(rules: &[Rule]) -> bool {
    priority_order(rules)
        .into_iter()
        .enumerate()
        .all(|(rank, index)| {
            let expected = u64::try_from(rank.saturating_add(1)).unwrap_or(u64::MAX);
            rules[index].priority == Some(expected)
        })
}

fn renumber(rules: &mut [Rule]) {
    for (rank, index) in priority_order(rules).into_iter().enumerate() {
        rules[index].priority = Some(u64::try_from(rank.saturating_add(1)).unwrap_or(u64::MAX));
    }
}

fn limit_failure(family: Family, count: usize, max: usize) -> Failure {
    Failure::usage(vocabulary().marks.format(
        family.limit_mark(),
        &[("count", &count.to_string()), ("max", &max.to_string())],
    ))
}

fn position_refusal(family: Family, position: &str, target: &str, count: usize) -> Failure {
    Failure::usage(vocabulary().marks.format(
        family.position_mark(),
        &[
            (family.position_key(), position),
            ("range", target),
            ("count", &count.to_string()),
        ],
    ))
}

/// The caller's 1-based position key, refused as a shape when absent or not a positive whole number.
fn position(family: Family, edit: &Value) -> Result<(u64, String), Failure> {
    let key = family.position_key();
    let value = edit.get(key).filter(|value| !value.is_null());
    let Some(number) = positive_integer(value) else {
        return Err(Failure::usage(vocabulary().marks.format(
            "edit_number_minimum",
            &[("what", key), ("value", &stringified(value))],
        )));
    };
    Ok((number, interpolated(value)))
}

fn operator_refusal(mark_key: &str, value: Option<&Value>, operators: &[String]) -> Failure {
    listed_refusal(mark_key, "operators", "operator", operators, value)
}

/// A refusal naming a set of allowed words under `list_key` and the caller's value under
/// `value_key`.
pub(super) fn listed_refusal(
    mark_key: &str,
    list_key: &str,
    value_key: &str,
    allowed: &[String],
    value: Option<&Value>,
) -> Failure {
    let marks = &vocabulary().marks;
    let listed = xml::listed(allowed, "or");
    Failure::usage(marks.format(
        mark_key,
        &[(list_key, &listed), (value_key, &stringified(value))],
    ))
}

fn criteria_refusal(mark_key: &str, subject_key: &str, subject: &str, needs: &str) -> Failure {
    Failure::usage(
        vocabulary()
            .marks
            .format(mark_key, &[(subject_key, subject), ("needs", needs)]),
    )
}

fn phrase_refusal(mark_key: &str, subject_key: &str, subject: &str, phrase_key: &str) -> Failure {
    criteria_refusal(mark_key, subject_key, subject, xlsx_phrase(phrase_key))
}

fn bool_phrase_refusal(mark_key: &str, subject_key: &str, subject: &str, name: &str) -> Failure {
    let needs = vocabulary()
        .marks
        .format("xlsx_phrase_bool", &[("name", name)]);
    criteria_refusal(mark_key, subject_key, subject, &needs)
}

/// The keys one family's named kind adds to its common keys.
fn kind_extra_keys(
    table: &'static [(&'static str, &'static [&'static str])],
    name: &str,
    fallback: Option<&str>,
) -> &'static [&'static str] {
    table
        .iter()
        .find(|(key, _)| *key == name)
        .or_else(|| fallback.and_then(|name| table.iter().find(|(key, _)| *key == name)))
        .map_or(&[], |(_, keys)| keys)
}

/// Every key an edit of one named kind may state.
pub(super) fn allowed_keys(
    common: &[&'static str],
    table: &'static [(&'static str, &'static [&'static str])],
    name: &str,
    fallback: Option<&str>,
) -> Vec<&'static str> {
    common
        .iter()
        .chain(kind_extra_keys(table, name, fallback))
        .copied()
        .collect()
}

/// Every key any edit of the family may state.
pub(super) fn all_keys(
    common: &[&'static str],
    table: &'static [(&'static str, &'static [&'static str])],
) -> Vec<&'static str> {
    let mut keys = common.to_vec();
    for (_, extra) in table {
        for key in *extra {
            if !keys.contains(key) {
                keys.push(key);
            }
        }
    }
    keys
}

// ── extended and base rewriting ──────────────────────────────────────────────────────────────

struct ExtCourse<'a> {
    shape: Shape,
    root_prefix: &'a str,
    dropped: &'a BTreeSet<usize>,
    replacements: &'a HashMap<usize, &'a str>,
    priorities: &'a HashMap<usize, u64>,
    sqrefs: &'a HashMap<usize, &'a str>,
    container_range: String,
    scopes: Vec<Vec<(String, String)>>,
    cached_bindings: Option<RuleNamespaces>,
    next: usize,
    changed: bool,
    work: u64,
}

impl ExtCourse<'_> {
    fn push_scope(&mut self, element: &str, local: &str) {
        let open = xml::open_of_local(element, local);
        let layer = xml::namespace_layer(open);
        if !layer.is_empty() {
            self.cached_bindings = None;
        }
        self.scopes.push(layer);
    }

    fn pop_scope(&mut self) {
        if self.scopes.pop().is_some_and(|layer| !layer.is_empty()) {
            self.cached_bindings = None;
        }
    }

    fn bindings(&mut self) -> &RuleNamespaces {
        if self.cached_bindings.is_none() {
            self.cached_bindings = Some(RuleNamespaces::new(self.root_prefix, &self.scopes));
        }
        self.cached_bindings
            .as_ref()
            .expect("a binding is cached above")
    }

    fn own_sqref(&self, rule: &str) -> Option<String> {
        let rule_local = self.shape.rule_local;
        let child = first_sqref_child(rule, rule_local, &self.scopes, self.root_prefix);
        let range = if self.shape.entry_local.is_some() {
            resolve_sqref(&[child.as_deref()])
        } else {
            let open = xml::open_of_local(rule, rule_local);
            let attr = xml::x_string_attribute(open, "sqref");
            resolve_sqref(&[child.as_deref(), attr.as_deref()])
        };
        (!range.is_empty()).then_some(range)
    }

    fn rule_text(&mut self, rule: &str, entry_range: &str) -> (Option<String>, Option<String>) {
        self.work = self.work.saturating_add(work_units(rule));
        let index = self.next;
        self.next = self.next.saturating_add(1);
        if self.dropped.contains(&index) {
            self.changed = true;
            return (None, None);
        }
        let mut bindings: Option<RuleNamespaces> = None;
        let replacement = self.replacements.get(&index).map(|raw| {
            let current = self.bindings().clone();
            let qualified = qualify_raw(raw, &current);
            bindings = Some(current);
            qualified
        });
        let replaced = replacement.as_deref().is_some_and(|raw| raw != rule);
        let mut updated = replacement.unwrap_or_else(|| rule.to_string());
        if let Some(priority) = self.priorities.get(&index) {
            updated =
                xml::set_local_attribute(&updated, "priority", "", Some(&priority.to_string()));
        }
        if let Some(range) = self.sqrefs.get(&index)
            && self
                .own_sqref(&updated)
                .unwrap_or_else(|| canonical_sqref(entry_range))
                != canonical_sqref(range)
        {
            let mut child = false;
            self.work = self.work.saturating_add(work_units(&updated));
            updated = xml::map_children_in_scope(
                &updated,
                self.shape.rule_local,
                "sqref",
                &self.scopes,
                "xm",
                self.root_prefix,
                &mut |text| {
                    child = true;
                    Some(rewrite_sqref_child(text, range))
                },
            );
            if !child && self.shape.entry_local.is_none() {
                updated = xml::set_xml_attribute(
                    &updated,
                    "sqref",
                    Some(&escaped_x_string_attribute(range)),
                );
            }
        }
        if replaced {
            let bindings = bindings
                .as_ref()
                .expect("a replaced rule states the bindings its replacement was built under");
            let x14_prefix = bindings.x14_prefix();
            let x14_uri = x14_uri();
            if element_uses_prefix(&updated, x14_prefix)
                && !prefix_in_scope(&self.scopes, x14_prefix, x14_uri)
            {
                updated = ensure_xmlns(&updated, x14_prefix, x14_uri);
            }
            let xm_prefix = bindings.xm_prefix();
            let uri = xm_uri();
            if element_uses_prefix(&updated, xm_prefix)
                && !prefix_in_scope(&self.scopes, xm_prefix, uri)
            {
                updated = ensure_xmlns(&updated, xm_prefix, uri);
            }
        }
        let sqref = if let Some(range) = self.sqrefs.get(&index) {
            (*range).to_string()
        } else {
            self.own_sqref(&updated)
                .unwrap_or_else(|| canonical_sqref(entry_range))
        };
        if updated != rule {
            self.changed = true;
        }
        (Some(updated), Some(sqref))
    }

    fn rule(&mut self, rule: &str) -> Option<String> {
        let entry_range = self.container_range.clone();
        self.rule_text(rule, &entry_range).0
    }

    fn entry(&mut self, entry: &str) -> Option<String> {
        let Some(entry_local) = self.shape.entry_local else {
            return Some(entry.to_string());
        };
        self.work = self.work.saturating_add(work_units(entry));
        let entry_range = self.entry_range(entry, entry_local);
        let mut kept: Vec<(String, Option<String>, bool)> = Vec::new();
        let mut had = 0usize;
        let outer = self.scopes.clone();
        self.push_scope(entry, entry_local);
        let root_prefix = self.root_prefix.to_string();
        let rule_local = self.shape.rule_local;
        let update = xml::map_children_in_scope(
            entry,
            entry_local,
            rule_local,
            &outer,
            "x14",
            &root_prefix,
            &mut |rule| {
                had = had.saturating_add(1);
                let (next, sqref) = self.rule_text(rule, &entry_range);
                if let Some(next) = next {
                    let own = self.own_sqref(&next).is_some();
                    kept.push((next.clone(), sqref, own));
                    Some(next)
                } else {
                    None
                }
            },
        );
        if had > 0 && kept.is_empty() {
            self.pop_scope();
            self.changed = true;
            return None;
        }
        if kept.is_empty() {
            self.pop_scope();
            if update != entry {
                self.changed = true;
            }
            return Some(update);
        }
        let ranges = entry_ranges(&kept);
        let updated = if ranges.len() > 1 {
            self.split_entry(entry, entry_local, &kept, &ranges)
        } else {
            self.single_entry(&update, entry_local, &kept, ranges.first(), &outer)
        };
        self.pop_scope();
        if updated != entry {
            self.changed = true;
        }
        Some(updated)
    }

    fn entry_range(&self, entry: &str, entry_local: &str) -> String {
        let own_range = first_sqref_child(entry, entry_local, &self.scopes, self.root_prefix);
        let attr_range = xml::x_string_attribute(xml::open_of_local(entry, entry_local), "sqref");
        resolve_sqref(&[
            own_range.as_deref(),
            attr_range.as_deref(),
            Some(self.container_range.as_str()),
        ])
    }

    fn split_entry(
        &mut self,
        entry: &str,
        entry_local: &str,
        kept: &[(String, Option<String>, bool)],
        ranges: &[String],
    ) -> String {
        let open = xml::set_xml_attribute(xml::open_of_local(entry, entry_local), "sqref", None);
        let xm_prefix = self.bindings().xm_prefix().to_string();
        let open = ensure_xmlns(&open, &xm_prefix, xm_uri());
        let opened =
            xml::first_tag_name(&open).map_or_else(|| entry_local.to_string(), str::to_owned);
        let mut out = String::new();
        let root_prefix = self.root_prefix.to_string();
        for (position, range) in ranges.iter().enumerate() {
            let mut body = String::new();
            for (rule, sqref, _) in kept {
                let rule_range = sqref.as_deref().unwrap_or_default();
                if rule_range == range || (position == 0 && rule_range.is_empty()) {
                    body.push_str(&strip_rule_sqref(
                        rule,
                        self.shape.rule_local,
                        &self.scopes,
                        &root_prefix,
                    ));
                }
            }
            let _ = write!(
                out,
                "{open}{body}{}</{opened}>",
                xm_sqref_element(range, &xm_prefix)
            );
        }
        out
    }

    fn single_entry(
        &mut self,
        update: &str,
        entry_local: &str,
        kept: &[(String, Option<String>, bool)],
        range: Option<&String>,
        outer: &[Vec<(String, String)>],
    ) -> String {
        self.work = self.work.saturating_add(work_units(update));
        if kept.iter().all(|(_, _, own)| *own) {
            return without_entry_sqref(update, entry_local, outer, self.root_prefix);
        }
        let xm_prefix = self.bindings().xm_prefix().to_string();
        let root_prefix = self.root_prefix.to_string();
        let rule_local = self.shape.rule_local;
        let cleaned = xml::map_children_in_scope(
            update,
            entry_local,
            rule_local,
            outer,
            "x14",
            &root_prefix,
            &mut |rule| {
                Some(strip_rule_sqref(
                    rule,
                    rule_local,
                    &self.scopes,
                    &root_prefix,
                ))
            },
        );
        match range {
            Some(range) => entry_with_sqref(
                &cleaned,
                entry_local,
                range,
                &xm_prefix,
                outer,
                &root_prefix,
            ),
            None => cleaned,
        }
    }

    /// The extension list with every matching container rewritten through this course.
    fn rewrite(&mut self, ext_text: &str, outer: &[Vec<(String, String)>]) -> String {
        let container_local = self.shape.container_local;
        let root_prefix = self.root_prefix;
        xml::map_children_in_scope(
            ext_text,
            "extLst",
            "ext",
            outer,
            "spreadsheetml",
            root_prefix,
            &mut |ext| {
                let mut removed = false;
                let layers = self.scopes.clone();
                self.push_scope(ext, "ext");
                let update = xml::map_children_in_scope(
                    ext,
                    "ext",
                    container_local,
                    &layers,
                    "x14",
                    root_prefix,
                    &mut |container| {
                        let next = self.container(container);
                        if next.is_none() {
                            removed = true;
                        }
                        next
                    },
                );
                self.pop_scope();
                if removed && xml::body_is_empty(&update, "ext") {
                    self.changed = true;
                    None
                } else {
                    Some(update)
                }
            },
        )
    }

    fn container(&mut self, container: &str) -> Option<String> {
        self.work = self.work.saturating_add(work_units(container));
        let entry_local = self.shape.entry_local;
        let child_local = entry_local.unwrap_or(self.shape.rule_local);
        let container_local = self.shape.container_local;
        let nested_containers = entry_local.is_some();
        let container_open = xml::open_of_local(container, container_local);
        let previous_range = self.container_range.clone();
        if let Some(range) = xml::x_string_attribute(container_open, "sqref")
            && !range.trim().is_empty()
        {
            self.container_range = range;
        }
        let mut had = 0usize;
        let mut kept = 0usize;
        let outer = self.scopes.clone();
        self.push_scope(container, container_local);
        let spans = xml::child_element_spans_sharing_containers(
            container,
            container_local,
            child_local,
            nested_containers,
            &outer,
            "x14",
            self.root_prefix,
        );
        let update = xml::replace_children(container, container_local, &spans, &mut |child| {
            had = had.saturating_add(1);
            let local = xml::first_tag_name(child).map_or("", xml::local_of);
            let next = if nested_containers && local == container_local {
                self.container(child)
            } else if entry_local.is_some() {
                self.entry(child)
            } else {
                self.rule(child)
            };
            if next.is_some() {
                kept = kept.saturating_add(1);
            }
            next
        });
        self.pop_scope();
        self.container_range = previous_range;
        if had > 0 && kept == 0 {
            self.changed = true;
            None
        } else if had > 0 {
            let counted = xml::set_count_if_present(&update, container_local, kept);
            if counted != container {
                self.changed = true;
            }
            Some(counted)
        } else {
            Some(update)
        }
    }
}

fn entry_ranges(kept: &[(String, Option<String>, bool)]) -> Vec<String> {
    let mut ranges: Vec<String> = Vec::new();
    for (_, sqref, _) in kept {
        if let Some(sqref) = sqref
            && !sqref.is_empty()
            && !ranges.contains(sqref)
        {
            ranges.push(sqref.clone());
        }
    }
    ranges
}

fn strip_rule_sqref(
    rule: &str,
    rule_local: &str,
    outer_layers: &[Vec<(String, String)>],
    root_prefix: &str,
) -> String {
    xml::map_children_in_scope(
        rule,
        rule_local,
        "sqref",
        outer_layers,
        "xm",
        root_prefix,
        &mut |_| None,
    )
}

fn without_entry_sqref(
    entry: &str,
    entry_local: &str,
    outer_layers: &[Vec<(String, String)>],
    root_prefix: &str,
) -> String {
    let without_child = xml::map_children_in_scope(
        entry,
        entry_local,
        "sqref",
        outer_layers,
        "xm",
        root_prefix,
        &mut |_| None,
    );
    xml::set_xml_attribute(&without_child, "sqref", None)
}

/// The `<xm:sqref>` element a range list is written into.
fn xm_sqref_element(range: &str, prefix: &str) -> String {
    format!(
        "<{prefix}:sqref>{}</{prefix}:sqref>",
        escaped_x_string_attribute(range)
    )
}

/// `entry` with its direct `<sqref>` child rewritten to `range`, or the entry's `sqref` attribute
/// when it states that legacy spelling, or a new child when it states neither.
fn entry_with_sqref(
    entry: &str,
    entry_local: &str,
    range: &str,
    xm_prefix: &str,
    outer_layers: &[Vec<(String, String)>],
    root_prefix: &str,
) -> String {
    let mut found = false;
    let updated = xml::map_children_in_scope(
        entry,
        entry_local,
        "sqref",
        outer_layers,
        "xm",
        root_prefix,
        &mut |child| {
            found = true;
            Some(rewrite_sqref_child(child, range))
        },
    );
    if found {
        return updated;
    }
    if xml::attribute_value(xml::open_of_local(&updated, entry_local), "sqref").is_some() {
        return xml::set_xml_attribute(&updated, "sqref", Some(&escaped_x_string_attribute(range)));
    }
    let declared = ensure_xmlns(&updated, xm_prefix, xm_uri());
    xml::append_child_element(&declared, entry_local, &xm_sqref_element(range, xm_prefix))
        .unwrap_or(declared)
}

fn rewrite_ext(
    sheet: &str,
    family: Family,
    root_prefix: &str,
    part: &str,
    rules: &[Rule],
    dropped: &BTreeSet<usize>,
    walk: &mut Walk,
) -> Result<String, Failure> {
    if !walk.claim(sheet) {
        return Ok(sheet.to_string());
    }
    let Some((ext_start, ext_end)) = ext_lst_span(sheet, part)? else {
        return Ok(sheet.to_string());
    };
    let ext_text = &sheet[ext_start..ext_end];
    if !walk.claim(&sheet[..ext_start]) {
        return Ok(sheet.to_string());
    }
    let replacements: HashMap<usize, &str> = rules
        .iter()
        .filter_map(|rule| match rule.origin {
            Origin::Extended(index) => Some((index, rule.raw.as_str())),
            _ => None,
        })
        .collect();
    let sqrefs: HashMap<usize, &str> = rules
        .iter()
        .filter_map(|rule| match rule.origin {
            Origin::Extended(index) => Some((index, rule.sqref.as_str())),
            _ => None,
        })
        .collect();
    let priorities = extended_priorities(rules);
    let outer = xml::namespace_layers_at(sheet, ext_start).map_err(|_| part_too_deep(part))?;
    let mut scopes = outer.clone();
    scopes.push(xml::namespace_layer(xml::open_of_local(ext_text, "extLst")));
    let mut course = ExtCourse {
        shape: family.shape,
        root_prefix,
        dropped,
        replacements: &replacements,
        priorities: &priorities,
        sqrefs: &sqrefs,
        container_range: String::new(),
        scopes,
        cached_bindings: None,
        next: 0,
        changed: false,
        work: 0,
    };
    if !walk.claim(ext_text) {
        return Ok(sheet.to_string());
    }
    let rewritten = course.rewrite(ext_text, &outer);
    if !walk.claim_performed(course.work) {
        return Ok(sheet.to_string());
    }
    if !course.changed {
        return Ok(sheet.to_string());
    }
    let replacement = if xml::body_is_empty(&rewritten, "extLst") {
        String::new()
    } else {
        rewritten
    };
    Ok(format!(
        "{}{}{}",
        &sheet[..ext_start],
        replacement,
        &sheet[ext_end..]
    ))
}

/// The URI `prefix` resolves to in the rewritten rule: its own local binding, else the outer
/// scope's.
fn scoped_prefix_uri<'a>(
    bindings: &'a RuleNamespaces,
    local: &'a xml::Bindings,
    prefix: &str,
) -> Option<&'a str> {
    local.uri(prefix).or_else(|| bindings.namespace_uri(prefix))
}

/// Record the declaration `name` needs on the rule's root when its own layers do not declare its
/// prefix: the outer binding's URI, unless it is the sheet's own main spelling already declared by
/// the destination.
fn record_needed(
    name: &str,
    bindings: &RuleNamespaces,
    local: &xml::Bindings,
    needed: &mut Vec<(String, String)>,
) {
    let Some((prefix, _)) = name.rsplit_once(':') else {
        if local.uri("").is_none()
            && let Some(uri) = bindings.namespace_uri("")
            && !uri_in_namespace(uri, "spreadsheetml")
        {
            needed.push((String::new(), uri.to_string()));
        }
        return;
    };
    if local.uri(prefix).is_some() {
        return;
    }
    let Some(uri) = bindings.namespace_uri(prefix) else {
        return;
    };
    if uri_in_namespace(uri, "spreadsheetml") && prefix == bindings.main_prefix() {
        return;
    }
    needed.push((prefix.to_string(), uri.to_string()));
}

/// `name` as the sheet spells it under `bindings` and the rule's own `layers`: a spreadsheetml name
/// takes the sheet's prefix, an extended rule name its binding's prefix, and any other name keeps
/// its prefix with the declaration it needs recorded in `needed`. A prefix the rule's own layers
/// rebind is resolved locally, so a crafted local declaration keeps its names in their namespace.
fn normalize_rule_name(
    name: &str,
    bindings: &RuleNamespaces,
    local: &xml::Bindings,
    attribute: bool,
    needed: &mut Vec<(String, String)>,
) -> String {
    let (prefix, local_name) = match name.rsplit_once(':') {
        Some((prefix, local)) => (Some(prefix), local),
        None => (None, name),
    };
    if prefix.is_none() && attribute {
        return name.to_string();
    }
    let main = bindings.main_prefix();
    let default_main = || match local.uri("") {
        Some(uri) => uri_in_namespace(uri, "spreadsheetml"),
        None => bindings.namespace_uri("").map_or_else(
            || bindings.default_is_main(),
            |uri| uri_in_namespace(uri, "spreadsheetml"),
        ),
    };
    let Some(prefix) = prefix else {
        return if default_main() {
            if main.is_empty() || main_resolves(bindings, local, main) {
                bindings.qualified(local_name)
            } else {
                name.to_string()
            }
        } else {
            record_needed(name, bindings, local, needed);
            name.to_string()
        };
    };
    let Some(uri) = scoped_prefix_uri(bindings, local, prefix) else {
        return name.to_string();
    };
    if uri_in_namespace(uri, "spreadsheetml") {
        let safe = if attribute {
            if main.is_empty() {
                false
            } else {
                main_resolves(bindings, local, main)
            }
        } else if main.is_empty() {
            default_main()
        } else {
            main_resolves(bindings, local, main)
        };
        return if safe {
            if attribute {
                xml::qualified_local(main, local_name)
            } else {
                bindings.qualified(local_name)
            }
        } else {
            record_needed(name, bindings, local, needed);
            name.to_string()
        };
    }
    if let Some((target, _)) = bindings.extended_target(uri) {
        let key = if uri_in_namespace(uri, "x14") {
            "x14"
        } else {
            "xm"
        };
        let safe = scoped_prefix_uri(bindings, local, &target)
            .is_some_and(|known| uri_in_namespace(known, key));
        if safe {
            let output = xml::qualified_local(&target, local_name);
            record_needed(&output, bindings, local, needed);
            return output;
        }
    }
    record_needed(name, bindings, local, needed);
    name.to_string()
}

/// Whether the sheet's main prefix `main` resolves to the spreadsheetml namespace in the rule's
/// own bindings as well as the outer scope.
fn main_resolves(bindings: &RuleNamespaces, local: &xml::Bindings, main: &str) -> bool {
    scoped_prefix_uri(bindings, local, main)
        .is_some_and(|uri| uri_in_namespace(uri, "spreadsheetml"))
}

/// `raw` rewritten to the sheet's own spelling under `bindings`, with any declaration the rule
/// still needs declared on its own root when `available` (the destination's in-scope bindings) does
/// not already bind that prefix to the same URI.
fn normalize_base_rule(
    raw: &str,
    bindings: &RuleNamespaces,
    available: &HashMap<String, String>,
    part: &str,
) -> Result<String, Failure> {
    let max = vocabulary().limits.xml_element_depth_max;
    let mut local = xml::Bindings::default();
    let mut needed: Vec<(String, String)> = Vec::new();
    let mut too_deep = false;
    let rewritten = xml::map_tags(raw, &mut |tag| {
        if too_deep {
            return tag.to_string();
        }
        let closing = tag.starts_with("</");
        let empty = tag.ends_with("/>");
        if !closing {
            if local.depth() >= max {
                too_deep = true;
                return tag.to_string();
            }
            local.push(&xml::namespace_layer(tag));
        }
        let mapped = xml::map_tag_parts(tag, &mut |name, element| {
            normalize_rule_name(name, bindings, &local, !element, &mut needed)
        });
        if closing || empty {
            local.pop();
        }
        mapped
    });
    if too_deep {
        return Err(part_too_deep(part));
    }
    let Some(root) = xml::root_element(&rewritten) else {
        return Ok(rewritten);
    };
    let mut open_declared: HashMap<String, String> = HashMap::new();
    xml::for_each_attribute(root.edges.open, |name, raw| {
        let prefix = if name == "xmlns" {
            String::new()
        } else {
            let Some(prefix) = name.strip_prefix("xmlns:") else {
                return;
            };
            prefix.to_string()
        };
        open_declared.insert(prefix, raw.to_string());
    });
    let mut open = root.edges.open.to_string();
    for (prefix, uri) in needed {
        if available.get(&prefix).is_some_and(|known| known == &uri)
            || open_declared.contains_key(&prefix)
        {
            continue;
        }
        let attribute = if prefix.is_empty() {
            "xmlns".to_string()
        } else {
            format!("xmlns:{prefix}")
        };
        open = xml::set_xml_attribute(&open, &attribute, Some(&escaped_x_string_attribute(&uri)));
        open_declared.insert(prefix, uri);
    }
    if open == root.edges.open {
        return Ok(rewritten);
    }
    let start = root.edges.body_start.saturating_sub(root.edges.open.len());
    let end = start.saturating_add(root.edges.open.len());
    Ok(format!(
        "{}{open}{}",
        &rewritten[..start],
        &rewritten[end..]
    ))
}

#[expect(
    clippy::too_many_lines,
    reason = "the base blocks are rewritten and their rules normalized in one pass"
)]
fn replace_base(
    sheet: &str,
    rules: &[Rule],
    shape: Shape,
    root_prefix: &str,
    part: &str,
    walk: &mut Walk,
) -> Result<String, Failure> {
    let base: Vec<&Rule> = rules
        .iter()
        .filter(|rule| matches!(rule.origin, Origin::Base))
        .collect();
    if !walk.claim(sheet) {
        return Ok(sheet.to_string());
    }
    let ext = ext_lst_span(sheet, part)?;
    if !walk.claim(sheet) {
        return Ok(sheet.to_string());
    }
    let spans = base_spans(sheet, shape.base_local, root_prefix, ext);
    let mut by_sqref: HashMap<String, VecDeque<usize>> = HashMap::new();
    for (index, (start, end)) in spans.iter().enumerate() {
        let open = xml::open_of_local(&sheet[*start..*end], shape.base_local);
        let sqref = xml::x_string_attribute(open, "sqref")
            .map_or_else(String::new, |range| canonical_sqref(&range));
        by_sqref.entry(sqref).or_default().push_back(index);
    }
    let root_decls: HashMap<String, String> = xml::root_element(sheet)
        .map(|root| xml::namespace_layer(root.edges.open).into_iter().collect())
        .unwrap_or_default();
    let bindings = RuleNamespaces::synthetic(root_prefix);
    let block = if shape.grouped_base {
        let mut blocks = String::new();
        let mut at = 0usize;
        while at < base.len() {
            let sqref = base[at].sqref.as_str();
            let start = at;
            while at < base.len() && base[at].sqref == sqref {
                at = at.saturating_add(1);
            }
            let existing = by_sqref.get_mut(sqref).and_then(VecDeque::pop_front);
            let (open, available) = if let Some(index) = existing {
                let (span_start, span_end) = spans[index];
                let existing_open =
                    xml::open_of_local(&sheet[span_start..span_end], shape.base_local);
                let mut available = root_decls.clone();
                available.extend(xml::namespace_layer(existing_open));
                let open = xml::open_to_paired(existing_open);
                (
                    xml::set_xml_attribute(
                        &open,
                        "sqref",
                        Some(&escaped_x_string_attribute(sqref)),
                    ),
                    available,
                )
            } else {
                (
                    format!(
                        "<{} sqref=\"{}\">",
                        bindings.qualified(shape.base_local),
                        escaped_x_string_attribute(sqref),
                    ),
                    root_decls.clone(),
                )
            };
            let close = xml::first_tag_name(&open)
                .unwrap_or(shape.base_local)
                .to_string();
            let mut inner = String::new();
            for rule in &base[start..at] {
                let priority = rule.priority.unwrap_or(1);
                if !walk.claim(&rule.raw) {
                    return Ok(sheet.to_string());
                }
                let raw = normalize_base_rule(&rule.raw, &rule.bindings, &available, part)?;
                inner.push_str(&xml::set_local_attribute(
                    &raw,
                    "priority",
                    "",
                    Some(&priority.to_string()),
                ));
            }
            let _ = write!(blocks, "{open}{inner}</{close}>");
        }
        blocks
    } else if base.is_empty() {
        String::new()
    } else {
        let existing = spans
            .first()
            .map(|&(start, end)| &sheet[start..end])
            .and_then(|existing| xml::element_parts_local(existing, shape.base_local));
        let mut available = root_decls.clone();
        if let Some(parts) = existing.as_ref() {
            available.extend(xml::namespace_layer(&parts.open));
        }
        let open = existing.map_or_else(
            || format!("<{}>", bindings.qualified(shape.base_local)),
            |parts| xml::open_to_paired(&parts.open),
        );
        let close = xml::first_tag_name(&open).unwrap_or(shape.base_local);
        let counted = xml::set_xml_attribute(&open, "count", Some(&base.len().to_string()));
        let mut body = String::new();
        for rule in &base {
            if !walk.claim(&rule.raw) {
                return Ok(sheet.to_string());
            }
            body.push_str(&normalize_base_rule(
                &rule.raw,
                &rule.bindings,
                &available,
                part,
            )?);
        }
        format!("{counted}{body}</{close}>")
    };
    if spans.is_empty() {
        if block.is_empty() {
            return Ok(sheet.to_string());
        }
        if !walk.claim(sheet) {
            return Ok(sheet.to_string());
        }
        return insert_worksheet_child(sheet, shape.base_local, &block);
    }
    let mut out = String::with_capacity(sheet.len().saturating_add(block.len()));
    let mut copied = 0usize;
    let mut inserted = false;
    for (start, end) in spans {
        out.push_str(&sheet[copied..start]);
        if !inserted {
            out.push_str(&block);
            inserted = true;
        }
        copied = end;
    }
    out.push_str(&sheet[copied..]);
    Ok(out)
}

fn extended_priorities(rules: &[Rule]) -> HashMap<usize, u64> {
    let mut priorities = HashMap::new();
    for rule in rules {
        if let Origin::Extended(index) = rule.origin
            && let Some(priority) = rule.priority
        {
            priorities.insert(index, priority);
        }
    }
    priorities
}

fn emit(
    sheet: &str,
    family: Family,
    root_prefix: &str,
    rules: &[Rule],
    dropped: &BTreeSet<usize>,
    part: &str,
    walk: &mut Walk,
) -> Result<String, Failure> {
    let without_ext = rewrite_ext(sheet, family, root_prefix, part, rules, dropped, walk)?;
    walk.check()?;
    let with_base = replace_base(&without_ext, rules, family.shape, root_prefix, part, walk)?;
    walk.check()?;
    let with_extended = append_new_extended(&with_base, family, root_prefix, rules, part, walk)?;
    walk.check()?;
    let sqrefs: Vec<&str> = rules.iter().map(|rule| rule.sqref.as_str()).collect();
    walk.claim(&with_extended);
    walk.check()?;
    let widened = widen_sheet_to_sqrefs(&with_extended, sqrefs, part)?.unwrap_or(with_extended);
    let normalized = normalize_families(&widened, Some(family.kind), part, walk)?;
    walk.check()?;
    Ok(normalized)
}

/// Where new extended rules join in a sheet's extension list: the chosen `<ext>`'s span in the
/// `extLst` text, its last matching container span, and the namespace layers in scope there.
struct ExtTarget {
    start: usize,
    end: usize,
    container: Option<(usize, usize)>,
    layers: Vec<Vec<(String, String)>>,
}

/// The sheet with the rules that need the extended spelling written into the last matching
/// extension container — after every extended rule already in the sheet, so priorities stay in
/// document order — creating the container or extension when the sheet holds none.
#[expect(
    clippy::too_many_lines,
    reason = "the matching extension container is rewritten in one guarded pass"
)]
fn append_new_extended(
    sheet: &str,
    family: Family,
    root_prefix: &str,
    rules: &[Rule],
    part: &str,
    walk: &mut Walk,
) -> Result<String, Failure> {
    let new_rules: Vec<&Rule> = rules
        .iter()
        .filter(|rule| matches!(rule.origin, Origin::NewExtended))
        .collect();
    if new_rules.is_empty() {
        return Ok(sheet.to_string());
    }
    if !walk.claim(sheet) {
        return Ok(sheet.to_string());
    }
    for rule in &new_rules {
        if !walk.claim(&rule.raw) {
            return Ok(sheet.to_string());
        }
    }
    let Some(entry_local) = family.shape.entry_local else {
        return Err(Failure::engine());
    };
    let container_local = family.shape.container_local;
    let ext_uri = xlsx_conditional_ext_uri();
    if let Some((ext_start, ext_end)) = ext_lst_span(sheet, part)? {
        let ext_text = &sheet[ext_start..ext_end];
        if !walk.claim(ext_text) {
            return Ok(sheet.to_string());
        }
        let outer = xml::namespace_layers_at(sheet, ext_start).map_err(|_| part_too_deep(part))?;
        let mut ext_lst_layers = outer.clone();
        ext_lst_layers.push(xml::namespace_layer(xml::open_of_local(ext_text, "extLst")));
        let ext_spans = xml::child_element_spans_in_scope(
            ext_text,
            "extLst",
            "ext",
            &outer,
            "spreadsheetml",
            root_prefix,
        );
        let mut canonical: Option<ExtTarget> = None;
        let mut target: Option<ExtTarget> = None;
        for &(start, end) in ext_spans.iter().rev() {
            let fragment = &ext_text[start..end];
            let mut ext_layers = ext_lst_layers.clone();
            ext_layers.push(xml::namespace_layer(xml::open_of_local(fragment, "ext")));
            let containers = xml::child_element_spans_in_scope(
                fragment,
                "ext",
                container_local,
                &ext_lst_layers,
                "x14",
                root_prefix,
            );
            if let Some(&(container_start, container_end)) = containers.last() {
                let mut container_layers = ext_layers;
                container_layers.push(xml::namespace_layer(xml::open_of_local(
                    &fragment[container_start..container_end],
                    container_local,
                )));
                target = Some(ExtTarget {
                    start,
                    end,
                    container: Some((container_start, container_end)),
                    layers: container_layers,
                });
                break;
            }
            let uri = xml::x_string_attribute(xml::open_of_local(fragment, "ext"), "uri");
            if canonical.is_none() && uri.as_deref() == Some(ext_uri) {
                canonical = Some(ExtTarget {
                    start,
                    end,
                    container: None,
                    layers: ext_layers,
                });
            }
        }
        let target = target.or(canonical);
        if let Some(ExtTarget {
            start,
            end,
            container,
            layers,
        }) = target
        {
            let ext_fragment = &ext_text[start..end];
            let bindings = RuleNamespaces::new(root_prefix, &layers);
            let entries = extended_entries(&new_rules, entry_local, &bindings);
            let x14_prefix = bindings.x14_prefix().to_string();
            let xm_prefix = bindings.xm_prefix().to_string();
            let mut updated_ext = if let Some((start, end)) = container {
                let appended = append_entries_to_container(
                    &ext_fragment[start..end],
                    container_local,
                    entry_local,
                    &entries,
                    new_rules.len(),
                )
                .ok_or_else(Failure::engine)?;
                format!(
                    "{}{appended}{}",
                    &ext_fragment[..start],
                    &ext_fragment[end..]
                )
            } else {
                let container = format!(
                    "<{x14_prefix}:{container_local}>{entries}</{x14_prefix}:{container_local}>"
                );
                xml::append_child_element(ext_fragment, "ext", &container)
                    .ok_or_else(Failure::engine)?
            };
            for (prefix, uri) in [(&x14_prefix, x14_uri()), (&xm_prefix, xm_uri())] {
                if !prefix_in_scope(&layers, prefix, uri) {
                    updated_ext = ensure_xmlns(&updated_ext, prefix, uri);
                }
            }
            return Ok(format!(
                "{}{}{updated_ext}{}{}",
                &sheet[..ext_start],
                &ext_text[..start],
                &ext_text[end..],
                &sheet[ext_end..],
            ));
        }
        let bindings = RuleNamespaces::new(root_prefix, &ext_lst_layers);
        let entries = extended_entries(&new_rules, entry_local, &bindings);
        let new_ext = extended_ext(&bindings, &entries, container_local, ext_uri);
        let next_lst =
            xml::append_child_element(ext_text, "extLst", &new_ext).ok_or_else(Failure::engine)?;
        return Ok(format!(
            "{}{}{}",
            &sheet[..ext_start],
            next_lst,
            &sheet[ext_end..]
        ));
    }
    let bindings = RuleNamespaces::new(root_prefix, &[]);
    let entries = extended_entries(&new_rules, entry_local, &bindings);
    let new_ext = extended_ext(&bindings, &entries, container_local, ext_uri);
    let ext_lst_local = bindings.qualified("extLst");
    if !walk.claim(sheet) {
        return Ok(sheet.to_string());
    }
    insert_worksheet_child(
        sheet,
        "extLst",
        &format!("<{ext_lst_local}>{new_ext}</{ext_lst_local}>"),
    )
}

/// The entries written into an extension container for the new rules, qualified under `bindings`.
fn extended_entries(rules: &[&Rule], entry_local: &str, bindings: &RuleNamespaces) -> String {
    let x14 = bindings.x14_prefix().to_string();
    let xm = bindings.xm_prefix().to_string();
    let mut entries = String::new();
    for rule in rules {
        let raw = qualify_raw(&rule.raw, bindings);
        let raw = if let Some(priority) = rule.priority {
            xml::set_local_attribute(&raw, "priority", "", Some(&priority.to_string()))
        } else {
            raw
        };
        let _ = write!(
            entries,
            "<{x14}:{entry_local}>{raw}{}</{x14}:{entry_local}>",
            xm_sqref_element(&rule.sqref, &xm)
        );
    }
    entries
}

/// A new `<ext>` element with its container and entries, declaring the prefixes `bindings` uses.
fn extended_ext(
    bindings: &RuleNamespaces,
    entries: &str,
    container_local: &str,
    ext_uri: &str,
) -> String {
    let x14 = bindings.x14_prefix();
    let xm = bindings.xm_prefix();
    let ext_local = bindings.qualified("ext");
    format!(
        "<{ext_local} uri=\"{ext_uri}\" xmlns:{x14}=\"{}\" xmlns:{xm}=\"{}\"><{x14}:{container_local}>{entries}</{x14}:{container_local}></{ext_local}>",
        x14_uri(),
        xm_uri(),
    )
}

/// Whether `prefix` resolves to `uri` in `layers` (outermost first).
fn prefix_in_scope(layers: &[Vec<(String, String)>], prefix: &str, uri: &str) -> bool {
    for layer in layers.iter().rev() {
        if let Some((_, bound)) = layer.iter().find(|(name, _)| name == prefix) {
            return bound == uri;
        }
    }
    false
}

fn x14_uri() -> &'static str {
    vocabulary().namespaces.uri("x14", 0)
}

fn xm_uri() -> &'static str {
    vocabulary().namespaces.uri("xm", 0)
}

fn append_entries_to_container(
    container: &str,
    local: &str,
    child_local: &str,
    entries: &str,
    additions: usize,
) -> Option<String> {
    let existing = xml::child_elements(container, local, child_local).len();
    let appended = xml::append_child_element(container, local, entries)?;
    if xml::attribute_value(xml::open_of_local(&appended, local), "count").is_some() {
        return Some(xml::set_count_if_present(
            &appended,
            local,
            existing.saturating_add(additions),
        ));
    }
    Some(appended)
}

fn element_uses_prefix(element: &str, prefix: &str) -> bool {
    let uses = |name: &str| {
        name.rsplit_once(':')
            .is_some_and(|(found, _)| found == prefix)
    };
    xml::tag_token_iter(element).any(|token| {
        matches!(token.kind, xml::TagKind::Open | xml::TagKind::Empty)
            && (uses(token.name)
                || xml::attributes(&element[token.start..token.end])
                    .iter()
                    .any(|(name, _)| uses(name)))
    })
}

fn ensure_xmlns(element: &str, prefix: &str, uri: &str) -> String {
    let name = format!("xmlns:{prefix}");
    let Some(open_end) = xml::open_tag_end(element) else {
        return element.to_string();
    };
    if xml::x_string_attribute(&element[..open_end], &name).as_deref() == Some(uri) {
        return element.to_string();
    }
    xml::set_xml_attribute(element, &name, Some(uri))
}

fn add(
    sheet: &str,
    family: Family,
    root_prefix: &str,
    labels: &[String],
    raw: &str,
    part: &str,
    walk: &mut Walk,
) -> Result<String, Failure> {
    let max = family.max();
    let sqref = canonical_sqref(&labels.join(" "));
    let target = sqref_first_token(&sqref);
    let bindings = RuleNamespaces::synthetic(root_prefix);
    let qualified = qualify_raw(raw, &bindings);
    let origin = if needs_extended_spelling(&qualified, family, &bindings) {
        Origin::NewExtended
    } else {
        Origin::Base
    };
    let raw = if matches!(origin, Origin::Base) {
        xml::qualify_elements(bindings.main_prefix(), &qualified)
    } else {
        raw.to_string()
    };
    let key_raw = if matches!(origin, Origin::Base) {
        raw.clone()
    } else {
        qualified
    };
    let new_key = rule_key_raw(
        &key_raw,
        &sqref,
        !matches!(origin, Origin::Base),
        family,
        &bindings,
    )?;
    let inserted = Rule::new(&sqref, &raw, None, origin, new_key, bindings);
    let (mut rules, mut dropped) = load_with(sheet, family, root_prefix, part, walk)?;
    if rules.len() >= max {
        return Err(limit_failure(family, rules.len(), max));
    }
    let mut kept = Vec::with_capacity(rules.len().saturating_add(1));
    for mut rule in rules.drain(..) {
        if rule.key == new_key
            && let Origin::Extended(index) = rule.origin
        {
            dropped.insert(index);
            continue;
        }
        if let Origin::Extended(index) = rule.origin
            && sqref_first_token(&rule.sqref) == target
            && let Some(base_raw) = to_base_spelling(&rule.raw, family, &rule.sqref, &rule.bindings)
        {
            dropped.insert(index);
            rule.raw = base_raw;
            rule.origin = Origin::Base;
            rule.key = rule_key_raw(&rule.raw, &rule.sqref, false, family, &rule.bindings)?;
        }
        kept.push(rule);
    }
    let mut rules = kept;
    let insert_at = if matches!(inserted.origin, Origin::NewExtended) {
        ext_insert_index(sheet, family, root_prefix, &rules, part)?
    } else {
        base_insert_index(&rules, &target)
    };
    rules.insert(insert_at, inserted);
    let (mut rules, copies) = settle(rules);
    dropped.extend(copies);
    if family.priorities {
        renumber(&mut rules);
    }
    emit(sheet, family, root_prefix, &rules, &dropped, part, walk)
}

/// Whether two canonical range lists name any shared cell.
fn sqrefs_overlap(first: &str, second: &str) -> bool {
    let rects = |sqref: &str| -> Vec<Rect> {
        sqref
            .split_whitespace()
            .filter_map(|token| grid_rect(Some(&Value::String(token.replace('$', "")))).ok())
            .collect()
    };
    let left = rects(first);
    let right = rects(second);
    left.iter()
        .any(|one| right.iter().any(|other| super::rects_overlap(one, other)))
}

/// Where a new base rule stands in the sheet's document order: after the base rules of its range,
/// else after the base block's last rule, else before every extended rule.
fn base_insert_index(rules: &[Rule], target: &str) -> usize {
    let end = rules
        .iter()
        .rposition(|rule| matches!(rule.origin, Origin::Base))
        .map_or(0, |index| index.saturating_add(1));
    rules
        .iter()
        .rposition(|rule| {
            matches!(rule.origin, Origin::Base) && sqref_first_token(&rule.sqref) == target
        })
        .map_or(end, |index| index.saturating_add(1))
}

/// Where a new extended rule stands: after the extended rules already in the sheet, else where the
/// sheet's `extLst` falls relative to its base block, else at the end a fresh `extLst` is placed.
fn ext_insert_index(
    sheet: &str,
    family: Family,
    root_prefix: &str,
    rules: &[Rule],
    part: &str,
) -> Result<usize, Failure> {
    if let Some(index) = rules
        .iter()
        .rposition(|rule| !matches!(rule.origin, Origin::Base))
    {
        return Ok(index.saturating_add(1));
    }
    let ext = ext_lst_span(sheet, part)?;
    let ext_start = ext.map(|(start, _)| start);
    let base_start = base_spans(sheet, family.shape.base_local, root_prefix, ext)
        .first()
        .map(|&(start, _)| start);
    Ok(match (ext_start, base_start) {
        (Some(ext), Some(base)) if ext < base => 0,
        _ => rules.len(),
    })
}

fn locate(
    rules: &[Rule],
    family: Family,
    target: &str,
    position: u64,
    position_text: &str,
) -> Result<usize, Failure> {
    let matching: Vec<usize> = rules
        .iter()
        .enumerate()
        .filter(|(_, rule)| sqref_first_token(&rule.sqref) == target)
        .map(|(index, _)| index)
        .collect();
    let found = usize::try_from(position.saturating_sub(1))
        .ok()
        .and_then(|position| matching.get(position).copied());
    found.ok_or_else(|| position_refusal(family, position_text, target, matching.len()))
}

/// Whether the rule needs the extended spelling: an x14-only icon set or a data bar with features
/// the base schema cannot state.
fn needs_extended_spelling(raw: &str, family: Family, bindings: &RuleNamespaces) -> bool {
    if family.kind != FamilyKind::Conditional {
        return false;
    }
    let stripped = strip_prefixes(raw, bindings);
    let layers = bindings.as_layers();
    let root_local = family.shape.rule_local;
    let open = xml::open_of_local(&stripped, root_local);
    for (name, _) in xml::attributes(open) {
        if name == "xmlns" || name.starts_with("xmlns:") {
            continue;
        }
        if !CF_RULE_ATTRIBUTES.contains(&xml::local_of(&name)) {
            return true;
        }
    }
    let kind = xml::local_attribute_value(open, "type").unwrap_or_default();
    match kind {
        "iconSet" => {
            let mut icon_name = xml::local_attribute_value(open, "iconSet").map(str::to_string);
            for wrapper in xml::child_elements_in_scope(
                &stripped,
                root_local,
                "iconSet",
                layers,
                "spreadsheetml",
                bindings.main_prefix(),
            ) {
                let wrapper_open = xml::open_of_local(wrapper, "iconSet");
                if icon_name.is_none() {
                    icon_name =
                        xml::local_attribute_value(wrapper_open, "iconSet").map(str::to_string);
                }
                for (name, _) in xml::attributes(wrapper_open) {
                    if name == "xmlns" || name.starts_with("xmlns:") {
                        continue;
                    }
                    if !matches!(xml::local_of(&name), "iconSet" | "showValue" | "reverse") {
                        return true;
                    }
                }
                if direct_child_locals(wrapper, "iconSet", bindings)
                    .iter()
                    .any(|child| child != "cfvo")
                {
                    return true;
                }
            }
            if let Some(name) = icon_name {
                if xlsx_conditional_icon_sets_extended()
                    .iter()
                    .any(|pair| pair[0] == name)
                {
                    return true;
                }
                if !xlsx_conditional_icon_sets()
                    .iter()
                    .any(|pair| pair[0] == name)
                {
                    return true;
                }
            }
            false
        }
        "dataBar" => xml::child_elements_in_scope(
            &stripped,
            root_local,
            "dataBar",
            layers,
            "spreadsheetml",
            bindings.main_prefix(),
        )
        .into_iter()
        .any(|wrapper| {
            let wrapper_open = xml::open_of_local(wrapper, "dataBar");
            xml::attributes(wrapper_open).into_iter().any(|(name, _)| {
                name != "xmlns"
                    && !name.starts_with("xmlns:")
                    && !matches!(
                        xml::local_of(&name),
                        "showValue" | "minLength" | "maxLength"
                    )
            }) || direct_child_locals(wrapper, "dataBar", bindings)
                .iter()
                .any(|child| !matches!(child.as_str(), "cfvo" | "color" | "fillColor"))
        }),
        _ => false,
    }
}

const CF_RULE_ATTRIBUTES: [&str; 15] = [
    "type",
    "dxfId",
    "priority",
    "stopIfTrue",
    "aboveAverage",
    "percent",
    "bottom",
    "operator",
    "text",
    "timePeriod",
    "equalAverage",
    "rank",
    "iconSet",
    "id",
    "sqref",
];

fn direct_child_locals(element: &str, local: &str, bindings: &RuleNamespaces) -> Vec<String> {
    let Some(edges) = xml::element_edges_local(element, local) else {
        return Vec::new();
    };
    if edges.self_closing {
        return Vec::new();
    }
    let Some(close) = edges.close else {
        return Vec::new();
    };
    xml::any_element_spans(&element[edges.body_start..close])
        .into_iter()
        .filter(|(_, _, name)| in_main(bindings, name))
        .map(|(_, _, name)| xml::local_of(&name).to_string())
        .collect()
}

/// An extended rule rewritten in the base spelling, or `None` when it needs the extended spelling:
/// prefixes stripped, x14 formulas and sqref children translated to the base rule's own children
/// and attributes.
fn to_base_spelling(
    raw: &str,
    family: Family,
    sqref: &str,
    bindings: &RuleNamespaces,
) -> Option<String> {
    if needs_extended_spelling(raw, family, bindings) {
        return None;
    }
    let stripped = strip_prefixes(raw, bindings);
    let main_layers = bindings.as_layers();
    let without_sqref = xml::map_children_in_scope(
        &stripped,
        family.shape.rule_local,
        "sqref",
        main_layers,
        "spreadsheetml",
        bindings.main_prefix(),
        &mut |_| None,
    );
    Some(match family.kind {
        FamilyKind::Conditional => {
            let cfvo_converted = cfvo_children_to_val(&without_sqref);
            let converted = rename_local_tags(&cfvo_converted, "f", "formula", bindings);
            let without_attr = xml::set_xml_attribute(&converted, "sqref", None);
            normalize_cfvo_thresholds(&without_attr)
        }
        FamilyKind::Validation => {
            let converted = validation_formulas(&without_sqref, bindings);
            let without_attr = xml::set_xml_attribute(&converted, "sqref", None);
            xml::set_xml_attribute(
                &without_attr,
                "sqref",
                Some(&escaped_x_string_attribute(sqref)),
            )
        }
    })
}

/// Whether `name` is qualified by the spreadsheetml namespace under `bindings`.
fn in_main(bindings: &RuleNamespaces, name: &str) -> bool {
    let prefix = name.rsplit_once(':').map_or("", |(prefix, _)| prefix);
    bindings.is_main_prefix(prefix)
}

/// A validation's formula children in the base spelling: a direct `<f>` child becomes
/// `<formula1>`/`<formula2>`, and an `<f>` wrapped inside `<formula1>`/`<formula2>` is unwrapped
/// into its parent's text.
fn validation_formulas(root: &str, bindings: &RuleNamespaces) -> String {
    let local = "dataValidation";
    let Some(edges) = xml::element_edges_local(root, local) else {
        return root.to_string();
    };
    if edges.self_closing {
        return root.to_string();
    }
    let Some(close) = edges.close else {
        return root.to_string();
    };
    let body = &root[edges.body_start..close];
    let spans = xml::any_element_spans(body);
    let mut out = String::with_capacity(body.len());
    let mut at = 0usize;
    let mut used = [false; 2];
    for (start, end, name) in spans {
        if !in_main(bindings, &name) {
            continue;
        }
        let child = &body[start..end];
        let child_local = xml::local_of(&name);
        match child_local {
            "formula1" | "formula2" => {
                let slot = usize::from(child_local == "formula2");
                used[slot] = true;
                out.push_str(&body[at..start]);
                out.push_str(&unwrap_f_child(child, child_local, bindings));
                at = end;
            }
            "f" => {
                out.push_str(&body[at..start]);
                if let Some(slot) = used.iter().position(|used| !*used) {
                    used[slot] = true;
                    let inner = raw_body(child, "f").unwrap_or("");
                    let formula = bindings.qualified(&format!("formula{}", slot + 1));
                    let _ = write!(out, "<{formula}>{inner}</{formula}>");
                }
                at = end;
            }
            _ => {}
        }
    }
    out.push_str(&body[at..]);
    format!("{}{out}{}", &root[..edges.body_start], &root[close..])
}

fn unwrap_f_child(child: &str, local: &str, bindings: &RuleNamespaces) -> String {
    let layers = bindings.as_layers();
    xml::map_children_in_scope(
        child,
        local,
        "f",
        layers,
        "spreadsheetml",
        bindings.main_prefix(),
        &mut |f_child| Some(raw_body(f_child, "f").unwrap_or("").to_string()),
    )
}

fn raw_body<'a>(element: &'a str, local: &str) -> Option<&'a str> {
    let edges = xml::element_edges_local(element, local)?;
    if edges.self_closing {
        return Some("");
    }
    let close = edges.close?;
    Some(&element[edges.body_start..close])
}

/// Each `<cfvo>` that states its value in a child formula carries it in the base spelling's `val`
/// attribute instead.
fn cfvo_children_to_val(text: &str) -> String {
    let mut replacements: Vec<(usize, usize, String)> = Vec::new();
    for token in xml::tag_token_iter(text) {
        if matches!(token.kind, xml::TagKind::Close) || xml::local_of(token.name) != "cfvo" {
            continue;
        }
        if replacements
            .last()
            .is_some_and(|(_, end, _)| token.start < *end)
        {
            continue;
        }
        let Some(end) = xml::element_end_from_open(text, &token) else {
            continue;
        };
        let element = &text[token.start..end];
        let Some(edges) = xml::element_edges_local(element, "cfvo") else {
            continue;
        };
        if edges.self_closing {
            continue;
        }
        let Some(close) = edges.close else {
            continue;
        };
        if xml::attributes(edges.open)
            .iter()
            .any(|(name, value)| xml::local_of(name) == "val" && !value.trim().is_empty())
        {
            continue;
        }
        let body = &element[edges.body_start..close];
        let children = xml::any_element_spans(body);
        if children.is_empty()
            || children
                .iter()
                .any(|(_, _, name)| !matches!(xml::local_of(name), "f" | "formula"))
        {
            continue;
        }
        let value: String = children
            .iter()
            .map(|(start, end, _)| xml::descendant_text(&body[*start..*end]))
            .collect();
        let open = xml::set_xml_attribute(
            edges.open,
            "val",
            Some(&escaped_x_string_attribute(value.trim())),
        );
        replacements.push((token.start, end, self_closed_tag(&open)));
    }
    if replacements.is_empty() {
        return text.to_string();
    }
    let mut out = String::with_capacity(text.len());
    let mut at = 0usize;
    for (start, end, replacement) in replacements {
        out.push_str(&text[at..start]);
        out.push_str(&replacement);
        at = end;
    }
    out.push_str(&text[at..]);
    out
}

fn self_closed_tag(open: &str) -> String {
    let trimmed = open.trim_end();
    if trimmed.ends_with("/>") {
        return trimmed.to_string();
    }
    let body = trimmed.strip_suffix('>').unwrap_or(trimmed);
    format!("{}/>", body.trim_end())
}

/// `xml_text` with min/max `cfvo` thresholds in the base spelling: `autoMin`/`autoMax` become
/// `min`/`max` and a min/max threshold states no value.
fn normalize_cfvo_thresholds(xml_text: &str) -> String {
    let mut replacements = Vec::new();
    for token in xml::tag_token_iter(xml_text) {
        if matches!(token.kind, xml::TagKind::Close) || xml::local_of(token.name) != "cfvo" {
            continue;
        }
        let tag = &xml_text[token.start..token.end];
        let raw_type = xml::attribute_value(tag, "type");
        let new_type = match raw_type {
            Some("autoMin") => Some("min"),
            Some("autoMax") => Some("max"),
            _ => None,
        };
        let final_type = new_type.or(raw_type);
        let mut rewritten = tag.to_string();
        if let Some(kind) = new_type {
            rewritten = xml::set_xml_attribute(&rewritten, "type", Some(kind));
        }
        if matches!(final_type, Some("min" | "max")) {
            rewritten = xml::set_xml_attribute(&rewritten, "val", None);
        }
        if rewritten != tag {
            replacements.push((token.start, token.end, rewritten));
        }
    }
    if replacements.is_empty() {
        return xml_text.to_string();
    }
    let mut out = String::with_capacity(xml_text.len());
    let mut copied = 0usize;
    for (start, end, replacement) in replacements {
        out.push_str(&xml_text[copied..start]);
        out.push_str(&replacement);
        copied = end;
    }
    out.push_str(&xml_text[copied..]);
    out
}

/// `raw` with every element and attribute name bound to `x14` or `xm` rewritten to the base
/// spelling: elements take the sheet's spreadsheetml prefix, attributes are unqualified, and
/// document-supplied text and values are untouched.
fn strip_prefixes(raw: &str, bindings: &RuleNamespaces) -> String {
    xml::map_tags(raw, &mut |tag| {
        xml::map_tag_names_split(
            tag,
            &mut |name| {
                let (prefix, local) = name
                    .rsplit_once(':')
                    .map_or((None, name), |(prefix, local)| (Some(prefix), local));
                let local = if local == "fillColor" { "color" } else { local };
                if prefix.is_some_and(|prefix| bindings.is_extended_prefix(prefix)) {
                    bindings.qualified(local)
                } else {
                    name.to_string()
                }
            },
            &mut |name| match name
                .rsplit_once(':')
                .map_or((None, name), |(prefix, local)| (Some(prefix), local))
            {
                (Some(prefix), local) if bindings.is_extended_prefix(prefix) => local.to_string(),
                _ => name.to_string(),
            },
        )
    })
}

/// `text` with every element whose local name is `from`, in the main namespace, renamed to `to`,
/// qualified the way the sheet spells its own elements.
fn rename_local_tags(text: &str, from: &str, to: &str, bindings: &RuleNamespaces) -> String {
    xml::map_tags(text, &mut |tag| {
        xml::map_element_names(tag, &mut |name| {
            if xml::local_of(name) == from && in_main(bindings, name) {
                bindings.qualified(to)
            } else {
                name.to_string()
            }
        })
    })
}

#[expect(
    clippy::too_many_arguments,
    reason = "one edit carries its sheet text, family, namespaces, target, position and rule"
)]
fn edit(
    sheet: &str,
    family: Family,
    root_prefix: &str,
    target_label: &str,
    position: u64,
    position_text: &str,
    labels: &[String],
    raw: &str,
    part: &str,
    walk: &mut Walk,
) -> Result<String, Failure> {
    let (mut rules, mut dropped) = load_with(sheet, family, root_prefix, part, walk)?;
    let target = sqref_first_token(target_label);
    let index = locate(&rules, family, &target, position, position_text)?;
    let old = rules[index].clone();
    let bindings = RuleNamespaces::synthetic(root_prefix);
    let extended = needs_extended_spelling(&qualify_raw(raw, &bindings), family, &bindings);
    let origin = match (old.origin, extended) {
        (Origin::Extended(ext_index), true) => Origin::Extended(ext_index),
        (Origin::Base | Origin::NewExtended, true) => Origin::NewExtended,
        _ => Origin::Base,
    };
    let requested = canonical_sqref(&labels.join(" "));
    let sqref = if requested == sqref_first_token(&old.sqref) {
        old.sqref.clone()
    } else {
        requested
    };
    let raw = if family.kind == FamilyKind::Validation {
        xml::set_xml_attribute(raw, "sqref", Some(&escaped_x_string_attribute(&sqref)))
    } else {
        carry_dxf_id(raw, &old.raw)
    };
    let qualified = qualify_raw(&raw, &bindings);
    let (stored_raw, key_raw) = if matches!(origin, Origin::Base) {
        let stored = xml::qualify_elements(bindings.main_prefix(), &qualified);
        (stored.clone(), stored)
    } else {
        (raw, qualified)
    };
    let new_key = rule_key_raw(
        &key_raw,
        &sqref,
        !matches!(origin, Origin::Base),
        family,
        &bindings,
    )?;
    let new_rule = Rule::new(&sqref, &stored_raw, old.priority, origin, new_key, bindings);
    if let Origin::Extended(ext_index) = old.origin
        && !extended
    {
        dropped.insert(ext_index);
        for (position, other) in rules.iter_mut().enumerate() {
            if position == index || !matches!(other.origin, Origin::Extended(_)) {
                continue;
            }
            if !sqrefs_overlap(&other.sqref, &old.sqref) && !sqrefs_overlap(&other.sqref, &sqref) {
                continue;
            }
            if let Some(base_raw) =
                to_base_spelling(&other.raw, family, &other.sqref, &other.bindings)
            {
                if let Origin::Extended(other_index) = other.origin {
                    dropped.insert(other_index);
                }
                other.origin = Origin::Base;
                other.raw = base_raw;
                other.key = rule_key_raw(&other.raw, &other.sqref, false, family, &other.bindings)?;
            }
        }
    }
    if matches!(origin, Origin::NewExtended) {
        rules.remove(index);
        let insert_at = ext_insert_index(sheet, family, root_prefix, &rules, part)?;
        rules.insert(insert_at, new_rule);
    } else {
        rules[index] = new_rule;
    }
    let (mut rules, copies) = settle(rules);
    dropped.extend(copies);
    if family.priorities {
        renumber(&mut rules);
    }
    emit(sheet, family, root_prefix, &rules, &dropped, part, walk)
}
/// A conditional rule edited without a new `format` keeps the previous rule's `dxfId`.
fn carry_dxf_id(raw: &str, previous: &str) -> String {
    if xml::local_attribute_value(xml::open_of_local(raw, "cfRule"), "dxfId").is_some() {
        return raw.to_string();
    }
    let Some(value) = xml::local_attribute_value(xml::open_of_local(previous, "cfRule"), "dxfId")
    else {
        return raw.to_string();
    };
    let escaped = escaped_x_string_attribute(&xml::xml_unescape(value));
    xml::set_xml_attribute(raw, "dxfId", Some(&escaped))
}

#[expect(
    clippy::too_many_arguments,
    reason = "one removal carries its sheet text, family, target, position and sheet part"
)]
fn remove(
    sheet: &str,
    family: Family,
    root_prefix: &str,
    target_label: &str,
    position: u64,
    position_text: &str,
    part: &str,
    walk: &mut Walk,
) -> Result<String, Failure> {
    let (mut rules, mut dropped) = load_with(sheet, family, root_prefix, part, walk)?;
    let target = sqref_first_token(target_label);
    let index = locate(&rules, family, &target, position, position_text)?;
    let removed = rules.remove(index);
    if let Origin::Extended(ext_index) = removed.origin {
        dropped.insert(ext_index);
    }
    let (mut rules, copies) = settle(rules);
    dropped.extend(copies);
    if family.priorities {
        renumber(&mut rules);
    }
    emit(sheet, family, root_prefix, &rules, &dropped, part, walk)
}

// ── shared edit plumbing ─────────────────────────────────────────────────────────────────────

type RuleBuilder<'a> = &'a mut dyn FnMut(&[Rect], &[String]) -> Result<String, Failure>;
type RuleAttach<'a> = &'a mut dyn FnMut(
    &mut Editor,
    String,
    &mut Option<String>,
) -> Result<(String, Option<StyleChange>), Failure>;

/// The ranges a rule edit names: a range, a whitespace- or comma-separated list as a reading
/// prints it, or a non-empty array of either. Each `$` marker is dropped and each range canonical.
pub(super) fn rule_ranges(value: Option<&Value>) -> Result<Vec<(Rect, String)>, Failure> {
    let marks = &vocabulary().marks;
    let shape = |value: Option<&Value>| {
        Failure::usage(marks.format("edit_range_shape", &[("range", &stringified(value))]))
    };
    let mut texts: Vec<String> = Vec::new();
    match value {
        Some(Value::String(text)) => texts.push(text.clone()),
        Some(Value::Array(items)) if !items.is_empty() => {
            for item in items {
                let Some(text) = item.as_str() else {
                    return Err(shape(Some(item)));
                };
                texts.push(text.to_string());
            }
        }
        _ => return Err(shape(value)),
    }
    let mut ranges = Vec::new();
    for text in texts {
        for token in text
            .split(|character: char| character.is_whitespace() || character == ',')
            .filter(|token| !token.is_empty())
        {
            let cleaned: String = token
                .chars()
                .filter(|character| *character != '$')
                .collect();
            let rect = grid_rect(Some(&Value::String(cleaned))).map_err(Failure::usage)?;
            let label = rect_label(&rect);
            ranges.push((rect, label));
        }
    }
    if ranges.is_empty() {
        return Err(shape(value));
    }
    Ok(ranges)
}

/// Add a rule to the ranges `edit` names, with `build` forming its raw XML and `attach` any
/// guarded per-rule step (the conditional format's style entry) that runs inside the sheet edit.
pub(super) fn add_rule(
    editor: &mut Editor,
    edit: &Value,
    family: Family,
    styles_slot: &mut Option<String>,
    build: RuleBuilder<'_>,
    attach: Option<RuleAttach<'_>>,
) -> Result<(), Failure> {
    write_rule(editor, edit, family, styles_slot, build, attach, false)
}

/// Replace one rule of its range at `edit`'s position, with the same build and attach steps.
pub(super) fn edit_rule(
    editor: &mut Editor,
    edit: &Value,
    family: Family,
    styles_slot: &mut Option<String>,
    build: RuleBuilder<'_>,
    attach: Option<RuleAttach<'_>>,
) -> Result<(), Failure> {
    write_rule(editor, edit, family, styles_slot, build, attach, true)
}

fn write_rule(
    editor: &mut Editor,
    edit: &Value,
    family: Family,
    styles_slot: &mut Option<String>,
    build: RuleBuilder<'_>,
    mut attach: Option<RuleAttach<'_>>,
    replace: bool,
) -> Result<(), Failure> {
    let sheet = sheet_part(editor, edit.get("sheet").and_then(Value::as_str))?;
    let ranges = rule_ranges(edit.get("range"))?;
    let labels: Vec<String> = ranges.iter().map(|(_, label)| label.clone()).collect();
    let target = if replace {
        let (position, position_text) = position(family, edit)?;
        Some((labels[0].clone(), position, position_text))
    } else {
        None
    };
    let rects: Vec<Rect> = ranges.iter().map(|(rect, _)| *rect).collect();
    let raw = build(&rects, &labels)?;
    let mut styles_change = None;
    let part = sheet.part;
    let name = sheet.name;
    sheet_rule_edit(editor, &part, &name, |text, editor| {
        let (raw, change) = match attach.as_mut() {
            Some(attach) => attach(editor, raw, styles_slot)?,
            None => (raw, None),
        };
        styles_change = change;
        let root_prefix = xml::root_prefix(text);
        let mut walk = Walk::from_editor(editor);
        let edited = match &target {
            Some((target_label, position, position_text)) => self::edit(
                text,
                family,
                &root_prefix,
                target_label,
                *position,
                position_text,
                &labels,
                &raw,
                &part,
                &mut walk,
            )?,
            None => add(text, family, &root_prefix, &labels, &raw, &part, &mut walk)?,
        };
        editor.charge(usize::try_from(walk.spent).unwrap_or(usize::MAX))?;
        Ok(edited)
    })?;
    if let Some((name, before, after)) = styles_change {
        commit_styles(editor, &name, &before, &after)?;
    }
    Ok(())
}

/// Remove one rule of its range at `edit`'s position.
pub(super) fn remove_rule(
    editor: &mut Editor,
    edit: &Value,
    family: Family,
) -> Result<(), Failure> {
    let sheet = sheet_part(editor, edit.get("sheet").and_then(Value::as_str))?;
    let ranges = rule_ranges(edit.get("range"))?;
    let target_label = &ranges[0].1;
    let (position, position_text) = position(family, edit)?;
    let part = &sheet.part;
    let name = &sheet.name;
    sheet_rule_edit(editor, part, name, |text, editor| {
        let root_prefix = xml::root_prefix(text);
        let mut walk = Walk::from_editor(editor);
        let removed = remove(
            text,
            family,
            &root_prefix,
            target_label,
            position,
            &position_text,
            part,
            &mut walk,
        )?;
        editor.charge(usize::try_from(walk.spent).unwrap_or(usize::MAX))?;
        Ok(removed)
    })
}

#[cfg(test)]
fn normalize_sheet(sheet: &str, part: &str) -> Result<String, Failure> {
    let mut walk = Walk::unbounded();
    normalize_families(sheet, None, part, &mut walk)
}

/// [`normalize_families`] answering the code units its walks read before passing `limit`; a walk
/// past `limit` is refused, naming the whole edit budget's work rather than leaving a partly
/// normalised package behind.
///
/// # Errors
///
/// The normalization's work takes the call past its limit, or a rule family's markup is opened and
/// never closed or nests past the element-depth bound, so it cannot be rewritten safely.
pub(super) fn normalize_sheet_work(
    sheet: &str,
    part: &str,
    limit: u64,
) -> Result<(String, u64), Failure> {
    let mut walk = Walk::new(
        vocabulary()
            .limits
            .edit_work_max_code_units
            .saturating_sub(limit),
        limit,
    );
    let normalized = normalize_families(sheet, None, part, &mut walk)?;
    walk.check()?;
    Ok((normalized, walk.spent))
}

/// `normalize_families` charging the walks it reads to `editor`'s work budget as it proceeds.
///
/// # Errors
///
/// The normalization's work takes the call past the vocabulary's edit-work bound, or a rule
/// family's markup is opened and never closed or nests past the element-depth bound, so it cannot
/// be rewritten safely.
pub(super) fn normalize_sheet_charged(
    editor: &mut Editor,
    sheet: &str,
    part: &str,
) -> Result<String, Failure> {
    let mut walk = Walk::from_editor(editor);
    let normalized = normalize_families(sheet, None, part, &mut walk)?;
    walk.check()?;
    editor.charge(usize::try_from(walk.spent).unwrap_or(usize::MAX))?;
    Ok(normalized)
}

/// Normalize every rule family but `skip`: duplicate copies dropped and priorities renumbered.
/// Every content rewrite passes through here, so an edit never leaves two copies of one rule in
/// the file or a priority out of order, duplicated or missing.
///
/// # Errors
///
/// A rule family's markup is opened and never closed, or nests past the element-depth bound, so it
/// cannot be rewritten safely.
fn normalize_families(
    sheet: &str,
    skip: Option<FamilyKind>,
    part: &str,
    walk: &mut Walk,
) -> Result<String, Failure> {
    let families: Vec<Family> = [CONDITIONAL, VALIDATION]
        .into_iter()
        .filter(|family| skip != Some(family.kind) && sheet.contains(family.shape.base_local))
        .collect();
    if families.is_empty() {
        return Ok(sheet.to_string());
    }
    if !walk.claim(sheet) {
        return Ok(sheet.to_string());
    }
    let mut locals: Vec<&str> = Vec::new();
    for family in &families {
        for local in family_locals(*family) {
            if !locals.contains(&local) {
                locals.push(local);
            }
        }
    }
    xml::ensure_locals_closed(sheet, &locals, "the sheet part")?;
    let root_prefix = xml::root_prefix(sheet);
    let mut current = sheet.to_string();
    for family in families {
        let shape = family.shape;
        let Some(collected) = collect(&current, family, &root_prefix, part, walk)? else {
            return Ok(current);
        };
        if collected.over_bound {
            // A sheet over the bound the reader already truncates is left as it stands by an edit
            // that does not name its rules.
            continue;
        }
        let mut rules = collected.rules;
        let dropped = collected.dropped;
        let mut rewrite = !dropped.is_empty() || collected.deduplicated;
        if family.priorities && !priorities_are_normalized(&rules) {
            renumber(&mut rules);
            rewrite = true;
        }
        if !rewrite {
            continue;
        }
        let without_ext =
            rewrite_ext(&current, family, &root_prefix, part, &rules, &dropped, walk)?;
        if walk.exceeded() {
            return Ok(current);
        }
        let next = replace_base(&without_ext, &rules, shape, &root_prefix, part, walk)?;
        if walk.exceeded() {
            return Ok(current);
        }
        current = next;
    }
    Ok(current)
}

#[cfg(test)]
pub(super) fn load_for_tests(sheet: &str, family: Family) -> Result<Vec<Rule>, Failure> {
    let root_prefix = xml::root_prefix(sheet);
    let mut walk = Walk::unbounded();
    load_with(
        sheet,
        family,
        &root_prefix,
        "xl/worksheets/sheet1.xml",
        &mut walk,
    )
    .map(|(rules, _)| rules)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::support::{too_deep_note, xml_well_formed};
    use quick_xml::Reader;
    use quick_xml::events::Event;
    const SHEET_PART: &str = "xl/worksheets/sheet1.xml";

    fn nesting_depth(markup: &str) -> usize {
        let mut reader = Reader::from_str(markup);
        let mut depth = 0usize;
        let mut deepest = 0usize;
        loop {
            match reader.read_event().expect("markup") {
                Event::Start(_) => {
                    depth += 1;
                    deepest = deepest.max(depth);
                }
                Event::Empty(_) => deepest = deepest.max(depth + 1),
                Event::End(_) => depth = depth.saturating_sub(1),
                Event::Eof => break,
                _ => {}
            }
        }
        deepest
    }

    fn ext_bindings() -> RuleNamespaces {
        let vocabulary = vocabulary();
        let x14 = vocabulary.namespaces.uri("x14", 0).to_string();
        let xm = vocabulary.namespaces.uri("xm", 0).to_string();
        RuleNamespaces::new(
            "",
            &[vec![
                ("x14".to_string(), x14.clone()),
                ("x".to_string(), x14),
                ("xm".to_string(), xm),
            ]],
        )
    }

    fn icon_set(priority: u64, middle: u8) -> String {
        format!(
            r#"<x14:cfRule type="iconSet" priority="{priority}"><x14:iconSet iconSet="3Stars"><x14:cfvo type="percent" val="0"/><x14:cfvo type="percent" val="{middle}"/><x14:cfvo type="percent" val="67"/></x14:iconSet></x14:cfRule>"#
        )
    }

    #[test]
    fn base_spelling_rewrites_names_and_formula_children() {
        let spelling = |raw: &str| to_base_spelling(raw, CONDITIONAL, "A1", &ext_bindings());
        assert_eq!(
            spelling(r#"<x14:cfRule x14:type="expression" text="keep xm:this"><x14:formula>a xm:b x14:c</x14:formula></x14:cfRule>"#),
            Some(r#"<cfRule type="expression" text="keep xm:this"><formula>a xm:b x14:c</formula></cfRule>"#.to_string())
        );
        assert_eq!(canonical_sqref("$a$1,$b$2  c3"), "A1 B2 C3");
        assert_eq!(
            spelling(r#"<x14:cfRule type="dataBar" priority="1"><x14:dataBar><x14:cfvo type="autoMin"/><x14:cfvo type="autoMax"/><x14:fillColor rgb="FF638EC6"/></x14:dataBar><xm:sqref>A1</xm:sqref></x14:cfRule>"#),
            Some(r#"<cfRule type="dataBar" priority="1"><dataBar><cfvo type="min"/><cfvo type="max"/><color rgb="FF638EC6"/></dataBar></cfRule>"#.to_string())
        );
        assert_eq!(
            spelling(
                r#"<x14:cfRule type="expression"><xm:f/><xm:sqref>A1</xm:sqref></x14:cfRule>"#
            ),
            Some(r#"<cfRule type="expression"><formula/></cfRule>"#.to_string())
        );
        assert_eq!(
            spelling(r#"<x14:cfRule type="colorScale" priority="1"><x14:colorScale><x14:cfvo type="percent"><xm:f>33</xm:f></x14:cfvo><x14:cfvo type="max"/></x14:colorScale></x14:cfRule>"#),
            Some(r#"<cfRule type="colorScale" priority="1"><colorScale><cfvo type="percent" val="33"/><cfvo type="max"/></colorScale></cfRule>"#.to_string())
        );
        assert!(spelling(r#"<x14:cfRule type="iconSet"><x14:iconSet iconSet="3Stars"><x14:cfvo type="percent" val="0"/></x14:iconSet></x14:cfRule>"#).is_none());
    }

    #[test]
    fn a_shadowed_extended_prefix_reads_under_its_own_scope() {
        let sheet = r#"<worksheet xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main" xmlns:x14="http://schemas.microsoft.com/office/spreadsheetml/2009/9/main" xmlns:xm="http://schemas.microsoft.com/office/excel/2006/main"><extLst><ext uri="a" xmlns:x14="urn:other"><x14:conditionalFormattings><x14:conditionalFormatting><x14:cfRule type="expression" priority="1"><xm:f>1</xm:f><xm:sqref>A1</xm:sqref></x14:cfRule></x14:conditionalFormatting></x14:conditionalFormattings></ext><ext uri="b" xmlns:xf="http://schemas.microsoft.com/office/spreadsheetml/2009/9/main" xmlns:xq="http://schemas.microsoft.com/office/excel/2006/main"><xf:conditionalFormattings><xf:conditionalFormatting sqref="B2"><xf:cfRule type="expression" priority="2"><xq:f>2</xq:f></xf:cfRule></xf:conditionalFormatting></xf:conditionalFormattings></ext></extLst></worksheet>"#;
        let rules = load_for_tests(sheet, CONDITIONAL).expect("a load");
        assert_eq!(rules.len(), 1, "{rules:?}");
        assert_eq!(rules[0].sqref, "B2");
        let base = to_base_spelling(&rules[0].raw, CONDITIONAL, "B2", &rules[0].bindings)
            .expect("a base rule");
        assert_eq!(
            base,
            r#"<cfRule type="expression" priority="2"><formula>2</formula></cfRule>"#
        );
    }

    #[test]
    fn alternate_extended_prefixes_are_matched_by_namespace() {
        let sheet = r#"<worksheet xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main" xmlns:xf="http://schemas.microsoft.com/office/spreadsheetml/2009/9/main" xmlns:xq="http://schemas.microsoft.com/office/excel/2006/main"><extLst><ext uri="{78C0D931-6437-407d-A8EE-F0AAD7539E65}"><xf:conditionalFormattings><xf:conditionalFormatting><xf:cfRule type="cellIs" operator="greaterThan" priority="1"><xq:f>5</xq:f><xq:sqref>A1</xq:sqref></xf:cfRule></xf:conditionalFormatting></xf:conditionalFormattings></ext></extLst></worksheet>"#;
        let rules = load_for_tests(sheet, CONDITIONAL).expect("a load");
        assert_eq!(rules.len(), 1, "{rules:?}");
        let base = to_base_spelling(&rules[0].raw, CONDITIONAL, "A1", &rules[0].bindings)
            .expect("a base rule");
        assert_eq!(
            base,
            r#"<cfRule type="cellIs" operator="greaterThan" priority="1"><formula>5</formula></cfRule>"#
        );
        let raw = icon_set(1, 33);
        let root_prefix = xml::root_prefix(sheet);
        let edited = edit(
            sheet,
            CONDITIONAL,
            &root_prefix,
            "A1",
            1,
            "1",
            &["A1".to_string()],
            &raw,
            SHEET_PART,
            &mut Walk::unbounded(),
        )
        .expect("an edit");
        assert!(edited.contains("<xf:cfRule"), "{edited}");
        assert!(edited.contains("<xq:sqref>A1</xq:sqref>"), "{edited}");
        assert!(
            !edited.contains("x14:") && !edited.contains("xm:"),
            "{edited}"
        );
        assert!(xml_well_formed(edited.as_bytes()).is_ok(), "{edited}");
    }

    #[test]
    fn a_normalization_past_its_budget_stops_before_rewriting() {
        let sheet = r#"<worksheet><conditionalFormatting sqref="A1"><cfRule type="uniqueValues" priority="2"/></conditionalFormatting></worksheet>"#;
        let failure = normalize_sheet_work(sheet, SHEET_PART, 1).expect_err("a refused walk");
        assert_eq!(
            failure.reason,
            over_budget(
                vocabulary()
                    .limits
                    .edit_work_max_code_units
                    .saturating_sub(1)
            )
            .reason
        );
        let (out, work) =
            normalize_sheet_work(sheet, SHEET_PART, u64::MAX).expect("a normalization");
        assert!(out.contains(r#"priority="1""#), "{out}");
        assert!(
            work > u64::try_from(sheet.len()).expect("a length"),
            "the walks are charged across passes: {work}"
        );
    }

    #[test]
    fn a_post_walk_budget_refusal_counts_the_work_it_walked() {
        let sheet = r#"<worksheet xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main" xmlns:x14="http://schemas.microsoft.com/office/spreadsheetml/2009/9/main" xmlns:xm="http://schemas.microsoft.com/office/excel/2006/main"><sheetData><row r="1"><c r="A1"><v>1</v></c></row></sheetData><extLst><ext uri="x"><x14:conditionalFormattings><x14:conditionalFormatting sqref="A1"><x14:cfRule type="expression" priority="1"><xm:f>1</xm:f><xm:sqref>A1</xm:sqref></x14:cfRule></x14:conditionalFormatting></x14:conditionalFormattings></ext></extLst></worksheet>"#;
        let root_prefix = xml::root_prefix(sheet);
        let rules = load_for_tests(sheet, CONDITIONAL).expect("a load");
        let (ext_start, ext_end) = ext_lst_span(sheet, SHEET_PART)
            .expect("an extension span")
            .expect("an extension list");
        let pre = work_units(sheet)
            .saturating_add(work_units(&sheet[..ext_start]))
            .saturating_add(work_units(&sheet[ext_start..ext_end]));
        let dropped = BTreeSet::new();
        let mut walk = Walk::unbounded();
        rewrite_ext(
            sheet,
            CONDITIONAL,
            &root_prefix,
            SHEET_PART,
            &rules,
            &dropped,
            &mut walk,
        )
        .expect("a rewrite");
        let total = walk.spent;
        assert!(total > pre, "the walk performed work past its claims");
        let mut walk = Walk::new(0, pre);
        rewrite_ext(
            sheet,
            CONDITIONAL,
            &root_prefix,
            SHEET_PART,
            &rules,
            &dropped,
            &mut walk,
        )
        .expect("a refused rewrite");
        assert!(walk.exceeded());
        assert_eq!(walk.spent, total, "the performed walk is counted");
        assert_eq!(
            walk.failure().reason,
            over_budget(total).reason,
            "the failure names the work performed"
        );
    }

    #[test]
    fn positions_follow_document_order_when_the_extension_list_precedes_base_rules() {
        let sheet = r#"<worksheet xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main" xmlns:x14="http://schemas.microsoft.com/office/spreadsheetml/2009/9/main" xmlns:xm="http://schemas.microsoft.com/office/excel/2006/main"><extLst><ext uri="x"><x14:conditionalFormattings><x14:conditionalFormatting><x14:cfRule type="expression" priority="1"><xm:f>1</xm:f><xm:sqref>A1</xm:sqref></x14:cfRule></x14:conditionalFormatting></x14:conditionalFormattings></ext></extLst><conditionalFormatting sqref="A1"><cfRule type="expression" priority="2"><formula>2</formula></cfRule></conditionalFormatting></worksheet>"#;
        let rules = load_for_tests(sheet, CONDITIONAL).expect("a load");
        assert_eq!(rules.len(), 2, "{rules:?}");
        assert!(rules[0].raw.contains("<x14:cfRule"), "{rules:?}");
        let root_prefix = xml::root_prefix(sheet);
        let removed = remove(
            sheet,
            CONDITIONAL,
            &root_prefix,
            "A1",
            1,
            "1",
            SHEET_PART,
            &mut Walk::unbounded(),
        )
        .expect("a remove");
        assert!(!removed.contains("<x14:cfRule"), "{removed}");
        assert!(removed.contains("<formula>2</formula>"), "{removed}");
    }

    #[test]
    fn a_duplicate_extended_copy_is_removed_in_either_document_order() {
        let base = r#"<conditionalFormatting sqref="A1"><cfRule type="uniqueValues" priority="1"/></conditionalFormatting>"#;
        let ext = r#"<extLst><ext uri="{78C0D931-6437-407d-A8EE-F0AAD7539E65}" xmlns:x14="http://schemas.microsoft.com/office/spreadsheetml/2009/9/main" xmlns:xm="http://schemas.microsoft.com/office/excel/2006/main"><x14:conditionalFormattings><x14:conditionalFormatting><x14:cfRule type="uniqueValues" priority="1"><xm:sqref>A1</xm:sqref></x14:cfRule></x14:conditionalFormatting></x14:conditionalFormattings></ext></extLst>"#;
        for sheet in [
            format!("<worksheet>{base}{ext}</worksheet>"),
            format!("<worksheet>{ext}{base}</worksheet>"),
        ] {
            let cleaned = normalize_sheet(&sheet, SHEET_PART).expect("a normalized sheet");
            assert!(!cleaned.contains("x14:conditionalFormatting"), "{cleaned}");
            let rules = load_for_tests(&cleaned, CONDITIONAL).expect("a load");
            assert_eq!(rules.len(), 1, "{cleaned}");
            assert!(matches!(rules[0].origin, Origin::Base), "{rules:?}");
        }
    }

    #[test]
    fn an_edited_extended_rule_declares_its_prefix_in_the_branch_that_uses_it() {
        let sheet = r#"<worksheet xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main"><extLst><ext uri="a" xmlns:x14="http://schemas.microsoft.com/office/spreadsheetml/2009/9/main" xmlns:xm="http://schemas.microsoft.com/office/excel/2006/main"><x14:conditionalFormattings><x14:conditionalFormatting sqref="A1"><x14:cfRule type="cellIs" operator="greaterThan" priority="1"><xm:f>5</xm:f></x14:cfRule></x14:conditionalFormatting></x14:conditionalFormattings></ext><ext uri="b"><x14:conditionalFormattings><x14:conditionalFormatting sqref="B2"><x14:cfRule type="expression" priority="2"><xm:f>1</xm:f></x14:cfRule></x14:conditionalFormatting></x14:conditionalFormattings></ext></extLst></worksheet>"#;
        let raw = icon_set(1, 34);
        let root_prefix = xml::root_prefix(sheet);
        let edited = edit(
            sheet,
            CONDITIONAL,
            &root_prefix,
            "B2",
            1,
            "1",
            &["B2".to_string()],
            &raw,
            SHEET_PART,
            &mut Walk::unbounded(),
        )
        .expect("an edit");
        assert!(xml_well_formed(edited.as_bytes()).is_ok(), "{edited}");
        assert!(edited.contains("<x14:cfRule"), "{edited}");
    }

    #[test]
    fn a_malformed_other_rule_family_refuses_normalization() {
        let sheet = r#"<worksheet><conditionalFormatting sqref="A1"><cfRule type="uniqueValues" priority="1"/></conditionalFormatting><dataValidations><dataValidation type="whole" sqref="A1"><formula1>1</formula1></dataValidations></worksheet>"#;
        assert!(normalize_sheet(sheet, SHEET_PART).is_err());
    }

    #[test]
    fn editing_a_multi_range_rule_keeps_its_other_ranges() {
        let sheet = r#"<worksheet><conditionalFormatting sqref="A1 B2"><cfRule type="uniqueValues" priority="1"/></conditionalFormatting></worksheet>"#;
        let raw = r#"<cfRule type="duplicateValues" priority="0"/>"#;
        let root_prefix = xml::root_prefix(sheet);
        let edited = edit(
            sheet,
            CONDITIONAL,
            &root_prefix,
            "A1",
            1,
            "1",
            &["A1".to_string()],
            raw,
            SHEET_PART,
            &mut Walk::unbounded(),
        )
        .expect("an edit");
        assert!(edited.contains(r#"sqref="A1 B2""#), "{edited}");
        let ranges = rule_ranges(Some(&Value::String("A1 B2".to_string()))).expect("printed list");
        assert_eq!(
            ranges
                .iter()
                .map(|(_, label)| label.as_str())
                .collect::<Vec<_>>(),
            ["A1", "B2"]
        );
    }

    #[test]
    fn a_prefixed_worksheet_validation_rewrite_keeps_its_prefix() {
        let sheet = r#"<s:worksheet xmlns:s="http://schemas.openxmlformats.org/spreadsheetml/2006/main"><s:dataValidations count="2"><s:dataValidation type="whole" operator="greaterThan" sqref="A1"><s:formula1>1</s:formula1></s:dataValidation></s:dataValidations><s:extLst><s:ext uri="{78C0D931-6437-407d-A8EE-F0AAD7539E65}" xmlns:x14="http://schemas.microsoft.com/office/spreadsheetml/2009/9/main" xmlns:xm="http://schemas.microsoft.com/office/excel/2006/main"><x14:dataValidations count="1"><x14:dataValidation type="whole" operator="greaterThan"><x14:formula1><xm:f>1</xm:f></x14:formula1><xm:sqref>A1</xm:sqref></x14:dataValidation></x14:dataValidations></s:ext></s:extLst></s:worksheet>"#;
        let cleaned = normalize_sheet(sheet, SHEET_PART).expect("a normalized sheet");
        let rules = load_for_tests(&cleaned, VALIDATION).expect("a load");
        assert_eq!(rules.len(), 1, "{cleaned}");
        assert!(matches!(rules[0].origin, Origin::Base), "{rules:?}");
        assert!(
            cleaned.contains(r#"<s:dataValidations count="1">"#),
            "{cleaned}"
        );
        assert!(cleaned.contains("</s:dataValidations>"), "{cleaned}");
        assert!(!cleaned.contains("<dataValidations"), "{cleaned}");
        assert!(!cleaned.contains("</dataValidations>"), "{cleaned}");
        assert!(xml_well_formed(cleaned.as_bytes()).is_ok(), "{cleaned}");
    }

    #[test]
    fn priorities_are_normalized_across_base_and_extended_rules() {
        let sheet = r#"<worksheet><conditionalFormatting sqref="A1"><cfRule type="uniqueValues" priority="2"/></conditionalFormatting><extLst><ext uri="{78C0D931-6437-407d-A8EE-F0AAD7539E65}" xmlns:x14="http://schemas.microsoft.com/office/spreadsheetml/2009/9/main" xmlns:xm="http://schemas.microsoft.com/office/excel/2006/main"><x14:conditionalFormattings><x14:conditionalFormatting><x14:cfRule type="expression"><xm:f>1</xm:f><xm:sqref>B2</xm:sqref></x14:cfRule><x14:cfRule type="expression" priority="1"><xm:f>2</xm:f><xm:sqref>C3</xm:sqref></x14:cfRule></x14:conditionalFormatting></x14:conditionalFormattings></ext></extLst></worksheet>"#;
        let cleaned = normalize_sheet(sheet, SHEET_PART).expect("a normalized sheet");
        let rules = load_for_tests(&cleaned, CONDITIONAL).expect("normalized rules");
        assert_eq!(
            rules.iter().map(|rule| rule.priority).collect::<Vec<_>>(),
            [Some(2), Some(3), Some(1)]
        );
        let mut priorities: Vec<u64> = rules.iter().filter_map(|rule| rule.priority).collect();
        priorities.sort_unstable();
        assert_eq!(priorities, [1, 2, 3]);
        assert!(xml_well_formed(cleaned.as_bytes()).is_ok(), "{cleaned}");
    }

    #[test]
    fn nested_same_name_rule_containers_do_not_panic() {
        let sheet = r#"<worksheet><conditionalFormatting sqref="A1"><conditionalFormatting sqref="B2"><cfRule type="uniqueValues" priority="3"/></conditionalFormatting><cfRule type="duplicateValues" priority="1"/></conditionalFormatting></worksheet>"#;
        let cleaned = normalize_sheet(sheet, SHEET_PART).expect("a normalized sheet");
        assert!(cleaned.contains(r#"sqref="A1""#), "{cleaned}");
        assert!(cleaned.contains(r#"sqref="B2""#), "{cleaned}");
        assert!(cleaned.contains("uniqueValues"), "{cleaned}");
        assert!(cleaned.contains("duplicateValues"), "{cleaned}");
        assert!(
            load_for_tests(&cleaned, CONDITIONAL)
                .expect("a load")
                .iter()
                .map(|rule| rule.sqref.as_str())
                .collect::<Vec<_>>()
                == ["B2", "A1"],
            "{cleaned}"
        );
        assert!(xml_well_formed(cleaned.as_bytes()).is_ok(), "{cleaned}");
        let edited = edit(
            sheet,
            CONDITIONAL,
            &xml::root_prefix(sheet),
            "A1",
            1,
            "1",
            &["A1".to_string()],
            r#"<cfRule type="uniqueValues"/>"#,
            SHEET_PART,
            &mut Walk::unbounded(),
        )
        .expect("an edit");
        assert!(edited.contains("<cfRule type=\"uniqueValues\""), "{edited}");
        assert!(edited.contains(r#"sqref="B2""#), "{edited}");
        assert!(!edited.contains("duplicateValues"), "{edited}");
        assert!(xml_well_formed(edited.as_bytes()).is_ok(), "{edited}");
    }

    #[test]
    fn a_deeply_nested_sheet_is_refused_as_too_deep() {
        let max = vocabulary().limits.xml_element_depth_max;
        let mut sheet = String::from("<worksheet><sheetData/>");
        for _ in 0..=max {
            sheet.push_str(r#"<conditionalFormatting sqref="A1">"#);
        }
        sheet.push_str(r#"<cfRule type="uniqueValues" priority="1"/>"#);
        for _ in 0..=max {
            sheet.push_str("</conditionalFormatting>");
        }
        sheet.push_str("</worksheet>");
        let failure = normalize_sheet(&sheet, SHEET_PART).expect_err("a too-deep refusal");
        assert_eq!(failure.reason, too_deep_note(SHEET_PART));
        assert!(!failure.is_usage());
    }

    #[test]
    fn a_deeply_nested_rule_body_is_refused_as_too_deep() {
        let max = vocabulary().limits.xml_element_depth_max;
        let mut nesting = String::new();
        for _ in 0..=max {
            nesting.push_str("<n>");
        }
        for _ in 0..=max {
            nesting.push_str("</n>");
        }
        let sheet = format!(
            r#"<worksheet><conditionalFormatting sqref="A1"><cfRule type="expression" priority="1">{nesting}</cfRule></conditionalFormatting></worksheet>"#
        );
        let failure = normalize_sheet(&sheet, SHEET_PART).expect_err("a too-deep refusal");
        assert_eq!(failure.reason, too_deep_note(SHEET_PART));
        let bindings = RuleNamespaces::new("", &[]);
        let raw = format!(r#"<cfRule type="expression" priority="1">{nesting}</cfRule>"#);
        let failure = normalize_base_rule(&raw, &bindings, &HashMap::new(), SHEET_PART)
            .expect_err("a too-deep rule");
        assert_eq!(failure.reason, too_deep_note(SHEET_PART));
    }

    #[test]
    fn an_extended_rule_at_the_depth_bound_is_rewritten() {
        let max = vocabulary().limits.xml_element_depth_max;
        let head = r#"<worksheet xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main" xmlns:x14="http://schemas.microsoft.com/office/spreadsheetml/2009/9/main" xmlns:xm="http://schemas.microsoft.com/office/excel/2006/main"><extLst><ext uri="x">"#;
        let rule = r#"<x14:conditionalFormatting sqref="A1"><x14:cfRule type="uniqueValues" priority="5"/></x14:conditionalFormatting>"#;
        let tail = r"</ext></extLst></worksheet>";
        let containers = max - nesting_depth(head) - nesting_depth(rule);
        let sheet = format!(
            "{head}{}{rule}{}{tail}",
            "<x14:conditionalFormattings>".repeat(containers),
            "</x14:conditionalFormattings>".repeat(containers),
        );
        assert_eq!(nesting_depth(&sheet), max);
        let normalized = normalize_sheet(&sheet, SHEET_PART).expect("a normalized sheet");
        assert!(normalized.contains(r#"priority="1""#), "{normalized}");
    }

    #[test]
    fn duplicate_base_rules_are_dropped_by_normalization() {
        let sheet = r#"<worksheet><conditionalFormatting sqref="A1"><cfRule type="uniqueValues" priority="1"/><cfRule type="uniqueValues" priority="2"/></conditionalFormatting></worksheet>"#;
        let cleaned = normalize_sheet(sheet, SHEET_PART).expect("a normalized sheet");
        assert!(
            cleaned.contains(r#"<cfRule type="uniqueValues" priority="1"/>"#),
            "{cleaned}"
        );
        assert!(!cleaned.contains(r#"priority="2""#), "{cleaned}");
    }

    #[test]
    fn rule_edits_refuse_unclosed_rule_markup() {
        let sheet = r#"<worksheet><conditionalFormatting sqref="A1"><cfRule type="uniqueValues" priority="1"></conditionalFormatting></worksheet>"#;
        let root_prefix = xml::root_prefix(sheet);
        assert!(
            edit(
                sheet,
                CONDITIONAL,
                &root_prefix,
                "A1",
                1,
                "1",
                &["A1".to_string()],
                r#"<cfRule type="duplicateValues"/>"#,
                SHEET_PART,
                &mut Walk::unbounded(),
            )
            .is_err()
        );
        assert!(
            remove(
                sheet,
                CONDITIONAL,
                &root_prefix,
                "A1",
                1,
                "1",
                SHEET_PART,
                &mut Walk::unbounded()
            )
            .is_err()
        );
        assert!(normalize_sheet(sheet, SHEET_PART).is_err());
        let unclosed_sqref = r#"<worksheet xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main" xmlns:x14="http://schemas.microsoft.com/office/spreadsheetml/2009/9/main" xmlns:xm="http://schemas.microsoft.com/office/excel/2006/main"><extLst><ext uri="x"><x14:conditionalFormattings><x14:conditionalFormatting><x14:cfRule type="expression"><xm:sqref>A1</x14:cfRule></x14:conditionalFormatting></x14:conditionalFormattings></ext></extLst></worksheet>"#;
        assert!(normalize_sheet(unclosed_sqref, SHEET_PART).is_err());
    }

    #[test]
    fn a_declared_foreign_binding_is_not_taken_for_the_extended_namespace() {
        let sheet = r#"<worksheet xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main" xmlns:x14="urn:other" xmlns:e="http://schemas.microsoft.com/office/spreadsheetml/2009/9/main" xmlns:xm="http://schemas.microsoft.com/office/excel/2006/main"><extLst><ext uri="x"><x14:conditionalFormattings><x14:conditionalFormatting sqref="A1"><x14:cfRule type="expression"><xm:f>1</xm:f></x14:cfRule></x14:conditionalFormatting></x14:conditionalFormattings><e:conditionalFormattings><e:conditionalFormatting sqref="B2"><e:cfRule type="expression"><xm:f>2</xm:f></e:cfRule></e:conditionalFormatting></e:conditionalFormattings></ext></extLst></worksheet>"#;
        let rules = load_for_tests(sheet, CONDITIONAL).expect("a load");
        assert_eq!(rules.len(), 1, "{rules:?}");
        assert_eq!(rules[0].sqref, "B2");
        let cleaned = normalize_sheet(sheet, SHEET_PART).expect("a normalized sheet");
        assert!(cleaned.contains("<x14:cfRule"), "{cleaned}");
        assert!(cleaned.contains("<e:cfRule"), "{cleaned}");
    }

    #[test]
    fn equivalent_data_bar_colours_normalize_to_one_rule() {
        let base = r#"<conditionalFormatting sqref="A1"><cfRule type="dataBar" priority="1"><dataBar><cfvo type="min"/><cfvo type="max"/></dataBar></cfRule></conditionalFormatting>"#;
        let ext = r#"<extLst><ext uri="{78C0D931-6437-407d-A8EE-F0AAD7539E65}" xmlns:x14="http://schemas.microsoft.com/office/spreadsheetml/2009/9/main" xmlns:xm="http://schemas.microsoft.com/office/excel/2006/main"><x14:conditionalFormattings><x14:conditionalFormatting><x14:cfRule type="dataBar" priority="1"><x14:dataBar><x14:cfvo type="autoMin"/><x14:cfvo type="autoMax"/><x14:fillColor rgb="FF638EC6"/></x14:dataBar><xm:sqref>A1</xm:sqref></x14:cfRule></x14:conditionalFormatting></x14:conditionalFormattings></ext></extLst>"#;
        for sheet in [
            format!("<worksheet>{base}{ext}</worksheet>"),
            format!("<worksheet>{ext}{base}</worksheet>"),
        ] {
            let cleaned = normalize_sheet(&sheet, SHEET_PART).expect("a normalized sheet");
            let rules = load_for_tests(&cleaned, CONDITIONAL).expect("a load");
            assert_eq!(rules.len(), 1, "{cleaned}");
            assert!(!cleaned.contains("<x14:cfRule"), "{cleaned}");
        }
    }

    #[test]
    fn a_prefix_declared_more_than_once_is_still_matched() {
        let sheet = r#"<worksheet xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main" xmlns:x14="http://schemas.microsoft.com/office/spreadsheetml/2009/9/main"><extLst><ext uri="x"><x14:conditionalFormattings><x14:conditionalFormatting sqref="A1"><x14:cfRule type="expression" priority="1"><xm:f>1</xm:f></x14:cfRule></x14:conditionalFormatting></x14:conditionalFormattings></ext></extLst><custom xmlns:x14="urn:other"/></worksheet>"#;
        let rules = load_for_tests(sheet, CONDITIONAL).expect("a load");
        assert_eq!(rules.len(), 1, "{rules:?}");
    }

    #[test]
    fn extended_rules_follow_the_shared_containment() {
        let sheet = r#"<worksheet xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main" xmlns:x14="http://schemas.microsoft.com/office/spreadsheetml/2009/9/main" xmlns:xm="http://schemas.microsoft.com/office/excel/2006/main"><extLst><ext uri="x"><x14:conditionalFormattings><x14:conditionalFormatting sqref="A1"><x14:cfRule type="expression" priority="1"><xm:f>1</xm:f></x14:cfRule><wrap><x14:cfRule type="expression" priority="2"><xm:f>2</xm:f></x14:cfRule></wrap></x14:conditionalFormatting><x14:conditionalFormatting sqref="B2"><wrap><x14:cfRule type="expression" priority="3"><xm:f>3</xm:f></x14:cfRule></wrap><x14:cfRule type="expression" priority="4"><xm:f>4</xm:f></x14:cfRule></x14:conditionalFormatting></x14:conditionalFormattings><x14:conditionalFormattings><x14:conditionalFormatting sqref="C3"><x14:cfRule type="expression" priority="5"><xm:f>5</xm:f></x14:cfRule></x14:conditionalFormatting></x14:conditionalFormattings></ext></extLst><x14:conditionalFormattings><x14:conditionalFormatting sqref="D4"><x14:cfRule type="expression" priority="6"><xm:f>6</xm:f></x14:cfRule></x14:conditionalFormatting></x14:conditionalFormattings></worksheet>"#;
        let rules = load_for_tests(sheet, CONDITIONAL).expect("a load");
        assert_eq!(
            rules
                .iter()
                .map(|rule| rule.sqref.as_str())
                .collect::<Vec<_>>(),
            ["A1", "B2", "C3"],
            "{rules:?}"
        );
    }

    #[test]
    fn nested_extended_conditional_containers_rewrite_and_remove_their_rules() {
        let sheet = r#"<worksheet xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main" xmlns:x14="http://schemas.microsoft.com/office/spreadsheetml/2009/9/main" xmlns:xm="http://schemas.microsoft.com/office/excel/2006/main"><extLst><ext uri="x"><x14:conditionalFormattings sqref="A1" count="2"><x14:conditionalFormattings sqref="B2" count="1"><x14:conditionalFormatting><x14:cfRule type="expression" priority="3"><xm:f>1</xm:f></x14:cfRule></x14:conditionalFormatting></x14:conditionalFormattings><x14:conditionalFormatting><x14:cfRule type="expression" priority="1"><xm:f>2</xm:f></x14:cfRule></x14:conditionalFormatting></x14:conditionalFormattings></ext></extLst></worksheet>"#;
        let root_prefix = xml::root_prefix(sheet);
        let cleaned = normalize_sheet(sheet, SHEET_PART).expect("a normalized sheet");
        assert!(
            cleaned.contains(r#"<x14:conditionalFormattings sqref="B2""#),
            "{cleaned}"
        );
        assert!(
            cleaned.contains(r#"priority="2""#) && cleaned.contains(r#"priority="1""#),
            "{cleaned}"
        );
        assert!(cleaned.contains("<xm:f>1</xm:f>"), "{cleaned}");
        assert!(cleaned.contains("<xm:f>2</xm:f>"), "{cleaned}");
        assert!(xml_well_formed(cleaned.as_bytes()).is_ok(), "{cleaned}");
        let removed = remove(
            sheet,
            CONDITIONAL,
            &root_prefix,
            "B2",
            1,
            "1",
            SHEET_PART,
            &mut Walk::unbounded(),
        )
        .expect("a removal");
        assert!(!removed.contains("sqref=\"B2\""), "{removed}");
        assert!(!removed.contains("<xm:f>1</xm:f>"), "{removed}");
        assert!(removed.contains("<xm:f>2</xm:f>"), "{removed}");
        assert!(xml_well_formed(removed.as_bytes()).is_ok(), "{removed}");
    }

    #[test]
    fn rule_ranges_resolve_like_the_reading() {
        let sheet = r#"<worksheet xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main" xmlns:x14="http://schemas.microsoft.com/office/spreadsheetml/2009/9/main" xmlns:xm="http://schemas.microsoft.com/office/excel/2006/main"><extLst><ext uri="x"><x14:conditionalFormattings sqref="D4"><x14:conditionalFormatting sqref="A1"><x14:cfRule type="expression"><xm:f>1</xm:f><xm:sqref/><xm:sqref>B2</xm:sqref></x14:cfRule><x14:cfRule type="expression"><xm:f>2</xm:f><xm:sqref/></x14:cfRule></x14:conditionalFormatting><x14:conditionalFormatting><x14:cfRule type="expression"><xm:f>3</xm:f></x14:cfRule></x14:conditionalFormatting></x14:conditionalFormattings></ext></extLst></worksheet>"#;
        let rules = load_for_tests(sheet, CONDITIONAL).expect("a load");
        assert_eq!(
            rules
                .iter()
                .map(|rule| rule.sqref.as_str())
                .collect::<Vec<_>>(),
            ["B2", "A1", "D4"],
            "{rules:?}"
        );
    }

    #[test]
    fn nested_rule_containers_inherit_the_nearest_stated_range() {
        let base = r#"<worksheet><conditionalFormatting sqref="A1"><conditionalFormatting><cfRule type="expression" priority="1"><formula>1</formula></cfRule></conditionalFormatting></conditionalFormatting></worksheet>"#;
        let rules = load_for_tests(base, CONDITIONAL).expect("a load");
        assert_eq!(rules.len(), 1);
        assert_eq!(rules[0].sqref, "A1");
        let extended = r#"<worksheet xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main" xmlns:x14="http://schemas.microsoft.com/office/spreadsheetml/2009/9/main" xmlns:xm="http://schemas.microsoft.com/office/excel/2006/main"><extLst><ext uri="x"><x14:conditionalFormattings sqref="A1"><x14:conditionalFormattings><x14:conditionalFormatting><x14:cfRule type="expression" priority="1"><xm:f>1</xm:f></x14:cfRule></x14:conditionalFormatting></x14:conditionalFormattings></x14:conditionalFormattings></ext></extLst></worksheet>"#;
        let rules = load_for_tests(extended, CONDITIONAL).expect("a load");
        assert_eq!(rules.len(), 1);
        assert_eq!(rules[0].sqref, "A1");
    }

    #[test]
    fn an_entry_missing_xm_sqref_gets_a_declared_sqref_child() {
        let single = r#"<worksheet xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main" xmlns:x14="http://schemas.microsoft.com/office/spreadsheetml/2009/9/main"><extLst><ext uri="{78C0D931-6437-407d-A8EE-F0AAD7539E65}"><x14:conditionalFormattings sqref="A1"><x14:conditionalFormatting><x14:cfRule type="expression"><xm:f>1</xm:f></x14:cfRule></x14:conditionalFormatting></x14:conditionalFormattings></ext></extLst></worksheet>"#;
        let uri = vocabulary().namespaces.uri("xm", 0);
        let declaration = format!(r#"xmlns:xm="{uri}""#);
        let cleaned = normalize_sheet(single, SHEET_PART).expect("a normalized sheet");
        assert!(
            cleaned.contains(&format!("<x14:conditionalFormatting {declaration}>")),
            "{cleaned}"
        );
        assert!(
            cleaned.contains("</x14:cfRule><xm:sqref>A1</xm:sqref></x14:conditionalFormatting>"),
            "{cleaned}"
        );
        assert!(xml_well_formed(cleaned.as_bytes()).is_ok(), "{cleaned}");
        let split = r#"<worksheet xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main" xmlns:x14="http://schemas.microsoft.com/office/spreadsheetml/2009/9/main"><extLst><ext uri="{78C0D931-6437-407d-A8EE-F0AAD7539E65}"><x14:conditionalFormattings><x14:conditionalFormatting><x14:cfRule type="expression"><xm:f>1</xm:f><xm:sqref>A1</xm:sqref></x14:cfRule><x14:cfRule type="expression"><xm:f>2</xm:f><xm:sqref>B2</xm:sqref></x14:cfRule></x14:conditionalFormatting></x14:conditionalFormattings></ext></extLst></worksheet>"#;
        let split_cleaned = normalize_sheet(split, SHEET_PART).expect("a normalized sheet");
        assert!(
            split_cleaned.contains("<xm:sqref>A1</xm:sqref>"),
            "{split_cleaned}"
        );
        assert!(
            split_cleaned.contains("<xm:sqref>B2</xm:sqref>"),
            "{split_cleaned}"
        );
        assert!(
            xml_well_formed(split_cleaned.as_bytes()).is_ok(),
            "{split_cleaned}"
        );
    }

    #[test]
    fn a_root_prefix_colliding_with_the_extended_prefix_keeps_distinct_declarations() {
        let bindings = RuleNamespaces::synthetic("x14");
        let mut prefixes: Vec<&str> = bindings
            .bindings()
            .iter()
            .map(|(prefix, _)| prefix.as_str())
            .collect();
        prefixes.sort_unstable();
        prefixes.dedup();
        assert_eq!(prefixes.len(), bindings.bindings().len(), "{bindings:?}");
        assert_eq!(bindings.main_prefix(), "x14");
        assert_ne!(bindings.x14_prefix(), "x14");
        let sheet = r#"<x14:worksheet xmlns:x14="http://schemas.openxmlformats.org/spreadsheetml/2006/main"><x14:sheetData/></x14:worksheet>"#;
        let raw = icon_set(0, 34);
        let edited = add(
            sheet,
            CONDITIONAL,
            "x14",
            &["A1".to_string()],
            &raw,
            SHEET_PART,
            &mut Walk::unbounded(),
        )
        .expect("an add");
        assert!(xml_well_formed(edited.as_bytes()).is_ok(), "{edited}");
        assert_eq!(
            load_for_tests(&edited, CONDITIONAL).expect("a load").len(),
            1
        );
    }

    #[test]
    fn a_validation_without_an_error_style_matches_one_stating_stop() {
        let sheet = r#"<worksheet><dataValidations count="2"><dataValidation type="whole" sqref="A1"><formula1>1</formula1></dataValidation></dataValidations><extLst><ext uri="{78C0D931-6437-407d-A8EE-F0AAD7539E65}" xmlns:x14="http://schemas.microsoft.com/office/spreadsheetml/2009/9/main" xmlns:xm="http://schemas.microsoft.com/office/excel/2006/main"><x14:dataValidations count="1"><x14:dataValidation type="whole" errorStyle="stop"><x14:formula1><xm:f>1</xm:f></x14:formula1><xm:sqref>A1</xm:sqref></x14:dataValidation></x14:dataValidations></ext></extLst></worksheet>"#;
        let cleaned = normalize_sheet(sheet, SHEET_PART).expect("a normalized sheet");
        let rules = load_for_tests(&cleaned, VALIDATION).expect("a load");
        assert_eq!(rules.len(), 1, "{cleaned}");
        assert!(matches!(rules[0].origin, Origin::Base), "{rules:?}");
    }

    #[test]
    fn a_new_extended_rule_lands_in_the_last_matching_extension_container() {
        let ext = format!(
            r#"<extLst><ext uri="{uri}" xmlns:x14="http://schemas.microsoft.com/office/spreadsheetml/2009/9/main" xmlns:xm="http://schemas.microsoft.com/office/excel/2006/main"><x14:conditionalFormattings><x14:conditionalFormatting><x14:cfRule type="expression" priority="1"><xm:f>1</xm:f><xm:sqref>A1</xm:sqref></x14:cfRule></x14:conditionalFormatting></x14:conditionalFormattings><x14:conditionalFormattings><x14:conditionalFormatting><x14:cfRule type="expression" priority="2"><xm:f>2</xm:f><xm:sqref>B2</xm:sqref></x14:cfRule></x14:conditionalFormatting></x14:conditionalFormattings></ext></extLst>"#,
            uri = xlsx_conditional_ext_uri(),
        );
        let sheet = format!("<worksheet>{ext}</worksheet>");
        let raw = icon_set(0, 34);
        let edited = add(
            &sheet,
            CONDITIONAL,
            "",
            &["C3".to_string()],
            &raw,
            SHEET_PART,
            &mut Walk::unbounded(),
        )
        .expect("an add");
        let rules = load_for_tests(&edited, CONDITIONAL).expect("a load");
        assert_eq!(
            rules
                .iter()
                .map(|rule| rule.sqref.as_str())
                .collect::<Vec<_>>(),
            ["A1", "B2", "C3"]
        );
        assert_eq!(
            rules.iter().map(|rule| rule.priority).collect::<Vec<_>>(),
            [Some(1), Some(2), Some(3)]
        );
    }

    #[test]
    fn a_new_extended_rule_joins_the_last_container_under_any_extension_uri() {
        let uri = xlsx_conditional_ext_uri();
        let sheet = format!(
            r#"<worksheet xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main" xmlns:x14="http://schemas.microsoft.com/office/spreadsheetml/2009/9/main" xmlns:xm="http://schemas.microsoft.com/office/excel/2006/main"><extLst><ext uri="{uri}"/><ext uri="other"><x14:conditionalFormattings><x14:conditionalFormatting><x14:cfRule type="expression" priority="1"><xm:f>1</xm:f><xm:sqref>A1</xm:sqref></x14:cfRule></x14:conditionalFormatting></x14:conditionalFormattings></ext></extLst></worksheet>"#
        );
        let raw = icon_set(0, 34);
        let edited = add(
            &sheet,
            CONDITIONAL,
            "",
            &["C3".to_string()],
            &raw,
            SHEET_PART,
            &mut Walk::unbounded(),
        )
        .expect("an add");
        let rules = load_for_tests(&edited, CONDITIONAL).expect("a load");
        assert_eq!(
            rules
                .iter()
                .map(|rule| rule.sqref.as_str())
                .collect::<Vec<_>>(),
            ["A1", "C3"]
        );
        assert_eq!(
            rules.iter().map(|rule| rule.priority).collect::<Vec<_>>(),
            [Some(1), Some(2)]
        );
        let old = edited
            .find("<xm:sqref>A1</xm:sqref>")
            .expect("the old range");
        let new = edited
            .find("<xm:sqref>C3</xm:sqref>")
            .expect("the new range");
        assert!(old < new, "{edited}");
    }

    #[test]
    fn appending_an_extended_rule_keeps_a_shadowed_outer_binding() {
        let x14 = vocabulary().namespaces.uri("x14", 0);
        let xm = vocabulary().namespaces.uri("xm", 0);
        let sheet = format!(
            r#"<worksheet xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main"><extLst><ext uri="other" xmlns:xf="urn:other" xmlns:xq="urn:other2"><xf:conditionalFormattings xmlns:xf="{x14}" xmlns:xq="{xm}"><xf:conditionalFormatting><xf:cfRule type="expression" priority="1"><xq:f>1</xq:f><xq:sqref>A1</xq:sqref></xf:cfRule></xf:conditionalFormatting></xf:conditionalFormattings></ext></extLst></worksheet>"#
        );
        let raw = icon_set(0, 34);
        let edited = add(
            &sheet,
            CONDITIONAL,
            "",
            &["C3".to_string()],
            &raw,
            SHEET_PART,
            &mut Walk::unbounded(),
        )
        .expect("an add");
        assert!(edited.contains(r#"xmlns:xf="urn:other""#), "{edited}");
        assert_eq!(
            load_for_tests(&edited, CONDITIONAL).expect("a load").len(),
            2
        );
        assert!(xml_well_formed(edited.as_bytes()).is_ok(), "{edited}");
    }

    #[test]
    fn rewriting_grouped_base_rules_keeps_the_block_open_tag() {
        let sheet = r#"<worksheet xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main"><conditionalFormatting sqref="A1" note="keep" xmlns:u="urn:u"><cfRule type="expression" priority="5"><formula>1</formula></cfRule><cfRule type="expression" priority="6"><formula>2</formula></cfRule></conditionalFormatting></worksheet>"#;
        let cleaned = normalize_sheet(sheet, SHEET_PART).expect("a normalized sheet");
        assert!(
            cleaned.contains(r#"<conditionalFormatting sqref="A1" note="keep" xmlns:u="urn:u">"#),
            "{cleaned}"
        );
        assert!(cleaned.contains(r#"priority="1""#), "{cleaned}");
        assert!(cleaned.contains(r#"priority="2""#), "{cleaned}");
        assert!(xml_well_formed(cleaned.as_bytes()).is_ok(), "{cleaned}");
    }

    #[test]
    fn a_regrouped_base_rule_does_not_reuse_another_range_open_tag() {
        let sheet = r#"<worksheet xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main"><conditionalFormatting sqref="A1" note="keep" xmlns:u="urn:u"><cfRule type="uniqueValues" priority="1"/></conditionalFormatting></worksheet>"#;
        let raw = r#"<cfRule type="duplicateValues"/>"#;
        let edited = edit(
            sheet,
            CONDITIONAL,
            &xml::root_prefix(sheet),
            "A1",
            1,
            "1",
            &["B2".to_string()],
            raw,
            SHEET_PART,
            &mut Walk::unbounded(),
        )
        .expect("an edit");
        assert!(edited.contains(r#"sqref="B2""#), "{edited}");
        assert!(!edited.contains("xmlns:u"), "{edited}");
    }

    #[test]
    fn an_untouched_extended_validation_keeps_its_bytes() {
        let sheet = r#"<worksheet xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main" xmlns:x14="http://schemas.microsoft.com/office/spreadsheetml/2009/9/main" xmlns:xm="http://schemas.microsoft.com/office/excel/2006/main"><extLst><ext uri="{78C0D931-6437-407d-A8EE-F0AAD7539E65}"><x14:dataValidations count="1" sqref="A1"><x14:dataValidation type="whole" operator="greaterThan"><x14:formula1><xm:f>1</xm:f></x14:formula1></x14:dataValidation></x14:dataValidations></ext></extLst></worksheet>"#;
        let raw = r#"<dataValidation type="whole" operator="greaterThan"><formula1>5</formula1></dataValidation>"#;
        let root_prefix = xml::root_prefix(sheet);
        let added = add(
            sheet,
            VALIDATION,
            &root_prefix,
            &["B2".to_string()],
            raw,
            SHEET_PART,
            &mut Walk::unbounded(),
        )
        .expect("an add");
        assert!(
            added.contains(
                r#"<x14:dataValidation type="whole" operator="greaterThan"><x14:formula1><xm:f>1</xm:f></x14:formula1></x14:dataValidation>"#
            ),
            "{added}"
        );
        assert!(xml_well_formed(added.as_bytes()).is_ok(), "{added}");
    }

    #[test]
    fn editing_an_extended_rule_to_base_converts_overlapping_extended_rules() {
        let sheet = r#"<worksheet xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main" xmlns:x14="http://schemas.microsoft.com/office/spreadsheetml/2009/9/main" xmlns:xm="http://schemas.microsoft.com/office/excel/2006/main"><extLst><ext uri="{78C0D931-6437-407d-A8EE-F0AAD7539E65}"><x14:conditionalFormattings><x14:conditionalFormatting><x14:cfRule type="expression" priority="1"><xm:f>1</xm:f><xm:sqref>B2:C3</xm:sqref></x14:cfRule><x14:cfRule type="expression" priority="2"><xm:f>2</xm:f><xm:sqref>A1:B2</xm:sqref></x14:cfRule><x14:cfRule type="expression" priority="3"><xm:f>3</xm:f><xm:sqref>D4</xm:sqref></x14:cfRule></x14:conditionalFormatting></x14:conditionalFormattings></ext></extLst></worksheet>"#;
        let raw = r#"<cfRule type="expression"><formula>9</formula></cfRule>"#;
        let edited = edit(
            sheet,
            CONDITIONAL,
            &xml::root_prefix(sheet),
            "A1:B2",
            1,
            "1",
            &["A1:B2".to_string()],
            raw,
            SHEET_PART,
            &mut Walk::unbounded(),
        )
        .expect("an edit");
        let rules = load_for_tests(&edited, CONDITIONAL).expect("an edited sheet");
        assert_eq!(rules.len(), 3, "{rules:?}");
        assert!(matches!(rules[0].origin, Origin::Base), "{rules:?}");
        assert!(matches!(rules[1].origin, Origin::Base), "{rules:?}");
        assert!(matches!(rules[2].origin, Origin::Extended(_)), "{rules:?}");
        assert_eq!(
            rules.iter().map(|rule| rule.priority).collect::<Vec<_>>(),
            [Some(1), Some(2), Some(3)]
        );
        assert!(edited.contains(r#"sqref="B2:C3""#), "{edited}");
        assert!(edited.contains(r#"sqref="A1:B2""#), "{edited}");
        assert!(xml_well_formed(edited.as_bytes()).is_ok(), "{edited}");
    }

    #[test]
    fn a_validation_with_its_own_xm_sqref_child_rewrites_that_child() {
        let sheet = r#"<worksheet xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main" xmlns:x14="http://schemas.microsoft.com/office/spreadsheetml/2009/9/main" xmlns:xm="http://schemas.microsoft.com/office/excel/2006/main"><extLst><ext uri="{78C0D931-6437-407d-A8EE-F0AAD7539E65}"><x14:dataValidations count="1"><x14:dataValidation type="whole"><x14:formula1><xm:f>1</xm:f></x14:formula1><xm:sqref>A1</xm:sqref></x14:dataValidation></x14:dataValidations></ext></extLst></worksheet>"#;
        let mut rules = load_for_tests(sheet, VALIDATION).expect("a load");
        rules[0].sqref = "B2".to_string();
        let mut walk = Walk::unbounded();
        let out = rewrite_ext(
            sheet,
            VALIDATION,
            &xml::root_prefix(sheet),
            SHEET_PART,
            &rules,
            &BTreeSet::new(),
            &mut walk,
        )
        .expect("a rewrite");
        assert!(out.contains("<xm:sqref>B2</xm:sqref>"), "{out}");
        assert!(!out.contains("sqref=\"B2\""), "{out}");
    }

    #[test]
    fn a_locally_prefixed_base_container_rule_is_normalized_to_the_root_spelling() {
        let main = "http://schemas.openxmlformats.org/spreadsheetml/2006/main";
        let sheet = format!(
            r#"<worksheet xmlns="{main}"><conditionalFormatting sqref="A1"><conditionalFormatting xmlns:c="{main}" xmlns:xr="urn:xr"><c:cfRule type="uniqueValues" priority="2" xr:uid="u"/><c:cfRule type="uniqueValues" priority="1"/></conditionalFormatting></conditionalFormatting></worksheet>"#
        );
        let cleaned = normalize_sheet(&sheet, SHEET_PART).expect("a normalized sheet");
        assert!(xml_well_formed(cleaned.as_bytes()).is_ok(), "{cleaned}");
        assert!(!cleaned.contains("c:cfRule"), "{cleaned}");
        assert!(
            cleaned.contains("<cfRule type=\"uniqueValues\" priority=\"1\" xr:uid=\"u\""),
            "{cleaned}"
        );
        assert!(cleaned.contains(r#"xmlns:xr="urn:xr""#), "{cleaned}");
    }

    #[test]
    fn a_base_rule_keeps_locally_rebound_names_in_their_namespace() {
        let main = vocabulary().namespaces.uri("spreadsheetml", 0);
        let sheet = format!(
            r#"<s:worksheet xmlns:s="{main}" xmlns:c="{main}" xmlns="{main}"><s:conditionalFormatting sqref="A1"><s:cfRule type="uniqueValues" priority="2" xmlns="urn:foreign"><formula>1</formula></s:cfRule><s:cfRule type="duplicateValues" priority="1"><c:formula xmlns:c="urn:foreign">2</c:formula></s:cfRule></s:conditionalFormatting></s:worksheet>"#
        );
        let cleaned = normalize_sheet(&sheet, SHEET_PART).expect("a normalized sheet");
        assert!(xml_well_formed(cleaned.as_bytes()).is_ok(), "{cleaned}");
        assert!(cleaned.contains("<formula>1</formula>"), "{cleaned}");
        assert!(
            cleaned.contains("<c:formula xmlns:c=\"urn:foreign\">2</c:formula>"),
            "{cleaned}"
        );
        assert!(!cleaned.contains("<s:formula"), "{cleaned}");
    }

    #[test]
    fn normalize_base_rule_declares_a_repeated_foreign_prefix_once() {
        let bindings = RuleNamespaces::new("", &[vec![("p".to_string(), "urn:p".to_string())]]);
        let raw = r#"<cfRule type="expression" priority="1"><p:a>1</p:a><p:b>2</p:b></cfRule>"#;
        let out = normalize_base_rule(raw, &bindings, &HashMap::new(), SHEET_PART)
            .expect("a shallow rule normalizes");
        assert_eq!(out.matches(r#"xmlns:p="urn:p""#).count(), 1, "{out}");
    }

    #[test]
    fn a_validation_without_a_range_is_not_loaded() {
        let main = vocabulary().namespaces.uri("spreadsheetml", 0);
        let sheet = format!(
            r#"<worksheet xmlns="{main}"><dataValidations><dataValidation type="whole"><formula1>1</formula1></dataValidation><dataValidation type="whole" sqref="A1"><formula1>2</formula1></dataValidation></dataValidations></worksheet>"#
        );
        let rules = load_for_tests(&sheet, VALIDATION).expect("a load");
        assert_eq!(rules.len(), 1, "{rules:?}");
        assert_eq!(rules[0].sqref, "A1");
    }

    #[test]
    fn an_extended_rule_without_a_range_is_dropped() {
        let sheet = r#"<worksheet xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main" xmlns:x14="http://schemas.microsoft.com/office/spreadsheetml/2009/9/main" xmlns:xm="http://schemas.microsoft.com/office/excel/2006/main"><extLst><ext uri="{78C0D931-6437-407d-A8EE-F0AAD7539E65}"><x14:conditionalFormattings><x14:conditionalFormatting><x14:cfRule type="expression" priority="1"><xm:f>1</xm:f></x14:cfRule></x14:conditionalFormatting></x14:conditionalFormattings></ext></extLst></worksheet>"#;
        let rules = load_for_tests(sheet, CONDITIONAL).expect("a load");
        assert!(rules.is_empty(), "{rules:?}");
        let cleaned = normalize_sheet(sheet, SHEET_PART).expect("a normalized sheet");
        assert!(!cleaned.contains("cfRule"), "{cleaned}");
    }
}
