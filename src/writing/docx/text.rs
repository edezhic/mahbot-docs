//! The paragraphs a Word edit addresses, and the rewrites it performs on them.
//!
//! A text edit addresses the joined, unescaped text of a `<w:p>` paragraph's `<w:t>` runs. A field's
//! cached result is not body text, and a run inside a text box belongs to its own paragraph, so the
//! runs of a field region, of a `<w:fldSimple>`, and of a nested paragraph are excluded from the
//! text an edit addresses. The runs, slots and rewrites a text edit performs are
//! family-agnostic machinery and live in [`super::super::text`], shared with the presentation edit;
//! this module is what Word reads into them.

use std::sync::{Arc, LazyLock};

use regex::Regex;

use super::super::quoted;
pub(super) use super::super::text::{
    Markup, Run, Runs, Slot, TagSpan, elements_with_attribute, joined, locate_slot, occurrences,
    replace_occurrences, require_no_bridged_markup, tag_spans,
};
use crate::operation::Failure;
use crate::vocabulary::vocabulary;
use crate::writing::xml;

/// The change a paragraph walk applies: the paragraph's offset in the walked part, its text and
/// the field regions that reach into it, answering with the rewritten text when the change really
/// changed it.
pub(super) type ParagraphChange<'a> =
    dyn FnMut(usize, &str, &[(usize, usize)]) -> Result<Option<String>, Failure> + 'a;

/// The `[start, end]` span of every complete `<w:p>` of a fragment, in the order the scan reaches
/// their closing tags (a nested one before the one that holds it).
pub(super) fn docx_paragraphs(xml_text: &str) -> Vec<(usize, usize)> {
    let prefix = super::fragment_prefix(xml_text);
    let pattern = super::prefixed_tag_pattern(&prefix, "p");
    complete_spans(&tag_spans(xml_text, &pattern))
        .map(|span| (span.start, span.end))
        .collect()
}

/// The spans an edit can address: a self-closing element holds nothing.
pub(super) fn complete_spans(spans: &[TagSpan]) -> impl Iterator<Item = &TagSpan> + '_ {
    spans.iter().filter(|span| !span.self_closing)
}

/// Whether a complete span is one no other element of its family contains: one at depth 1.
fn is_root(span: &TagSpan) -> bool {
    span.depth == 1
}

/// The spans of the paragraphs nested in `fragment`, i.e. every complete `<w:p>` that is not the
/// fragment's own element (the only one at depth 1).
pub(super) fn nested_paragraph_spans(fragment: &str) -> Vec<(usize, usize)> {
    let prefix = super::fragment_prefix(fragment);
    let spans = tag_spans(fragment, &super::prefixed_tag_pattern(&prefix, "p"));
    complete_spans(&spans)
        .filter(|span| span.depth > 1)
        .map(|span| (span.start, span.end))
        .collect()
}

/// The nested paragraphs that are not themselves inside another nested one: the fragment's direct
/// child paragraphs, the ones a recursive edit walks.
pub(super) fn child_paragraph_spans(fragment: &str) -> Vec<(usize, usize)> {
    let nested = nested_paragraph_spans(fragment);
    nested
        .iter()
        .copied()
        .filter(|(start, end)| {
            !nested
                .iter()
                .any(|(outer_start, outer_end)| outer_start < start && outer_end > end)
        })
        .collect()
}

/// The spans of the `<w:fldSimple>` elements of a fragment: everything inside one is a field, which
/// a text edit does not address.
pub(super) fn field_simple_spans(fragment: &str) -> Vec<(usize, usize)> {
    let prefix = super::fragment_prefix(fragment);
    tag_spans(fragment, &super::prefixed_tag_pattern(&prefix, "fldSimple"))
        .into_iter()
        .map(|span| (span.start, span.end))
        .collect()
}

/// The `[start, end]` spans of every field of a whole part: each `<w:fldSimple>`, and the region
/// from a `<w:fldChar begin>` to its `<w:fldChar end>`. Computed over the part rather than per
/// paragraph, because a field's begin and end may sit in different paragraphs.
pub(super) fn field_regions(xml_text: &str) -> Vec<(usize, usize)> {
    let prefix = super::fragment_prefix(xml_text);
    let fld_char = super::prefixed_tag_pattern(&prefix, "fldChar");
    let mut regions = Vec::new();
    let mut stack: Vec<usize> = Vec::new();
    for found in fld_char.find_iter(xml_text) {
        let kind = xml::local_attribute_value(found.as_str(), "fldCharType").unwrap_or_default();
        if kind == "begin" {
            stack.push(found.start());
        } else if kind == "end"
            && let Some(start) = stack.pop()
        {
            regions.push((start, found.end()));
        }
    }
    regions.extend(field_simple_spans(xml_text));
    regions
}

