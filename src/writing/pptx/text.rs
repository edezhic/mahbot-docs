//! The five slide-text operations and the text a slide addresses.
//!
//! A text operation addresses the joined text of the `<a:t>` runs inside one `<a:p>` paragraph and
//! never matches across paragraphs; every occurrence in every matching paragraph is rewritten. A
//! paragraph added or removed is addressed the same way, into the slide's own text bodies — the
//! `<p:txBody>` of its top-level `<p:sp>` shapes — or into one table cell's, which the edit names by
//! table, row and cell. Without a cell address the two differ: `add_paragraph` writes into the
//! slide's own bodies alone, while `remove_paragraph` matches every paragraph in the part, a table
//! cell's included, and blanks a cell whose every paragraph it removes. Only those two take a cell
//! address: the find-based ops — `replace_text`, `remove_text` and `format_text` — search every
//! paragraph on the slide, table cells included, so a cell address is refused rather than applied to
//! matches the caller did not scope. A cell a removal would empty keeps one empty paragraph, since a
//! table cannot hold a cell with none, while a shape's body with no paragraph is refused. A diagram's
//! text and a comment's text are never addressable: a find that falls in a diagram is named as the
//! diagram's, and one copied from a comment is not named at all.

use std::sync::{Arc, LazyLock};

use regex::Regex;
use serde_json::Value;

use super::super::text::{
    Markup, Run, Runs, Slot, break_reason, joined, locate_slot, occurrences, replace_occurrences,
    require_no_bridged_markup, splice, tag_spans, without_indent,
};
use super::super::{
    Editor, edit_text, hex_digits, in_span, interpolated, js_round, quoted, span_bounds,
    stringified,
};
use super::{ReadingText, addressed_slide, positive_index, related_part};
use crate::operation::Failure;
use crate::reading::ooxml::pptx_table::{Span, tables};
use crate::reading::output::slide_label;
use crate::vocabulary::{
    Marks, diagram_marks, ppt_marks, ppt_slide_labels, slide_alignments, slide_text_size_points,
    vocabulary,
};
use crate::writing::xml;

/// A `<a:p>` paragraph and an `<a:r>` run of a slide part. `<a:pPr>` and `<a:rPr>` are not
/// paragraph or run starts: the character after `a:p`/`a:r` is `P`, which the optional
/// whitespace-and-attributes group does not swallow.
pub(super) static SLIDE_PARAGRAPH: LazyLock<Arc<Regex>> = LazyLock::new(|| xml::tag_pattern("a:p"));
pub(super) static SLIDE_RUN: LazyLock<Arc<Regex>> = LazyLock::new(|| xml::tag_pattern("a:r"));
static SLIDE_PPR: LazyLock<Arc<Regex>> = LazyLock::new(|| xml::element_pattern("a:pPr"));
/// A paragraph's open tag, and the two shapes its own properties tag can take.
static SLIDE_P_OPEN: LazyLock<Arc<Regex>> = LazyLock::new(|| xml::pattern(xml::open_tag("a:p")));
static SLIDE_PPR_TAG: LazyLock<Arc<Regex>> =
    LazyLock::new(|| xml::pattern(xml::tag_shapes("a:pPr")));
static SLIDE_RUN_PROPERTIES: LazyLock<Arc<Regex>> = LazyLock::new(|| xml::element_pattern("a:rPr"));

/// A drawing field: its cached result is not slide text an edit addresses.
static SLIDE_FIELD: LazyLock<Arc<Regex>> = LazyLock::new(|| xml::tag_pattern("a:fld"));
/// The text element of a drawing part.
static SLIDE_TEXT: LazyLock<Arc<Regex>> = LazyLock::new(|| {
    xml::pattern(format!(
        "{}([\\s\\S]*?){}",
        xml::open_tag("a:t"),
        xml::close_tag("a:t")
    ))
});

/// The slide's shape tree and the object shapes its own text never lives in: a `<p:graphicFrame>`
/// carries a table or a chart, a `<p:grpSp>` holds other shapes.
pub(super) static SLIDE_SHAPE_TREE: LazyLock<Arc<Regex>> =
    LazyLock::new(|| xml::tag_pattern("p:spTree"));
pub(super) static SLIDE_SHAPE: LazyLock<Arc<Regex>> = LazyLock::new(|| xml::tag_pattern("p:sp"));
pub(super) static SLIDE_FRAME: LazyLock<Arc<Regex>> =
    LazyLock::new(|| xml::tag_pattern("p:graphicFrame"));
static SLIDE_GROUP: LazyLock<Arc<Regex>> = LazyLock::new(|| xml::tag_pattern("p:grpSp"));
/// A DrawingML table, which a text body's own paragraphs stop at.
static SLIDE_TABLE: LazyLock<Arc<Regex>> = LazyLock::new(|| xml::tag_pattern("a:tbl"));

/// A shape's `<p:txBody>`, with the body's own text and where its close tag begins.
static SLIDE_TX_BODY: LazyLock<Arc<Regex>> = LazyLock::new(|| {
    xml::pattern(format!(
        "{}([\\s\\S]*?)({})",
        xml::open_tag("p:txBody"),
        xml::close_tag("p:txBody")
    ))
});

/// The text bodies of a slide part — a shape's `<p:txBody>` and a table cell's `<a:txBody>`. A body
/// never nests inside another, so one sweep over the bodies and the paragraphs in order groups the
/// paragraphs by the body holding them.
static SLIDE_TEXT_BODIES: LazyLock<Arc<Regex>> = LazyLock::new(|| {
    xml::pattern(format!(
        "{}[\\s\\S]*?{}|{}[\\s\\S]*?{}",
        xml::open_tag("p:txBody"),
        xml::close_tag("p:txBody"),
        xml::open_tag("a:txBody"),
        xml::close_tag("a:txBody")
    ))
});

/// A `<p:txBody>` of a shape: where it sits in the part, and where its own close tag begins — the
/// place a paragraph added at its end goes.
#[derive(Clone, Copy, Debug)]
pub(super) struct TextBody {
    pub(super) start: usize,
    pub(super) end: usize,
    pub(super) close_at: usize,
}

/// One text body a slide part holds, and whether it is a table cell's rather than a shape's.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Body {
    start: usize,
    end: usize,
    /// Where the body's own close tag begins — the place an empty paragraph a removal left goes.
    close_at: usize,
    cell: bool,
}

/// The `[start, end]` spans of a part's `<a:p>` paragraphs, at any nesting — a table cell's
/// `p:txBody`, a group shape — in part order. An empty paragraph written self-closing still counts,
/// so "the last paragraph" is the last one a reader would see.
fn slide_paragraphs(xml_text: &str) -> Vec<(usize, usize)> {
    tag_spans(xml_text, &SLIDE_PARAGRAPH)
        .into_iter()
        .map(|span| (span.start, span.end))
        .collect()
}

/// The `[start, end]` spans of the paragraphs inside one text body, in part order. A table nested in
/// the body is a table of its own: the body's paragraphs stop at it, the rule the table model states.
fn body_paragraphs(xml_text: &str, body: Span) -> Vec<(usize, usize)> {
    let nested: Vec<(usize, usize)> = tag_spans(xml_text, &SLIDE_TABLE)
        .into_iter()
        .filter(|span| body.start < span.start && span.end < body.end)
        .map(|span| (span.start, span.end))
        .collect();
    slide_paragraphs(xml_text)
        .into_iter()
        .filter(|(start, end)| body.start < *start && *end < body.end)
        .filter(|(start, end)| !nested.iter().any(|(from, to)| *from < *start && *end < *to))
        .collect()
}

/// The slide's own top-level `<p:sp>` shapes, in part order: the shape tree's direct children that
/// are not inside a table's frame or a group. This is the set the slide's own text lives in.
pub(super) fn slide_shape_spans(xml_text: &str) -> Vec<(usize, usize)> {
    let Some(tree) = tag_spans(xml_text, &SLIDE_SHAPE_TREE)
        .into_iter()
        .find(|span| !span.self_closing)
    else {
        return Vec::new();
    };
    let excluded: Vec<(usize, usize)> = tag_spans(xml_text, &SLIDE_FRAME)
        .into_iter()
        .chain(tag_spans(xml_text, &SLIDE_GROUP))
        .map(|span| (span.start, span.end))
        .collect();
    tag_spans(xml_text, &SLIDE_SHAPE)
        .into_iter()
        .filter(|span| {
            !span.self_closing
                && span.depth == 1
                && tree.start < span.start
                && span.end < tree.end
                && !excluded
                    .iter()
                    .any(|(start, end)| *start < span.start && span.end < *end)
        })
        .map(|span| (span.start, span.end))
        .collect()
}

/// The `<p:txBody>` span of a shape, or `None` when it holds none (a self-closing `<p:txBody/>` has
/// nowhere for a paragraph to go).
pub(super) fn shape_text_body(
    xml_text: &str,
    shape_start: usize,
    shape_end: usize,
) -> Option<TextBody> {
    let slice = xml_text.get(shape_start..shape_end)?;
    let found = SLIDE_TX_BODY.captures(slice)?;
    let whole = found.get(0)?;
    let close = found.get(2)?;
    // Every offset is relative to the shape slice the match was read from.
    Some(TextBody {
        start: shape_start.saturating_add(whole.start()),
        end: shape_start.saturating_add(whole.end()),
        close_at: shape_start.saturating_add(close.start()),
    })
}

