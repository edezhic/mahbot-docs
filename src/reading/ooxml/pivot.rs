//! The pivot table blocks a worksheet prints where they sit.
//!
//! A worksheet's relationships name the pivot tables it holds; each block prints the pivot's name,
//! location, source, field layout and whether the engine can recompute it. The layout is resolved
//! against the pivot's cache definition, found through the pivot part's own relationships, the
//! workbook's cache list or the conventional cache part.

use super::{read_relationships, resolve_part};
use crate::package::PartSource;
use crate::package::family::{REL_PIVOT_TABLE, XLSX_BASE, XLSX_PIVOT_TABLES_PREFIX};
use crate::package::rels::Relationship;
use crate::pivot::{
    PageField, ParsedCache, ParsedPivot, PivotParts, aggregation_mark_key, page_selected_labels,
    parse_cache, parse_pivot_table, pivot_effective_name, recompute_reasons, resolve_cache_part,
    resolve_records_part, worksheet_source,
};
use crate::reading::output::note;
use crate::support::{mark, part_directory, sentence_value};

/// The placeholder a vocabulary count template carries.
const COUNT: &str = "count";

/// The workbook facts a sheet's pivot reading resolves its caches against.
pub(crate) struct Pivots<'a> {
    pub(crate) sheets: &'a [String],
    pub(crate) rels: &'a [Relationship],
    pub(crate) caches: &'a [(String, String)],
}

/// The pivot table blocks `sheet_rels` names, read in relationship order and capped over `read`,
/// with one line counting the pivots past [`max_pivot_tables`].
pub(crate) fn sheet_pivots<A: PartSource>(
    archive: &mut A,
    sheet_part: &str,
    sheet_rels: &[Relationship],
    workbook: &Pivots<'_>,
    read: &mut usize,
    described: &mut std::collections::HashSet<String>,
) -> Vec<String> {
    let base = part_directory(sheet_part);
    let mut parts: Vec<String> = Vec::new();
    let mut seen: std::collections::HashSet<String> = std::collections::HashSet::new();
    for rel in sheet_rels
        .iter()
        .filter(|rel| !rel.external && rel.kind.ends_with(REL_PIVOT_TABLE))
    {
        let part = resolve_part(base, &rel.target);
        if part.starts_with(XLSX_PIVOT_TABLES_PREFIX) && seen.insert(part.clone()) {
            described.insert(part.clone());
            parts.push(part);
        }
    }
    let max = crate::vocabulary::vocabulary().limits.pivot_tables_max;
    let mut lines = Vec::new();
    let mut excess = 0_usize;
    for part in parts {
        if *read >= max {
            excess += 1;
            continue;
        }
        *read += 1;
        lines.extend(pivot_lines(archive, &part, workbook));
    }
    if excess > 0 {
        lines.push(note(
            "pivot_tables_excess",
            &[
                (COUNT, &excess.to_string()),
                ("noun", mark("pivot_noun_table")),
            ],
        ));
    }
    lines
}

fn read_pivot_table<A: PartSource>(archive: &mut A, part: &str) -> Option<ParsedPivot> {
    let crate::package::Entry::Bytes(xml) = archive.read(part) else {
        return None;
    };
    let parsed = parse_pivot_table(&xml);
    parsed.readable.then_some(parsed)
}

fn read_cache<A: PartSource>(archive: &mut A, part: &str) -> Option<ParsedCache> {
    let crate::package::Entry::Bytes(xml) = archive.read(part) else {
        return None;
    };
    let parsed = parse_cache(&xml);
    parsed.readable.then_some(parsed)
}

/// Whether `name` is a numbered pivot table part.
pub(crate) fn is_pivot_table_part(name: &str) -> bool {
    name.strip_prefix(XLSX_PIVOT_TABLES_PREFIX)
        .and_then(|rest| rest.strip_prefix("pivotTable"))
        .and_then(|rest| rest.strip_suffix(".xml"))
        .is_some_and(|digits| !digits.is_empty() && digits.bytes().all(|b| b.is_ascii_digit()))
}

/// The reading archive's view of the parts a pivot cache's resolution reads.
struct ReadingParts<'a, A: PartSource> {
    archive: &'a mut A,
    workbook_rels: &'a [Relationship],
    workbook_caches: &'a [(String, String)],
}

impl<A: PartSource> PivotParts for ReadingParts<'_, A> {
    type Error = ();

    fn relationships(&mut self, part: &str) -> Result<Vec<Relationship>, ()> {
        Ok(read_relationships(self.archive, part)
            .ok()
            .and_then(|declared| declared.entries)
            .unwrap_or_default())
    }

    fn workbook_cache_target(&mut self, cache_id: &str) -> Result<Option<String>, ()> {
        let Some((_, id)) = self
            .workbook_caches
            .iter()
            .find(|(id, _)| id.as_str() == cache_id)
        else {
            return Ok(None);
        };
        let Some(rel) = self.workbook_rels.iter().find(|rel| rel.id == *id) else {
            return Ok(None);
        };
        Ok(Some(resolve_part(XLSX_BASE, &rel.target)))
    }

    fn holds(&mut self, part: &str) -> bool {
        self.archive.names().iter().any(|name| name == part)
    }
}

