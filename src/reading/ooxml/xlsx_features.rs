//! The worksheet features the Excel reader states beyond cells: freeze and split panes, worksheet
//! and table filters, conditional formats and data validations, and the cell formats a conditional
//! format's `dxfId` names. [`super::xlsx`] owns the sheet walk; this module reads each feature in
//! the sheet's own document order and answers the lines that stand before the cells.
//!
//! # Ordering
//!
//! A sheet's annotations stand before its cells: hidden geometry, then the pane, the worksheet
//! filter, the conditional formats and the data validations in document order, then the table
//! filters of the sheet's table parts before the cells. A base rule and the `extLst` copy a
//! producer writes beside it are one rule — the base rule is kept and the copy is not admitted as
//! a second — and each list is bounded by the vocabulary's per-sheet limit, each entry past the
//! bound counted once in the tail the caller reports.

use super::xlsx::Styles;
use crate::names::{Fault, Scopes};
use crate::number::js_number;
use crate::numfmt::builtin_code;
use crate::package::address::leading_column;
use crate::package::family::REL_TABLE;
use crate::package::rels::Relationship;
use crate::package::{Entry, Package};
use crate::reading::output::{column_letters, note};
use crate::support::{
    Ending, Step, append_entity, attr, canonical_sqref, is_true, mark, one_line, part_directory,
    printed_x_string, resolve_part, sqref_first_token, step,
};
use crate::vocabulary::{vocabulary, xlsx_filter_operator, xlsx_format_none, xlsx_percent_suffix};
use crate::xlsx_rule::{
    CfBuilder, CfRule, ExtAdmission, ExtKind, ExtRole, ExtWalk, RuleBodyKey, RuleFingerprint,
    RuleLedger, ValidationBuilder, ValidationRule, attribute_line, canonical_comparison_operator,
    colour_text, nearest_stated_sqref, resolve_sqref, walk_namespace_uri,
};
use quick_xml::Reader;
use quick_xml::events::{BytesEnd, BytesStart, Event};
use std::collections::{BTreeMap, HashMap};
use std::io::{Read, Seek};

/// The lines a sheet's features state, in the order they stand before the cells.
pub(super) struct SheetFeatureLines {
    pub(super) pane: Option<String>,
    pub(super) filter: Option<String>,
    pub(super) conditional_formats: Vec<String>,
    pub(super) conditional_formats_left_out: usize,
    pub(super) validations: Vec<String>,
    pub(super) validations_left_out: usize,
}

/// A deferred rule's identity before its entry range resolves, or its full fingerprint once known.
/// A rule without its own range resolves to its entry's range; one that states its own range keeps
/// that range whatever its entry states.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
enum PendingKey {
    Body(RuleBodyKey),
    Full(RuleFingerprint),
}

fn pending_key(rule: &CfRule) -> PendingKey {
    if rule.range.is_empty() {
        PendingKey::Body(rule.body_key())
    } else {
        PendingKey::Full(rule.fingerprint())
    }
}

/// One extended conditional-formatting entry whose rules are read in document order before the
/// sheet admits them. The open entries' candidates total at most twice the sheet's rule bound, so a
/// crafted sheet cannot buffer an unbounded run of parsed rules; further entries keep no state and
/// are counted in `left_out` with a running counter.
struct PendingExt {
    attr_sqref: Option<String>,
    container_sqref: Option<String>,
    sqref_text: String,
    sqref_first: Option<String>,
    in_sqref: bool,
    candidates: Vec<(PendingKey, CfRule)>,
    counts: HashMap<PendingKey, usize>,
    left_out: usize,
    left_out_inherited: usize,
}

impl PendingExt {
    fn new(attr_sqref: Option<String>, container_sqref: Option<String>) -> Self {
        Self {
            attr_sqref,
            container_sqref,
            sqref_text: String::new(),
            sqref_first: None,
            in_sqref: false,
            candidates: Vec::new(),
            counts: HashMap::new(),
            left_out: 0,
            left_out_inherited: 0,
        }
    }

    fn entry_range(&self) -> String {
        resolve_sqref(&[
            self.sqref_first.as_deref(),
            self.attr_sqref.as_deref(),
            self.container_sqref.as_deref(),
        ])
    }

    fn record_sqref_child(&mut self) {
        if self.sqref_first.is_some() {
            return;
        }
        let text = one_line(self.sqref_text.trim().to_owned());
        if !text.is_empty() {
            self.sqref_first = Some(text);
        }
    }

    fn defer(&mut self, rule: CfRule, candidate_room: bool) -> bool {
        let key = pending_key(&rule);
        if let Some(count) = self.counts.get_mut(&key) {
            *count = count.saturating_add(1);
            return false;
        }
        let inherited = rule.range.is_empty();
        if !candidate_room {
            if inherited {
                self.left_out_inherited = self.left_out_inherited.saturating_add(1);
            } else {
                self.left_out = self.left_out.saturating_add(1);
            }
            return false;
        }
        self.counts.insert(key.clone(), 1);
        self.candidates.push((key, rule));
        true
    }

    fn flush(self, rules: &mut RuleLedger<CfRule>) {
        let range = self.entry_range();
        let range_empty = range.is_empty();
        for (key, mut rule) in self.candidates {
            rule.range = resolve_sqref(&[Some(rule.range.as_str()), Some(range.as_str())]);
            if rule.range.is_empty() {
                continue;
            }
            let fingerprint = rule.fingerprint();
            let copies = self
                .counts
                .get(&key)
                .copied()
                .unwrap_or(1)
                .saturating_sub(1);
            if matches!(
                rules.push_extended_with(fingerprint, || rule),
                ExtAdmission::LeftOut
            ) {
                rules.left_out = rules.left_out.saturating_add(copies);
            }
        }
        rules.left_out = rules.left_out.saturating_add(self.left_out);
        if !range_empty {
            rules.left_out = rules.left_out.saturating_add(self.left_out_inherited);
        }
    }
}

/// Collects a worksheet's pane, filter, conditional formats and data validations during the
/// single streaming walk [`super::xlsx::sheet_rows`] makes over the part.
#[expect(
    clippy::struct_excessive_bools,
    reason = "the worksheet's feature flags are its own element states"
)]
pub(super) struct SheetFeatures<'a> {
    styles: &'a Styles,
    depth: usize,
    in_sheet_views: bool,
    pane: Option<String>,
    pane_seen: bool,
    filter_seen: bool,
    in_auto_filter: bool,
    filter_range: Option<String>,
    filter_state: Option<FilterState>,
    in_ext: bool,
    ext_walk: ExtWalk,
    base_cf_blocks: Vec<(usize, Option<String>)>,
    ext_cf_container_sqrefs: Vec<Option<String>>,
    ext_cf_entry: Option<PendingExt>,
    ext_cf_candidates: usize,
    cf_max: usize,
    cf_builder: Option<CfBuilder>,
    cf_rule_depth: Option<usize>,
    cf_rules: RuleLedger<CfRule>,
    base_dv_depth: Option<usize>,
    ext_dv_container_sqref: Option<String>,
    dv_builder: Option<ValidationBuilder>,
    dv_rule_depth: Option<usize>,
    dv_rules: RuleLedger<ValidationRule>,
}

impl<'a> SheetFeatures<'a> {
    pub(super) fn new(styles: &'a Styles) -> Self {
        let cf_max = vocabulary().limits.xlsx_conditional_formats_max;
        Self {
            styles,
            depth: 0,
            in_sheet_views: false,
            pane: None,
            pane_seen: false,
            filter_seen: false,
            in_auto_filter: false,
            filter_range: None,
            filter_state: None,
            in_ext: false,
            ext_walk: ExtWalk::default(),
            base_cf_blocks: Vec::new(),
            ext_cf_container_sqrefs: Vec::new(),
            ext_cf_entry: None,
            ext_cf_candidates: 0,
            cf_max,
            cf_builder: None,
            cf_rule_depth: None,
            cf_rules: RuleLedger::new(cf_max),
            base_dv_depth: None,
            ext_dv_container_sqref: None,
            dv_builder: None,
            dv_rule_depth: None,
            dv_rules: RuleLedger::new(vocabulary().limits.xlsx_validations_max),
        }
    }

    fn push_base_cf(&mut self, rule: CfRule) {
        let _ = self.cf_rules.push_base(rule.fingerprint(), rule);
    }

    fn push_ext_cf(&mut self, rule: CfRule) {
        let fingerprint = rule.fingerprint();
        self.cf_rules.push_extended(fingerprint, rule);
    }

    /// The nearest enclosing base container that states a non-empty range, outermost last.
    fn base_cf_range(&self) -> String {
        nearest_stated_sqref(
            self.base_cf_blocks
                .iter()
                .map(|(_, sqref)| sqref.as_deref()),
        )
        .map(canonical_sqref)
        .unwrap_or_default()
    }

    /// The nearest enclosing extended container that states a non-empty range.
    fn ext_cf_range(&self) -> Option<String> {
        nearest_stated_sqref(self.ext_cf_container_sqrefs.iter().map(Option::as_deref))
            .map(canonical_sqref)
    }

    fn finish_cf(&mut self, is_ext: bool, rule: CfRule) {
        if is_ext && let Some(entry) = self.ext_cf_entry.as_mut() {
            let room = self.ext_cf_candidates < self.cf_max.saturating_mul(2);
            if entry.defer(rule, room) {
                self.ext_cf_candidates = self.ext_cf_candidates.saturating_add(1);
            }
        } else if !rule.range.is_empty() {
            if is_ext {
                self.push_ext_cf(rule);
            } else {
                self.push_base_cf(rule);
            }
        }
    }

    fn push_dv(&mut self, is_ext: bool, rule: ValidationRule) {
        if rule.range.is_empty() {
            return;
        }
        let fingerprint = rule.fingerprint();
        if is_ext {
            self.dv_rules.push_extended(fingerprint, rule);
        } else {
            let _ = self.dv_rules.push_base(fingerprint, rule);
        }
    }

    fn observe_auto_filter(&mut self, scopes: &Scopes, event: &BytesStart<'_>, open: bool) {
        self.filter_seen = true;
        self.filter_range =
            attribute_line(scopes, event, "ref").map(|range| canonical_sqref(&range));
        self.filter_state = self
            .filter_range
            .as_ref()
            .map(|range| FilterState::new(range));
        self.in_auto_filter = open;
    }

    /// Feed one event of the sheet's single streaming walk, after its scopes have advanced.
    pub(super) fn advance(&mut self, scopes: &Scopes, event: &Event<'_>) {
        match event {
            Event::Start(start) => {
                let local = start.local_name();
                let ext_role = self.ext_walk.enter(
                    walk_namespace_uri(scopes, start.name().as_ref()),
                    local.as_ref(),
                    false,
                );
                self.start(scopes, start, ext_role);
                self.depth += 1;
            }
            Event::Empty(start) => {
                let local = start.local_name();
                let ext_role = self.ext_walk.enter(
                    walk_namespace_uri(scopes, start.name().as_ref()),
                    local.as_ref(),
                    true,
                );
                self.empty(scopes, start, ext_role);
            }
            Event::End(end) => {
                let ext_role = self.ext_walk.leave();
                self.end(scopes, end, ext_role);
                self.depth = self.depth.saturating_sub(1);
            }
            Event::Text(text) => {
                let entry_capture = self
                    .ext_cf_entry
                    .as_ref()
                    .is_some_and(|entry| entry.in_sqref);
                if !entry_capture && self.cf_builder.is_none() && self.dv_builder.is_none() {
                    return;
                }
                let text = text.xml10_content();
                if entry_capture && let Some(entry) = self.ext_cf_entry.as_mut() {
                    entry.sqref_text.push_str(&text);
                }
                if let Some(builder) = self.cf_builder.as_mut() {
                    builder.text(&text);
                }
                if let Some(builder) = self.dv_builder.as_mut() {
                    builder.text(&text);
                }
            }
            Event::GeneralRef(reference) => {
                if let Some(entry) = self.ext_cf_entry.as_mut()
                    && entry.in_sqref
                {
                    append_entity(&mut entry.sqref_text, reference);
                }
                if let Some(builder) = self.cf_builder.as_mut() {
                    builder.entity(reference);
                }
                if let Some(builder) = self.dv_builder.as_mut() {
                    builder.entity(reference);
                }
            }
            _ => {}
        }
    }