/// The slide's OWN text: the `<p:txBody>` bodies of its top-level `<p:sp>` shapes and the paragraphs
/// inside them. A table's cells, a chart's frame and a group shape's children are not the slide's
/// text, so a paragraph added here never lands in a frame the caller did not address. This is
/// deliberately narrower than [`slide_paragraphs`], which numbers every paragraph (tables included)
/// for the text ops that address the same text the reader shows.
fn slide_text_bodies(xml_text: &str) -> (Vec<TextBody>, Vec<(usize, usize)>) {
    let bodies: Vec<TextBody> = slide_shape_spans(xml_text)
        .into_iter()
        .filter_map(|(start, end)| shape_text_body(xml_text, start, end))
        .collect();
    let paragraphs = slide_paragraphs(xml_text)
        .into_iter()
        .filter(|(start, end)| {
            bodies
                .iter()
                .any(|body| body.start < *start && *end < body.end)
        })
        .collect();
    (bodies, paragraphs)
}

/// A run's `<a:rPr>` as the run wrote it, or `None` when it has none. DrawingML states no run
/// properties inside run properties, so the first element of the family in a run is the run's own.
fn slide_run_properties(run_xml: &str) -> Option<String> {
    SLIDE_RUN_PROPERTIES
        .find(run_xml)
        .map(|found| found.as_str().to_string())
}

/// A paragraph's runs and text slots, shaped like the Word edit's so the shared
/// [`replace_occurrences`] rewrites one. A slot is an `<a:t>` inside a run; a field's cached result
/// is not addressed, while the reader delivers it after the field's mark.
fn slide_runs(fragment: &str) -> Runs {
    let mut runs = Vec::new();
    let mut slots = Vec::new();
    for span in tag_spans(fragment, &SLIDE_RUN) {
        if span.self_closing {
            continue;
        }
        let run_xml = fragment.get(span.start..span.end).unwrap_or_default();
        let index = runs.len();
        runs.push(Run {
            start: span.start,
            end: span.end,
            rpr: slide_run_properties(run_xml),
        });
        for text in SLIDE_TEXT.captures_iter(run_xml) {
            let Some(whole) = text.get(0) else {
                continue;
            };
            let at = span.start.saturating_add(whole.start());
            let raw = text.get(1).map_or("", |found| found.as_str()).to_string();
            slots.push(Slot {
                start: at,
                end: at.saturating_add(whole.end().saturating_sub(whole.start())),
                unescaped: xml::holds_entity(&raw),
                raw,
                run: index,
            });
        }
    }
    Runs { runs, slots }
}

/// A paragraph's joined, unescaped run text — the text an edit addresses.
fn slide_paragraph_text(paragraph: &str) -> String {
    joined(&slide_runs(paragraph).slots)
}

/// `xml_text` with `change` applied to every paragraph in part order: `change` answers the
/// paragraph's replacement text, `None` to leave it alone, or `Some("")` to drop it. The paragraphs
/// are written from the last to the first so an earlier one's byte positions stay valid.
fn map_slide_paragraphs(
    xml_text: &str,
    change: &mut dyn FnMut(&str) -> Result<Option<String>, Failure>,
) -> Result<String, Failure> {
    let spans = slide_paragraphs(xml_text);
    let mut out = xml_text.to_string();
    for (start, end) in spans.into_iter().rev() {
        let element = xml_text.get(start..end).unwrap_or_default();
        let Some(edited) = change(element)? else {
            continue;
        };
        splice(&mut out, start, end, &edited);
    }
    Ok(out)
}

/// A part's text as a reading prints it: one line per paragraph, so a find copied across paragraphs
/// matches the part that holds it.
pub(super) fn paragraph_lines(xml_text: &str) -> String {
    slide_paragraphs(xml_text)
        .into_iter()
        .map(|(start, end)| slide_paragraph_text(xml_text.get(start..end).unwrap_or_default()))
        .collect::<Vec<String>>()
        .join("\n")
}

/// The labels the reader prints for a slide — its number, its notes, its comments, its layout and
/// master text, its tables, its fields and its drawing text — which are not the slide's own text,
/// each as the pattern that finds it in a pasted fragment. Word's table marks are the same
/// family-neutral marks a slide prints, so the table cell and merge labels are listed too.
fn slide_labels(slide: &str) -> Vec<Arc<Regex>> {
    let mut patterns = layout_labels(slide);
    // The lines and marks carrying a table's cells: their content is text, so only a slide's own
    // labels name them, never a find copied from a layout or master table.
    patterns.extend(
        ["block_table_row"]
            .into_iter()
            .filter_map(|key| template_regex(vocabulary().marks.get(key), true)),
    );
    patterns.extend(
        ["block_table_cell", "block_table_cell_marks"]
            .into_iter()
            .filter_map(|key| template_regex(vocabulary().marks.get(key), false)),
    );
    patterns
}

/// The reader labels a slide reading prints — its number, notes, comments, title, hidden-slide
/// mark, diagram and drawing marks, layout and master headers, and table labels that carry no
/// content. The table row and cell templates are left to `slide_labels`, so a find copied from a
/// layout or master table cell stays layout or master text.
fn layout_labels(slide: &str) -> Vec<Arc<Regex>> {
    let templates = ppt_slide_labels();
    let marks = ppt_marks();
    let diagrams = diagram_marks();
    let vocabulary = vocabulary();
    let mut patterns: Vec<Arc<Regex>> = [
        slide_label(&templates.slide, slide),
        slide_label(&templates.notes, slide),
        slide_label(&templates.comments, slide),
        marks.title.clone(),
        marks.hidden_slide.clone(),
        diagrams.diagram_text.clone(),
        diagrams.diagram_text_lost.clone(),
        marks.no_text.clone(),
        vocabulary.marks.get("pptx_layouts_header").to_owned(),
        vocabulary.marks.get("pptx_master_header").to_owned(),
        vocabulary.marks.get("pptx_master_shapes_hidden").to_owned(),
        vocabulary
            .marks
            .get("pptx_slide_number_from_layout")
            .to_owned(),
        vocabulary.marks.get("pptx_field_from_layout").to_owned(),
        vocabulary.marks.get("drawing_text").to_owned(),
        vocabulary.marks.get("field_empty").to_owned(),
    ]
    .iter()
    .map(|label| label_regex(label))
    .collect();
    // And a label naming ANOTHER slide's number, which is only ever at the start of one: a fragment
    // copied from a reading of slide 2 is not text slide 1 holds.
    patterns.extend(SLIDE_LABEL_PATTERNS.iter().cloned());
    // The layout and table lines, whose templates are read rather than hand-copied: a wording change
    // moves the label with it. The layout entry's `{position}. {name}` is left out: its name is
    // arbitrary, so any numbered line would read as a label.
    patterns.extend(
        [
            "pptx_layout_line",
            "pptx_layout_text_header",
            "block_table_summary",
        ]
        .into_iter()
        .filter_map(|key| template_regex(vocabulary.marks.get(key), true)),
    );
    // The labels printed inside a line: the merge marks and a field's mark.
    patterns.extend(
        ["table_cell_spans", "table_cell_part_of", "field"]
            .into_iter()
            .filter_map(|key| template_regex(vocabulary.marks.get(key), false)),
    );
    patterns
}

/// A fixed label as the pattern that finds it anywhere in a fragment.
fn label_regex(label: &str) -> Arc<Regex> {
    xml::pattern(regex::escape(label))
}

/// The reader's slide-label templates with any slide's number in them, so a label naming a number
/// other than the addressed slide's is recognised too.
static SLIDE_LABEL_PATTERNS: LazyLock<Vec<Arc<Regex>>> = LazyLock::new(|| {
    let labels = ppt_slide_labels();
    [&labels.slide, &labels.notes, &labels.comments]
        .into_iter()
        .map(|template| {
            xml::pattern(format!(
                "^{}",
                regex::escape(template).replace(&regex::escape("{n}"), "\\d+")
            ))
        })
        .collect()
});

/// A mark template as the pattern that finds a line the reader printed: its literal text, with a
/// numeric placeholder matched by a number and a text placeholder by a run of characters. Anchored
/// at the start of a line when the label is printed there, and matched anywhere for a label printed
/// inside one; a non-numeric placeholder followed by a closing bracket stops at it, so an inline
/// mark matches only itself rather than spanning the text between two marks; `None` for a template
/// with no literal text at all — such a pattern would match every fragment. A template the reader
/// prints indented is matched from the line's first non-blank character, so a fragment a caller
/// pasted with its indentation stripped is recognised too.
fn template_regex(template: &str, anchored: bool) -> Option<Arc<Regex>> {
    let template = template.trim_start();
    let mut pattern = if anchored {
        String::from("^[ \\t]*")
    } else {
        String::new()
    };
    let mut rest = template;
    let mut literal = false;
    while let Some(open) = rest.find('{') {
        let text = &rest[..open];
        pattern.push_str(&regex::escape(text));
        literal |= !text.is_empty();
        let Some(close) = rest[open..].find('}') else {
            break;
        };
        let name = &rest[open.saturating_add(1)..open.saturating_add(close)];
        let after = &rest[open.saturating_add(close).saturating_add(1)..];
        pattern.push_str(if is_numeric_placeholder(name) {
            "\\d+"
        } else if after.starts_with(']') {
            r"[^\]]*"
        } else {
            ".*"
        });
        rest = after;
    }
    pattern.push_str(&regex::escape(rest));
    literal |= !rest.is_empty();
    literal.then(|| xml::pattern(pattern))
}