fn unreadable_line(part: &str) -> String {
    let name = pivot_effective_name(part, None);
    note(
        "pivot_unreadable_line",
        &[("name", &name), ("mark", mark("pivot_unreadable"))],
    )
}

fn aggregation_mark(token: &str) -> String {
    mark(&aggregation_mark_key(token)).to_owned()
}

fn joined(items: &[String]) -> String {
    if items.is_empty() {
        mark("list_none").to_owned()
    } else {
        items.join(", ")
    }
}

fn capped_names(
    fields: &[String],
    indices: &[usize],
    remaining: &mut usize,
    excess: &mut usize,
) -> Vec<String> {
    let mut out = Vec::new();
    for index in indices {
        let Some(field) = fields.get(*index) else {
            continue;
        };
        if *remaining == 0 {
            *excess += 1;
        } else {
            *remaining -= 1;
            out.push(field.clone());
        }
    }
    out
}

/// One page field's printed filter entry.
fn filter_display(field: &str, cache: &ParsedCache, page: &PageField) -> String {
    let Some(selection) = page_selected_labels(cache, page) else {
        return field.to_owned();
    };
    note(
        "pivot_filter_selected",
        &[("field", field), ("items", &selection)],
    )
}

#[expect(
    clippy::too_many_lines,
    reason = "one pivot block prints its location, source, field layout and recompute line in order"
)]
fn pivot_lines<A: PartSource>(archive: &mut A, part: &str, workbook: &Pivots<'_>) -> Vec<String> {
    let Some(layout) = read_pivot_table(archive, part) else {
        return vec![unreadable_line(part)];
    };
    let cache_part = {
        let mut parts = ReadingParts {
            archive: &mut *archive,
            workbook_rels: workbook.rels,
            workbook_caches: workbook.caches,
        };
        resolve_cache_part(&mut parts, part, layout.cache_id.as_deref())
            .ok()
            .flatten()
    };
    let cache = cache_part
        .as_deref()
        .and_then(|cache_part| read_cache(archive, cache_part));
    let cache_records = cache_part.as_deref().and_then(|cache_part| {
        let mut parts = ReadingParts {
            archive: &mut *archive,
            workbook_rels: workbook.rels,
            workbook_caches: workbook.caches,
        };
        resolve_records_part(&mut parts, cache_part, layout.cache_id.as_deref())
            .ok()
            .flatten()
    });
    let cache = cache.unwrap_or_default();
    let fields = &cache.fields;
    let mut remaining = crate::vocabulary::vocabulary().limits.pivot_fields_max;
    let mut excess = 0usize;
    let rows = capped_names(fields, &layout.rows, &mut remaining, &mut excess);
    let columns = capped_names(fields, &layout.columns, &mut remaining, &mut excess);
    let mut values = Vec::new();
    for data in &layout.data {
        let Some(field) = data.field.and_then(|index| fields.get(index)) else {
            continue;
        };
        if remaining == 0 {
            excess += 1;
            continue;
        }
        remaining -= 1;
        let aggregation = aggregation_mark(&data.aggregation);
        values.push(note(
            "pivot_value_item",
            &[("field", field), ("aggregation", &aggregation)],
        ));
    }
    let mut filters = Vec::new();
    for page in &layout.pages {
        let Some(field) = page.field.and_then(|index| fields.get(index)) else {
            continue;
        };
        if remaining == 0 {
            excess += 1;
            continue;
        }
        remaining -= 1;
        filters.push(filter_display(field, &cache, page));
    }
    let reasons: Vec<String> =
        recompute_reasons(&layout, &cache, cache_records.is_some(), workbook.sheets)
            .into_iter()
            .map(|key| mark(key).to_owned())
            .collect();
    let source = match worksheet_source(&cache) {
        Some((sheet, reference)) => format!(
            "{}!{}",
            sentence_value(sheet.to_owned()),
            sentence_value(reference.to_owned())
        ),
        None => mark("list_none").to_owned(),
    };
    let name = pivot_effective_name(part, layout.name.as_deref());
    let location = layout
        .location
        .as_deref()
        .filter(|location| !location.trim().is_empty())
        .map_or_else(
            || mark("list_none").to_owned(),
            |location| sentence_value(location.to_owned()),
        );
    let mut body = vec![
        note("pivot_location_line", &[("range", &location)]),
        note("pivot_source_line", &[("source", &source)]),
        note("pivot_rows_line", &[("fields", &joined(&rows))]),
        note("pivot_columns_line", &[("fields", &joined(&columns))]),
        note("pivot_values_line", &[("values", &joined(&values))]),
        note("pivot_filters_line", &[("filters", &joined(&filters))]),
    ];
    if excess > 0 {
        body.push(note(
            "pivot_excess",
            &[
                (COUNT, &excess.to_string()),
                ("noun", mark("pivot_noun_field")),
            ],
        ));
    }
    if reasons.is_empty() {
        body.push(mark("pivot_recompute_line").to_owned());
    } else {
        body.push(note(
            "pivot_not_recompute_line",
            &[("reasons", &reasons.join(", "))],
        ));
    }
    let mut lines = vec![note("pivot_header", &[("name", &name)])];
    lines.extend(body.into_iter().map(|line| format!("  {line}")));
    lines
}