/// The part of each excluded span that falls inside `[start, end]`, moved to that slice's own
/// origin — how a span found over a whole part reaches the fragment a recursive edit works on.
pub(super) fn clip_spans(
    spans: &[(usize, usize)],
    start: usize,
    end: usize,
) -> Vec<(usize, usize)> {
    spans
        .iter()
        .map(|(from, to)| ((*from).max(start), (*to).min(end)))
        .filter(|(from, to)| from < to)
        .map(|(from, to)| (from.saturating_sub(start), to.saturating_sub(start)))
        .collect()
}

/// A paragraph's own addressed text with the field regions that reach into it excluded.
pub(super) fn addressed_text(fragment: &str, excluded: &[(usize, usize)]) -> String {
    joined(&docx_runs(fragment, excluded).slots)
}

/// A paragraph of a part: its span, whether no other paragraph contains it, and the text a text
/// edit addresses in it.
#[derive(Clone, Debug)]
pub(super) struct ParagraphText {
    pub(super) start: usize,
    pub(super) end: usize,
    /// Whether the paragraph is one no other paragraph contains — the roots an edit starts from.
    pub(super) own: bool,
    pub(super) text: String,
}

/// The addressed text of every paragraph of a part, in document order.
///
/// # Errors
///
/// The part holds more paragraphs open at once than the engine walks: every nested paragraph's own
/// bytes are read again, so the scan costs more the deeper the part goes.
pub(super) fn docx_paragraph_texts(xml_text: &str) -> Result<Vec<ParagraphText>, Failure> {
    let prefix = super::fragment_prefix(xml_text);
    let spans = tag_spans(xml_text, &super::prefixed_tag_pattern(&prefix, "p"));
    refuse_depth(&spans)?;
    let regions = field_regions(xml_text);
    let mut paragraphs: Vec<(usize, usize, bool)> = complete_spans(&spans)
        .map(|span| (span.start, span.end, is_root(span)))
        .collect();
    paragraphs.sort_by_key(|(start, _, _)| *start);
    Ok(paragraphs
        .into_iter()
        .map(|(start, end, own)| ParagraphText {
            start,
            end,
            own,
            text: addressed_text(&xml_text[start..end], &clip_spans(&regions, start, end)),
        })
        .collect())
}

/// The text a tracked deletion holds, one entry per paragraph — the `w:delText` runs a reading
/// prints as deleted.
pub(super) fn docx_deleted_texts(xml_text: &str) -> Vec<String> {
    let prefix = super::fragment_prefix(xml_text);
    let deleted = super::prefixed_text_pattern(&prefix, "delText");
    docx_paragraphs(xml_text)
        .into_iter()
        .map(|(start, end)| run_text(&xml_text[start..end], &deleted))
        .collect()
}

/// Whether a field's cached result in `xml_text` holds `needle`: the `<w:t>` runs inside a
/// `<w:fldSimple>` or a complex field's region, which an edit does not address.
pub(super) fn docx_field_holds(xml_text: &str, needle: &str) -> bool {
    let prefix = super::fragment_prefix(xml_text);
    let text = super::prefixed_text_pattern(&prefix, "t");
    field_regions(xml_text).into_iter().any(|(start, end)| {
        let region = xml_text.get(start..end).unwrap_or_default();
        run_text(region, &text).contains(needle)
    })
}

/// Every run's text of a part, joined — what the part's own markup spells, whether or not an edit
/// addresses it.
pub(super) fn spelled_text(xml_text: &str) -> String {
    let prefix = super::fragment_prefix(xml_text);
    run_text(xml_text, &super::prefixed_text_pattern(&prefix, "t"))
}

/// The joined, unescaped text of every run of `element` matching `runs`.
pub(super) fn run_text(element: &str, runs: &Regex) -> String {
    let mut text = String::new();
    for captures in runs.captures_iter(element) {
        if let Some(body) = captures.get(1) {
            text.push_str(body.as_str());
        }
    }
    xml::xml_unescape(&text)
}