/// Whether a template's placeholder holds a number the reading prints: a slide's own number, a
/// table's, a row's, a cell's, a merge coordinate or a layout's position. A placeholder holding a
/// counted noun (`2 rows`) is text, and is matched as one.
fn is_numeric_placeholder(name: &str) -> bool {
    matches!(name, "n" | "position" | "a" | "b" | "r" | "c")
}

/// The reader label `find` names, or `None` when it names none. The longest label that fits wins: a
/// find of the whole `(diagram text could not be read)` mark names that mark rather than the
/// shorter `(diagram text)` heading written inside it.
fn named_slide_label(find: &str, slide: &str) -> Option<String> {
    let mut candidates: Vec<String> = slide_labels(slide)
        .iter()
        .filter_map(|pattern| pattern.find(find).map(|found| found.as_str().to_string()))
        .collect();
    candidates.sort_by_key(|candidate| std::cmp::Reverse(candidate.len()));
    candidates.into_iter().next()
}

/// The reader label a find names inside delivered layout or master text, or `None` when no label
/// span of those lines covers it. A find copied as a substring of a label line is named as the
/// label rather than as the layout or master text itself.
fn layout_named_label(reading: &ReadingText, needle: &str, slide: &str) -> Option<String> {
    let patterns = layout_labels(slide);
    let mut candidates = Vec::new();
    for block in reading.layout_text() {
        for line in block.lines() {
            if !line.contains(needle) {
                continue;
            }
            for pattern in &patterns {
                for found in pattern.find_iter(line) {
                    if found.as_str().contains(needle) {
                        candidates.push(found.as_str().to_string());
                    }
                }
            }
        }
    }
    candidates.sort_by_key(|candidate| std::cmp::Reverse(candidate.len()));
    candidates.into_iter().next()
}

/// The wording one part's own text gives a miss: what a fragment is said not to be in, what it is
/// said to be instead of text, the op that addresses one paragraph at a time, and the slide the
/// labels are read for.
struct Miss {
    where_: String,
    not_text: String,
    what: String,
    slide: String,
}

/// The refusal a find that is not in the part states: the reason the part's own text gives, or the
/// plain "not there" sentence when it gives none.
fn miss_failure(marks: &Marks, miss: &Miss, xml_text: &str, find: &str) -> Failure {
    part_miss_reason(marks, miss, xml_text, find)
        .map_or_else(|| absent_failure(marks, miss, find), Failure::usage)
}

/// The plain "not there" refusal for a find neither the part nor any addressed alternative holds.
fn absent_failure(marks: &Marks, miss: &Miss, find: &str) -> Failure {
    Failure::usage(marks.format(
        "edit_pptx_find_absent",
        &[("find", &quoted(find)), ("where", &miss.where_)],
    ))
}

/// The reasons one part's own text gives for a miss, or `None` when none holds: a fragment reaching
/// from one paragraph into the next, a leading whitespace the reader printed rather than the file
/// holding it, a reader's label the part's own text does not spell, and a tab or a line break the
/// reading shows. Each is VERIFIED against the part's own text, so the sentence names a cause that
/// is true.
fn part_miss_reason(marks: &Marks, miss: &Miss, xml_text: &str, find: &str) -> Option<String> {
    let needle = without_indent(find);
    let lines = paragraph_lines(xml_text);
    // Only a fragment holding a newline can reach from one paragraph into the next: a newline sits
    // between the paragraphs of the join, never inside one.
    if needle.contains('\n') && lines.contains(&needle) {
        return Some(marks.format(
            "edit_pptx_find_across",
            &[
                ("find", &quoted(find)),
                ("where", &miss.where_),
                ("what", &miss.what),
            ],
        ));
    }
    if needle != find && !needle.is_empty() && lines.contains(&needle) {
        return Some(marks.format(
            "edit_pptx_find_indent",
            &[
                ("find", &quoted(find)),
                ("where", &miss.where_),
                ("trimmed", &quoted(&needle)),
            ],
        ));
    }
    // An equation's own text is not addressed text: the reading prints it as the equation it states,
    // and an edit rewrites runs, not markup.
    if crate::math::part_states(xml_text.as_bytes(), &needle) {
        return Some(marks.format(
            "edit_pptx_find_equation",
            &[("find", &quoted(find)), ("where", &miss.where_)],
        ));
    }
    if let Some(label) = named_slide_label(&needle, &miss.slide)
        && !lines.contains(&label)
    {
        return Some(marks.format(
            "edit_pptx_find_label",
            &[
                ("find", &quoted(find)),
                ("where", &miss.where_),
                ("label", &quoted(&label)),
                ("not_text", &miss.not_text),
            ],
        ));
    }
    if find
        .chars()
        .any(|character| matches!(character, '\t' | '\n' | '\r'))
    {
        return Some(marks.format(
            "edit_pptx_find_break",
            &[
                ("find", &quoted(find)),
                ("where", &miss.where_),
                ("reason", &break_reason(Markup::Drawing)),
            ],
        ));
    }
    None
}

/// The cached result text of every `<a:fld>` in `xml_text`, which an edit does not address.
fn field_result_text(xml_text: &str) -> String {
    let mut out = String::new();
    for span in tag_spans(xml_text, &SLIDE_FIELD) {
        let part = xml_text.get(span.start..span.end).unwrap_or_default();
        for captures in SLIDE_TEXT.captures_iter(part) {
            if let Some(body) = captures.get(1) {
                out.push_str(&xml::xml_unescape(body.as_str()));
            }
        }
        out.push('\n');
    }
    out
}

/// The refusal a slide text op states when its `find` is not on the slide: a diagram's text, a
/// slide's speaker notes, the fragment's own paragraph boundary, the indentation the reader printed
/// under a block, the reader's own labels, and a tab or a line break it holds are all things a
/// reading showed but no slide text op changes, so naming them is what the refusal says rather than
/// passing them off as text the slide does not have.
fn slide_find_refusal(
    editor: &Editor,
    xml_text: &str,
    part: &str,
    find: &str,
    slide: &str,
    reading: &ReadingText,
) -> Failure {
    let marks = &vocabulary().marks;
    let needle = without_indent(find);
    let shown = reading.shown(part);
    if shown.iter().any(|text| text.contains(&needle)) {
        return Failure::usage(marks.format(
            "edit_pptx_find_diagram",
            &[("find", &quoted(find)), ("slide", slide)],
        ));
    }
    // The notes are read under the reader's notes label and edited by the notes ops, so a find the
    // slide's own notes hold names them rather than passing it off as text the slide lacks.
    if let Some(text) = related_part(editor, part, "/notesSlide")
        .as_deref()
        .and_then(|notes| editor.peek(notes))
        && paragraph_lines(&text).contains(&needle)
    {
        return Failure::usage(marks.format(
            "edit_pptx_find_notes",
            &[("find", &quoted(find)), ("slide", slide)],
        ));
    }
    if field_result_text(xml_text).contains(&needle) {
        return Failure::usage(marks.format(
            "edit_find_unaddressed",
            &[
                ("find", &quoted(find)),
                ("story", &format!("slide {slide}")),
                ("what", marks.get("edit_find_field")),
            ],
        ));
    }
    let miss = Miss {
        where_: marks.format("edit_pptx_miss_where_slide", &[("slide", slide)]),
        not_text: marks.get("edit_pptx_miss_not_text_slide").to_string(),
        what: marks.get("edit_pptx_miss_what_slide").to_string(),
        slide: slide.to_string(),
    };
    if let Some(reason) = part_miss_reason(marks, &miss, xml_text, find) {
        return Failure::usage(reason);
    }
    if reading.layout_holds(&needle) {
        if let Some(label) = layout_named_label(reading, &needle, slide) {
            return Failure::usage(marks.format(
                "edit_pptx_find_label",
                &[
                    ("find", &quoted(find)),
                    ("where", &miss.where_),
                    ("label", &quoted(&label)),
                    ("not_text", &miss.not_text),
                ],
            ));
        }
        return Failure::usage(marks.format(
            "edit_find_unaddressed",
            &[
                ("find", &quoted(find)),
                ("story", &format!("slide {slide}")),
                ("what", marks.get("edit_find_layout")),
            ],
        ));
    }
    absent_failure(marks, &miss, find)
}

