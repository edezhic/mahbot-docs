//! The pivot table's own parser and recomputability rules, shared by its reading and its edits.

use quick_xml::events::{BytesEnd, BytesStart, Event};
use strum::{EnumIter, IntoEnumIterator, IntoStaticStr};

use crate::names::Scopes;
use crate::package::address::{Accept, parse_cell};
use crate::package::family::{
    REL_PIVOT_CACHE_DEFINITION, REL_PIVOT_CACHE_RECORDS, XLSX_PIVOT_CACHE_PREFIX,
};
use crate::package::rels::Relationship;
use crate::support::{
    attr, events, part_directory, rels_part_for, resolve_part, sentence_value, unescaped_x_string,
};
use crate::vocabulary::{pivot_aggregation_xml, pivot_aggregations};

/// A pivot value's printed text: its `_xHHHH_` escape undone and its control characters folded.
pub(crate) fn text_value(raw: &str) -> String {
    sentence_value(unescaped_x_string(raw).into_owned())
}

/// A pivot aggregation the engine computes.
#[derive(Clone, Copy, Debug, PartialEq, Eq, EnumIter, IntoStaticStr)]
#[strum(serialize_all = "snake_case")]
pub(crate) enum Aggregation {
    Sum,
    Count,
    CountNumbers,
    Average,
    Minimum,
    Maximum,
    Product,
}

impl Aggregation {
    /// The aggregation `token` names.
    pub(crate) fn parse(token: &str) -> Option<Self> {
        Self::iter().find(|aggregation| aggregation.as_str() == token)
    }

    /// The token the vocabulary lists for this aggregation.
    pub(crate) fn as_str(self) -> &'static str {
        self.into()
    }
}

/// The first aggregation token the vocabulary lists, the default when none is stated.
pub(crate) fn default_aggregation() -> String {
    pivot_aggregations().first().cloned().unwrap_or_default()
}

/// The aggregation token the OOXML `subtotal` value `xml` states, if the vocabulary lists it.
fn aggregation_for_xml(xml: &str) -> Option<&'static str> {
    let xml = xml.trim();
    pivot_aggregation_xml()
        .iter()
        .find(|[_, value]| value == xml)
        .map(|[token, _]| token.as_str())
}

/// The vocabulary mark key printing aggregation `token` as its word.
pub(crate) fn aggregation_mark_key(token: &str) -> String {
    format!("pivot_aggregation_{token}")
}

/// The `subtotal` value an aggregation token is written as, or the default's when unlisted.
pub(crate) fn aggregation_xml(token: &str) -> String {
    let pairs = pivot_aggregation_xml();
    if let Some([_, xml]) = pairs.iter().find(|[name, _]| name == token) {
        return xml.clone();
    }
    let default = default_aggregation();
    pairs
        .iter()
        .find(|[name, _]| *name == default)
        .map(|[_, xml]| xml.clone())
        .unwrap_or_default()
}

/// The number of columns a pivot source range spans, when it is a valid in-grid reference.
pub(crate) fn reference_columns(reference: &str) -> Option<usize> {
    let parts = reference_parts(reference)?;
    let columns: Vec<usize> = parts
        .iter()
        .map(|part| parse_cell(part, Accept::FORMULA).and_then(|cell| cell.column()))
        .collect::<Option<Vec<u32>>>()?
        .into_iter()
        .map(|column| column as usize)
        .collect();
    let low = columns.iter().copied().min()?;
    let high = columns.iter().copied().max()?;
    Some(high.saturating_sub(low).saturating_add(1))
}

fn reference_parts(text: &str) -> Option<Vec<String>> {
    let cleaned = text.trim().replace('$', "");
    if cleaned.is_empty() {
        return None;
    }
    let parts: Vec<String> = cleaned.split(':').map(str::to_string).collect();
    (1..=2).contains(&parts.len()).then_some(parts)
}

/// Whether a pivot source reference is an in-grid cell or range.
fn valid_reference(text: &str) -> bool {
    reference_parts(text).is_some_and(|parts| {
        parts
            .iter()
            .all(|part| parse_cell(part, Accept::FORMULA).is_some())
    })
}