/// The paragraph elements no other paragraph contains: the roots a recursive edit starts from, so a
/// nested paragraph is edited once and not a second time as part of its ancestor.
fn roots(spans: &[TagSpan]) -> Vec<(usize, usize)> {
    complete_spans(spans)
        .filter(|span| is_root(span))
        .map(|span| (span.start, span.end))
        .collect()
}

/// The roots a recursive edit starts from, refusing a body that holds more paragraphs open at once
/// than the engine walks — see [`refuse_depth`].
///
/// # Errors
///
/// The body holds more paragraphs open at once than the vocabulary's engine bound allows.
pub(super) fn walk_roots(xml_text: &str) -> Result<Vec<(usize, usize)>, Failure> {
    let prefix = super::fragment_prefix(xml_text);
    let spans = tag_spans(xml_text, &super::prefixed_tag_pattern(&prefix, "p"));
    refuse_depth(&spans)?;
    Ok(roots(&spans))
}

/// Refuse one scan of a part whose paragraphs stand open deeper than the engine walks.
///
/// The refusal is the engine's rather than the request's: the request is well formed, and the
/// document in front of it is what the engine cannot carry out.
///
/// # Errors
///
/// The part holds more paragraphs open at once than the vocabulary's engine bound allows.
fn refuse_depth(spans: &[TagSpan]) -> Result<(), Failure> {
    let depth = spans.iter().map(|span| span.depth).max().unwrap_or(0);
    let max = vocabulary().engine.paragraph_nesting_max;
    if depth <= max {
        return Ok(());
    }
    Err(Failure::internal(vocabulary().marks.format(
        "edit_docx_nested",
        &[("depth", &depth.to_string()), ("max", &max.to_string())],
    )))
}

/// A run's own `<w:rPr>`, in either shape it starts in.
pub(super) static RUN_PROPERTIES_TAG: LazyLock<Arc<Regex>> =
    LazyLock::new(|| xml::pattern(xml::local_tag_shapes("rPr")));

/// A run's own `<w:rPr>` as its own first child, or `None` when it has none. The properties element
/// a Word run opens with is its own — `CT_R` puts `<w:rPr>` first — and one anywhere else in the run
/// is not read as this run's.
pub(super) fn run_properties(run_xml: &str) -> Option<String> {
    let open = xml::element_edges_local(run_xml, "r")?.open;
    let rest = &run_xml[open.len()..];
    let lead = rest.len().saturating_sub(rest.trim_start().len());
    if !RUN_PROPERTIES_TAG.is_match(rest.trim_start()) {
        return None;
    }
    let at = open.len().saturating_add(lead);
    xml::local_element_span(run_xml, at, "rPr").map(|(start, end)| run_xml[start..end].to_string())
}

/// A paragraph's own runs and text slots. A run is skipped when it carries the paragraph-mark
/// property (a `<w:rPr>` with a `<w:sectPr>`, where a Word section break sits), when it is not a
/// depth-1 run, or when it lies inside a nested paragraph or a field.
pub(super) fn docx_runs(fragment: &str, extra: &[(usize, usize)]) -> Runs {
    let prefix = super::fragment_prefix(fragment);
    let run_pattern = super::prefixed_tag_pattern(&prefix, "r");
    let text_pattern = super::prefixed_text_pattern(&prefix, "t");
    let section_in_properties = super::prefixed_regex(&format!(
        "{}[\\s\\S]*?{}",
        xml::open_tag(&super::prefixed_name(&prefix, "rPr")),
        xml::open_tag(&super::prefixed_name(&prefix, "sectPr"))
    ));
    let mut excluded = nested_paragraph_spans(fragment);
    excluded.extend(field_simple_spans(fragment));
    excluded.extend_from_slice(extra);
    let in_excluded = |at: usize| {
        excluded
            .iter()
            .any(|(start, end)| at >= *start && at < *end)
    };
    let mut runs = Vec::new();
    let mut slots = Vec::new();
    for span in tag_spans(fragment, &run_pattern) {
        if span.depth != 1 || in_excluded(span.start) {
            continue;
        }
        let run_xml = &fragment[span.start..span.end];
        if section_in_properties.is_match(run_xml) {
            continue;
        }
        let index = runs.len();
        runs.push(Run {
            start: span.start,
            end: span.end,
            rpr: run_properties(run_xml),
        });
        for captures in text_pattern.captures_iter(run_xml) {
            let at = span
                .start
                .saturating_add(captures.get(0).map_or(0, |found| found.start()));
            if in_excluded(at) {
                continue;
            }
            let raw = captures
                .get(1)
                .map_or("", |found| found.as_str())
                .to_string();
            slots.push(Slot {
                start: at,
                end: at.saturating_add(captures.get(0).map_or(0, |found| found.len())),
                unescaped: xml::holds_entity(&raw),
                raw,
                run: index,
            });
        }
    }
    Runs { runs, slots }
}