/// The refusal a notes edit that searched and found nothing states. Notes hold no diagram, so the
/// reasons are the ones every part gives, each verified against the notes part's own text.
fn missing_notes_find(find: &str, xml_text: &str, slide: &str) -> Failure {
    let marks = &vocabulary().marks;
    if field_result_text(xml_text).contains(&without_indent(find)) {
        return Failure::usage(marks.format(
            "edit_find_unaddressed",
            &[
                ("find", &quoted(find)),
                ("story", &format!("the speaker notes of slide {slide}")),
                ("what", marks.get("edit_find_field")),
            ],
        ));
    }
    let miss = Miss {
        where_: marks.format("edit_pptx_miss_where_notes", &[("slide", slide)]),
        not_text: marks.get("edit_pptx_miss_not_text_notes").to_string(),
        what: marks.get("edit_pptx_miss_what_notes").to_string(),
        slide: slide.to_string(),
    };
    miss_failure(marks, &miss, xml_text, find)
}

/// The pptx text ops over one part: every occurrence of `find` in a matching paragraph's joined
/// text is rewritten, the replacement taking the formatting of the run it starts in. `replacing` is
/// what tells a replace op from a remove one, and `missing` words the refusal a search that found
/// nothing states, handed the part's text as this edit found it.
fn edit_part_text(
    editor: &mut Editor,
    part: &str,
    edit: &Value,
    replacing: bool,
    missing: &dyn Fn(&Editor, &str, &str) -> Failure,
) -> Result<(), Failure> {
    let find = edit_text(edit.get("find"), "find")?;
    if find.is_empty() {
        return Err(Failure::usage(
            vocabulary().marks.get("edit_docx_find_empty").to_string(),
        ));
    }
    let replacement = if replacing {
        edit_text(edit.get("replace"), "replace")?
    } else {
        String::new()
    };
    let mut found = false;
    editor.part_edit_with(part, |xml_text, editor| {
        let out = map_slide_paragraphs(xml_text, &mut |paragraph| {
            let runs = slide_runs(paragraph);
            let offsets = occurrences(&joined(&runs.slots), &find);
            if offsets.is_empty() {
                return Ok(None);
            }
            found = true;
            // A rewrite must not bridge a tab or a line break the joined text skips over.
            require_no_bridged_markup(paragraph, &runs.slots, &offsets, &find, Markup::Drawing)?;
            Ok(Some(
                replace_occurrences(
                    paragraph,
                    &runs.runs,
                    &runs.slots,
                    &offsets,
                    &replacement,
                    &mut |message, loss| editor.note(message, loss),
                    Markup::Drawing,
                )
                .xml,
            ))
        })?;
        if !found {
            return Err(missing(editor, &find, xml_text));
        }
        Ok(out)
    })
}

/// `pptx_edit`'s `replace_text`/`remove_text` on a slide's own text: a fragment the slide does not
/// hold is refused with the reason the reader's labels and any diagram's text give it.
pub(super) fn edit_slide_text(
    editor: &mut Editor,
    edit: &Value,
    replacing: bool,
    reading: &ReadingText,
) -> Result<(), Failure> {
    let (_, part) = addressed_slide(editor, edit.get("slide"))?;
    refuse_cell_address(edit)?;
    let slide = interpolated(edit.get("slide"));
    edit_part_text(editor, &part, edit, replacing, &|editor, find, xml_text| {
        slide_find_refusal(editor, xml_text, &part, find, &slide, reading)
    })
}

/// The run markup a new paragraph takes: the anchor's own first-run properties, or a bare run when
/// there is no anchor to copy.
fn slide_run_xml(anchor: Option<&str>, text: &str) -> String {
    let rpr = anchor
        .and_then(|anchor| {
            slide_runs(anchor)
                .runs
                .first()
                .and_then(|run| run.rpr.clone())
        })
        .unwrap_or_default();
    format!(
        "<a:r>{rpr}{}</a:r>",
        Markup::Drawing.text_element(&xml::xml_escape(text))
    )
}

/// One `lvl="…"` attribute of a paragraph's properties.
static LEVEL: LazyLock<Arc<Regex>> = LazyLock::new(|| xml::pattern(r#"\blvl="[^"]*""#.to_string()));

/// The `<a:pPr>` a new paragraph takes: the anchor's own with `level` merged in, or a bare level
/// when there is no anchor.
fn slide_paragraph_properties(anchor: Option<&str>, level: Option<u64>) -> String {
    let properties = anchor
        .and_then(|anchor| SLIDE_PPR.find(anchor))
        .map(|found| found.as_str().to_string());
    let Some(level) = level else {
        return properties.unwrap_or_default();
    };
    let Some(properties) = properties else {
        return format!("<a:pPr lvl=\"{level}\"/>");
    };
    if LEVEL.is_match(&properties) {
        return LEVEL
            .replace(&properties, format!("lvl=\"{level}\"").as_str())
            .into_owned();
    }
    xml::pattern("<a:pPr".to_string())
        .replace(&properties, format!("<a:pPr lvl=\"{level}\"").as_str())
        .into_owned()
}

/// Whether an edit addresses a table cell, and the refusal a request that names only some of the
/// three numbers states: a cell is addressed by table, row and cell together. A `null` value counts
/// as absent, so a request that states the key and no number names no cell either.
fn cell_addressed(edit: &Value) -> Result<bool, Failure> {
    let keys = ["table", "row", "cell"];
    let given = keys
        .iter()
        .filter(|key| edit.get(**key).is_some_and(|value| !value.is_null()))
        .count();
    if given == 0 {
        Ok(false)
    } else if given == keys.len() {
        Ok(true)
    } else {
        Err(Failure::usage(
            vocabulary().marks.get("edit_pptx_cell_address").to_string(),
        ))
    }
}

/// The refusal a find-based text op gives a request that names a table cell: `replace_text`,
/// `remove_text` and `format_text` search every paragraph on the slide, a table cell's included, so
/// an address would be answered with matches the caller did not scope. A partial address gets the
/// same sentence, since these operations address no cell at all.
fn refuse_cell_address(edit: &Value) -> Result<(), Failure> {
    let names_cell = ["table", "row", "cell"]
        .iter()
        .any(|key| edit.get(*key).is_some_and(|value| !value.is_null()));
    if names_cell {
        return Err(Failure::usage(
            vocabulary().marks.get("edit_pptx_cell_op").to_string(),
        ));
    }
    Ok(())
}

/// The cell an edit addresses: the table's number on the slide, then a row and a cell of it, each
/// one-based as the reading numbers them, resolved to the cell that owns the merge — a merge is
/// addressed by the cell it starts in, so an address landing on a cell it absorbed names the owner.
/// A number that names nothing is refused with the count the table model gives: the row's stated
/// cells, since a slot the part states no cell for is not addressable. Answers the owning cell's
/// text body, the only part of the cell an edit writes into.
fn addressed_cell(xml_text: &str, edit: &Value, slide: &str) -> Result<Option<Span>, Failure> {
    let marks = &vocabulary().marks;
    // A number the request states as something else — a string, a fraction — names no cell, and
    // "no cell 1" of a table that has cell 1 would send the caller after the wrong number. A whole
    // number the table does not hold is refused below with the count it does hold.
    for key in ["table", "row", "cell"] {
        let value = edit.get(key).filter(|value| !value.is_null());
        if let Some(value) = value.filter(|value| !super::super::whole_number(value)) {
            return Err(Failure::usage(marks.format(
                "edit_pptx_not_whole",
                &[("key", key), ("value", &stringified(Some(value)))],
            )));
        }
    }
    let tables = tables(xml_text.as_bytes());
    let given = |key: &str| interpolated(edit.get(key));
    let Some(table) = positive_index(edit.get("table"))
        .and_then(|table| table.checked_sub(1))
        .and_then(|table| tables.get(table))
    else {
        return Err(Failure::usage(marks.format(
            "edit_pptx_no_table",
            &[
                ("table", &given("table")),
                ("slide", slide),
                ("count", &tables.len().to_string()),
            ],
        )));
    };
    let Some(row) = positive_index(edit.get("row")).filter(|row| *row <= table.rows) else {
        return Err(Failure::usage(marks.format(
            "edit_pptx_no_row",
            &[
                ("row", &given("row")),
                ("table", &given("table")),
                ("count", &table.rows.to_string()),
            ],
        )));
    };
    let stated = table
        .cells
        .iter()
        .filter(|cell| cell.row == row - 1)
        .count();
    let Some(cell) = positive_index(edit.get("cell"))
        .and_then(|cell| cell.checked_sub(1))
        .and_then(|column| table.cell(row - 1, column))
    else {
        return Err(Failure::usage(marks.format(
            "edit_pptx_no_cell",
            &[
                ("cell", &given("cell")),
                ("row", &given("row")),
                ("table", &given("table")),
                ("count", &stated.to_string()),
            ],
        )));
    };
    // A merge names a grid cell as its owner, so this resolves; a table model that said otherwise
    // would be a defect in the engine rather than a request it can refuse.
    let Some(owner) = table.cell(cell.owner.0, cell.owner.1) else {
        return Err(Failure::engine());
    };
    Ok(owner.body)
}

/// The refusal a cell the edit addressed but cannot write into states: the cell states no
/// `a:txBody`, or a self-closing one, so there is nowhere for a paragraph to go.
fn cell_no_body(edit: &Value) -> Failure {
    Failure::usage(vocabulary().marks.format(
        "edit_pptx_cell_no_body",
        &[
            ("table", &interpolated(edit.get("table"))),
            ("row", &interpolated(edit.get("row"))),
            ("cell", &interpolated(edit.get("cell"))),
        ],
    ))
}

/// `pptx_edit`'s `add_paragraph`: a new `<a:p>` after the first paragraph of the slide's OWN text
/// whose text holds `after`, or after its last one, carrying the anchor's own paragraph and run
/// properties so the new bullet keeps the deck's style. An `after` that names text only inside a
/// table is refused rather than placed silently, and a slide with no text body at all has nowhere
/// for one to go. A cell addressed by table, row and cell takes the paragraph at the end of its own
/// body instead, anchored on the cell's last paragraph — `after` names the slide's own text, so the
/// two are never given together.
#[expect(
    clippy::cast_precision_loss,
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    reason = "the level rule's bound and a whole, non-negative level are far below 2^53"
)]
pub(super) fn add_slide_paragraph(
    editor: &mut Editor,
    edit: &Value,
    reading: &ReadingText,
) -> Result<(), Failure> {
    let marks = &vocabulary().marks;
    let (_, part) = addressed_slide(editor, edit.get("slide"))?;
    let slide = interpolated(edit.get("slide"));
    let text = edit_text(edit.get("text"), "text")?;
    let level = match edit.get("level").filter(|value| !value.is_null()) {
        None => None,
        Some(value) => {
            let max = *crate::vocabulary::paragraph_level_max();
            let level = value
                .as_f64()
                .filter(|level| level.fract() == 0.0 && *level >= 0.0 && *level <= max as f64)
                .map(|level| level as u64);
            let Some(level) = level else {
                return Err(Failure::usage(marks.format(
                    "edit_docx_level",
                    &[
                        ("max", &max.to_string()),
                        ("value", &stringified(Some(value))),
                    ],
                )));
            };
            Some(level)
        }
    };
    let cell = cell_addressed(edit)?;
    if cell && edit.get("after").is_some_and(|after| !after.is_null()) {
        return Err(Failure::usage(
            marks.get("edit_pptx_cell_after").to_string(),
        ));
    }
    editor.part_edit_with(&part, |xml_text, editor| {
        if cell {
            return add_cell_paragraph(xml_text, edit, &text, level, &slide);
        }
        let (bodies, paragraphs) = slide_text_bodies(xml_text);
        let mut anchor = None;
        let at;
        if let Some(value) = edit.get("after").filter(|value| !value.is_null()) {
            let after = edit_text(Some(value), "after")?;
            if after.is_empty() {
                return Err(Failure::usage(
                    marks.get("edit_docx_after_empty").to_string(),
                ));
            }
            let found = paragraphs.iter().find(|(start, end)| {
                slide_paragraph_text(xml_text.get(*start..*end).unwrap_or_default())
                    .contains(&after)
            });
            if let Some((start, end)) = found {
                anchor = Some(xml_text.get(*start..*end).unwrap_or_default().to_string());
                at = *end;
            } else {
                // The text may still be on the slide inside a table. Say where it is rather than
                // writing into a shape the caller did not address.
                let frames: Vec<(usize, usize)> = tag_spans(xml_text, &SLIDE_FRAME)
                    .into_iter()
                    .map(|frame| (frame.start, frame.end))
                    .collect();
                let buried = slide_paragraphs(xml_text).into_iter().any(|(start, end)| {
                    frames.iter().any(|(from, to)| *from < start && end < *to)
                        && slide_paragraph_text(xml_text.get(start..end).unwrap_or_default())
                            .contains(&after)
                });
                if buried {
                    return Err(Failure::usage(marks.format(
                        "edit_pptx_after_table",
                        &[("find", &quoted(&after)), ("slide", &slide)],
                    )));
                }
                return Err(slide_find_refusal(
                    editor, xml_text, &part, &after, &slide, reading,
                ));
            }
        } else if let Some((start, end)) = paragraphs.last() {
            anchor = Some(xml_text.get(*start..*end).unwrap_or_default().to_string());
            at = *end;
        } else if let Some(body) = bodies.last() {
            at = body.close_at;
        } else {
            return Err(Failure::usage(
                marks.get("edit_pptx_no_text_body").to_string(),
            ));
        }
        let paragraph = format!(
            "<a:p>{}{}</a:p>",
            slide_paragraph_properties(anchor.as_deref(), level),
            slide_run_xml(anchor.as_deref(), &text)
        );
        Ok(format!("{}{paragraph}{}", &xml_text[..at], &xml_text[at..]))
    })
}