/// What resolving a pivot's cache and records parts needs from a package.
pub(crate) trait PivotParts {
    /// The failure the package can answer instead of its parts.
    type Error;

    /// The relationships the part `part` declares, or none when it declares none.
    fn relationships(&mut self, part: &str) -> Result<Vec<Relationship>, Self::Error>;

    /// The cache definition part the workbook's cache entry for `cache_id` names.
    fn workbook_cache_target(&mut self, cache_id: &str) -> Result<Option<String>, Self::Error>;

    /// Whether the package holds a part under `part`.
    fn holds(&mut self, part: &str) -> bool;
}

/// The cache definition part a pivot table's own relationships name, else the workbook's cache
/// entry, else the conventional part named after `cache_id`.
pub(crate) fn resolve_cache_part<S: PivotParts>(
    parts: &mut S,
    pivot_part: &str,
    cache_id: Option<&str>,
) -> Result<Option<String>, S::Error> {
    let rels = parts.relationships(&rels_part_for(pivot_part))?;
    if let Some(rel) = rels
        .iter()
        .find(|rel| !rel.external && rel.kind.ends_with(REL_PIVOT_CACHE_DEFINITION))
    {
        let part = resolve_part(part_directory(pivot_part), &rel.target);
        if parts.holds(&part) {
            return Ok(Some(part));
        }
    }
    let Some(cache_id) = cache_id else {
        return Ok(None);
    };
    if let Some(target) = parts.workbook_cache_target(cache_id)?
        && parts.holds(&target)
    {
        return Ok(Some(target));
    }
    let conventional = format!("{XLSX_PIVOT_CACHE_PREFIX}pivotCacheDefinition{cache_id}.xml");
    Ok(parts.holds(&conventional).then_some(conventional))
}

/// The cache records part a cache definition's own relationships name, else the conventional part
/// named after `cache_id` or the cache definition's number.
pub(crate) fn resolve_records_part<S: PivotParts>(
    parts: &mut S,
    cache_part: &str,
    cache_id: Option<&str>,
) -> Result<Option<String>, S::Error> {
    let rels = parts.relationships(&rels_part_for(cache_part))?;
    if let Some(rel) = rels
        .iter()
        .find(|rel| !rel.external && rel.kind.ends_with(REL_PIVOT_CACHE_RECORDS))
    {
        let part = resolve_part(part_directory(cache_part), &rel.target);
        if parts.holds(&part) {
            return Ok(Some(part));
        }
    }
    let directory = part_directory(cache_part);
    let mut candidates = Vec::new();
    if let Some(id) = cache_id {
        candidates.push(format!("{directory}pivotCacheRecords{id}.xml"));
    }
    if let Some(number) = cache_part
        .rsplit('/')
        .next()
        .and_then(|name| name.strip_prefix("pivotCacheDefinition"))
        .and_then(|rest| rest.strip_suffix(".xml"))
    {
        candidates.push(format!("{directory}pivotCacheRecords{number}.xml"));
    }
    for candidate in candidates {
        if parts.holds(&candidate) {
            return Ok(Some(candidate));
        }
    }
    Ok(None)
}

/// The facts one pivot table's recomputability reads.
#[expect(
    clippy::struct_excessive_bools,
    reason = "each flag names one recompute reason the layout or cache carries"
)]
struct PivotRecompute<'a> {
    sorting: bool,
    subtotals: bool,
    grouping: bool,
    calculated: bool,
    value_filters: bool,
    has_fields_element: bool,
    field_count: usize,
    has_records: bool,
    worksheet_range: bool,
    source_sheet: &'a str,
    source_columns: Option<usize>,
    sheets: &'a [String],
    malformed: bool,
    index_bad: bool,
}

/// The cache's worksheet source `(sheet, reference)`, trimmed, when it names a valid in-grid range.
pub(crate) fn worksheet_source(cache: &ParsedCache) -> Option<(&str, &str)> {
    if cache.kind.as_deref() != Some("worksheet") || cache.named {
        return None;
    }
    let sheet = cache.sheet.as_deref()?.trim();
    let reference = cache.reference.as_deref()?.trim();
    (!sheet.is_empty() && valid_reference(reference)).then_some((sheet, reference))
}