/// `element` with `change` applied to it and, first, to each of its nested paragraphs.
pub(super) fn edit_paragraph(
    element: &str,
    excluded: &[(usize, usize)],
    change: &mut ParagraphChange<'_>,
    base: usize,
) -> Result<String, Failure> {
    let children = child_paragraph_spans(element);
    let mut out = element.to_string();
    let mut regions = excluded.to_vec();
    for (start, end) in children.into_iter().rev() {
        let before = out[start..end].to_string();
        let edited = edit_paragraph(
            &before,
            &clip_spans(&regions, start, end),
            change,
            base.saturating_add(start),
        )?;
        out = format!("{}{}{}", &out[..start], edited, &out[end..]);
        let delta = isize::try_from(edited.len()).unwrap_or(isize::MAX)
            - isize::try_from(before.len()).unwrap_or(isize::MAX);
        if delta != 0 {
            regions = regions
                .iter()
                .map(|(from, to)| {
                    if *from >= end {
                        (shift(*from, delta), shift(*to, delta))
                    } else {
                        (*from, *to)
                    }
                })
                .collect();
        }
    }
    Ok(change(base, &out, &regions)?.unwrap_or(out))
}

/// `offset` moved by `delta`, saturating at zero.
fn shift(offset: usize, delta: isize) -> usize {
    usize::try_from(
        isize::try_from(offset)
            .unwrap_or(isize::MAX)
            .saturating_add(delta),
    )
    .unwrap_or(0)
}

/// `xml` with every top-level paragraph put through `change`, from the last to the first so an
/// earlier paragraph's byte positions stay valid.
pub(super) fn map_paragraphs(
    xml_text: &str,
    change: &mut ParagraphChange<'_>,
) -> Result<String, Failure> {
    let regions = field_regions(xml_text);
    let tops = walk_roots(xml_text)?;
    let mut pieces: Vec<String> = Vec::new();
    let mut end = xml_text.len();
    for (start, stop) in tops.into_iter().rev() {
        let element = &xml_text[start..stop];
        let edited = edit_paragraph(element, &clip_spans(&regions, start, stop), change, start)?;
        pieces.push(xml_text[stop..end].to_string());
        pieces.push(edited);
        end = start;
    }
    pieces.push(xml_text[..end].to_string());
    pieces.reverse();
    Ok(pieces.concat())
}

/// The paragraphs a container holds of its OWN — the ones that keep it valid. A paragraph of a
/// table nested in it is that table's cell's, not this container's.
///
/// The roots are taken without a depth refusal: this takes only a container's own top-level
/// paragraphs, each once, so its cost does not grow with the number of paragraphs open at once. The
/// cap belongs to the whole-part entry points, [`walk_roots`] and [`docx_paragraph_texts`].
fn own_paragraph_spans(container: &str) -> Vec<(usize, usize)> {
    let prefix = super::fragment_prefix(container);
    let tables: Vec<(usize, usize)> = complete_spans(&tag_spans(
        container,
        &super::prefixed_tag_pattern(&prefix, "tbl"),
    ))
    .map(|span| (span.start, span.end))
    .collect();
    roots(&tag_spans(
        container,
        &super::prefixed_tag_pattern(&prefix, "p"),
    ))
    .into_iter()
    .filter(|(start, end)| {
        !tables
            .iter()
            .any(|(outer_start, outer_end)| outer_start < start && end <= outer_end)
    })
    .collect()
}

/// Refuse a removal that would leave a container ECMA-376 requires a paragraph in with none of its
/// own.
///
/// # Errors
///
/// Every paragraph of a table cell or a text box holds `find`, so removing them all would empty it.
pub(super) fn require_paragraph_left(xml_text: &str, find: &str) -> Result<(), Failure> {
    let prefix = super::fragment_prefix(xml_text);
    let regions = field_regions(xml_text);
    for (local, name) in [("tc", "table cell"), ("txbxContent", "text box")] {
        let pattern = super::prefixed_tag_pattern(&prefix, local);
        let spans = tag_spans(xml_text, &pattern);
        for span in complete_spans(&spans) {
            let own = own_paragraph_spans(&xml_text[span.start..span.end]);
            if own.is_empty() {
                continue;
            }
            let every_one_goes = own.iter().all(|(start, end)| {
                let start = span.start.saturating_add(*start);
                let end = span.start.saturating_add(*end);
                addressed_text(&xml_text[start..end], &clip_spans(&regions, start, end))
                    .contains(find)
            });
            if every_one_goes {
                return Err(Failure::usage(vocabulary().marks.format(
                    "edit_docx_container_last",
                    &[("find", &quoted(find)), ("container", name)],
                )));
            }
        }
    }
    Ok(())
}