/// `add_paragraph` into an addressed table cell: one `<a:p>` just before the cell's `</a:txBody>`,
/// carrying the cell's last paragraph's own `<a:pPr>` and its first run's `<a:rPr>` as the anchor, so
/// the new paragraph keeps the style the cell already holds. A cell that holds no paragraph takes a
/// bare one with the run and the level.
fn add_cell_paragraph(
    xml_text: &str,
    edit: &Value,
    text: &str,
    level: Option<u64>,
    slide: &str,
) -> Result<String, Failure> {
    let Some(body) = addressed_cell(xml_text, edit, slide)? else {
        return Err(cell_no_body(edit));
    };
    let anchor = body_paragraphs(xml_text, body)
        .last()
        .and_then(|(start, end)| xml_text.get(*start..*end))
        .map(str::to_string);
    let at = body.close_at;
    let paragraph = format!(
        "<a:p>{}{}</a:p>",
        slide_paragraph_properties(anchor.as_deref(), level),
        slide_run_xml(anchor.as_deref(), text)
    );
    Ok(format!("{}{paragraph}{}", &xml_text[..at], &xml_text[at..]))
}

/// `pptx_edit`'s `remove_paragraph`: every paragraph whose joined text holds `find` is dropped
/// whole, so a fragment matching several paragraphs removes each of them. A removal that would
/// leave a shape's text body with no paragraph is refused, since that body would be one no reader
/// may hold; a table cell's text is blanked rather than removed, so a cell that loses every
/// paragraph keeps one empty one and the table never holds a cell the format cannot.
pub(super) fn remove_slide_paragraphs(
    editor: &mut Editor,
    edit: &Value,
    reading: &ReadingText,
) -> Result<(), Failure> {
    let marks = &vocabulary().marks;
    let (_, part) = addressed_slide(editor, edit.get("slide"))?;
    let slide = interpolated(edit.get("slide"));
    let find = edit_text(edit.get("find"), "find")?;
    if find.is_empty() {
        return Err(Failure::usage(
            marks.get("edit_docx_find_empty").to_string(),
        ));
    }
    let cell = cell_addressed(edit)?;
    editor.part_edit_with(&part, |xml_text, editor| {
        if cell {
            return remove_cell_paragraphs(xml_text, edit, &find, &slide);
        }
        let spans = slide_paragraphs(xml_text);
        let matched = matched_paragraphs(xml_text, &spans, &find);
        if matched.is_empty() {
            return Err(slide_find_refusal(
                editor, xml_text, &part, &find, &slide, reading,
            ));
        }
        // The paragraphs of each text body, so a body whose every paragraph goes is caught before
        // any of them is dropped. Both lists are in part order and neither kind nests, so the body
        // holding a paragraph is the first one that has not ended before it.
        let bodies: Vec<Body> = SLIDE_TEXT_BODIES
            .find_iter(xml_text)
            .map(|found| Body {
                start: found.start(),
                end: found.end(),
                close_at: found.start()
                    + found
                        .as_str()
                        .rfind("</")
                        .unwrap_or_else(|| found.as_str().len()),
                cell: found.as_str().starts_with("<a:"),
            })
            .collect();
        let emptied = emptied_bodies(&spans, &bodies, &matched, marks, &find)?;
        Ok(remove_paragraphs(xml_text, &matched, &emptied))
    })
}

/// The spans among `spans` whose joined text holds `find`, in part order.
fn matched_paragraphs(xml_text: &str, spans: &[(usize, usize)], find: &str) -> Vec<(usize, usize)> {
    spans
        .iter()
        .copied()
        .filter(|(start, end)| {
            slide_paragraph_text(xml_text.get(*start..*end).unwrap_or_default()).contains(find)
        })
        .collect()
}

/// The close tags of the cell bodies among `bodies` whose every paragraph is matched. A shape body
/// that would be left with no paragraph is refused, since it would be one no reader may hold.
fn emptied_bodies(
    spans: &[(usize, usize)],
    bodies: &[Body],
    matched: &[(usize, usize)],
    marks: &Marks,
    find: &str,
) -> Result<Vec<usize>, Failure> {
    let mut groups: Vec<(Option<Body>, Vec<usize>)> = Vec::new();
    let mut body = 0usize;
    for (start, _) in spans {
        while body < bodies.len() && bodies[body].end <= *start {
            body = body.saturating_add(1);
        }
        let holder = bodies.get(body).copied();
        match groups.last_mut() {
            Some((held, group)) if *held == holder => group.push(*start),
            _ => groups.push((holder, vec![*start])),
        }
    }
    let mut emptied = Vec::new();
    for (holder, group) in &groups {
        if let Some(body) = holder
            && group
                .iter()
                .all(|start| matched.iter().any(|(matched, _)| matched == start))
        {
            if body.cell {
                emptied.push(body.close_at);
            } else {
                return Err(Failure::usage(
                    marks.format("edit_pptx_remove_last", &[("find", &quoted(find))]),
                ));
            }
        }
    }
    Ok(emptied)
}