/// Whether a layout field index names no cache field.
fn layout_index_bad(layout: &ParsedPivot, field_count: usize) -> bool {
    layout.rows.iter().any(|index| *index >= field_count)
        || layout.columns.iter().any(|index| *index >= field_count)
        || layout
            .pages
            .iter()
            .any(|page| page.field.is_none_or(|index| index >= field_count))
        || layout
            .data
            .iter()
            .any(|data| data.field.is_none_or(|index| index >= field_count))
}

/// The recomputability facts a pivot's layout and cache state, shared by its reading and its edits.
fn recompute_facts<'a>(
    layout: &ParsedPivot,
    cache: &'a ParsedCache,
    has_records: bool,
    sheets: &'a [String],
) -> PivotRecompute<'a> {
    let cache = cache.readable.then_some(cache);
    let field_count = cache.map_or(0, |cache| cache.fields.len());
    let source = cache.and_then(worksheet_source);
    PivotRecompute {
        sorting: layout.sorting,
        subtotals: layout.subtotals,
        grouping: cache.is_some_and(|cache| cache.grouping),
        calculated: layout.calculated || cache.is_some_and(|cache| cache.calculated),
        value_filters: layout.value_filters,
        has_fields_element: cache.is_some_and(|cache| cache.has_fields_element),
        field_count,
        has_records,
        worksheet_range: source.is_some(),
        source_sheet: cache
            .and_then(|cache| cache.sheet.as_deref())
            .unwrap_or("")
            .trim(),
        source_columns: source.and_then(|(_, reference)| reference_columns(reference)),
        sheets,
        malformed: layout.malformed,
        index_bad: layout_index_bad(layout, field_count),
    }
}

/// The vocabulary keys of the reasons a pivot cannot be recomputed, in the order a reading or a
/// refusal states them.
pub(crate) fn recompute_reasons(
    layout: &ParsedPivot,
    cache: &ParsedCache,
    has_records: bool,
    sheets: &[String],
) -> Vec<&'static str> {
    let facts = recompute_facts(layout, cache, has_records, sheets);
    let mut reasons = Vec::new();
    if facts.sorting {
        reasons.push("pivot_reason_sorting");
    }
    if facts.subtotals {
        reasons.push("pivot_reason_subtotals");
    }
    if facts.grouping {
        reasons.push("pivot_reason_grouping");
    }
    if facts.calculated {
        reasons.push("pivot_reason_calculated_fields");
    }
    if facts.value_filters {
        reasons.push("pivot_reason_value_filters");
    }
    let fields = facts.has_fields_element && facts.field_count > 0;
    if fields && facts.has_records {
        if !facts.worksheet_range {
            reasons.push("pivot_reason_source");
        } else if facts.source_columns != Some(facts.field_count) {
            reasons.push("pivot_reason_source_columns");
        }
        if !facts.source_sheet.is_empty()
            && !facts
                .sheets
                .iter()
                .any(|name| name.eq_ignore_ascii_case(facts.source_sheet))
        {
            reasons.push("pivot_reason_source_sheet");
        }
    } else {
        reasons.push("pivot_reason_cache");
    }
    if facts.malformed || !layout.readable || (fields && facts.index_bad) {
        reasons.push("pivot_reason_part");
    }
    reasons
}

/// A pivot table's name as a reading prints it: the `_xHHHH_` escape undone, trimmed and folded.
fn name_value(raw: &str) -> String {
    sentence_value(unescaped_x_string(raw).trim().to_owned())
}

/// The name a pivot table part answers by: the name it states, or its own part stem
/// (`pivotTable3`) when that name is absent or blank, folded as a reading prints it.
pub(crate) fn pivot_effective_name(part: &str, name: Option<&str>) -> String {
    if let Some(name) = name.map(str::trim).filter(|name| !name.is_empty()) {
        return sentence_value(name.to_owned());
    }
    let stem = part.rsplit('/').next().unwrap_or(part);
    let stem = stem.strip_suffix(".xml").unwrap_or(stem);
    sentence_value(stem.trim().to_owned())
}