/// `element` with every paragraph — itself or a nested one — whose joined text holds `find`
/// removed, `None` when the whole element goes.
#[expect(
    clippy::too_many_arguments,
    reason = "the removal carries its scope and selection beside its fragment"
)]
pub(super) fn remove_paragraph(
    element: &str,
    excluded: &[(usize, usize)],
    find: &str,
    matched: &mut u64,
    note: &mut dyn FnMut(String, bool),
    listed: bool,
    base: usize,
    selected: Option<usize>,
) -> Result<Option<String>, Failure> {
    let children = child_paragraph_spans(element);
    let mut out = element.to_string();
    let mut regions = excluded.to_vec();
    for (start, end) in children.into_iter().rev() {
        let before = out[start..end].to_string();
        let removed = remove_paragraph(
            &before,
            &clip_spans(&regions, start, end),
            find,
            matched,
            note,
            listed,
            base.saturating_add(start),
            selected,
        )?;
        out = match &removed {
            None => format!("{}{}", &out[..start], &out[end..]),
            Some(removed) if removed != &before => {
                format!("{}{}{}", &out[..start], removed, &out[end..])
            }
            Some(_) => out,
        };
        let delta = isize::try_from(removed.as_ref().map_or(0, String::len)).unwrap_or(isize::MAX)
            - isize::try_from(before.len()).unwrap_or(isize::MAX);
        if delta != 0 {
            regions = regions
                .iter()
                .map(|(from, to)| {
                    if *from >= end {
                        (shift(*from, delta), shift(*to, delta))
                    } else {
                        (*from, *to)
                    }
                })
                .collect();
        }
    }
    let addressed = addressed_text(&out, &regions);
    if !addressed.contains(find) {
        return Ok(Some(out));
    }
    if selected.is_some_and(|start| start != base) {
        return Ok(Some(out));
    }
    if listed && super::contents::toc_listed(&out) {
        return Err(super::contents::refuse_listed_heading(find));
    }
    if let Some(own) = super::format::paragraph_properties(&out)
        && xml::first_local_element(&own, "sectPr").is_some()
    {
        return Err(Failure::usage(
            vocabulary()
                .marks
                .format("edit_docx_section_break", &[("find", &quoted(find))]),
        ));
    }
    if !elements_with_attribute(&out, "br", "type", "page").is_empty() {
        return Err(Failure::usage(
            vocabulary()
                .marks
                .format("edit_docx_page_break", &[("find", &quoted(find))]),
        ));
    }
    *matched = matched
        .saturating_add(u64::try_from(occurrences(&addressed, find).len()).unwrap_or(u64::MAX));
    // The whole element goes, so everything drawn inside it goes too — and the note is raised
    // here, where the paragraph really removed is known.
    super::marks::note_unnamed(element, &[(0, element.len())], note);
    Ok(None)
}

/// `xml` with the top-level paragraphs put through [`remove_paragraph`], from the last to the first.
pub(super) fn remove_paragraphs(
    xml_text: &str,
    find: &str,
    note: &mut dyn FnMut(String, bool),
    listed: bool,
    selected: Option<usize>,
) -> Result<(String, u64), Failure> {
    require_paragraph_left(xml_text, find)?;
    let regions = field_regions(xml_text);
    let tops = walk_roots(xml_text)?;
    let mut matched = 0u64;
    let mut pieces: Vec<String> = Vec::new();
    let mut end = xml_text.len();
    for (start, stop) in tops.into_iter().rev() {
        let element = &xml_text[start..stop];
        let removed = remove_paragraph(
            element,
            &clip_spans(&regions, start, stop),
            find,
            &mut matched,
            note,
            listed,
            start,
            selected,
        )?;
        pieces.push(xml_text[stop..end].to_string());
        if let Some(removed) = removed {
            pieces.push(removed);
        }
        end = start;
    }
    pieces.push(xml_text[..end].to_string());
    pieces.reverse();
    Ok((pieces.concat(), matched))
}