    #[expect(
        clippy::too_many_lines,
        reason = "the worksheet feature elements are read in one streaming pass"
    )]
    fn start(&mut self, scopes: &Scopes, event: &BytesStart<'_>, ext_role: Option<ExtRole>) {
        let local = event.local_name();
        let local = local.as_ref();
        let namespace = scopes.namespace(event.name().as_ref());
        if namespace == Some("spreadsheetml") {
            match local {
                "sheetViews" => self.in_sheet_views = true,
                "pane" if self.in_sheet_views && !self.pane_seen => {
                    self.pane_seen = true;
                    self.pane = pane_line(scopes, event);
                }
                "autoFilter" if self.depth == 1 && !self.filter_seen => {
                    self.observe_auto_filter(scopes, event, true);
                }
                _ => {
                    if self.in_auto_filter
                        && let Some(state) = self.filter_state.as_mut()
                    {
                        state.open(scopes, event, local);
                    }
                }
            }
        }
        let mut handled = match ext_role {
            Some(ExtRole::ExtLst) => {
                self.in_ext = true;
                true
            }
            Some(ExtRole::Container(ExtKind::Conditional)) => {
                self.ext_cf_container_sqrefs
                    .push(attribute_line(scopes, event, "sqref"));
                true
            }
            Some(ExtRole::Entry) => {
                self.ext_cf_entry = Some(PendingExt::new(
                    attribute_line(scopes, event, "sqref"),
                    self.ext_cf_range(),
                ));
                true
            }
            Some(ExtRole::Rule(ExtKind::Conditional)) if self.cf_builder.is_none() => {
                self.cf_builder = Some(CfBuilder::new(scopes, event, true, String::new()));
                self.cf_rule_depth = Some(self.depth + 1);
                true
            }
            Some(ExtRole::EntrySqref) => {
                if let Some(entry) = self.ext_cf_entry.as_mut()
                    && !entry.in_sqref
                {
                    entry.sqref_text.clear();
                    entry.in_sqref = true;
                }
                true
            }
            Some(ExtRole::RuleSqref) => {
                if let Some(builder) = self.cf_builder.as_mut() {
                    builder.open(scopes, event, local);
                }
                if let Some(builder) = self.dv_builder.as_mut() {
                    builder.open(scopes, event, local);
                }
                true
            }
            Some(ExtRole::Container(ExtKind::Validation)) => {
                self.ext_dv_container_sqref = attribute_line(scopes, event, "sqref");
                true
            }
            Some(ExtRole::Rule(ExtKind::Validation)) if self.dv_builder.is_none() => {
                self.dv_builder = Some(ValidationBuilder::new(
                    scopes,
                    event,
                    true,
                    self.ext_dv_container_sqref.clone(),
                ));
                self.dv_rule_depth = Some(self.depth + 1);
                true
            }
            _ => false,
        };
        if !handled {
            handled = match (namespace, local) {
                (Some("spreadsheetml"), "conditionalFormatting") if !self.in_ext => {
                    self.base_cf_blocks
                        .push((self.depth + 1, attribute_line(scopes, event, "sqref")));
                    true
                }
                (Some("spreadsheetml"), "cfRule")
                    if !self.in_ext
                        && self
                            .base_cf_blocks
                            .last()
                            .is_some_and(|(depth, _)| *depth == self.depth)
                        && self.cf_builder.is_none() =>
                {
                    self.cf_builder =
                        Some(CfBuilder::new(scopes, event, false, self.base_cf_range()));
                    self.cf_rule_depth = Some(self.depth + 1);
                    true
                }
                (Some("spreadsheetml"), "dataValidations") if !self.in_ext => {
                    if self.base_dv_depth.is_none() {
                        self.base_dv_depth = Some(self.depth + 1);
                    }
                    true
                }
                (Some("spreadsheetml"), "dataValidation")
                    if !self.in_ext
                        && self.base_dv_depth == Some(self.depth)
                        && self.dv_builder.is_none() =>
                {
                    self.dv_builder = Some(ValidationBuilder::new(scopes, event, false, None));
                    self.dv_rule_depth = Some(self.depth + 1);
                    true
                }
                _ => false,
            };
        }
        if !handled {
            let sqref = namespace == Some("xm") && local == "sqref";
            if let Some(builder) = self.cf_builder.as_mut()
                && !sqref
            {
                builder.open(scopes, event, local);
            }
            if let Some(builder) = self.dv_builder.as_mut()
                && !sqref
            {
                builder.open(scopes, event, local);
            }
        }
    }

    fn empty(&mut self, scopes: &Scopes, event: &BytesStart<'_>, ext_role: Option<ExtRole>) {
        let local = event.local_name();
        let local = local.as_ref();
        let namespace = scopes.namespace(event.name().as_ref());
        if namespace == Some("spreadsheetml") {
            match local {
                "pane" if self.in_sheet_views && !self.pane_seen => {
                    self.pane_seen = true;
                    self.pane = pane_line(scopes, event);
                }
                "autoFilter" if self.depth == 1 && !self.filter_seen => {
                    self.observe_auto_filter(scopes, event, false);
                }
                _ => {
                    if self.in_auto_filter
                        && let Some(state) = self.filter_state.as_mut()
                    {
                        state.empty(scopes, event, local);
                    }
                }
            }
        }
        let mut handled = match ext_role {
            Some(ExtRole::Rule(ExtKind::Conditional)) if self.cf_builder.is_none() => {
                let builder = CfBuilder::new(scopes, event, true, String::new());
                let (is_ext, rule) = builder.finish();
                self.finish_cf(is_ext, rule);
                true
            }
            Some(ExtRole::Rule(ExtKind::Validation)) if self.dv_builder.is_none() => {
                let (is_ext, rule) = ValidationBuilder::new(
                    scopes,
                    event,
                    true,
                    self.ext_dv_container_sqref.clone(),
                )
                .finish();
                self.push_dv(is_ext, rule);
                true
            }
            Some(ExtRole::EntrySqref | ExtRole::RuleSqref) => true,
            _ => false,
        };
        if !handled {
            handled = match (namespace, local) {
                (Some("spreadsheetml"), "cfRule")
                    if !self.in_ext
                        && self
                            .base_cf_blocks
                            .last()
                            .is_some_and(|(depth, _)| *depth == self.depth)
                        && self.cf_builder.is_none() =>
                {
                    let builder = CfBuilder::new(scopes, event, false, self.base_cf_range());
                    let (is_ext, rule) = builder.finish();
                    self.finish_cf(is_ext, rule);
                    true
                }
                (Some("spreadsheetml"), "dataValidation")
                    if !self.in_ext
                        && self.base_dv_depth == Some(self.depth)
                        && self.dv_builder.is_none() =>
                {
                    let (is_ext, rule) =
                        ValidationBuilder::new(scopes, event, false, None).finish();
                    self.push_dv(is_ext, rule);
                    true
                }
                _ => false,
            };
        }
        if !handled {
            let sqref = namespace == Some("xm") && local == "sqref";
            if let Some(builder) = self.cf_builder.as_mut()
                && !sqref
            {
                builder.open(scopes, event, local);
                builder.close(local);
            }
            if let Some(builder) = self.dv_builder.as_mut()
                && !sqref
            {
                builder.open(scopes, event, local);
                builder.close(local);
            }
        }
    }

    fn end(&mut self, scopes: &Scopes, event: &BytesEnd<'_>, ext_role: Option<ExtRole>) {
        let local = event.local_name();
        let local = local.as_ref();
        let namespace = scopes.namespace(event.name().as_ref());
        if namespace == Some("spreadsheetml") {
            match local {
                "sheetViews" => self.in_sheet_views = false,
                "autoFilter" if self.in_auto_filter => self.in_auto_filter = false,
                _ => {
                    if self.in_auto_filter
                        && let Some(state) = self.filter_state.as_mut()
                    {
                        state.close(local);
                    }
                }
            }
        }
        let sqref = namespace == Some("xm") && local == "sqref";
        if local == "cfRule" && self.cf_rule_depth == Some(self.depth) {
            self.cf_rule_depth = None;
            if let Some(builder) = self.cf_builder.take() {
                let (is_ext, rule) = builder.finish();
                self.finish_cf(is_ext, rule);
            }
        } else if let Some(builder) = self.cf_builder.as_mut()
            && (!sqref || ext_role == Some(ExtRole::RuleSqref))
        {
            builder.close(local);
        }
        if ext_role == Some(ExtRole::EntrySqref)
            && let Some(entry) = self.ext_cf_entry.as_mut()
        {
            entry.in_sqref = false;
            entry.record_sqref_child();
        }
        if local == "dataValidation" && self.dv_rule_depth == Some(self.depth) {
            self.dv_rule_depth = None;
            if let Some(builder) = self.dv_builder.take() {
                let (is_ext, rule) = builder.finish();
                self.push_dv(is_ext, rule);
            }
        } else if let Some(builder) = self.dv_builder.as_mut()
            && (!sqref || ext_role == Some(ExtRole::RuleSqref))
        {
            builder.close(local);
        }
        match ext_role {
            Some(ExtRole::ExtLst) => self.in_ext = false,
            Some(ExtRole::Entry) => {
                if let Some(entry) = self.ext_cf_entry.take() {
                    let accepted = entry.candidates.len();
                    entry.flush(&mut self.cf_rules);
                    self.ext_cf_candidates = self.ext_cf_candidates.saturating_sub(accepted);
                }
            }
            Some(ExtRole::Container(ExtKind::Conditional)) => {
                self.ext_cf_container_sqrefs.pop();
            }
            Some(ExtRole::Container(ExtKind::Validation)) => {
                self.ext_dv_container_sqref = None;
            }
            _ => {}
        }
        match (namespace, local) {
            (Some("spreadsheetml"), "conditionalFormatting")
                if !self.in_ext
                    && self
                        .base_cf_blocks
                        .last()
                        .is_some_and(|(depth, _)| *depth == self.depth) =>
            {
                self.base_cf_blocks.pop();
            }
            (Some("spreadsheetml"), "dataValidations")
                if !self.in_ext && self.base_dv_depth == Some(self.depth) =>
            {
                self.base_dv_depth = None;
            }
            _ => {}
        }
    }

    /// The feature lines and counts, in document order.
    pub(super) fn finish(self) -> SheetFeatureLines {
        let filter = self.filter_range.map(|range| {
            let criteria = self.filter_state.as_ref().map_or_else(
                || mark("xlsx_filter_none").to_owned(),
                FilterState::criteria,
            );
            note("xlsx_filter", &[("range", &range), ("criteria", &criteria)])
        });
        let (conditional_formats, conditional_formats_left_out) =
            conditional_format_lines(self.cf_rules, self.styles);
        let (validations, validations_left_out) = validation_lines(self.dv_rules);
        SheetFeatureLines {
            pane: self.pane,
            filter,
            conditional_formats,
            conditional_formats_left_out,
            validations,
            validations_left_out,
        }
    }
}