/// The name a parsed pivot answers by: the name it states when the part reads, and its part stem
/// otherwise, as the reading prints it.
pub(crate) fn pivot_name_of(part: &str, parsed: &ParsedPivot) -> String {
    pivot_effective_name(
        part,
        parsed.readable.then_some(parsed.name.as_deref()).flatten(),
    )
}

/// A page filter's item selection, as indices into the cache field's shared items.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
enum PageSelection {
    #[default]
    All,
    Items(Vec<usize>),
}

/// One page field in the pivot's layout.
#[derive(Clone, Debug, Default)]
pub(crate) struct PageField {
    pub(crate) field: Option<usize>,
    selection: PageSelection,
}

/// One data field in the pivot's layout.
#[derive(Clone, Debug, Default)]
pub(crate) struct DataField {
    pub(crate) field: Option<usize>,
    pub(crate) aggregation: String,
}

/// A pivot table definition as both halves read it.
#[derive(Clone, Debug, Default)]
#[expect(
    clippy::struct_excessive_bools,
    reason = "each flag names an independent recompute reason or part-readability fact"
)]
pub(crate) struct ParsedPivot {
    pub(crate) name: Option<String>,
    pub(crate) cache_id: Option<String>,
    pub(crate) location: Option<String>,
    pub(crate) rows: Vec<usize>,
    pub(crate) columns: Vec<usize>,
    pub(crate) pages: Vec<PageField>,
    pub(crate) data: Vec<DataField>,
    pub(crate) sorting: bool,
    pub(crate) subtotals: bool,
    pub(crate) calculated: bool,
    pub(crate) value_filters: bool,
    pub(crate) malformed: bool,
    pub(crate) readable: bool,
}

/// A pivot cache definition as both halves read it.
#[derive(Clone, Debug, Default)]
#[expect(
    clippy::struct_excessive_bools,
    reason = "each flag names an independent recompute reason or part-readability fact"
)]
pub(crate) struct ParsedCache {
    pub(crate) kind: Option<String>,
    pub(crate) sheet: Option<String>,
    pub(crate) reference: Option<String>,
    pub(crate) named: bool,
    pub(crate) fields: Vec<String>,
    pub(crate) shared_items: Vec<Vec<String>>,
    pub(crate) has_fields_element: bool,
    pub(crate) grouping: bool,
    pub(crate) calculated: bool,
    pub(crate) readable: bool,
}

/// The selected item labels of `page` resolved against `cache`'s shared items in full. An explicit
/// empty selection answers `Some(empty)`.
pub(crate) fn selected_labels(cache: &ParsedCache, page: &PageField) -> Option<Vec<String>> {
    let PageSelection::Items(indices) = &page.selection else {
        return None;
    };
    let field = page.field?;
    let items = cache.shared_items.get(field)?;
    Some(
        indices
            .iter()
            .filter_map(|index| items.get(*index).cloned())
            .collect(),
    )
}

/// The bounded labels a selection shows: at most the vocabulary's selection-item cap, each
/// truncated to its character cap, and the count left out by that cap.
struct SelectionDisplay {
    labels: Vec<String>,
    excess: usize,
}

/// [`SelectionDisplay`] for `labels` in order.
fn selection_display(labels: impl IntoIterator<Item = String>) -> SelectionDisplay {
    let limits = &crate::vocabulary::vocabulary().limits;
    let max = limits.pivot_selection_items_max;
    let max_chars = limits.pivot_selection_item_chars_max;
    let mut shown = Vec::new();
    let mut excess = 0usize;
    for label in labels {
        if shown.len() < max {
            shown.push(crate::support::truncate(&label, max_chars));
        } else {
            excess += 1;
        }
    }
    SelectionDisplay {
        labels: shown,
        excess,
    }
}