/// `xml_text` with every span in `matched` dropped and an empty paragraph written at each of
/// `emptied` — a body that loses all its paragraphs keeps one, so a shape or cell a reader may hold
/// never ends up with none. The edits are applied from the last to the first, so an earlier one's
/// offsets stay valid.
fn remove_paragraphs(xml_text: &str, matched: &[(usize, usize)], emptied: &[usize]) -> String {
    let mut edits: Vec<(usize, usize, &str)> = matched
        .iter()
        .map(|(start, end)| (*start, *end, ""))
        .chain(emptied.iter().map(|at| (*at, *at, "<a:p/>")))
        .collect();
    edits.sort_by_key(|(start, _, _)| *start);
    let mut out = xml_text.to_string();
    for (start, end, replacement) in edits.into_iter().rev() {
        splice(&mut out, start, end, replacement);
    }
    out
}

/// `remove_paragraph` from an addressed table cell: every paragraph of the cell whose joined text
/// holds `find` is dropped, and a cell that loses all of them keeps one empty paragraph. A find the
/// cell does not hold is refused with the cell's own address, since the reasons a slide's miss gives
/// name text the slide shows rather than text one cell lacks.
fn remove_cell_paragraphs(
    xml_text: &str,
    edit: &Value,
    find: &str,
    slide: &str,
) -> Result<String, Failure> {
    let Some(body) = addressed_cell(xml_text, edit, slide)? else {
        return Err(cell_no_body(edit));
    };
    let spans = body_paragraphs(xml_text, body);
    let matched = matched_paragraphs(xml_text, &spans, find);
    if matched.is_empty() {
        let where_ = vocabulary().marks.format(
            "edit_pptx_miss_where_cell",
            &[
                ("row", &interpolated(edit.get("row"))),
                ("cell", &interpolated(edit.get("cell"))),
                ("table", &interpolated(edit.get("table"))),
                ("slide", slide),
            ],
        );
        return Err(Failure::usage(vocabulary().marks.format(
            "edit_pptx_find_absent",
            &[("find", &quoted(find)), ("where", &where_)],
        )));
    }
    let bodies = [Body {
        start: body.start,
        end: body.end,
        close_at: body.close_at,
        cell: true,
    }];
    let emptied = emptied_bodies(&spans, &bodies, &matched, &vocabulary().marks, find)?;
    Ok(remove_paragraphs(xml_text, &matched, &emptied))
}

/// The formatting a `format_text` states, normalized to what the writer needs: `size` in
/// DrawingML's hundredths of a point, `color` as the rule's uppercase hex digits and `align` as the
/// `algn` value its word names.
#[derive(Default)]
struct SlideFormat {
    runs: bool,
    bold: Option<bool>,
    italic: Option<bool>,
    underline: Option<bool>,
    strike: Option<bool>,
    size: Option<String>,
    color: Option<String>,
    align: Option<String>,
}

/// The formatting a `format_text` states, refused when it names nothing a run or paragraph carries.
fn slide_format(edit: &Value) -> Result<SlideFormat, Failure> {
    let marks = &vocabulary().marks;
    let mut format = SlideFormat::default();
    // A `null` property counts as absent, so only a stated one is written.
    for (name, slot) in [
        ("bold", &mut format.bold),
        ("italic", &mut format.italic),
        ("underline", &mut format.underline),
        ("strike", &mut format.strike),
    ] {
        let Some(value) = edit.get(name).filter(|value| !value.is_null()) else {
            continue;
        };
        let Some(flag) = value.as_bool() else {
            return Err(Failure::usage(
                marks.format("edit_toggle_boolean", &[("toggle", name)]),
            ));
        };
        *slot = Some(flag);
        format.runs = true;
    }
    if let Some(value) = edit.get("size").filter(|value| !value.is_null()) {
        let span = slide_text_size_points();
        let size = value
            .as_f64()
            .filter(|size| in_span(*size, span))
            .ok_or_else(|| {
                Failure::usage(marks.format(
                    "edit_docx_points",
                    &[
                        ("key", "size"),
                        ("bounds", &span_bounds(span)),
                        ("value", &stringified(Some(value))),
                    ],
                ))
            })?;
        format.size = Some(format!("{}", js_round(size * 100.0)));
        format.runs = true;
    }
    if let Some(value) = edit.get("color").filter(|value| !value.is_null()) {
        format.color = Some(hex_digits(Some(value))?.to_uppercase());
        format.runs = true;
    }
    if let Some(value) = edit.get("align").filter(|value| !value.is_null()) {
        let alignments = slide_alignments();
        let named = value.as_str().and_then(|word| {
            alignments
                .iter()
                .find(|pair| pair[0] == word)
                .map(|pair| pair[1].clone())
        });
        let Some(align) = named else {
            let values: Vec<&str> = alignments.iter().map(|pair| pair[0].as_str()).collect();
            return Err(Failure::usage(marks.format(
                "edit_align_value",
                &[
                    ("values", &xml::listed(&values, "or")),
                    ("value", &stringified(Some(value))),
                ],
            )));
        };
        format.align = Some(align);
    }
    if !format.runs && format.align.is_none() {
        return Err(Failure::usage(
            marks.get("edit_pptx_format_no_property").to_string(),
        ));
    }
    Ok(format)
}

/// DrawingML's `CT_TextCharacterProperties` children in the sequence ECMA-376 requires: a
/// `<a:solidFill>` written after a later child is dropped by a reader, so a colour goes where the
/// sequence puts it.
const RUN_CHILD_ORDER: [&str; 22] = [
    "ln",
    "noFill",
    "solidFill",
    "gradFill",
    "blipFill",
    "pattFill",
    "grpFill",
    "effectLst",
    "effectDag",
    "highlight",
    "uLnTx",
    "uLn",
    "uFillTx",
    "uFill",
    "latin",
    "ea",
    "cs",
    "sym",
    "hlinkClick",
    "hlinkMouseOver",
    "rtl",
    "extLst",
];

/// The members of DrawingML's `EG_FillProperties`, which is a choice group: the six are exclusive,
/// so a run stating its own fill drops whichever one it had.
const RUN_FILL_CHILDREN: [&str; 6] = [
    "noFill",
    "solidFill",
    "gradFill",
    "blipFill",
    "pattFill",
    "grpFill",
];

/// One child of a run-properties body at its own level, with its name.
struct Child {
    start: usize,
    end: usize,
    name: String,
}

/// The children of a run-properties body at its own level: `<a:ln>` holds a `<a:solidFill>` of its
/// own — the outline's fill, not the run's — so the level a child sits at is what tells the two
/// apart.
fn top_level_children(body: &str) -> Vec<Child> {
    static OPEN: LazyLock<Arc<Regex>> = LazyLock::new(|| {
        xml::pattern(format!(
            "{}|{}",
            xml::open_tag("a:([A-Za-z0-9_]+)"),
            xml::self_closing_tag("a:([A-Za-z0-9_]+)")
        ))
    });
    let mut children = Vec::new();
    let mut cursor = 0usize;
    while let Some(found) = OPEN.captures(&body[cursor..]) {
        let Some(whole) = found.get(0) else {
            break;
        };
        let Some(name) = found.get(1).or_else(|| found.get(2)) else {
            break;
        };
        let start = cursor.saturating_add(whole.start());
        let mut end = cursor.saturating_add(whole.end());
        let name = name.as_str().to_string();
        if !whole.as_str().ends_with("/>") {
            // The close tag is spelled from the document's own element name, so it is compiled here
            // rather than through `xml::pattern`, whose cache holds only a format's own words. The
            // name is `[A-Za-z0-9_]+`, so the pattern always builds.
            let close = Regex::new(&xml::close_tag(&format!("a:{name}")))
                .expect("a close tag of an element name must build a pattern");
            let Some(found) = close.find(&body[end..]) else {
                cursor = end;
                continue;
            };
            end = end.saturating_add(found.end());
        }
        children.push(Child { start, end, name });
        cursor = end;
    }
    children
}

/// `body` with the run's own text fill replaced by `element`. The six members of DrawingML's
/// `EG_FillProperties` are a choice group, so whichever one the run had goes, and the replacement
/// is written where ECMA-376's child sequence puts it rather than after a child it must precede.
fn with_run_fill(body: &str, element: &str) -> String {
    let rank = |name: &str| {
        RUN_CHILD_ORDER
            .iter()
            .position(|child| *child == name)
            .unwrap_or(RUN_CHILD_ORDER.len())
    };
    let fill = rank("solidFill");
    let mut out = String::new();
    let mut cursor = 0usize;
    let mut written = false;
    for child in top_level_children(body) {
        out.push_str(&body[cursor..child.start]);
        cursor = child.end;
        if RUN_FILL_CHILDREN.contains(&child.name.as_str()) {
            continue;
        }
        if !written && rank(&child.name) > fill {
            out.push_str(element);
            written = true;
        }
        out.push_str(&body[child.start..child.end]);
    }
    out.push_str(&body[cursor..]);
    if written { out } else { out + element }
}