/// The pane line a `<pane .../>` states, or `None` when it states no split at all.
fn pane_line(scopes: &Scopes, event: &BytesStart<'_>) -> Option<String> {
    let x = attribute_line(scopes, event, "xSplit");
    let y = attribute_line(scopes, event, "ySplit");
    if x.is_none() && y.is_none() {
        return None;
    }
    let state = attr(scopes, event, "state").unwrap_or_default();
    if state.eq_ignore_ascii_case("frozen") || state.eq_ignore_ascii_case("frozenSplit") {
        let rows = y.clone().unwrap_or_else(|| "0".to_owned());
        let columns = x.clone().unwrap_or_else(|| "0".to_owned());
        let x_split: u32 = x
            .as_deref()
            .and_then(|value| value.parse().ok())
            .unwrap_or(0);
        let y_split: u32 = y
            .as_deref()
            .and_then(|value| value.parse().ok())
            .unwrap_or(0);
        let cell = attribute_line(scopes, event, "topLeftCell")
            .filter(|cell| !cell.is_empty())
            .unwrap_or_else(|| {
                format!(
                    "{}{}",
                    column_letters(x_split as usize),
                    y_split.saturating_add(1)
                )
            });
        Some(note(
            "xlsx_frozen_pane",
            &[("rows", &rows), ("columns", &columns), ("cell", &cell)],
        ))
    } else {
        let x = x.unwrap_or_else(|| "0".to_owned());
        let y = y.unwrap_or_else(|| "0".to_owned());
        Some(note("xlsx_split_pane", &[("x", &x), ("y", &y)]))
    }
}

/// The worksheet autoFilter's children read into criteria lines, one per filter column.
struct FilterState {
    start_column: u32,
    parts: Vec<String>,
    current: Option<FilterColumn>,
    in_filters: bool,
    in_custom_filters: bool,
}

#[derive(Default)]
#[expect(
    clippy::struct_excessive_bools,
    reason = "the filter column's flags are the format's own attributes"
)]
struct FilterColumn {
    col_id: u32,
    values: Vec<String>,
    blank: bool,
    has_filters: bool,
    customs: Vec<String>,
    has_custom: bool,
    and: bool,
    top: Option<TopTen>,
}

struct TopTen {
    top: bool,
    percent: bool,
    value: String,
}

impl FilterState {
    fn new(range: &str) -> Self {
        let start_column = leading_column(range.trim_start_matches('$')).unwrap_or(0);
        Self {
            start_column,
            parts: Vec::new(),
            current: None,
            in_filters: false,
            in_custom_filters: false,
        }
    }

    fn open(&mut self, scopes: &Scopes, event: &BytesStart<'_>, local: &str) {
        match local {
            "filterColumn" => {
                let col_id = attr(scopes, event, "colId")
                    .and_then(|value| value.trim().parse().ok())
                    .unwrap_or(0);
                self.current = Some(FilterColumn {
                    col_id,
                    ..FilterColumn::default()
                });
            }
            "filters" => {
                self.in_filters = true;
                self.empty(scopes, event, local);
            }
            "customFilters" => {
                if let Some(column) = self.current.as_mut() {
                    self.in_custom_filters = true;
                    column.has_custom = true;
                    column.and = attr(scopes, event, "and").as_deref().is_some_and(is_true);
                }
            }
            _ => self.empty(scopes, event, local),
        }
    }

    fn empty(&mut self, scopes: &Scopes, event: &BytesStart<'_>, local: &str) {
        match local {
            "filters" => {
                if let Some(column) = self.current.as_mut() {
                    column.has_filters = true;
                    if attr(scopes, event, "blank").as_deref().is_some_and(is_true) {
                        column.blank = true;
                    }
                }
            }
            "filter" if self.in_filters => self.add_value(scopes, event),
            "customFilter" if self.in_custom_filters => self.add_custom(scopes, event),
            "top10" if self.current.is_some() => self.add_top(scopes, event),
            _ => {}
        }
    }

    fn close(&mut self, local: &str) {
        match local {
            "filters" => self.in_filters = false,
            "customFilters" => self.in_custom_filters = false,
            "filterColumn" => {
                if let Some(column) = self.current.take()
                    && let Some(part) = self.finish_column(&column)
                {
                    self.parts.push(part);
                }
            }
            _ => {}
        }
    }

    fn add_value(&mut self, scopes: &Scopes, event: &BytesStart<'_>) {
        if let Some(column) = self.current.as_mut() {
            column.values.push(
                attr(scopes, event, "val")
                    .map(|value| printed_x_string(&value))
                    .unwrap_or_default(),
            );
        }
    }

    fn add_custom(&mut self, scopes: &Scopes, event: &BytesStart<'_>) {
        let Some(column) = self.current.as_mut() else {
            return;
        };
        let operator = attr(scopes, event, "operator").map_or_else(|| "equal".to_owned(), one_line);
        let value = attr(scopes, event, "val")
            .map(|value| printed_x_string(&value))
            .unwrap_or_default();
        let criterion = if value.is_empty() {
            filter_operator(&operator)
        } else {
            vocabulary().marks.format(
                "xlsx_filter_operator_value",
                &[("operator", &filter_operator(&operator)), ("value", &value)],
            )
        };
        column.customs.push(criterion);
    }

    fn add_top(&mut self, scopes: &Scopes, event: &BytesStart<'_>) {
        let Some(column) = self.current.as_mut() else {
            return;
        };
        let top = attr(scopes, event, "top").as_deref().is_none_or(is_true);
        let percent = attr(scopes, event, "percent")
            .as_deref()
            .is_some_and(is_true);
        let value = attr(scopes, event, "val").unwrap_or_default();
        column.top = Some(TopTen {
            top,
            percent,
            value,
        });
    }

    fn finish_column(&self, column: &FilterColumn) -> Option<String> {
        let index = self.start_column.saturating_add(column.col_id);
        let name = column_letters(index as usize);
        if column.has_filters || !column.values.is_empty() || column.blank {
            let quoted = &vocabulary().marks;
            let mut values = column
                .values
                .iter()
                .map(|value| quoted.format("xlsx_filter_quoted_value", &[("value", value)]))
                .collect::<Vec<_>>()
                .join(", ");
            if column.blank {
                if !values.is_empty() {
                    values.push_str(", ");
                }
                values.push_str(mark("xlsx_filter_blank"));
            } else if values.is_empty() {
                values.push_str(mark("xlsx_empty"));
            }
            return Some(note(
                "xlsx_filter_values",
                &[("column", &name), ("values", &values)],
            ));
        }
        if column.has_custom && !column.customs.is_empty() {
            let key = if column.and {
                "xlsx_join_and"
            } else {
                "xlsx_join_or"
            };
            let criteria = join_all(&column.customs, key);
            return Some(note(
                "xlsx_filter_custom",
                &[("column", &name), ("criteria", &criteria)],
            ));
        }
        if let Some(top) = &column.top {
            let count = js_num(&top.value);
            let percent = if top.percent {
                xlsx_percent_suffix().as_str()
            } else {
                ""
            };
            let key = if top.top {
                "xlsx_filter_top"
            } else {
                "xlsx_filter_bottom"
            };
            return Some(note(
                key,
                &[("column", &name), ("count", &count), ("percent", percent)],
            ));
        }
        None
    }

    fn criteria(&self) -> String {
        if self.parts.is_empty() {
            mark("xlsx_filter_none").to_owned()
        } else {
            self.parts.join("; ")
        }
    }
}

/// The comparison symbol a filter's `operator` names.
fn filter_operator(operator: &str) -> String {
    let trimmed = operator.trim();
    xlsx_filter_operator(trimmed).map_or_else(
        || one_line(trimmed.to_owned()),
        |(_, symbol)| symbol.to_owned(),
    )
}

/// A number as JavaScript spells it, or its text when it does not parse.
fn js_num(text: &str) -> String {
    match text.trim().parse::<f64>() {
        Ok(value) => js_number(value),
        Err(_) => one_line(text.trim().to_owned()),
    }
}

fn join_two(key: &str, first: &str, second: &str) -> String {
    vocabulary()
        .marks
        .format(key, &[("first", first), ("second", second)])
}

fn join_all(parts: &[String], key: &str) -> String {
    parts.iter().fold(String::new(), |joined, part| {
        if joined.is_empty() {
            part.clone()
        } else {
            join_two(key, &joined, part)
        }
    })
}

/// A worksheet's conditional formats: the kept rule lines and how many were left out.
fn conditional_format_lines(rules: RuleLedger<CfRule>, styles: &Styles) -> (Vec<String>, usize) {
    let kept = rules.kept;
    let left_out = rules.left_out;
    let mut counts: BTreeMap<String, usize> = BTreeMap::new();
    let mut lines = Vec::with_capacity(kept.len());
    for rule in &kept {
        let first = sqref_first_token(&rule.range);
        let position = counts.entry(first).or_insert(0);
        *position += 1;
        let detail = cf_detail(rule);
        let format = match &rule.dxf_id {
            Some(id) if !id.is_empty() => {
                let description = styles.dxf_description(id).map_or_else(
                    || vocabulary().marks.format("xlsx_dxf_ref", &[("id", id)]),
                    str::to_owned,
                );
                note("xlsx_cf_format", &[("format", &description)])
            }
            _ => String::new(),
        };
        lines.push(note(
            "xlsx_conditional_format",
            &[
                ("range", &rule.range),
                ("position", &position.to_string()),
                ("detail", &detail),
                ("format", &format),
            ],
        ));
    }
    (lines, left_out)
}

fn cf_detail(rule: &CfRule) -> String {
    match rule.kind.as_str() {
        "cellIs" => {
            let operator = rule.operator.as_deref().unwrap_or_default();
            let values = join_formula_values(&rule.formulas);
            note(
                "xlsx_cf_comparison",
                &[("operator", operator), ("values", &values)],
            )
        }
        "top10" => {
            let count = rule.rank.as_deref().map_or_else(String::new, js_num);
            let percent = if rule.percent {
                xlsx_percent_suffix().as_str()
            } else {
                ""
            };
            let key = if rule.bottom {
                "xlsx_cf_bottom"
            } else {
                "xlsx_cf_top"
            };
            note(key, &[("count", &count), ("percent", percent)])
        }
        "aboveAverage" => {
            let below = rule.above_average.is_some();
            let key = match (below, rule.equal_average) {
                (false, false) => "xlsx_cf_above_average",
                (true, false) => "xlsx_cf_below_average",
                (false, true) => "xlsx_cf_above_average_equal",
                (true, true) => "xlsx_cf_below_average_equal",
            };
            mark(key).to_owned()
        }
        "duplicateValues" => mark("xlsx_cf_duplicates").to_owned(),
        "uniqueValues" => mark("xlsx_cf_unique").to_owned(),
        "containsText" | "notContainsText" | "beginsWith" | "endsWith" => {
            let operator = rule.operator.as_deref().unwrap_or_default();
            let text = rule.text.clone().unwrap_or_default();
            note("xlsx_cf_text", &[("operator", operator), ("text", &text)])
        }
        "timePeriod" => note(
            "xlsx_cf_date",
            &[("period", rule.time_period.as_deref().unwrap_or(""))],
        ),
        "expression" => {
            let formula = join_formula_values(&rule.formulas);
            note("xlsx_cf_formula", &[("formula", &formula)])
        }
        "colorScale" => {
            let thresholds = rule.thresholds.join(", ");
            let colors = rule.colors.join(", ");
            note(
                "xlsx_cf_color_scale",
                &[("thresholds", &thresholds), ("colors", &colors)],
            )
        }
        "dataBar" => {
            let thresholds = rule.thresholds.join(", ");
            let color = rule
                .colors
                .first()
                .cloned()
                .unwrap_or_else(|| mark("xlsx_cf_data_bar_color_default").to_owned());
            let mut detail = note(
                "xlsx_cf_data_bar",
                &[("thresholds", &thresholds), ("color", &color)],
            );
            if !rule.show_value {
                detail.push_str(mark("xlsx_cf_hide_value"));
            }
            detail
        }
        "iconSet" => {
            let icon_set = rule.icon_set.as_deref().unwrap_or_default();
            let thresholds = rule.thresholds.join(", ");
            let mut detail = if thresholds.is_empty() {
                note("xlsx_cf_icon_set", &[("icon_set", icon_set)])
            } else {
                note(
                    "xlsx_cf_icon_set_with_thresholds",
                    &[("icon_set", icon_set), ("thresholds", &thresholds)],
                )
            };
            if rule.reverse {
                detail.push_str(mark("xlsx_cf_reversed"));
            }
            if !rule.show_value {
                detail.push_str(mark("xlsx_cf_hide_value"));
            }
            detail
        }
        other => other.to_owned(),
    }
}