/// One selection's printed text: its labels joined, or the vocabulary's own word when empty, with
/// the excess note when the cap cut some out.
fn selection_display_text(selection: &SelectionDisplay) -> String {
    let marks = &crate::vocabulary::vocabulary().marks;
    if selection.labels.is_empty() {
        return marks.get("xlsx_none").to_string();
    }
    let mut joined = selection
        .labels
        .iter()
        .map(|item| sentence_value(item.clone()))
        .collect::<Vec<_>>()
        .join(", ");
    if selection.excess > 0 {
        joined.push_str(&marks.format(
            "pivot_selection_excess",
            &[
                ("count", &selection.excess.to_string()),
                ("noun", marks.get("pivot_noun_item")),
            ],
        ));
    }
    joined
}

/// [`selection_display_text`] for `labels` in order.
pub(crate) fn selection_text(labels: impl IntoIterator<Item = String>) -> String {
    selection_display_text(&selection_display(labels))
}

/// The selected item labels of `page` as a reading prints them, or `None` when the field selects
/// every item. An explicit empty selection answers `Some` with no labels.
pub(crate) fn page_selected_labels(cache: &ParsedCache, page: &PageField) -> Option<String> {
    let PageSelection::Items(indices) = &page.selection else {
        return None;
    };
    let field = page.field?;
    let items = cache.shared_items.get(field)?;
    Some(selection_text(
        indices
            .iter()
            .filter_map(|index| items.get(*index).cloned()),
    ))
}

/// What a caller's selected item names among a field's values.
pub(crate) enum LabelMatch {
    /// The full label it names.
    Found(String),
    /// More than one label shortens to the stated item.
    Ambiguous,
    /// No label names the item.
    Unknown,
}

/// The full label among `available` that `item` names: its exact folded value, or the one displayed
/// label a reading prints for it when that truncates to `item`.
pub(crate) fn selected_label(available: &[String], item: &str) -> LabelMatch {
    if let Some(found) = available.iter().find(|label| *label == item) {
        return LabelMatch::Found(found.clone());
    }
    let max_chars = crate::vocabulary::vocabulary()
        .limits
        .pivot_selection_item_chars_max;
    let mut matching = available
        .iter()
        .filter(|label| crate::support::truncate(label, max_chars) == item);
    match (matching.next(), matching.next()) {
        (Some(first), None) => LabelMatch::Found(first.clone()),
        (Some(_), Some(_)) => LabelMatch::Ambiguous,
        (None, _) => LabelMatch::Unknown,
    }
}

fn xml_flag(value: Option<&str>, default: bool) -> bool {
    match value {
        Some(text) if text == "0" || text.eq_ignore_ascii_case("false") => false,
        Some(text) if text == "1" || text.eq_ignore_ascii_case("true") => true,
        _ => default,
    }
}

#[derive(Clone, Copy, Default)]
#[expect(
    clippy::struct_excessive_bools,
    reason = "each flag names one unsupported feature a pivot field carries"
)]
struct FieldFlags {
    sorting: bool,
    subtotals: bool,
    calculated: bool,
    value_filters: bool,
}

fn field_flags(event: &BytesStart<'_>) -> FieldFlags {
    let mut flags = FieldFlags::default();
    let mut axis = false;
    let mut default_subtotal = None;
    let mut custom_subtotal = false;
    for attribute in event.attributes().with_checks(false).flatten() {
        let local = attribute.key.local_name();
        let local = local.as_ref();
        let value = crate::support::value(&attribute);
        let text = value.as_deref();
        match local {
            "sortType" => {
                if text.is_some_and(|sort| sort != "manual") {
                    flags.sorting = true;
                }
            }
            "axis" => axis = true,
            "defaultSubtotal" => default_subtotal = Some(xml_flag(text, true)),
            "formula" => flags.calculated = true,
            name if name.ends_with("Subtotal")
                && name != "defaultSubtotal"
                && xml_flag(text, false) =>
            {
                custom_subtotal = true;
            }
            _ => {}
        }
    }
    if custom_subtotal || (axis && default_subtotal.unwrap_or(true)) {
        flags.subtotals = true;
    }
    flags
}

#[derive(Default)]
struct RawPage {
    field: Option<usize>,
    item: Option<usize>,
}