/// The run properties a format request writes for one run: `bold`, `italic`, `underline` and
/// `strike` are attributes of `<a:rPr>`, `size` replaces its `sz` attribute and `color` the run's
/// own solid fill. Everything the request does not name keeps the bytes it had, and a toggle set to
/// `false` writes the off value so it overrides what the run inherits.
fn formatted_slide_run_properties(run_xml: &str, format: &SlideFormat) -> Result<String, Failure> {
    let current = slide_run_properties(run_xml).unwrap_or_default();
    let (open, body) = if current.is_empty() {
        ("<a:rPr>".to_string(), String::new())
    } else {
        let parts = xml::element_parts(&current, "a:rPr").ok_or_else(Failure::engine)?;
        (parts.open, parts.body)
    };
    let mut tag = open;
    let mut body = body;
    for (name, value) in [
        ("b", format.bold.map(|flag| if flag { "1" } else { "0" })),
        ("i", format.italic.map(|flag| if flag { "1" } else { "0" })),
        (
            "u",
            format
                .underline
                .map(|flag| if flag { "sng" } else { "none" }),
        ),
        (
            "strike",
            format
                .strike
                .map(|flag| if flag { "sngStrike" } else { "noStrike" }),
        ),
    ] {
        if let Some(value) = value {
            tag = xml::set_xml_attribute(&tag, name, Some(value));
        }
    }
    if let Some(size) = &format.size {
        tag = xml::set_xml_attribute(&tag, "sz", Some(size));
    }
    if let Some(color) = &format.color {
        body = with_run_fill(
            &body,
            &format!("<a:solidFill><a:srgbClr val=\"{color}\"/></a:solidFill>"),
        );
    }
    Ok(if body.is_empty() {
        format!("{}/>", &tag[..tag.len().saturating_sub(1)])
    } else {
        format!("{tag}{body}</a:rPr>")
    })
}

/// `xml_text` with the run-level properties of `format` written on the runs the named fragments
/// cover. A run is the smallest unit DrawingML states run properties in, so a fragment covering
/// part of a run formats that whole run — which the note the caller raises says.
fn format_slide_runs(
    xml_text: &str,
    runs: &[Run],
    run_indices: &[usize],
    format: &SlideFormat,
) -> Result<String, Failure> {
    static OPEN_RUN: LazyLock<Arc<Regex>> = LazyLock::new(|| xml::pattern(xml::open_tag("a:r")));
    let mut pieces = Vec::new();
    let mut sorted = run_indices.to_vec();
    sorted.sort_unstable();
    for index in sorted {
        let Some(run) = runs.get(index) else {
            continue;
        };
        let run_xml = &xml_text[run.start..run.end];
        let open = OPEN_RUN
            .find(run_xml)
            .map_or_default(|found| found.as_str().to_string());
        let own = slide_run_properties(run_xml).unwrap_or_default();
        let at = (!own.is_empty()).then(|| run_xml.find(&own)).flatten();
        let next = formatted_slide_run_properties(run_xml, format)?;
        let piece = match at {
            Some(at) => format!(
                "{}{}{}",
                &run_xml[..at],
                next,
                &run_xml[at.saturating_add(own.len())..]
            ),
            None => format!("{open}{next}{}", &run_xml[open.len()..]),
        };
        pieces.push((run.start, run.end, piece));
    }
    pieces.sort_by_key(|piece| std::cmp::Reverse(piece.0));
    let mut out = xml_text.to_string();
    for (start, end, piece) in pieces {
        splice(&mut out, start, end, &piece);
    }
    Ok(out)
}

/// The paragraph with its alignment set. `<a:pPr>` is a paragraph's first child, so one is written
/// there when the paragraph has none; otherwise the attribute goes on the paragraph's own
/// `<a:pPr>` tag, never on its close.
fn align_slide_paragraph(element: &str, align: &str) -> String {
    let Some(open) = SLIDE_P_OPEN.find(element) else {
        return element.to_string();
    };
    let open = open.as_str().to_string();
    let Some(properties) = SLIDE_PPR.find(element) else {
        return format!("{open}<a:pPr algn=\"{align}\"/>{}", &element[open.len()..]);
    };
    let properties = properties.as_str().to_string();
    let Some(tag) = SLIDE_PPR_TAG.find(&properties) else {
        return element.to_string();
    };
    let tag = tag.as_str().to_string();
    let at = element.find(&properties).unwrap_or(0);
    format!(
        "{}{}{}{}",
        &element[..at],
        xml::set_xml_attribute(&tag, "algn", Some(align)),
        &properties[tag.len()..],
        &element[at.saturating_add(properties.len())..]
    )
}

/// `pptx_edit`'s `format_text`: the run properties of `edit` on the runs the named fragment covers,
/// and its alignment on the paragraph holding it. Two things the caller is owed a note about: run
/// properties live on the run, so a fragment covering part of one formats all of it, and `algn` is
/// a paragraph's, so it applies to the paragraph's whole text.
pub(super) fn format_slide_text(
    editor: &mut Editor,
    edit: &Value,
    reading: &ReadingText,
) -> Result<(), Failure> {
    let marks = &vocabulary().marks;
    let (_, part) = addressed_slide(editor, edit.get("slide"))?;
    refuse_cell_address(edit)?;
    let slide = interpolated(edit.get("slide"));
    let find = edit_text(edit.get("find"), "find")?;
    if find.is_empty() {
        return Err(Failure::usage(
            marks.get("edit_docx_find_empty").to_string(),
        ));
    }
    let format = slide_format(edit)?;
    editor.part_edit_with(&part, |xml_text, editor| {
        let mut found = false;
        let out = map_slide_paragraphs(xml_text, &mut |paragraph| {
            let runs = slide_runs(paragraph);
            let text = joined(&runs.slots);
            let offsets = occurrences(&text, &find);
            if offsets.is_empty() {
                return Ok(None);
            }
            found = true;
            // The code points the fragments cover, so a run or paragraph the request reaches
            // beyond them can be reported.
            let mut covered = vec![false; text.chars().count()];
            for (start, end) in &offsets {
                for at in *start..*end {
                    if let Some(point) = covered.get_mut(at) {
                        *point = true;
                    }
                }
            }
            let mut ranges = Vec::with_capacity(runs.slots.len());
            let mut walked = 0usize;
            for slot in &runs.slots {
                let length = slot.chars();
                ranges.push((walked, walked.saturating_add(length)));
                walked = walked.saturating_add(length);
            }
            let mut run_indices = Vec::new();
            for (start, end) in &offsets {
                let (first, _) = locate_slot(&runs.slots, *start, false);
                let (last, _) = locate_slot(&runs.slots, *end, true);
                for index in first..=last {
                    if let Some(slot) = runs.slots.get(index) {
                        run_indices.push(slot.run);
                    }
                }
            }
            run_indices.sort_unstable();
            run_indices.dedup();
            // A run the fragments only partly cover: its properties are the run's, so the whole of
            // it is formatted.
            let partial = runs.slots.iter().enumerate().any(|(index, slot)| {
                run_indices.contains(&slot.run)
                    && ranges.get(index).is_some_and(|(start, end)| {
                        (*start..*end).any(|point| !covered.get(point).copied().unwrap_or(true))
                    })
            });
            if format.runs && partial {
                editor.note(marks.get("note_pptx_partial_run").to_string(), false);
            }
            let mut element = paragraph.to_string();
            if format.runs {
                element = format_slide_runs(&element, &runs.runs, &run_indices, &format)?;
            }
            if let Some(align) = &format.align {
                if !covered.iter().all(|point| *point) {
                    editor.note(marks.get("note_pptx_paragraph_align").to_string(), false);
                }
                element = align_slide_paragraph(&element, align);
            }
            Ok(Some(element))
        })?;
        if !found {
            return Err(slide_find_refusal(
                editor, xml_text, &part, &find, &slide, reading,
            ));
        }
        Ok(out)
    })
}

/// `pptx_edit`'s `replace_notes`/`remove_notes`: the notes are plain text, so a fragment is matched
/// in one notes paragraph's joined run text exactly as it is on a slide. A slide that holds no
/// notes part at all has nothing to search, and that is said rather than reported as text that is
/// not there.
pub(super) fn edit_slide_notes(
    editor: &mut Editor,
    edit: &Value,
    replacing: bool,
) -> Result<(), Failure> {
    let (_, part) = addressed_slide(editor, edit.get("slide"))?;
    let notes = related_part(editor, &part, "/notesSlide").filter(|notes| editor.holds(notes));
    let Some(notes) = notes else {
        return Err(Failure::usage(vocabulary().marks.format(
            "edit_pptx_no_notes",
            &[
                ("slide", &interpolated(edit.get("slide"))),
                (
                    "action",
                    if replacing {
                        "replace text in"
                    } else {
                        "remove text from"
                    },
                ),
            ],
        )));
    };
    let slide = interpolated(edit.get("slide"));
    edit_part_text(editor, &notes, edit, replacing, &|_, find, xml_text| {
        missing_notes_find(find, xml_text, &slide)
    })
}