fn join_formula_values(formulas: &[String]) -> String {
    match formulas {
        [] => String::new(),
        [only] => only.clone(),
        [first, second] => join_two("xlsx_join_and", first, second),
        many => many.join(", "),
    }
}

/// A worksheet's data validations: the kept validation lines and how many were left out.
fn validation_lines(rules: RuleLedger<ValidationRule>) -> (Vec<String>, usize) {
    let kept = rules.kept;
    let left_out = rules.left_out;
    let mut counts: BTreeMap<String, usize> = BTreeMap::new();
    let mut lines = Vec::with_capacity(kept.len());
    for rule in &kept {
        let first = sqref_first_token(&rule.range);
        let index = counts.entry(first).or_insert(0);
        *index += 1;
        let criteria = validation_criteria(rule);
        let flags = validation_flags(rule);
        lines.push(note(
            "xlsx_data_validation",
            &[
                ("range", &rule.range),
                ("index", &index.to_string()),
                ("criteria", &criteria),
                ("flags", &flags),
            ],
        ));
    }
    (lines, left_out)
}

fn validation_criteria(rule: &ValidationRule) -> String {
    let first = rule.formulas[0].as_str();
    let second = rule.formulas[1].as_str();
    match rule.kind.as_deref() {
        Some("list") => note("xlsx_validation_list", &[("source", first)]),
        Some("custom") => note("xlsx_validation_custom", &[("formula", first)]),
        kind => {
            let type_name = match kind {
                Some(raw) => raw,
                None => mark("xlsx_none"),
            };
            let raw_operator = rule.operator.as_deref().unwrap_or("between");
            let operator = canonical_comparison_operator(raw_operator)
                .map_or_else(|| raw_operator.trim().to_owned(), str::to_owned);
            let operands =
                if (operator == "between" || operator == "notBetween") && !second.is_empty() {
                    join_two("xlsx_join_to", first, second)
                } else if !second.is_empty() {
                    join_two("xlsx_join_and", first, second)
                } else {
                    first.to_owned()
                };
            note(
                "xlsx_validation_rule",
                &[
                    ("type", type_name),
                    ("operator", &operator),
                    ("operands", &operands),
                ],
            )
        }
    }
}

fn validation_flags(rule: &ValidationRule) -> String {
    let allow_blank = if rule.allow_blank {
        mark("xlsx_allow_blank_yes")
    } else {
        mark("xlsx_allow_blank_no")
    };
    let dropdown = if rule.show_drop_down {
        mark("xlsx_dropdown_hidden")
    } else {
        mark("xlsx_dropdown_shown")
    };
    let input = if rule.show_input {
        message(rule.prompt_title.as_deref(), rule.prompt.as_deref())
    } else {
        mark("xlsx_none").to_owned()
    };
    let alert = if rule.show_error {
        error_message(
            rule.error_style.as_deref(),
            rule.error_title.as_deref(),
            rule.error.as_deref(),
        )
    } else {
        mark("xlsx_none").to_owned()
    };
    note(
        "xlsx_validation_flags",
        &[
            ("allow_blank", allow_blank),
            ("dropdown", dropdown),
            ("input", &input),
            ("alert", &alert),
        ],
    )
}

fn message_body(title: Option<&str>, text: Option<&str>) -> String {
    let marks = &vocabulary().marks;
    match (title, text) {
        (Some(title), Some(text)) => {
            marks.format("xlsx_message_join", &[("heading", title), ("text", text)])
        }
        (Some(title), None) => title.to_owned(),
        (None, Some(text)) => text.to_owned(),
        (None, None) => mark("xlsx_empty").to_owned(),
    }
}

fn message(title: Option<&str>, text: Option<&str>) -> String {
    let title = title.map(str::trim).filter(|value| !value.is_empty());
    let text = text.map(str::trim).filter(|value| !value.is_empty());
    message_body(title, text)
}

fn error_message(style: Option<&str>, title: Option<&str>, text: Option<&str>) -> String {
    let style = style.map(str::trim).filter(|value| !value.is_empty());
    let title = title.map(str::trim).filter(|value| !value.is_empty());
    let text = text.map(str::trim).filter(|value| !value.is_empty());
    if style.is_none() && title.is_none() && text.is_none() {
        return mark("xlsx_empty").to_owned();
    }
    match style {
        Some(style) if title.is_some() || text.is_some() => {
            let message = message_body(title, text);
            vocabulary().marks.format(
                "xlsx_error_message_join",
                &[("style", style), ("message", &message)],
            )
        }
        Some(style) => style.to_owned(),
        None => message_body(title, text),
    }
}

/// Every table part a sheet's relationships name, as its `xlsx_table_filter` line, in relationship
/// order. A table part that is missing or unreadable is skipped; one whose walk stops is named in
/// `notes` instead of delivering a partial line.
pub(super) fn table_filters<R: Read + Seek>(
    archive: &mut Package<R>,
    rels: &[Relationship],
    sheet_part: &str,
    notes: &mut Vec<String>,
) -> Vec<String> {
    let base = part_directory(sheet_part);
    let mut lines = Vec::new();
    for rel in rels {
        if rel.external || !rel.kind.ends_with(REL_TABLE) {
            continue;
        }
        let part = resolve_part(base, &rel.target);
        let Some(xml) = archive.read(&part).unwrap_or(Entry::Unreadable).bytes() else {
            continue;
        };
        let (line, ending) = table_filter(&xml);
        if ending.report(notes, &part) {
            continue;
        }
        lines.extend(line);
    }
    lines
}

fn table_display_name(scopes: &Scopes, event: &BytesStart<'_>) -> Option<String> {
    attribute_line(scopes, event, "displayName")
        .filter(|name| !name.is_empty())
        .or_else(|| attribute_line(scopes, event, "name"))
}

#[expect(
    clippy::too_many_arguments,
    reason = "the table walk's state is passed to its shared start/empty observer"
)]
fn observe_table_filter(
    scopes: &Scopes,
    event: &BytesStart<'_>,
    open: bool,
    depth: usize,
    seen_table: &mut bool,
    name: &mut Option<String>,
    table_range: &mut Option<String>,
    auto_filter_seen: &mut bool,
    in_auto_filter: &mut bool,
    filter_range: &mut Option<String>,
    filter_state: &mut Option<FilterState>,
) {
    let local = event.local_name();
    let local = local.as_ref();
    if scopes.namespace(event.name().as_ref()) != Some("spreadsheetml") {
        return;
    }
    match local {
        "table" if depth == 0 && !*seen_table => {
            *seen_table = true;
            *name = table_display_name(scopes, event);
            *table_range =
                attribute_line(scopes, event, "ref").map(|range| canonical_sqref(&range));
        }
        "autoFilter" if depth == 1 && *seen_table && !*auto_filter_seen => {
            *auto_filter_seen = true;
            *filter_range =
                attribute_line(scopes, event, "ref").map(|range| canonical_sqref(&range));
            let range = filter_range.clone().or_else(|| table_range.clone());
            *filter_state = range.as_ref().map(|range| FilterState::new(range));
            if open {
                *in_auto_filter = true;
            }
        }
        _ if *in_auto_filter => {
            if let Some(state) = filter_state.as_mut() {
                if open {
                    state.open(scopes, event, local);
                } else {
                    state.empty(scopes, event, local);
                }
            }
        }
        _ => {}
    }
}

/// The table's `xlsx_table_filter` line, `None` when it states no filter or its walk stopped, and
/// how the walk ended: the fault that stopped it, a cut, or a chunk left out.
#[expect(
    clippy::too_many_lines,
    reason = "the table part is streamed once with its filter state"
)]
fn table_filter(xml: &[u8]) -> (Option<String>, Ending) {
    let mut reader = Reader::from_reader(xml);
    let mut buffer = Vec::new();
    let mut scopes = Scopes::new();
    let mut ending = Ending::default();
    let mut seen_table = false;
    let mut name: Option<String> = None;
    let mut table_range: Option<String> = None;
    let mut auto_filter_seen = false;
    let mut in_auto_filter = false;
    let mut filter_range: Option<String> = None;
    let mut filter_state: Option<FilterState> = None;
    let mut depth = 0usize;
    loop {
        let event = match step(&mut reader, &mut buffer) {
            Step::Event(event) => event,
            Step::LostChunk => {
                ending.lost_chunk = true;
                continue;
            }
            Step::Cut => {
                ending.cut = true;
                break;
            }
            Step::Malformed(reason) => {
                ending.fault = Some(Fault::Malformed(reason));
                break;
            }
        };
        if let Err(fault) = scopes.advance(&event) {
            ending.fault = Some(fault);
            break;
        }
        match event {
            Event::Start(event) => {
                if depth == 0
                    && (scopes.namespace(event.name().as_ref()) != Some("spreadsheetml")
                        || event.local_name().as_ref() != "table")
                {
                    return (None, Ending::default());
                }
                observe_table_filter(
                    &scopes,
                    &event,
                    true,
                    depth,
                    &mut seen_table,
                    &mut name,
                    &mut table_range,
                    &mut auto_filter_seen,
                    &mut in_auto_filter,
                    &mut filter_range,
                    &mut filter_state,
                );
                depth += 1;
            }
            Event::Empty(event) => {
                if depth == 0
                    && (scopes.namespace(event.name().as_ref()) != Some("spreadsheetml")
                        || event.local_name().as_ref() != "table")
                {
                    return (None, Ending::default());
                }
                observe_table_filter(
                    &scopes,
                    &event,
                    false,
                    depth,
                    &mut seen_table,
                    &mut name,
                    &mut table_range,
                    &mut auto_filter_seen,
                    &mut in_auto_filter,
                    &mut filter_range,
                    &mut filter_state,
                );
            }
            Event::End(event) => {
                let local = event.local_name();
                let local = local.as_ref();
                let namespace = scopes.namespace(event.name().as_ref());
                if namespace == Some("spreadsheetml") && local == "autoFilter" && in_auto_filter {
                    in_auto_filter = false;
                } else if in_auto_filter && let Some(state) = filter_state.as_mut() {
                    state.close(local);
                }
                depth = depth.saturating_sub(1);
            }
            Event::Eof => break,
            _ => {}
        }
        buffer.clear();
    }
    let ending = ending.finish(&scopes);
    if ending.fault.is_some() || ending.cut {
        return (None, ending);
    }
    let line = if !seen_table || !auto_filter_seen {
        None
    } else {
        filter_range.or(table_range).map(|range| {
            let criteria = filter_state.as_ref().map_or_else(
                || mark("xlsx_filter_none").to_owned(),
                FilterState::criteria,
            );
            let name = name.unwrap_or_default();
            note(
                "xlsx_table_filter",
                &[("name", &name), ("range", &range), ("criteria", &criteria)],
            )
        })
    };
    (line, ending)
}

/// Collects a styles part's `<dxfs>` entries during the single streaming walk
/// [`super::xlsx::styles`] makes over the part: each conditional format rule's `dxfId` indexes
/// this list.
pub(super) struct DxfCollector {
    in_dxfs: bool,
    in_font: usize,
    in_fill: usize,
    in_border: usize,
    current: Option<DxfBuilder>,
    descriptions: Vec<String>,
}

impl DxfCollector {
    pub(super) fn new() -> Self {
        Self {
            in_dxfs: false,
            in_font: 0,
            in_fill: 0,
            in_border: 0,
            current: None,
            descriptions: Vec::new(),
        }
    }

    /// Feed one event of the styles part's single streaming walk.
    pub(super) fn advance(&mut self, scopes: &Scopes, event: &Event<'_>) {
        match event {
            Event::Start(event) => self.start(scopes, event),
            Event::Empty(event) => self.empty(scopes, event),
            Event::End(event) => self.end(scopes, event),
            _ => {}
        }
    }