#[derive(Default)]
#[expect(
    clippy::struct_excessive_bools,
    reason = "each flag names the layout list currently open in the part"
)]
struct TableParse {
    parsed: ParsedPivot,
    root: bool,
    in_rows: bool,
    in_columns: bool,
    in_pages: bool,
    in_data: bool,
    in_items: bool,
    item_ordinal: usize,
    field: Option<FieldFlags>,
    current_field: Option<usize>,
    pivot_items: Vec<Vec<(usize, bool)>>,
    raw_pages: Vec<RawPage>,
}

impl TableParse {
    #[expect(
        clippy::too_many_lines,
        reason = "a pivot table's definition, layout and unsupported-feature flags are read together"
    )]
    fn start(&mut self, scopes: &Scopes, event: &BytesStart<'_>, empty: bool) {
        if scopes.namespace(event.name().as_ref()) != Some("spreadsheetml") {
            return;
        }
        match event.local_name().as_ref() {
            "pivotTableDefinition" => {
                self.root = true;
                if let Some(name) = attr(scopes, event, "name") {
                    self.parsed.name = Some(name_value(&name));
                } else {
                    self.parsed.malformed = true;
                }
                if let Some(cache_id) = attr(scopes, event, "cacheId") {
                    self.parsed.cache_id = Some(text_value(&cache_id));
                } else {
                    self.parsed.malformed = true;
                }
            }
            "location" if self.parsed.location.is_none() => {
                if let Some(reference) = attr(scopes, event, "ref") {
                    let reference = text_value(&reference);
                    if !valid_reference(&reference) {
                        self.parsed.malformed = true;
                    }
                    self.parsed.location = Some(reference);
                } else {
                    self.parsed.malformed = true;
                }
            }
            "rowFields" if !empty => self.in_rows = true,
            "colFields" if !empty => self.in_columns = true,
            "pageFields" if !empty => self.in_pages = true,
            "dataFields" if !empty => self.in_data = true,
            "field" if self.in_rows => {
                if let Some(index) =
                    attr(scopes, event, "x").and_then(|value| value.trim().parse::<usize>().ok())
                {
                    self.parsed.rows.push(index);
                } else {
                    self.parsed.malformed = true;
                }
            }
            "field" if self.in_columns => {
                if let Some(index) =
                    attr(scopes, event, "x").and_then(|value| value.trim().parse::<usize>().ok())
                {
                    self.parsed.columns.push(index);
                } else {
                    self.parsed.malformed = true;
                }
            }
            "pageField" if self.in_pages => {
                let field =
                    attr(scopes, event, "fld").and_then(|value| value.trim().parse::<usize>().ok());
                if field.is_none() {
                    self.parsed.malformed = true;
                }
                let raw_item = attr(scopes, event, "item");
                let item = match raw_item.as_deref() {
                    None => None,
                    Some(text) => {
                        let parsed = text.trim().parse::<usize>().ok();
                        if parsed.is_none() {
                            self.parsed.malformed = true;
                        }
                        parsed
                    }
                };
                self.raw_pages.push(RawPage { field, item });
            }
            "dataField" if self.in_data => {
                let field =
                    attr(scopes, event, "fld").and_then(|value| value.trim().parse::<usize>().ok());
                if field.is_none() {
                    self.parsed.malformed = true;
                }
                let raw_subtotal = attr(scopes, event, "subtotal");
                let aggregation = raw_subtotal.as_deref().and_then(aggregation_for_xml);
                if raw_subtotal.is_some() && aggregation.is_none() {
                    self.parsed.subtotals = true;
                }
                if attr(scopes, event, "showDataAs").is_some_and(|value| value != "normal") {
                    self.parsed.calculated = true;
                }
                if attr(scopes, event, "baseField").is_some_and(|value| value.trim() != "0")
                    || attr(scopes, event, "baseItem").is_some_and(|value| value.trim() != "0")
                {
                    self.parsed.calculated = true;
                }
                self.parsed.data.push(DataField {
                    field,
                    aggregation: aggregation.map_or_else(default_aggregation, str::to_owned),
                });
            }
            "pivotField" => {
                let flags = field_flags(event);
                let ordinal = self.pivot_items.len();
                self.pivot_items.push(Vec::new());
                if empty {
                    flags.apply_to(&mut self.parsed);
                } else {
                    self.field = Some(flags);
                    self.current_field = Some(ordinal);
                }
            }
            "items" if self.current_field.is_some() => {
                self.in_items = !empty;
                self.item_ordinal = 0;
            }
            "item" if self.in_items => {
                if let Some(current) = self.current_field
                    && let Some(entry) = self.pivot_items.get_mut(current)
                {
                    let index = attr(scopes, event, "x")
                        .and_then(|value| value.trim().parse::<usize>().ok())
                        .unwrap_or(self.item_ordinal);
                    let hidden = xml_flag(attr(scopes, event, "h").as_deref(), false);
                    entry.push((index, hidden));
                }
                self.item_ordinal = self.item_ordinal.saturating_add(1);
            }
            "autoSortScope" => {
                if let Some(field) = self.field.as_mut() {
                    field.sorting = true;
                }
            }
            "filters" | "filter" | "pivotFilters" => {
                self.parsed.value_filters = true;
            }
            _ => {}
        }
    }

    fn end(&mut self, scopes: &Scopes, event: &BytesEnd<'_>) {
        if scopes.namespace(event.name().as_ref()) != Some("spreadsheetml") {
            return;
        }
        match event.local_name().as_ref() {
            "rowFields" => self.in_rows = false,
            "colFields" => self.in_columns = false,
            "pageFields" => self.in_pages = false,
            "dataFields" => self.in_data = false,
            "items" => self.in_items = false,
            "pivotField" => {
                if let Some(field) = self.field.take() {
                    field.apply_to(&mut self.parsed);
                }
                self.current_field = None;
                self.in_items = false;
            }
            _ => {}
        }
    }

    fn finish_pages(&mut self) {
        let items = std::mem::take(&mut self.pivot_items);
        for raw in std::mem::take(&mut self.raw_pages) {
            let selection = match raw.field {
                Some(field) => {
                    let hidden = items
                        .get(field)
                        .filter(|items| items.iter().any(|(_, hidden)| *hidden));
                    if let Some(found) = hidden {
                        let mut visible: Vec<usize> = found
                            .iter()
                            .filter(|(_, hidden)| !*hidden)
                            .map(|(index, _)| *index)
                            .collect();
                        visible.sort_unstable();
                        PageSelection::Items(visible)
                    } else if let Some(item) = raw.item {
                        PageSelection::Items(vec![item])
                    } else {
                        PageSelection::All
                    }
                }
                None => PageSelection::All,
            };
            self.parsed.pages.push(PageField {
                field: raw.field,
                selection,
            });
        }
    }
}