/// A run of speaker notes carrying `text`; notes are plain text, so the run states nothing but the
/// language a reader draws it in.
pub(super) fn notes_paragraph(text: &str) -> String {
    format!(
        "<a:p><a:r><a:rPr lang=\"{}\" dirty=\"0\"/>{}</a:r></a:p>",
        super::SLIDE_LANG,
        Markup::Drawing.text_element(&xml::xml_escape(text))
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    use serde_json::json;

    const SLIDE: &str = concat!(
        r#"<p:sld xmlns:p="http://schemas.openxmlformats.org/presentationml/2006/main" xmlns:a="http://schemas.openxmlformats.org/drawingml/2006/main"><p:cSld><p:spTree>"#,
        r#"<p:sp><p:nvSpPr><p:cNvPr id="2" name="Title"/><p:cNvSpPr/><p:nvPr/></p:nvSpPr>"#,
        r#"<p:spPr/><p:txBody><a:bodyPr/><a:lstStyle/>"#,
        r#"<a:p><a:r><a:rPr lang="en-US"/><a:t>First</a:t></a:r></a:p>"#,
        r#"</p:txBody></p:sp>"#,
        r#"<p:graphicFrame><a:graphic><a:graphicData uri="table">"#,
        r#"<a:tbl xmlns:a="http://schemas.openxmlformats.org/drawingml/2006/main"><a:tr><a:tc><a:txBody><a:bodyPr/><a:p><a:r><a:t>Cell</a:t></a:r></a:p></a:txBody></a:tc></a:tr></a:tbl>"#,
        r#"</a:graphicData></a:graphic></p:graphicFrame>"#,
        r#"</p:spTree></p:cSld></p:sld>"#,
    );

    #[test]
    fn a_slide_s_own_text_is_its_shapes_and_a_table_cell_is_not() {
        let (bodies, paragraphs) = slide_text_bodies(SLIDE);
        assert_eq!(bodies.len(), 1);
        assert_eq!(paragraphs.len(), 1);
        assert_eq!(slide_paragraphs(SLIDE).len(), 2, "the cell's counts too");
        assert_eq!(slide_paragraph_text(SLIDE), "FirstCell");
    }

    #[test]
    fn a_part_whose_paragraphs_nest_is_cut_where_pptxgenjs_cuts_it() {
        // DrawingML paragraphs do not nest. A malformed part that does is written from the last
        // paragraph to the first, so the outer one's rewrite moves the inner one's range: the splice
        // clamps to the bytes it has, and these are the bytes it writes.
        let nested = concat!(
            r#"<a:p><a:r><a:t>Outer</a:t></a:r>"#,
            r#"<a:p><a:r><a:t>Inner</a:t></a:r></a:p></a:p>"#,
        );
        let out = map_slide_paragraphs(nested, &mut |paragraph| {
            Ok(Some(paragraph.replace("Outer", "A longer replacement")))
        })
        .expect("the walk does not refuse");
        assert_eq!(
            out,
            concat!(
                r#"<a:p><a:r><a:t>A longer replacem"#,
                r#"<a:p><a:r><a:t>Inner</a:t></a:r></a:p>"#,
                r#":t></a:r></a:p></a:p>"#,
            )
        );
    }

    #[test]
    fn a_part_whose_runs_nest_is_rewritten_where_pptxgenjs_rewrites_it() {
        // DrawingML runs do not nest. A malformed part that does gives the walk two slots at one
        // offset, so the second rewrite's range ends past what the first left; the splice writes
        // nothing after it, and these are the bytes it writes.
        let text = "Nested runs do not nest";
        let shape = format!(r"<a:p><a:r><a:r><a:t>{text}</a:t></a:r></a:r></a:p>");
        let runs = slide_runs(&shape);
        let whole = joined(&runs.slots);
        let offsets = occurrences(&whole, &whole);
        let out = replace_occurrences(
            &shape,
            &runs.runs,
            &runs.slots,
            &offsets,
            "",
            &mut |_, _| {},
            Markup::Drawing,
        )
        .xml;
        assert_eq!(out, "<a:p><a:r><a:r><a:t></a:t>");
    }

    /// A slide whose only table is one row of two grid columns: `R1C1` spans both and `R1C2` is the
    /// cell it absorbed.
    const MERGED: &str = concat!(
        r#"<p:sld xmlns:p="http://schemas.openxmlformats.org/presentationml/2006/main" xmlns:a="http://schemas.openxmlformats.org/drawingml/2006/main"><p:cSld><p:spTree>"#,
        r#"<p:graphicFrame><a:graphic><a:graphicData uri="table">"#,
        r#"<a:tbl xmlns:a="http://schemas.openxmlformats.org/drawingml/2006/main"><a:tblGrid><a:gridCol w="1"/><a:gridCol w="1"/></a:tblGrid><a:tr h="1">"#,
        r#"<a:tc gridSpan="2"><a:txBody><a:bodyPr/>"#,
        r#"<a:p><a:r><a:rPr lang="en-US"/><a:t>Merged</a:t></a:r></a:p></a:txBody></a:tc>"#,
        r#"<a:tc hMerge="1"><a:txBody><a:bodyPr/>"#,
        r#"<a:p><a:r><a:t>Gone</a:t></a:r></a:p></a:txBody></a:tc>"#,
        r#"</a:tr></a:tbl>"#,
        r#"</a:graphicData></a:graphic></p:graphicFrame>"#,
        r#"</p:spTree></p:cSld></p:sld>"#,
    );

    /// A slide whose only table cell states a self-closing `a:txBody` — a body with nowhere for a
    /// paragraph to go.
    const NO_BODY: &str = concat!(
        r#"<p:sld xmlns:p="http://schemas.openxmlformats.org/presentationml/2006/main" xmlns:a="http://schemas.openxmlformats.org/drawingml/2006/main"><p:cSld><p:spTree><p:graphicFrame><a:graphic><a:graphicData uri="table">"#,
        r#"<a:tbl xmlns:a="http://schemas.openxmlformats.org/drawingml/2006/main"><a:tblGrid><a:gridCol w="1"/></a:tblGrid><a:tr h="1">"#,
        r#"<a:tc><a:txBody/></a:tc>"#,
        r#"</a:tr></a:tbl></a:graphicData></a:graphic></p:graphicFrame></p:spTree></p:cSld></p:sld>"#,
    );

    #[test]
    fn a_reader_label_is_read_from_the_vocabulary_s_own_template() {
        // A table's row line and its summary are the reader's labels, recognised by the mark that
        // prints them, so a wording change moves the label with it. The miss path hands the label
        // finder the fragment with its indentation stripped, which a template's own leading
        // whitespace must not defeat. A slide's own text that merely mentions a table is no label.
        let row = without_indent("  R2: A2 B2");
        assert_eq!(named_slide_label(&row, "1").as_deref(), Some(row.as_str()));
        let summary = without_indent("Table 1: 2 rows, 3 columns");
        assert_eq!(
            named_slide_label(&summary, "1").as_deref(),
            Some(summary.as_str())
        );
        assert_eq!(named_slide_label("the table of contents", "1"), None);
    }

    #[test]
    fn a_merged_cell_is_addressed_by_the_cell_that_owns_the_merge() {
        let edit = json!({ "table": 1, "row": 1, "cell": 2 });
        let body = addressed_cell(MERGED, &edit, "1")
            .expect("the cell is there")
            .expect("the owner states a text body");
        assert!(
            MERGED[body.start..body.end].contains("Merged"),
            "the address lands on the cell the merge absorbed, so it names the merge's owner"
        );
        let out = add_cell_paragraph(MERGED, &edit, "More", None, "1").expect("the cell takes it");
        assert_eq!(out.matches("More").count(), 1, "{out}");
        assert_eq!(
            out,
            MERGED.replace(
                r"<a:t>Merged</a:t></a:r></a:p></a:txBody>",
                concat!(
                    r#"<a:t>Merged</a:t></a:r></a:p>"#,
                    r#"<a:p><a:r><a:rPr lang="en-US"/><a:t>More</a:t></a:r></a:p></a:txBody>"#,
                ),
            ),
            "the paragraph lands in the cell that owns the merge, and nowhere else"
        );
    }

    #[test]
    fn a_cell_stating_no_text_body_has_nowhere_for_a_paragraph_to_go() {
        let edit = json!({ "table": 1, "row": 1, "cell": 1 });
        let failure = add_cell_paragraph(NO_BODY, &edit, "X", None, "1").expect_err("a refusal");
        assert!(failure.is_usage(), "{failure:?}");
        assert_eq!(
            failure.reason,
            "the cell in row 1, cell 1 of table 1 has no text body to write into"
        );
        // A removal answers the same sentence, rather than reporting text the cell cannot hold.
        let failure = remove_cell_paragraphs(NO_BODY, &edit, "X", "1").expect_err("a refusal");
        assert_eq!(
            failure.reason,
            "the cell in row 1, cell 1 of table 1 has no text body to write into"
        );
    }
}