    fn start(&mut self, scopes: &Scopes, event: &BytesStart<'_>) {
        let local = event.local_name();
        let local = local.as_ref();
        let namespace = scopes.namespace(event.name().as_ref());
        if namespace == Some("spreadsheetml") && local == "dxfs" {
            self.in_dxfs = true;
            return;
        }
        if !self.in_dxfs {
            return;
        }
        if namespace == Some("spreadsheetml") && local == "dxf" {
            self.current = Some(DxfBuilder::default());
            return;
        }
        if self.current.is_none() {
            return;
        }
        match local {
            "font" => self.in_font += 1,
            "fill" => self.in_fill += 1,
            "border" => {
                self.in_border += 1;
                if let Some(builder) = self.current.as_mut() {
                    builder.border_seen = true;
                }
            }
            _ => self.property(scopes, event, local),
        }
    }

    fn empty(&mut self, scopes: &Scopes, event: &BytesStart<'_>) {
        let local = event.local_name();
        let local = local.as_ref();
        let namespace = scopes.namespace(event.name().as_ref());
        if namespace == Some("spreadsheetml") && local == "dxfs" {
            return;
        }
        if !self.in_dxfs {
            return;
        }
        if namespace == Some("spreadsheetml") && local == "dxf" {
            self.descriptions.push(String::new());
            return;
        }
        if self.current.is_none() {
            return;
        }
        if local == "border" {
            if let Some(builder) = self.current.as_mut() {
                builder.border_seen = true;
            }
        } else {
            self.property(scopes, event, local);
        }
    }

    fn end(&mut self, scopes: &Scopes, event: &BytesEnd<'_>) {
        let local = event.local_name();
        let local = local.as_ref();
        let namespace = scopes.namespace(event.name().as_ref());
        if namespace == Some("spreadsheetml") && local == "dxfs" {
            self.in_dxfs = false;
            return;
        }
        if !self.in_dxfs {
            return;
        }
        if namespace == Some("spreadsheetml") && local == "dxf" {
            if let Some(builder) = self.current.take() {
                self.descriptions.push(builder.describe());
            }
            return;
        }
        if self.current.is_some() {
            match local {
                "font" => self.in_font = self.in_font.saturating_sub(1),
                "fill" => self.in_fill = self.in_fill.saturating_sub(1),
                "border" => self.in_border = self.in_border.saturating_sub(1),
                _ => {}
            }
        }
    }

    fn property(&mut self, scopes: &Scopes, event: &BytesStart<'_>, local: &str) {
        let in_font = self.in_font;
        let in_fill = self.in_fill;
        let in_border = self.in_border;
        let Some(builder) = self.current.as_mut() else {
            return;
        };
        match local {
            "b" | "i" | "u" | "strike" if in_font > 0 => {
                builder.set_font_trait(local, property_present(scopes, event));
            }
            "name" if in_font > 0 => {
                if let Some(name) = attr(scopes, event, "val") {
                    builder.font_name = Some(printed_x_string(&name));
                }
            }
            "sz" if in_font > 0 => {
                if let Some(size) = attribute_line(scopes, event, "val") {
                    builder.font_size = Some(size);
                }
            }
            "color" if in_font > 0 => {
                if let Some(color) = colour_text(scopes, event) {
                    builder.font_color = Some(color);
                }
            }
            "color" if in_fill > 0 => {
                if let Some(color) = colour_text(scopes, event) {
                    builder.fill_other = Some(color);
                }
            }
            "fgColor" if in_fill > 0 => {
                if let Some(color) = colour_text(scopes, event) {
                    builder.fill_fg = Some(color);
                }
            }
            "bgColor" if in_fill > 0 => {
                if let Some(color) = colour_text(scopes, event) {
                    builder.fill_bg = Some(color);
                }
            }
            "left" | "right" | "top" | "bottom" | "diagonal" if in_border > 0 => {
                if border_side_present(scopes, event) {
                    builder.border_sides.push(local.to_owned());
                }
            }
            "numFmt" => {
                if let Some(code) = attr(scopes, event, "formatCode") {
                    builder.num_fmt = Some(printed_x_string(&code));
                } else if let Some(id) = attribute_line(scopes, event, "numFmtId")
                    .and_then(|value| value.parse::<u32>().ok())
                    && let Some(code) = builtin_code(id)
                {
                    builder.num_fmt = Some(code.to_owned());
                }
            }
            "alignment" => {
                if let Some(horizontal) =
                    attribute_line(scopes, event, "horizontal").filter(|value| !value.is_empty())
                {
                    builder.horizontal = Some(horizontal);
                }
                if let Some(vertical) =
                    attribute_line(scopes, event, "vertical").filter(|value| !value.is_empty())
                {
                    builder.vertical = Some(vertical);
                }
                if attr(scopes, event, "wrapText")
                    .as_deref()
                    .is_some_and(is_true)
                {
                    builder.wrap = true;
                }
            }
            _ => {}
        }
    }

    /// The dxf descriptions in document order.
    pub(super) fn finish(self) -> Vec<String> {
        self.descriptions
    }
}

#[derive(Default)]
#[expect(
    clippy::struct_excessive_bools,
    reason = "the dxf's flags are the format's own font properties"
)]
struct DxfBuilder {
    bold: bool,
    italic: bool,
    underline: bool,
    strike: bool,
    font_name: Option<String>,
    font_size: Option<String>,
    font_color: Option<String>,
    fill_fg: Option<String>,
    fill_bg: Option<String>,
    fill_other: Option<String>,
    border_seen: bool,
    border_sides: Vec<String>,
    num_fmt: Option<String>,
    horizontal: Option<String>,
    vertical: Option<String>,
    wrap: bool,
}

impl DxfBuilder {
    fn set_font_trait(&mut self, local: &str, present: bool) {
        match local {
            "b" => self.bold = present,
            "i" => self.italic = present,
            "u" => self.underline = present,
            "strike" => self.strike = present,
            _ => {}
        }
    }

    fn describe(self) -> String {
        let marks = &vocabulary().marks;
        let mut parts = Vec::new();
        if self.bold {
            parts.push(marks.format("xlsx_dxf_bold", &[]));
        }
        if self.italic {
            parts.push(marks.format("xlsx_dxf_italic", &[]));
        }
        if self.underline {
            parts.push(marks.format("xlsx_dxf_underline", &[]));
        }
        if self.strike {
            parts.push(marks.format("xlsx_dxf_strike", &[]));
        }
        if let Some(name) = self.font_name {
            parts.push(marks.format("xlsx_dxf_font_name", &[("name", &name)]));
        }
        if let Some(size) = self.font_size {
            parts.push(marks.format("xlsx_dxf_font_size", &[("size", &size)]));
        }
        if let Some(color) = self.font_color {
            parts.push(marks.format("xlsx_dxf_font_color", &[("color", &color)]));
        }
        if let Some(fill) = self.fill_fg.or(self.fill_bg).or(self.fill_other) {
            parts.push(marks.format("xlsx_dxf_fill_color", &[("fill", &fill)]));
        }
        if self.border_seen {
            if self.border_sides.is_empty() {
                parts.push(marks.format("xlsx_dxf_borders", &[]));
            } else {
                let sides = self.border_sides.join(", ");
                parts.push(marks.format("xlsx_dxf_border_sides", &[("sides", &sides)]));
            }
        }
        if let Some(code) = self.num_fmt {
            parts.push(marks.format("xlsx_dxf_number_format", &[("code", &code)]));
        }
        if let Some(horizontal) = self.horizontal {
            parts.push(marks.format("xlsx_dxf_alignment", &[("align", &horizontal)]));
        }
        if let Some(vertical) = self.vertical {
            parts.push(marks.format("xlsx_dxf_vertical", &[("vertical", &vertical)]));
        }
        if self.wrap {
            parts.push(marks.format("xlsx_dxf_wrap", &[]));
        }
        parts.join(", ")
    }
}

fn property_present(scopes: &Scopes, event: &BytesStart<'_>) -> bool {
    match attr(scopes, event, "val") {
        None => true,
        Some(value) => {
            let value = value.trim();
            !(value.is_empty()
                || value == "0"
                || value.eq_ignore_ascii_case("false")
                || value.eq_ignore_ascii_case(xlsx_format_none()))
        }
    }
}