impl FieldFlags {
    fn apply_to(self, parsed: &mut ParsedPivot) {
        parsed.sorting |= self.sorting;
        parsed.subtotals |= self.subtotals;
        parsed.calculated |= self.calculated;
        parsed.value_filters |= self.value_filters;
    }
}

/// Read one pivot table definition, keeping every fact a readable part reached even when its walk
/// stopped short; `readable` states whether the walk reached the end of a root element.
pub(crate) fn parse_pivot_table(xml: &[u8]) -> ParsedPivot {
    let mut parser = TableParse::default();
    let (ending, scopes) = events(xml, |scopes, event| {
        match event {
            Event::Start(start) => parser.start(scopes, &start, false),
            Event::Empty(start) => parser.start(scopes, &start, true),
            Event::End(end) => parser.end(scopes, &end),
            _ => {}
        }
        true
    });
    let ending = ending.finish(&scopes);
    let readable = parser.root && ending.fault.is_none() && !ending.cut;
    parser.parsed.readable = readable;
    if !readable || parser.parsed.location.is_none() {
        parser.parsed.malformed = true;
    }
    parser.finish_pages();
    parser.parsed
}

struct CacheParse {
    parsed: ParsedCache,
    root: bool,
    in_source: bool,
    in_field: bool,
    shared_items_depth: usize,
}