fn border_side_present(scopes: &Scopes, event: &BytesStart<'_>) -> bool {
    attr(scopes, event, "style").is_some_and(|style| {
        let style = style.trim();
        !style.is_empty() && !style.eq_ignore_ascii_case(xlsx_format_none())
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::reading::ooxml::test_fixtures::zip_fixture;
    use crate::support::{Step, part_cut_note, part_note, step};
    use quick_xml::Reader;

    const WORKSHEET: &str = r#"<worksheet xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main" xmlns:x14="http://schemas.microsoft.com/office/spreadsheetml/2009/9/main" xmlns:xm="http://schemas.microsoft.com/office/excel/2006/main">"#;

    fn worksheet_with(body: impl std::fmt::Display) -> String {
        format!("{WORKSHEET}{body}</worksheet>")
    }

    fn read_sheet(xml: &[u8], styles: &Styles) -> SheetFeatureLines {
        let mut features = SheetFeatures::new(styles);
        walk(xml, |scopes, event| features.advance(scopes, event));
        features.finish()
    }

    fn read_dxfs(xml: &[u8]) -> Vec<String> {
        let mut dxfs = DxfCollector::new();
        walk(xml, |scopes, event| dxfs.advance(scopes, event));
        dxfs.finish()
    }

    fn table_line(xml: &[u8]) -> Option<String> {
        let (line, ending) = table_filter(xml);
        assert!(ending.fault.is_none() && !ending.cut && !ending.lost_chunk);
        line
    }

    fn walk(xml: &[u8], mut advance: impl FnMut(&Scopes, &Event<'_>)) {
        let mut reader = Reader::from_reader(xml);
        let mut buffer = Vec::new();
        let mut scopes = Scopes::new();
        loop {
            let event = match step(&mut reader, &mut buffer) {
                Step::Event(event) => event,
                Step::LostChunk => continue,
                Step::Cut | Step::Malformed(_) => break,
            };
            if matches!(event, Event::Eof) {
                break;
            }
            if scopes.advance(&event).is_err() {
                break;
            }
            advance(&scopes, &event);
            buffer.clear();
        }
    }

    #[test]
    fn an_unknown_comparison_operator_keeps_its_trimmed_spelling() {
        let xml = worksheet_with(
            "<conditionalFormatting sqref=\"A1\">\
             <cfRule type=\"cellIs\" operator=\" bogus \" priority=\"1\"><formula>5</formula></cfRule>\
             </conditionalFormatting>",
        );
        let features = read_sheet(xml.as_bytes(), &Styles::default());
        assert_eq!(features.conditional_formats.len(), 1);
        assert!(
            features.conditional_formats[0].contains("comparison bogus 5"),
            "{}",
            features.conditional_formats[0]
        );
    }

    #[test]
    fn distinct_conditional_rules_dedupe_by_full_semantics() {
        let xml = worksheet_with(
            "<conditionalFormatting sqref=\"A1\">\
             <cfRule type=\"cellIs\" operator=\"greaterThan\" priority=\"8\"><formula>5</formula></cfRule>\
             </conditionalFormatting>\
             <extLst><ext uri=\"x\"><x14:conditionalFormattings><x14:conditionalFormatting>\
             <x14:cfRule type=\"cellIs\" operator=\"lessThan\"><xm:f>5</xm:f><xm:sqref>A1</xm:sqref></x14:cfRule>\
             <x14:cfRule type=\"cellIs\" operator=\"greaterThan\" priority=\"1\"><xm:f>5</xm:f><xm:sqref>A1</xm:sqref></x14:cfRule>\
             </x14:conditionalFormatting></x14:conditionalFormattings></ext></extLst>",
        );
        let features = read_sheet(xml.as_bytes(), &Styles::default());
        assert_eq!(
            features.conditional_formats,
            [
                "(conditional format A1 #1: comparison greaterThan 5)",
                "(conditional format A1 #2: comparison lessThan 5)",
            ]
        );
    }

    #[test]
    fn distinct_validations_are_not_deduped_by_operator_flags_or_messages() {
        let xml = format!(
            "{WORKSHEET}<dataValidations>\
             <dataValidation type=\"whole\" operator=\"between\" sqref=\"A1\"><formula1>1</formula1><formula2>10</formula2></dataValidation>\
             <dataValidation type=\"list\" showDropDown=\"1\" showInputMessage=\"1\" promptTitle=\"Pick\" prompt=\"choose one\" sqref=\"C1\"><formula1>\"A,B\"</formula1></dataValidation>\
             <dataValidation type=\"custom\" sqref=\"D1\"><formula1>A1&gt;0</formula1></dataValidation>\
             </dataValidations>\
             <extLst><ext uri=\"x\"><x14:dataValidations>\
             <x14:dataValidation type=\"whole\" operator=\"notBetween\" sqref=\"A1\"><x14:formula1><xm:f>1</xm:f></x14:formula1><x14:formula2><xm:f>10</xm:f></x14:formula2></x14:dataValidation>\
             <x14:dataValidation type=\"list\" showDropDown=\"1\" showInputMessage=\"1\" promptTitle=\"Pick\" prompt=\"choose one\" sqref=\"C1\"><x14:formula1><xm:f>\"A,B\"</xm:f></x14:formula1></x14:dataValidation>\
             <x14:dataValidation type=\"custom\" showInputMessage=\"1\" promptTitle=\"Tip\" prompt=\"hint\" sqref=\"D1\"><x14:formula1><xm:f>A1&gt;0</xm:f></x14:formula1></x14:dataValidation>\
             </x14:dataValidations></ext></extLst></worksheet>"
        );
        let features = read_sheet(xml.as_bytes(), &Styles::default());
        assert_eq!(
            features.validations,
            [
                "(data validation A1 #1: whole between 1 to 10; allow blank no, dropdown shown, input none, alert none)",
                "(data validation C1 #1: list \"A,B\"; allow blank no, dropdown hidden, input Pick: choose one, alert none)",
                "(data validation D1 #1: custom formula A1>0; allow blank no, dropdown shown, input none, alert none)",
                "(data validation A1 #2: whole notBetween 1 to 10; allow blank no, dropdown shown, input none, alert none)",
                "(data validation D1 #2: custom formula A1>0; allow blank no, dropdown shown, input Tip: hint, alert none)",
            ]
        );
    }

    #[test]
    fn extended_rules_take_only_their_own_spelling_and_direct_range() {
        let xml = worksheet_with(
            "<extLst><ext uri=\"x\"><x14:conditionalFormattings>\
             <x14:conditionalFormatting sqref=\"D4\">\
             <x14:cfRule type=\"cellIs\" operator=\"greaterThan\" priority=\"1\">\
             <sqref>Z9</sqref><wm:sqref xmlns:wm=\"urn:other\">Y8</wm:sqref><x14:sqref>C3</x14:sqref>\
             <x14:cfRule type=\"cellIs\" operator=\"greaterThan\"><xm:sqref>C4</xm:sqref></x14:cfRule>\
             <xm:f>5</xm:f><xm:sqref>B2</xm:sqref></x14:cfRule>\
             </x14:conditionalFormatting></x14:conditionalFormattings></ext>\
             <ext uri=\"y\"><x14:dataValidations count=\"1\"><x14:dataValidation type=\"whole\" operator=\"greaterThan\">\
             <sqref>Z9</sqref><wm:sqref xmlns:wm=\"urn:other\">Y8</wm:sqref>\
             <formula1>5</formula1><x14:formula1><xm:f>7</xm:f></x14:formula1><xm:sqref>A1</xm:sqref>\
             </x14:dataValidation></x14:dataValidations></ext></extLst>",
        );
        let features = read_sheet(xml.as_bytes(), &Styles::default());
        assert_eq!(
            features.conditional_formats,
            ["(conditional format B2 #1: comparison greaterThan 5)"]
        );
        assert_eq!(
            features.validations,
            [
                "(data validation A1 #1: whole greaterThan 7; allow blank no, dropdown shown, input none, alert none)",
            ]
        );
    }

    #[test]
    fn absent_validation_flags_read_false() {
        let xml = worksheet_with(
            "<dataValidations><dataValidation type=\"list\" promptTitle=\"Tip\" prompt=\"hint\" errorTitle=\"Bad\" error=\"No\" sqref=\"A1\"><formula1>\"x\"</formula1></dataValidation></dataValidations>",
        );
        let features = read_sheet(xml.as_bytes(), &Styles::default());
        assert_eq!(
            features.validations,
            [
                "(data validation A1 #1: list \"x\"; allow blank no, dropdown shown, input none, alert none)",
            ]
        );
    }

    #[test]
    fn icon_set_without_thresholds_has_no_trailing_space() {
        let xml = worksheet_with(
            "<conditionalFormatting sqref=\"A1\"><cfRule type=\"iconSet\" priority=\"1\"/></conditionalFormatting>",
        );
        let features = read_sheet(xml.as_bytes(), &Styles::default());
        assert_eq!(
            features.conditional_formats,
            ["(conditional format A1 #1: icon set 3TrafficLights1)"]
        );
    }

    #[test]
    fn dollar_sign_ranges_are_canonical_and_still_dedupe() {
        let xml = worksheet_with(
            "<autoFilter ref=\"$A$1:$B$2\"/>\
             <conditionalFormatting sqref=\"$A$1:$A$5\"><cfRule type=\"cellIs\" operator=\"greaterThan\" priority=\"1\"><formula>5</formula></cfRule></conditionalFormatting>\
             <dataValidations><dataValidation type=\"whole\" operator=\"between\" sqref=\"$C$1:$C$10\"><formula1>1</formula1><formula2>10</formula2></dataValidation></dataValidations>\
             <extLst><ext uri=\"x\"><x14:conditionalFormattings><x14:conditionalFormatting>\
             <x14:cfRule type=\"cellIs\" operator=\"greaterThan\" priority=\"1\"><xm:f>5</xm:f><xm:sqref>A1:A5</xm:sqref></x14:cfRule>\
             </x14:conditionalFormatting></x14:conditionalFormattings></ext></extLst>",
        );
        let features = read_sheet(xml.as_bytes(), &Styles::default());
        assert_eq!(
            features.filter.as_deref(),
            Some("(filter on A1:B2: no criteria)")
        );
        assert_eq!(
            features.conditional_formats,
            ["(conditional format A1:A5 #1: comparison greaterThan 5)"]
        );
        assert_eq!(
            features.validations,
            [
                "(data validation C1:C10 #1: whole between 1 to 10; allow blank no, dropdown shown, input none, alert none)"
            ]
        );
    }

    #[test]
    fn table_without_auto_filter_is_not_reported_while_sheet_filter_states_no_criteria() {
        let table = br#"<table xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main" id="1" name="Sales" ref="$A$1:$C$3"><tableColumns count="1"><tableColumn id="1" name="A"/></tableColumns></table>"#;
        assert_eq!(table_line(table), None);
        let with_auto_filter = br#"<table xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main" id="1" name="Sales" ref="$A$1:$C$3"><autoFilter/></table>"#;
        assert_eq!(
            table_line(with_auto_filter).as_deref(),
            Some("(table Sales filter on A1:C3: no criteria)")
        );
        let xml = worksheet_with("<autoFilter ref=\"$A$1:$B$2\"/>");
        assert_eq!(
            read_sheet(xml.as_bytes(), &Styles::default())
                .filter
                .as_deref(),
            Some("(filter on A1:B2: no criteria)")
        );
    }

    #[test]
    fn only_a_direct_child_worksheet_auto_filter_is_the_sheet_filter() {
        let nested = worksheet_with("<sortState><autoFilter ref=\"A1:B2\"/></sortState>");
        assert_eq!(
            read_sheet(nested.as_bytes(), &Styles::default()).filter,
            None
        );
        let direct = worksheet_with(
            "<sheetData><row r=\"1\"><c r=\"A1\"><v>1</v></c></row></sheetData><autoFilter ref=\"$A$1:$B$2\"/>",
        );
        assert_eq!(
            read_sheet(direct.as_bytes(), &Styles::default())
                .filter
                .as_deref(),
            Some("(filter on A1:B2: no criteria)")
        );
    }

    #[test]
    fn table_filter_reads_only_a_table_root_and_its_direct_auto_filter() {
        let not_root = br#"<root xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main"><table id="1" name="Sales" ref="A1:C3"><autoFilter ref="A1:C3"/></table></root>"#;
        assert_eq!(table_line(not_root), None);
        let other_namespace = br#"<table xmlns="urn:other" id="1" name="Sales" ref="A1:C3"><autoFilter ref="A1:C3"/></table>"#;
        assert_eq!(table_line(other_namespace), None);
        let nested = br#"<table xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main" id="1" name="Sales" ref="A1:C3"><tableColumns><autoFilter ref="A1:C3"/></tableColumns></table>"#;
        assert_eq!(table_line(nested), None);
        let prefixed = br#"<x:table xmlns:x="http://schemas.openxmlformats.org/spreadsheetml/2006/main" id="1" name="Sales" ref="A1:C3"><x:autoFilter ref="A1:C3"/></x:table>"#;
        assert_eq!(
            table_line(prefixed).as_deref(),
            Some("(table Sales filter on A1:C3: no criteria)")
        );
    }

    #[test]
    fn a_table_part_walk_stop_is_named_as_the_fault_that_stopped_it() {
        let max = vocabulary().limits.xml_element_depth_max;
        let deep = format!(
            r#"<table xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main" id="1" name="Sales" ref="A1:C3">{}<d/>{}<autoFilter ref="A1:C3"/></table>"#,
            "<d>".repeat(max),
            "</d>".repeat(max)
        );
        let reason = "invalid character reference: 0x0 character is not permitted in XML";
        let malformed = br#"<table xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main" id="1" name="Sales" ref="A1:C3"><autoFilter ref="A1:C3"/><x xmlns:a="&#x0;"/></table>"#;
        let cut = br#"<table xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main" id="1" name="Sales" ref="A1:C3"><autoFilter ref="A1:C3"/><x"#;
        let part = "xl/tables/table1.xml";
        let cases: [(Vec<u8>, Option<Fault>, String); 3] = [
            (
                deep.into_bytes(),
                Some(Fault::TooDeep),
                part_note(part, &Fault::TooDeep),
            ),
            (
                malformed.to_vec(),
                Some(Fault::Malformed(reason.to_owned())),
                part_note(part, &Fault::Malformed(reason.to_owned())),
            ),
            (cut.to_vec(), None, part_cut_note(part)),
        ];
        for (xml, expected_fault, expected_note) in cases {
            let (line, ending) = table_filter(&xml);
            assert!(line.is_none(), "a stopped walk delivers no partial line");
            assert_eq!(ending.fault, expected_fault);
            if expected_fault.is_none() {
                assert!(ending.cut);
            }
            let bytes = zip_fixture(&[("xl/tables/table1.xml", xml.as_slice())]);
            let mut archive = Package::open(&bytes).expect("a package");
            let rels = [Relationship {
                id: "rId1".to_owned(),
                kind: format!(
                    "http://schemas.openxmlformats.org/officeDocument/2006/relationships{REL_TABLE}"
                ),
                target: "../tables/table1.xml".to_owned(),
                external: false,
            }];
            let mut notes = Vec::new();
            let lines = table_filters(&mut archive, &rels, "xl/worksheets/sheet1.xml", &mut notes);
            assert!(lines.is_empty(), "{lines:?}");
            assert_eq!(notes, [expected_note]);
        }
    }

    #[test]
    fn dxf_descriptions_read_font_name_size_and_alignment() {
        let xml = br#"<styleSheet xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main"><dxfs count="1"><dxf><font><name val="Calibri"/><sz val="12"/></font><alignment horizontal="center" vertical="top" wrapText="1"/></dxf></dxfs></styleSheet>"#;
        assert_eq!(
            read_dxfs(xml),
            [
                "font name Calibri, font size 12, alignment center, vertical alignment top, wrap text",
            ]
        );
    }

    #[test]
    fn a_self_closing_dxfs_ends_and_empty_border_sides_are_not_styled() {
        let xml = br#"<styleSheet xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main"><dxfs/><extLst><dxf><font><b/></font></dxf></extLst></styleSheet>"#;
        assert_eq!(read_dxfs(xml), [] as [String; 0]);
        let xml = br#"<styleSheet xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main"><dxfs count="1"><dxf><border><left/><right style="none"/><top style="thin"/><bottom/></border></dxf></dxfs></styleSheet>"#;
        assert_eq!(read_dxfs(xml), ["border styling top"]);
    }

    #[test]
    fn conditional_children_state_icon_set_and_show_value() {
        let icon = worksheet_with(
            "<conditionalFormatting sqref=\"A1\"><cfRule type=\"iconSet\" priority=\"1\">\
             <iconSet iconSet=\"3Arrows\" reverse=\"1\" showValue=\"0\">\
             <cfvo type=\"percent\" val=\"0\"/><cfvo type=\"percent\" val=\"33\"/>\
             <cfvo type=\"percent\" val=\"67\"/></iconSet></cfRule></conditionalFormatting>",
        );
        assert_eq!(
            read_sheet(icon.as_bytes(), &Styles::default()).conditional_formats,
            [
                "(conditional format A1 #1: icon set 3Arrows percent 0, percent 33, percent 67, reversed, show value hidden)"
            ]
        );
        let bar = worksheet_with(
            "<conditionalFormatting sqref=\"A1\"><cfRule type=\"dataBar\" priority=\"1\">\
             <dataBar showValue=\"0\"><cfvo type=\"min\"/><cfvo type=\"max\"/>\
             <color rgb=\"FF638EC6\"/></dataBar></cfRule></conditionalFormatting>",
        );
        assert!(
            read_sheet(bar.as_bytes(), &Styles::default()).conditional_formats[0]
                .ends_with(", show value hidden)")
        );
    }

    #[test]
    fn enabled_empty_validation_messages_are_not_none() {
        let xml = worksheet_with(
            "<dataValidations count=\"1\"><dataValidation type=\"whole\" showInputMessage=\"1\" showErrorMessage=\"1\" sqref=\"A1\"><formula1>0</formula1></dataValidation></dataValidations>",
        );
        let features = read_sheet(xml.as_bytes(), &Styles::default());
        assert!(
            features.validations[0].contains("input empty, alert stop"),
            "{:?}",
            features.validations
        );
    }

    #[test]
    fn excel_base_and_extended_data_bars_are_one_rule() {
        let xml = worksheet_with(
            "<conditionalFormatting sqref=\"A1:A5\"><cfRule type=\"dataBar\" priority=\"1\"><dataBar><cfvo type=\"min\"/><cfvo type=\"max\"/><color rgb=\"FF638EC6\"/></dataBar></cfRule></conditionalFormatting>\
             <extLst><ext uri=\"x\"><x14:conditionalFormattings><x14:conditionalFormatting><x14:cfRule type=\"dataBar\" priority=\"1\"><x14:dataBar><x14:cfvo type=\"autoMin\"/><x14:cfvo type=\"autoMax\"/><x14:fillColor rgb=\"FF638EC6\"/></x14:dataBar><xm:sqref>A1:A5</xm:sqref></x14:cfRule></x14:conditionalFormatting></x14:conditionalFormattings></ext></extLst>",
        );
        let features = read_sheet(xml.as_bytes(), &Styles::default());
        assert_eq!(
            features.conditional_formats,
            ["(conditional format A1:A5 #1: data bar minimum, maximum color default)"]
        );
    }

    #[test]
    fn extended_copies_merge_in_any_order_and_each_omitted_entry_is_counted() {
        use std::fmt::Write as _;
        let ext = "<extLst><ext uri=\"x\"><x14:conditionalFormattings><x14:conditionalFormatting sqref=\"A1\">\
             <x14:cfRule type=\"expression\" priority=\"1\"><xm:f>7</xm:f></x14:cfRule>\
             </x14:conditionalFormatting></x14:conditionalFormattings></ext></extLst>";
        let base = "<conditionalFormatting sqref=\"A1\"><cfRule type=\"expression\" priority=\"1\"><formula>7</formula></cfRule></conditionalFormatting>";
        let features = read_sheet(
            worksheet_with(format!("{ext}{base}")).as_bytes(),
            &Styles::default(),
        );
        assert_eq!(
            features.conditional_formats,
            ["(conditional format A1 #1: formula 7)"]
        );

        let max = vocabulary().limits.xlsx_conditional_formats_max;
        let mut xml = WORKSHEET.to_string();
        for i in 1..=max.saturating_add(1) {
            let _ = write!(
                xml,
                "<conditionalFormatting sqref=\"A1\"><cfRule type=\"expression\" priority=\"{i}\"><formula>{i}</formula></cfRule></conditionalFormatting>"
            );
        }
        let last = max.saturating_add(1);
        let _ = write!(
            xml,
            "<extLst><ext uri=\"x\"><x14:conditionalFormattings><x14:conditionalFormatting sqref=\"A1\">\
             <x14:cfRule type=\"expression\" priority=\"{last}\"><xm:f>{last}</xm:f></x14:cfRule>\
             <x14:cfRule type=\"expression\" priority=\"{last}\"><xm:f>{last}</xm:f></x14:cfRule>\
             </x14:conditionalFormatting></x14:conditionalFormattings></ext></extLst></worksheet>"
        );
        let features = read_sheet(xml.as_bytes(), &Styles::default());
        assert_eq!(features.conditional_formats.len(), max);
        assert_eq!(features.conditional_formats_left_out, 3);

        let mut xml = WORKSHEET.to_string();
        for i in 1..=max {
            let _ = write!(
                xml,
                "<conditionalFormatting sqref=\"A1\"><cfRule type=\"expression\" priority=\"{i}\"><formula>{i}</formula></cfRule></conditionalFormatting>"
            );
        }
        let _ = write!(
            xml,
            "<extLst><ext uri=\"x\"><x14:conditionalFormattings>\
             <x14:conditionalFormatting sqref=\"A1\">\
             <x14:cfRule type=\"expression\" priority=\"{last}\"><xm:f>{last}</xm:f></x14:cfRule>\
             <x14:cfRule type=\"expression\" priority=\"{last}\"><xm:f>{last}</xm:f></x14:cfRule>\
             </x14:conditionalFormatting></x14:conditionalFormattings></ext></extLst></worksheet>"
        );
        let features = read_sheet(xml.as_bytes(), &Styles::default());
        assert_eq!(features.conditional_formats.len(), max);
        assert_eq!(features.conditional_formats_left_out, 2);
    }

    #[test]
    fn extended_entry_sqref_resolves_after_the_rules_and_merges_either_order() {
        let base = "<conditionalFormatting sqref=\"$B$2:$B$6\"><cfRule type=\"expression\" priority=\"1\"><formula>7</formula></cfRule></conditionalFormatting>";
        let ext = "<extLst><ext uri=\"x\"><x14:conditionalFormattings><x14:conditionalFormatting>\
             <x14:cfRule type=\"expression\" priority=\"1\"><xm:f>7</xm:f></x14:cfRule>\
             <xm:sqref>B2:B6</xm:sqref>\
             </x14:conditionalFormatting></x14:conditionalFormattings></ext></extLst>";
        for xml in [
            worksheet_with(format!("{base}{ext}")),
            worksheet_with(format!("{ext}{base}")),
        ] {
            let features = read_sheet(xml.as_bytes(), &Styles::default());
            assert_eq!(
                features.conditional_formats,
                ["(conditional format B2:B6 #1: formula 7)"]
            );
            assert_eq!(features.conditional_formats_left_out, 0);
        }
    }

    #[test]
    fn extended_rules_read_their_sibling_sqref_and_xm_f_thresholds_and_merge_a_base_copy() {
        let xml = worksheet_with(
            "<extLst><ext uri=\"x\"><x14:conditionalFormattings><x14:conditionalFormatting>\
             <x14:cfRule type=\"iconSet\" priority=\"1\"><x14:iconSet iconSet=\"3Stars\">\
             <x14:cfvo type=\"percent\"><xm:f>0</xm:f></x14:cfvo>\
             <x14:cfvo type=\"percent\"><xm:f>33</xm:f></x14:cfvo>\
             <x14:cfvo type=\"percent\"><xm:f>67</xm:f></x14:cfvo>\
             </x14:iconSet></x14:cfRule>\
             <x14:cfRule type=\"dataBar\" priority=\"2\"><x14:dataBar>\
             <x14:cfvo type=\"autoMin\"/><x14:cfvo type=\"autoMax\"/><x14:fillColor rgb=\"FF638EC6\"/>\
             </x14:dataBar></x14:cfRule>\
             <xm:sqref>B2:B6</xm:sqref>\
             </x14:conditionalFormatting></x14:conditionalFormattings></ext></extLst>",
        );
        let features = read_sheet(xml.as_bytes(), &Styles::default());
        assert_eq!(
            features.conditional_formats,
            [
                "(conditional format B2:B6 #1: icon set 3Stars percent 0, percent 33, percent 67)",
                "(conditional format B2:B6 #2: data bar minimum, maximum color default)",
            ]
        );

        let merged = worksheet_with(
            "<conditionalFormatting sqref=\"A1\"><cfRule type=\"colorScale\" priority=\"1\">\
             <cfvo type=\"percent\" val=\"0\"/><cfvo type=\"percent\" val=\"50\"/><cfvo type=\"max\"/>\
             <color rgb=\"FFFF0000\"/><color rgb=\"FF00FF00\"/></cfRule></conditionalFormatting>\
             <extLst><ext uri=\"x\"><x14:conditionalFormattings><x14:conditionalFormatting>\
             <x14:cfRule type=\"colorScale\" priority=\"1\"><x14:colorScale>\
             <x14:cfvo type=\"percent\"><xm:f>0</xm:f></x14:cfvo>\
             <x14:cfvo type=\"percent\"><xm:f>50</xm:f></x14:cfvo>\
             <x14:cfvo type=\"max\"/><x14:color rgb=\"FFFF0000\"/><x14:color rgb=\"FF00FF00\"/>\
             </x14:colorScale></x14:cfRule><xm:sqref>A1</xm:sqref>\
             </x14:conditionalFormatting></x14:conditionalFormattings></ext></extLst>",
        );
        let features = read_sheet(merged.as_bytes(), &Styles::default());
        assert_eq!(
            features.conditional_formats,
            [
                "(conditional format A1 #1: color scale percent 0, percent 50, maximum colors FFFF0000, FF00FF00)"
            ]
        );
    }

    #[test]
    fn extended_validation_keeps_direct_xm_f_operands_and_merges_default_operators() {
        let xml = worksheet_with(
            "<extLst><ext uri=\"x\"><x14:dataValidations count=\"1\">\
             <x14:dataValidation type=\"whole\"><xm:sqref>C2:C3</xm:sqref>\
             <xm:f>1</xm:f><xm:f>9</xm:f></x14:dataValidation>\
             </x14:dataValidations></ext></extLst>",
        );
        let features = read_sheet(xml.as_bytes(), &Styles::default());
        assert_eq!(
            features.validations,
            [
                "(data validation C2:C3 #1: whole between 1 to 9; allow blank no, dropdown shown, input none, alert none)"
            ]
        );
        let merged = worksheet_with(
            "<dataValidations>\
             <dataValidation type=\"whole\" operator=\"between\" sqref=\"A1\"><formula1>1</formula1><formula2>9</formula2></dataValidation>\
             </dataValidations>\
             <extLst><ext uri=\"x\"><x14:dataValidations>\
             <x14:dataValidation type=\"whole\" sqref=\"A1\"><x14:formula1><xm:f>1</xm:f></x14:formula1><x14:formula2><xm:f>9</xm:f></x14:formula2></x14:dataValidation>\
             </x14:dataValidations></ext></extLst>",
        );
        let features = read_sheet(merged.as_bytes(), &Styles::default());
        assert_eq!(features.validations.len(), 1, "{:?}", features.validations);
    }

    #[test]
    fn an_extended_conditional_rule_without_a_range_is_dropped() {
        let xml = worksheet_with(
            "<extLst><ext uri=\"x\"><x14:conditionalFormattings><x14:conditionalFormatting>\
             <x14:cfRule type=\"expression\"><xm:f>1</xm:f></x14:cfRule>\
             </x14:conditionalFormatting></x14:conditionalFormattings></ext></extLst>",
        );
        let features = read_sheet(xml.as_bytes(), &Styles::default());
        assert!(
            features.conditional_formats.is_empty(),
            "{:?}",
            features.conditional_formats
        );
    }

    #[test]
    fn an_unresolved_entry_past_the_candidate_bound_is_not_counted_out() {
        use std::fmt::Write as _;
        let max = vocabulary().limits.xlsx_conditional_formats_max;
        let total = max.saturating_mul(2).saturating_add(2);
        let mut xml = format!(
            "{WORKSHEET}<extLst><ext uri=\"x\"><x14:conditionalFormattings><x14:conditionalFormatting>"
        );
        for i in 0..total {
            let _ = write!(
                xml,
                "<x14:cfRule type=\"expression\"><xm:f>{i}</xm:f></x14:cfRule>"
            );
        }
        xml.push_str(
            "</x14:conditionalFormatting></x14:conditionalFormattings></ext></extLst></worksheet>",
        );
        let features = read_sheet(xml.as_bytes(), &Styles::default());
        assert_eq!(features.conditional_formats, Vec::<String>::new());
        assert_eq!(features.conditional_formats_left_out, 0);
    }

    #[test]
    fn a_validation_without_a_range_is_dropped() {
        let xml = worksheet_with(
            "<dataValidations>\
             <dataValidation type=\"list\"><formula1>\"drop\"</formula1></dataValidation>\
             <dataValidation type=\"list\" sqref=\"A1\"><formula1>\"A,B\"</formula1></dataValidation>\
             </dataValidations>\
             <extLst><ext uri=\"x\"><x14:dataValidations>\
             <x14:dataValidation type=\"custom\"><x14:formula1><xm:f>1</xm:f></x14:formula1></x14:dataValidation>\
             <x14:dataValidation type=\"custom\"><x14:formula1><xm:f>A1&gt;0</xm:f></x14:formula1><xm:sqref>C3</xm:sqref></x14:dataValidation>\
             </x14:dataValidations></ext></extLst>",
        );
        let features = read_sheet(xml.as_bytes(), &Styles::default());
        assert_eq!(
            features.validations,
            [
                "(data validation A1 #1: list \"A,B\"; allow blank no, dropdown shown, input none, alert none)",
                "(data validation C3 #1: custom formula A1>0; allow blank no, dropdown shown, input none, alert none)",
            ]
        );
        assert_eq!(features.validations_left_out, 0);
    }

    #[test]
    fn a_nested_extended_entry_is_not_a_rule_the_entry_holds() {
        let xml = worksheet_with(
            "<extLst><ext uri=\"x\"><x14:conditionalFormattings>\
             <x14:conditionalFormatting>\
             <x14:cfRule type=\"expression\"><xm:f>1</xm:f></x14:cfRule>\
             <x14:conditionalFormatting>\
             <x14:cfRule type=\"expression\"><xm:f>2</xm:f><xm:sqref>C3</xm:sqref></x14:cfRule>\
             </x14:conditionalFormatting>\
             <xm:sqref>B2</xm:sqref>\
             </x14:conditionalFormatting>\
             </x14:conditionalFormattings></ext></extLst>",
        );
        let features = read_sheet(xml.as_bytes(), &Styles::default());
        assert_eq!(
            features.conditional_formats,
            ["(conditional format B2 #1: formula 1)"]
        );
    }

    #[test]
    fn every_container_under_the_extension_list_is_read() {
        let xml = worksheet_with(
            "<extLst><ext uri=\"x\">\
             <x14:conditionalFormattings><x14:conditionalFormatting sqref=\"A1\">\
             <x14:cfRule type=\"expression\"><xm:f>1</xm:f></x14:cfRule>\
             </x14:conditionalFormatting></x14:conditionalFormattings>\
             <x14:conditionalFormattings><x14:conditionalFormatting sqref=\"B2\">\
             <x14:cfRule type=\"expression\"><xm:f>2</xm:f></x14:cfRule>\
             </x14:conditionalFormatting></x14:conditionalFormattings>\
             </ext></extLst>",
        );
        let features = read_sheet(xml.as_bytes(), &Styles::default());
        assert_eq!(
            features.conditional_formats,
            [
                "(conditional format A1 #1: formula 1)",
                "(conditional format B2 #1: formula 2)",
            ]
        );
    }

    #[test]
    fn nested_base_conditional_containers_take_the_nearest_stated_range() {
        let stated = worksheet_with(
            "<conditionalFormatting sqref=\"A1\">\
             <conditionalFormatting sqref=\"B2\">\
             <cfRule type=\"cellIs\" operator=\"greaterThan\" priority=\"1\"><formula>5</formula></cfRule>\
             </conditionalFormatting>\
             <cfRule type=\"expression\" priority=\"2\"><formula>7</formula></cfRule>\
             </conditionalFormatting>",
        );
        assert_eq!(
            read_sheet(stated.as_bytes(), &Styles::default()).conditional_formats,
            [
                "(conditional format B2 #1: comparison greaterThan 5)",
                "(conditional format A1 #1: formula 7)",
            ]
        );
        let inherited = worksheet_with(
            "<conditionalFormatting sqref=\"A1\">\
             <conditionalFormatting>\
             <cfRule type=\"expression\" priority=\"1\"><formula>1</formula></cfRule>\
             </conditionalFormatting>\
             </conditionalFormatting>",
        );
        assert_eq!(
            read_sheet(inherited.as_bytes(), &Styles::default()).conditional_formats,
            ["(conditional format A1 #1: formula 1)"]
        );
    }

    #[test]
    fn nested_extended_conditional_containers_take_the_nearest_stated_range() {
        let stated = worksheet_with(
            "<extLst><ext uri=\"x\"><x14:conditionalFormattings sqref=\"A1\">\
             <x14:conditionalFormattings sqref=\"B2\">\
             <x14:conditionalFormatting><x14:cfRule type=\"expression\"><xm:f>1</xm:f></x14:cfRule></x14:conditionalFormatting>\
             </x14:conditionalFormattings>\
             <x14:conditionalFormatting><x14:cfRule type=\"expression\"><xm:f>2</xm:f></x14:cfRule></x14:conditionalFormatting>\
             </x14:conditionalFormattings></ext></extLst>",
        );
        assert_eq!(
            read_sheet(stated.as_bytes(), &Styles::default()).conditional_formats,
            [
                "(conditional format B2 #1: formula 1)",
                "(conditional format A1 #1: formula 2)",
            ]
        );
        let inherited = worksheet_with(
            "<extLst><ext uri=\"x\"><x14:conditionalFormattings sqref=\"A1\">\
             <x14:conditionalFormattings>\
             <x14:conditionalFormatting><x14:cfRule type=\"expression\"><xm:f>1</xm:f></x14:cfRule></x14:conditionalFormatting>\
             </x14:conditionalFormattings>\
             </x14:conditionalFormattings></ext></extLst>",
        );
        assert_eq!(
            read_sheet(inherited.as_bytes(), &Styles::default()).conditional_formats,
            ["(conditional format A1 #1: formula 1)"]
        );
    }

    #[test]
    fn an_entry_past_the_rule_bound_counts_each_omitted_entry() {
        use std::fmt::Write as _;
        let max = vocabulary().limits.xlsx_conditional_formats_max;
        let mut xml = format!(
            "{WORKSHEET}<extLst><ext uri=\"x\"><x14:conditionalFormattings><x14:conditionalFormatting>"
        );
        for i in 0..=max {
            let _ = write!(
                xml,
                "<x14:cfRule type=\"expression\"><xm:f>{i}</xm:f></x14:cfRule>"
            );
        }
        let last = max;
        let _ = write!(
            xml,
            "<x14:cfRule type=\"expression\"><xm:f>{last}</xm:f></x14:cfRule><xm:sqref>A1</xm:sqref>\
             </x14:conditionalFormatting></x14:conditionalFormattings></ext></extLst></worksheet>"
        );
        let features = read_sheet(xml.as_bytes(), &Styles::default());
        assert_eq!(features.conditional_formats.len(), max);
        assert_eq!(features.conditional_formats_left_out, 2);
    }

    #[test]
    fn rule_ranges_resolve_from_the_rule_then_entry_then_container() {
        let xml = worksheet_with(
            "<extLst><ext uri=\"x\"><x14:conditionalFormattings sqref=\"D4\">\
             <x14:conditionalFormatting sqref=\"A1\">\
             <x14:cfRule type=\"expression\"><xm:f>1</xm:f><xm:sqref/><xm:sqref>B2</xm:sqref></x14:cfRule>\
             <x14:cfRule type=\"expression\"><xm:f>2</xm:f><xm:sqref/></x14:cfRule>\
             </x14:conditionalFormatting>\
             <x14:conditionalFormatting>\
             <x14:cfRule type=\"expression\"><xm:f>3</xm:f></x14:cfRule>\
             </x14:conditionalFormatting>\
             </x14:conditionalFormattings></ext></extLst>",
        );
        let features = read_sheet(xml.as_bytes(), &Styles::default());
        assert_eq!(
            features.conditional_formats,
            [
                "(conditional format B2 #1: formula 1)",
                "(conditional format A1 #1: formula 2)",
                "(conditional format D4 #1: formula 3)",
            ]
        );
    }

    #[test]
    fn omission_counts_stay_exact_past_twice_the_rule_bound() {
        use std::fmt::Write as _;
        let max = vocabulary().limits.xlsx_conditional_formats_max;
        let total = max.saturating_mul(2).saturating_add(2);
        let mut xml = format!(
            "{WORKSHEET}<extLst><ext uri=\"x\"><x14:conditionalFormattings><x14:conditionalFormatting sqref=\"A1\">"
        );
        for i in 0..total {
            let _ = write!(
                xml,
                "<x14:cfRule type=\"expression\"><xm:f>{i}</xm:f></x14:cfRule>"
            );
        }
        xml.push_str(
            "</x14:conditionalFormatting></x14:conditionalFormattings></ext></extLst></worksheet>",
        );
        let features = read_sheet(xml.as_bytes(), &Styles::default());
        assert_eq!(features.conditional_formats.len(), max);
        assert_eq!(features.conditional_formats_left_out, total - max);
    }

    #[test]
    fn a_pending_rule_and_its_explicit_copy_do_not_crowd_the_candidate_bound() {
        use std::fmt::Write as _;
        let max = vocabulary().limits.xlsx_conditional_formats_max;
        let mut xml = format!(
            "{WORKSHEET}<extLst><ext uri=\"x\"><x14:conditionalFormattings><x14:conditionalFormatting>"
        );
        let _ = write!(
            xml,
            "<x14:cfRule type=\"expression\"><xm:f>0</xm:f></x14:cfRule>"
        );
        let _ = write!(
            xml,
            "<x14:cfRule type=\"expression\"><xm:f>0</xm:f><xm:sqref>A1</xm:sqref></x14:cfRule>"
        );
        for i in 1..max {
            let _ = write!(
                xml,
                "<x14:cfRule type=\"expression\"><xm:f>{i}</xm:f></x14:cfRule>"
            );
        }
        let _ = write!(
            xml,
            "<xm:sqref>A1</xm:sqref></x14:conditionalFormatting></x14:conditionalFormattings></ext></extLst></worksheet>"
        );
        let features = read_sheet(xml.as_bytes(), &Styles::default());
        assert_eq!(features.conditional_formats.len(), max);
        assert_eq!(features.conditional_formats_left_out, 0);
    }
}