impl CacheParse {
    fn start(&mut self, scopes: &Scopes, event: &BytesStart<'_>, empty: bool) {
        if scopes.namespace(event.name().as_ref()) != Some("spreadsheetml") {
            return;
        }
        match event.local_name().as_ref() {
            "pivotCacheDefinition" => self.root = true,
            "cacheSource" => {
                if !empty {
                    self.in_source = true;
                }
                if self.parsed.kind.is_none() {
                    self.parsed.kind = attr(scopes, event, "type");
                }
            }
            "worksheetSource" if self.in_source => {
                if attr(scopes, event, "name").is_some() {
                    self.parsed.named = true;
                }
                if let Some(sheet) = attr(scopes, event, "sheet") {
                    self.parsed.sheet = Some(text_value(&sheet));
                }
                if let Some(reference) = attr(scopes, event, "ref") {
                    self.parsed.reference = Some(text_value(&reference));
                }
            }
            "cacheFields" => self.parsed.has_fields_element = true,
            "cacheField" => {
                let name = attr(scopes, event, "name").unwrap_or_default();
                self.parsed.fields.push(text_value(&name));
                self.parsed.shared_items.push(Vec::new());
                if attr(scopes, event, "formula").is_some() {
                    self.parsed.calculated = true;
                }
                if !empty {
                    self.in_field = true;
                }
            }
            "fieldGrouping" | "fieldGroup" | "rangePr" if self.in_field => {
                self.parsed.grouping = true;
            }
            "sharedItems" if self.in_field && !empty => {
                self.shared_items_depth = self.shared_items_depth.saturating_add(1);
            }
            "s" | "n" | "d" | "b" | "e" | "m" if self.in_field && self.shared_items_depth > 0 => {
                let raw = attr(scopes, event, "v");
                let label = shared_item_label(event.local_name().as_ref(), raw);
                if let Some(items) = self.parsed.shared_items.last_mut() {
                    items.push(label);
                }
            }
            "group" if self.shared_items_depth > 0 => self.parsed.grouping = true,
            "calculatedColumnFormula" | "formula" if self.in_field => {
                self.parsed.calculated = true;
            }
            _ => {}
        }
    }

    fn end(&mut self, scopes: &Scopes, event: &BytesEnd<'_>) {
        if scopes.namespace(event.name().as_ref()) != Some("spreadsheetml") {
            return;
        }
        match event.local_name().as_ref() {
            "cacheSource" => self.in_source = false,
            "cacheField" => {
                self.in_field = false;
                self.shared_items_depth = 0;
            }
            "sharedItems" => {
                self.shared_items_depth = self.shared_items_depth.saturating_sub(1);
            }
            _ => {}
        }
    }
}

fn shared_item_label(local: &str, raw: Option<String>) -> String {
    match local {
        "b" => match raw.as_deref().map(str::trim) {
            Some("1") => "true".to_string(),
            Some("0") => "false".to_string(),
            _ => raw.unwrap_or_default(),
        },
        "m" => String::new(),
        _ => text_value(raw.as_deref().unwrap_or("")),
    }
}

/// Read one pivot cache definition, keeping every fact a readable part reached even when its walk
/// stopped short; `readable` states whether the walk reached the end of a root element.
pub(crate) fn parse_cache(xml: &[u8]) -> ParsedCache {
    let mut parser = CacheParse {
        parsed: ParsedCache::default(),
        root: false,
        in_source: false,
        in_field: false,
        shared_items_depth: 0,
    };
    let (ending, scopes) = events(xml, |scopes, event| {
        match event {
            Event::Start(start) => parser.start(scopes, &start, false),
            Event::Empty(start) => parser.start(scopes, &start, true),
            Event::End(end) => parser.end(scopes, &end),
            _ => {}
        }
        true
    });
    let ending = ending.finish(&scopes);
    parser.parsed.readable = parser.root && ending.fault.is_none() && !ending.cut;
    parser.parsed
}

#[cfg(test)]
mod tests {
    use super::Aggregation;
    use crate::vocabulary::pivot_aggregations;
    use strum::IntoEnumIterator;

    #[test]
    fn the_aggregation_enumerations_match_the_vocabulary() {
        let tokens: Vec<String> = Aggregation::iter()
            .map(|aggregation| aggregation.as_str().to_owned())
            .collect();
        assert_eq!(&tokens, pivot_aggregations());
    }
}
