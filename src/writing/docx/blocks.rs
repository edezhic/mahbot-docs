//! The blocks a Word edit adds — a paragraph, a picture and a table — and the body and page they
//! are placed against.
//!
//! All three are placed the same way: after the first of the document's own paragraphs whose text
//! holds the anchor the request names, a paragraph inside a table cell addressing the whole table
//! rather than a place inside it, and a fragment the body does not hold refused rather than appended
//! at the end.

use std::collections::HashSet;

use serde_json::Value;

use super::super::Editor;
use super::super::image;
use super::super::opc;
use super::super::package::CONTENT_TYPES;
use super::super::{edit_text, js_number, js_round, quoted, table_cell};
use super::DOCX_MEDIA_PREFIX;
use super::Dialect;
use super::create::{Row, table_xml};
use super::find::docx_find_refusal;
use super::text;
use crate::operation::Failure;
use crate::package::family::REL_IMAGE;
use crate::vocabulary::dimension_points;
use crate::vocabulary::table_columns_max;
use crate::vocabulary::vocabulary;
use crate::writing::xml;

/// The page a document stating none of its own is read at, in twips: the one `create` lays down.
pub(super) const CREATED_WIDTH: f64 = 11_906.0;
pub(super) const CREATED_HEIGHT: f64 = 16_838.0;
/// One inch in twips, the margin a created page states on every side.
pub(super) const TWIPS_PER_INCH: f64 = 1440.0;
/// The twips one 96-dpi pixel is: 96 px = 1 in.
pub(super) const TWIPS_PER_PIXEL: f64 = TWIPS_PER_INCH / 96.0;

/// The body's own content: where it ends, and the span of its own section properties.
struct BodyLayout {
    end: usize,
    section: Option<(usize, usize)>,
}

/// The `<w:body>` part of `xml`: the end of its content and the span of its OWN section properties
/// — the last `<w:sectPr>` outside every paragraph. A fragment that is not a body — a header or
/// footer part, a note definition, a table cell — is its own root element.
fn body_layout(xml_text: &str) -> Option<BodyLayout> {
    let (open_end, close_at) = if let Some(found) =
        xml::local_element_pattern("body").find(xml_text)
        && !found.as_str().starts_with("</")
    {
        let start = found.start();
        let edges = xml::element_edges_local(&xml_text[start..], "body")?;
        if edges.self_closing {
            return None;
        }
        (
            start.saturating_add(edges.body_start),
            edges
                .close
                .map_or(xml_text.len(), |close| start.saturating_add(close)),
        )
    } else {
        let root = xml::root_element(xml_text)?;
        let local = xml::local_of(root.name);
        let story_root = crate::vocabulary::story_kinds().iter().any(|rule| {
            rule.word != crate::vocabulary::StoryKind::Body
                && (rule.part == local || rule.word.definition_tag() == Some(local))
        });
        if root.edges.self_closing || !(story_root || local == "tc") {
            return None;
        }
        let close = root.edges.close?;
        if close < root.edges.body_start {
            return None;
        }
        (root.edges.body_start, close)
    };
    let content = &xml_text[open_end..close_at];
    let paragraphs = text::docx_paragraphs(content);
    let inside_paragraph = |at: usize| {
        paragraphs
            .iter()
            .any(|(start, end)| at >= *start && at < *end)
    };
    let section = text::tag_spans(content, &xml::local_tag_pattern("sectPr"))
        .into_iter()
        .filter(|span| span.depth == 1)
        .rev()
        .find(|span| !inside_paragraph(span.start))
        .map(|span| {
            (
                open_end.saturating_add(span.start),
                open_end.saturating_add(span.end),
            )
        });
    Some(BodyLayout {
        end: close_at,
        section,
    })
}

/// The `<w:body>` position a paragraph added "at the end" goes to.
///
/// # Errors
///
/// The document has no body.
pub(super) fn body_end(xml_text: &str, miss: &str) -> Result<usize, Failure> {
    let Some(body) = body_layout(xml_text) else {
        return Err(Failure::usage(
            vocabulary()
                .marks
                .format("edit_docx_no_body", &[("story", miss)]),
        ));
    };
    Ok(body.section.map_or(body.end, |(start, _)| start))
}

/// The paragraph a block is placed after, with the body position it goes to.
pub(super) struct Anchor {
    pub(super) span: (usize, usize),
    pub(super) at: usize,
    pub(super) in_table: bool,
}

/// The paragraph a block added after `after` anchors on.
pub(super) fn docx_anchor_in(
    xml_text: &str,
    edit: &Value,
    miss: &str,
    word: &str,
) -> Result<Anchor, Failure> {
    let op = edit.get("op").and_then(Value::as_str).unwrap_or_default();
    let after = edit_text(edit.get("after"), "after")?;
    anchor_after(xml_text, &after, op, miss, word)
}

/// The paragraph a block added after `after` anchors on, with the operation and scope a refusal
/// names.
pub(super) fn anchor_after(
    xml_text: &str,
    after: &str,
    op: &str,
    miss: &str,
    word: &str,
) -> Result<Anchor, Failure> {
    let marks = &vocabulary().marks;
    if after.is_empty() {
        return Err(Failure::usage(
            marks.get("edit_docx_after_empty").to_string(),
        ));
    }
    if body_layout(xml_text).is_none() {
        return Err(Failure::usage(marks.format(
            "edit_docx_no_body_anchor",
            &[("op", op), ("story", miss)],
        )));
    }
    let paragraphs = text::docx_paragraph_texts(xml_text)?;
    let Some(span) = paragraphs
        .iter()
        .find(|paragraph| paragraph.own && paragraph.text.contains(after))
    else {
        // The fragment may still be text this document holds and the text ops can edit — a text
        // box's own paragraph — so the refusal says where it is.
        if paragraphs
            .iter()
            .any(|paragraph| paragraph.text.contains(after))
        {
            return Err(Failure::usage(marks.format(
                "edit_docx_anchor_text_box",
                &[("after", &quoted(after)), ("op", op)],
            )));
        }
        return Err(Failure::usage(docx_find_refusal(
            xml_text, after, true, miss, word,
        )?));
    };
    let prefix = super::fragment_prefix(xml_text);
    let spans = text::tag_spans(xml_text, &super::prefixed_tag_pattern(&prefix, "tbl"));
    let table = text::complete_spans(&spans).find(|candidate| {
        candidate.depth == 1 && candidate.start < span.start && span.end <= candidate.end
    });
    Ok(Anchor {
        span: (span.start, span.end),
        at: table.map_or(span.end, |table| table.end),
        in_table: table.is_some(),
    })
}

/// `xml` with a paragraph holding `text` added: after the first paragraph whose text holds `after`,
/// or at the end of the body.
///
/// # Errors
///
/// The anchor names nothing, or the body is missing.
pub(super) fn add_paragraph(
    editor: &mut Editor,
    xml_text: &str,
    part_text: &str,
    edit: &Value,
    listed: bool,
    miss: &str,
) -> Result<String, Failure> {
    let text = edit_text(edit.get("text"), "text")?;
    let prefix = super::fragment_word_prefix(part_text, xml_text, Dialect::of(part_text));
    if edit.get("after").is_none_or(Value::is_null) {
        let at = body_end(xml_text, miss)?;
        return Ok(format!(
            "{}{}{}",
            &xml_text[..at],
            added_paragraph(&prefix, None, None, &text),
            &xml_text[at..]
        ));
    }
    let anchor = docx_anchor_in(xml_text, edit, miss, &prefix)?;
    let anchor_xml = &xml_text[anchor.span.0..anchor.span.1];
    // A paragraph added after a heading takes the heading's style, so it becomes one of its own —
    // which a table of contents written with this document does not list.
    if listed && super::contents::toc_listed(anchor_xml) {
        editor.note(
            vocabulary()
                .marks
                .get("note_docx_added_heading")
                .to_string(),
            false,
        );
    }
    let inherited = inherited_paragraph(&prefix, anchor_xml, &text, &mut |message, loss| {
        editor.note(message, loss);
    });
    Ok(format!(
        "{}{inherited}{}",
        &xml_text[..anchor.span.1],
        &xml_text[anchor.span.1..]
    ))
}

/// A `<w:p>` holding one run and `text`.
fn added_paragraph(prefix: &str, p_pr: Option<&str>, r_pr: Option<&str>, text: &str) -> String {
    format!(
        "<{prefix}p>{}{}<{prefix}t xml:space=\"preserve\">{}</{prefix}t></{prefix}r></{prefix}p>",
        p_pr.unwrap_or_default(),
        r_pr.map_or_else(
            || format!("<{prefix}r>"),
            |r_pr| format!("<{prefix}r>{r_pr}")
        ),
        xml::xml_escape(text)
    )
}

/// A copied property body with the markers that must not be fabricated in new content taken out.
fn without_tracked_markers(xml_text: &str) -> String {
    super::marks::TRACKED_MARKERS
        .iter()
        .fold(xml_text.to_string(), |kept, name| {
            xml::local_element_pattern(name)
                .replace_all(&kept, "")
                .into_owned()
        })
}

/// The paragraph `add_paragraph` inserts after `anchor`.
fn inherited_paragraph(
    prefix: &str,
    anchor: &str,
    text: &str,
    note: &mut dyn FnMut(String, bool),
) -> String {
    let p_pr = super::format::paragraph_properties(anchor);
    let mut inherited: Option<String> = None;
    if let Some(p_pr) = &p_pr {
        if xml::local_element_pattern("sectPr").is_match(p_pr) {
            note(
                vocabulary()
                    .marks
                    .get("note_docx_added_section")
                    .to_string(),
                true,
            );
        }
        let kept =
            without_tracked_markers(&xml::local_element_pattern("sectPr").replace_all(p_pr, ""));
        if element_body(&kept, "pPr").is_some_and(|body| !body.trim().is_empty()) {
            inherited = Some(kept);
        }
    }
    let runs = text::docx_runs(anchor, &[]);
    let stripped = runs
        .runs
        .first()
        .and_then(|run| run.rpr.as_deref())
        .map(without_tracked_markers);
    let r_pr = stripped.filter(|stripped| {
        element_body(stripped, "rPr").is_some_and(|body| !body.trim().is_empty())
    });
    added_paragraph(prefix, inherited.as_deref(), r_pr.as_deref(), text)
}

/// The body text of `element` named `name`, or `None` when it does not start with such a tag.
fn element_body<'a>(element: &'a str, name: &str) -> Option<&'a str> {
    let edges = xml::element_edges_local(element, name)?;
    if edges.self_closing {
        return Some("");
    }
    let close = edges.close.unwrap_or(element.len());
    element.get(edges.body_start..close)
}

// ── the page a block lands on ───────────────────────────────────────────────────────────────

/// A page's own size and margins, in twips.
#[derive(Clone, Copy, Debug)]
pub(super) struct Page {
    pub(super) width: f64,
    pub(super) height: f64,
    pub(super) left: f64,
    pub(super) right: f64,
    pub(super) top: f64,
    pub(super) bottom: f64,
}

/// The page `create` writes a document on, in twips: the library's A4 with the one-inch margin it
/// states on every side. A created picture is fitted into
/// the column these margins leave, and the answer says when one reaches past the page.
pub(super) const CREATED_PAGE: Page = Page {
    width: CREATED_WIDTH,
    height: CREATED_HEIGHT,
    left: TWIPS_PER_INCH,
    right: TWIPS_PER_INCH,
    top: TWIPS_PER_INCH,
    bottom: TWIPS_PER_INCH,
};

/// The distance a created page states from its top and bottom edges to its header and footer, in
/// twips: the library's own `w:header`/`w:footer`.
pub(super) const CREATED_HEADER_TWIPS: f64 = 708.0;

/// The line pitch a created page's document grid states, in twips: the library's own `w:linePitch`.
pub(super) const CREATED_LINE_PITCH_TWIPS: f64 = 360.0;

/// One section of a document: its `w:sectPr` span and, when a paragraph ends it, that paragraph's
/// span.
pub(super) struct SectionSpan {
    pub(super) section: (usize, usize),
    pub(super) paragraph: Option<(usize, usize)>,
}

/// The property-change elements whose content is a historical copy rather than live content.
const PROPERTY_CHANGES: &[&str] = &[
    "sectPrChange",
    "pPrChange",
    "rPrChange",
    "tblPrChange",
    "tblPrExChange",
    "tblGridChange",
    "trPrChange",
    "tcPrChange",
];

/// Every live `<w:sectPr>` of `xml_text`, in document order: the top-level sections, excluding a
/// historical section inside a property change and a section inside a text box.
pub(super) fn section_tag_spans(xml_text: &str) -> Vec<(usize, usize)> {
    let mut excluded: Vec<(usize, usize)> = Vec::new();
    for tag in std::iter::once("txbxContent").chain(PROPERTY_CHANGES.iter().copied()) {
        excluded.extend(
            text::complete_spans(&text::tag_spans(xml_text, &xml::local_tag_pattern(tag)))
                .map(|span| (span.start, span.end)),
        );
    }
    let mut spans: Vec<(usize, usize)> =
        text::tag_spans(xml_text, &xml::local_tag_pattern("sectPr"))
            .into_iter()
            .filter(|span| span.depth == 1)
            .map(|span| (span.start, span.end))
            .filter(|(start, end)| {
                !excluded
                    .iter()
                    .any(|(outer_start, outer_end)| outer_start <= start && end <= outer_end)
            })
            .collect();
    spans.sort_unstable();
    spans
}

/// Every section of a document in document order: each paragraph's own `w:sectPr` and the body's
/// final one.
pub(super) fn document_sections(xml_text: &str) -> Vec<SectionSpan> {
    let paragraphs = text::docx_paragraphs(xml_text);
    let mut sections: Vec<SectionSpan> = section_tag_spans(xml_text)
        .into_iter()
        .map(|(start, end)| {
            let paragraph = paragraphs
                .iter()
                .copied()
                .filter(|(paragraph_start, paragraph_end)| {
                    *paragraph_start <= start && end <= *paragraph_end
                })
                .min_by_key(|(paragraph_start, paragraph_end)| {
                    paragraph_end.saturating_sub(*paragraph_start)
                });
            SectionSpan {
                section: (start, end),
                paragraph,
            }
        })
        .collect();
    sections.sort_by_key(|section| section.section.0);
    sections
}

/// Whether a picture's box reaches past the page it is placed on.
pub(super) fn reaches_past_page(size: image::Pixels, page: Page) -> bool {
    size.width * TWIPS_PER_PIXEL > page.width - page.left
        || size.height * TWIPS_PER_PIXEL > page.height - page.top
}

// ── add_image ───────────────────────────────────────────────────────────────────────────────

/// `xml` with the picture `edit` names added after the anchor it names.
///
/// # Errors
///
/// The anchor names nothing, the picture cannot be read, or the package cannot declare the part it
/// gains.
#[expect(
    clippy::too_many_lines,
    reason = "one picture, its anchor and its answer in one place"
)]
#[expect(
    clippy::too_many_arguments,
    reason = "an edit carries its part, its scope and the document it belongs to"
)]
pub(super) fn add_image(
    editor: &mut Editor,
    working: &mut super::target::Working,
    part: &str,
    xml_text: &str,
    part_text: &str,
    scope: Option<(usize, usize)>,
    document: &str,
    edit: &Value,
    miss: &str,
) -> Result<String, Failure> {
    let marks = &vocabulary().marks;
    if edit.get("anchor").is_some_and(|value| !value.is_null())
        && edit.get("after").is_none_or(Value::is_null)
    {
        return Err(Failure::usage(
            marks.get("edit_docx_anchor_after").to_string(),
        ));
    }
    let dialect = Dialect::of(part_text);
    let word = super::fragment_word_prefix(part_text, xml_text, dialect);
    let anchor = docx_anchor_in(xml_text, edit, miss, &word)?;
    let spec = edit
        .get("anchor")
        .filter(|value| !value.is_null())
        .map(super::anchor::parse)
        .transpose()?;
    let picture = image::read_image(edit.get("image"))?;
    editor.require_content_types()?;
    let base = scope.map_or(0, |(start, _)| start);
    let paragraph_span = (
        anchor.span.0.saturating_add(base),
        anchor.span.1.saturating_add(base),
    );
    let geometry =
        super::anchor::answer_geometry(editor, working, part, part_text, document, paragraph_span)?;
    let page = Page {
        width: geometry.width * 20.0,
        height: geometry.height * 20.0,
        left: geometry.left * 20.0,
        right: geometry.right * 20.0,
        top: geometry.top * 20.0,
        bottom: geometry.bottom * 20.0,
    };
    let container = image::Pixels {
        width: js_round((page.width - page.left - page.right).max(1.0) / TWIPS_PER_PIXEL),
        height: js_round((page.height - page.top - page.bottom).max(1.0) / TWIPS_PER_PIXEL),
    };
    let size = image::image_size(
        image::Pixels {
            width: f64::from(picture.width),
            height: f64::from(picture.height),
        },
        edit.get("width"),
        edit.get("height"),
        dimension_points(),
        Some(container),
    )?;
    let reaches = reaches_past_page(size, page);
    let media = opc::next_media_part(&editor.part_names(), DOCX_MEDIA_PREFIX, picture.kind);
    editor.add_bytes(&media, picture.bytes.clone())?;
    editor.part_edit(CONTENT_TYPES, |types| {
        opc::with_override(types, &media, picture.content_type)
    })?;
    let rel_type = dialect.relationship_type(REL_IMAGE);
    let relationship = working
        .add_relationship(editor, part, &rel_type, &media)?
        .id;
    // A picture wider than the text column still shows, into the margin, so a size that does not
    // fit there is said to reach past the page rather than reported as a plain success.
    if reaches {
        editor.note(
            marks.format(
                "note_box_past_edge",
                &[("what", "picture"), ("where", "the page")],
            ),
            false,
        );
    }
    let cx = js_number(js_round(size.width * image::PX_TO_EMU).max(1.0));
    let cy = js_number(js_round(size.height * image::PX_TO_EMU).max(1.0));
    let id = next_drawing_id(part_text);
    let (wp_ns, a_ns, pic_ns) = dialect.drawing_namespaces();
    let rel_ns = dialect.relationship_ns();
    let id_text = id.to_string();
    let name = format!("Picture {id}");
    let payload = super::anchor::new_payload(&super::anchor::PictureFields {
        cx: &cx,
        cy: &cy,
        id: &id_text,
        relationship: &relationship,
        name: &name,
        description: None,
        title: None,
        src_rect: None,
        cstate: Some("none"),
        pic_id: "0",
        pic_ns,
        a_ns,
    });
    let word = super::word_prefix(part_text, dialect);
    if let Some(spec) = spec {
        let drawing = super::anchor::anchored_drawing(
            &word,
            &spec,
            &id_text,
            &payload,
            (wp_ns, a_ns, pic_ns, rel_ns),
        );
        let paragraph = &xml_text[anchor.span.0..anchor.span.1];
        let paragraph_prefix = {
            let tag = xml::tag_prefix(paragraph);
            if tag.is_empty() { word.clone() } else { tag }
        };
        let run = format!("<{paragraph_prefix}r>{drawing}</{paragraph_prefix}r>");
        let close_tag = format!("</{paragraph_prefix}p>");
        let updated = if paragraph.ends_with("/>") {
            let open = paragraph.trim_end_matches("/>");
            format!("{open}>{run}{close_tag}")
        } else if let Some(close) = paragraph.rfind(&close_tag) {
            format!("{}{run}{}", &paragraph[..close], &paragraph[close..])
        } else {
            format!("{paragraph}{run}")
        };
        let out = format!(
            "{}{}{}",
            &xml_text[..anchor.span.0],
            updated,
            &xml_text[anchor.span.1..]
        );
        let branches = super::target::alternate_branches(editor, working, part, part_text)?;
        let insertion = anchor.span.1.saturating_add(base);
        let number = super::anchor::story_pictures(part_text, &branches.pictures, scope)
            .iter()
            .filter(|picture| picture.name.is_some() && picture.span.0 < insertion)
            .count()
            .saturating_add(1);
        let number = u64::try_from(number).unwrap_or(u64::MAX);
        let size_points = super::anchor::emu_points(&cx, &cy);
        let unplaceable = super::anchor::anchor_unplaceable(part_text, paragraph_span);
        for note in super::anchor::answer_notes(
            &spec,
            number,
            geometry,
            size_points,
            super::anchor::PictureOrientation::default(),
            unplaceable,
        ) {
            editor.note(note, false);
        }
        return Ok(out);
    }
    let drawing =
        super::anchor::inline_drawing(&word, &payload, Some((wp_ns, a_ns, pic_ns, rel_ns)));
    Ok(format!(
        "{}<{word}p><{word}r>{drawing}</{word}r></{word}p>{}",
        &xml_text[..anchor.at],
        &xml_text[anchor.at..]
    ))
}

/// The drawing ids a document's own `<wp:docPr>` elements hold, handing out an unused one at a
/// time.
pub(super) struct DrawingIds {
    used: HashSet<u64>,
    next: u64,
}

impl DrawingIds {
    pub(super) fn of(xml_text: &str) -> Self {
        let used: HashSet<u64> = xml::local_tag_pattern("docPr")
            .find_iter(xml_text)
            .map(|found| found.as_str())
            .filter(|tag| !tag.starts_with("</"))
            .filter_map(|tag| xml::local_attribute_value(tag, "id"))
            .filter_map(|id| id.trim().parse::<u64>().ok())
            .collect();
        let next = used
            .iter()
            .copied()
            .max()
            .unwrap_or(0)
            .checked_add(1)
            .unwrap_or(1);
        Self { used, next }
    }

    pub(super) fn next(&mut self) -> u64 {
        let mut candidate = self.next.max(1);
        while !self.used.insert(candidate) {
            candidate = candidate.checked_add(1).unwrap_or(1);
        }
        self.next = candidate.checked_add(1).unwrap_or(1);
        candidate
    }
}

/// The next free drawing id a document's own `<wp:docPr>` elements allow.
pub(super) fn next_drawing_id(xml_text: &str) -> u64 {
    DrawingIds::of(xml_text).next()
}

// ── add_table ───────────────────────────────────────────────────────────────────────────────

/// `xml` with the table `edit` names added after the anchor it names.
///
/// # Errors
///
/// The anchor names nothing, a row is not a list, the table holds no row, or it names more columns
/// than the writing action's own bound allows.
#[expect(
    clippy::too_many_arguments,
    reason = "an edit carries its part, its scope and the document it belongs to"
)]
pub(super) fn add_table(
    editor: &mut Editor,
    working: &mut super::target::Working,
    part: &str,
    xml_text: &str,
    part_text: &str,
    scope: Option<(usize, usize)>,
    document: &str,
    edit: &Value,
    miss: &str,
) -> Result<String, Failure> {
    let marks = &vocabulary().marks;
    let dialect = Dialect::of(part_text);
    let word = super::fragment_word_prefix(part_text, xml_text, dialect);
    let anchor = docx_anchor_in(xml_text, edit, miss, &word)?;
    let headers: Vec<Value> = match edit.get("headers").filter(|value| !value.is_null()) {
        None => Vec::new(),
        Some(Value::Array(headers)) => headers.clone(),
        Some(_) => {
            return Err(Failure::usage(
                marks.get("edit_docx_headers_shape").to_string(),
            ));
        }
    };
    let mut rows: Vec<Vec<Value>> = Vec::new();
    match edit.get("rows").filter(|value| !value.is_null()) {
        None => {}
        Some(Value::Array(list)) => {
            for row in list {
                let Some(cells) = row.as_array() else {
                    return Err(Failure::usage(marks.get("edit_docx_row_shape").to_string()));
                };
                if !cells.is_empty() {
                    rows.push(cells.clone());
                }
            }
        }
        Some(_) => {
            return Err(Failure::usage(marks.get("edit_docx_row_shape").to_string()));
        }
    }
    if headers.is_empty() && rows.is_empty() {
        return Err(Failure::usage(
            marks.get("edit_docx_table_empty").to_string(),
        ));
    }
    // A separator paragraph goes on either side that needs one: after the anchor's own table when
    // the anchor resolved to one, and before a table or the body's end on the next side.
    let trailing = next_block_kind(xml_text, anchor.at) != Some("p");
    let base = scope.map_or(0, |(start, _)| start);
    let paragraph = (
        anchor.span.0.saturating_add(base),
        anchor.span.1.saturating_add(base),
    );
    let geometry =
        super::anchor::answer_geometry(editor, working, part, part_text, document, paragraph)?;
    let usable = (geometry.width - geometry.left - geometry.right).max(0.0) * 20.0;
    let table = docx_table(&headers, &rows, usable, &word)?;
    let separator = format!("<{word}p/>");
    Ok(format!(
        "{}{}{}{}{}",
        &xml_text[..anchor.at],
        if anchor.in_table {
            separator.as_str()
        } else {
            ""
        },
        table,
        if trailing { separator.as_str() } else { "" },
        &xml_text[anchor.at..]
    ))
}

/// The `<w:tbl>` a `create` table block writes, refusing a table past the column bound.
///
/// # Errors
///
/// The table names more columns than the writing action's own bound allows, or a cell is not a
/// scalar or a cell object with valid text, fill and vertical alignment.
fn docx_table(
    headers: &[Value],
    rows: &[Vec<Value>],
    usable: f64,
    prefix: &str,
) -> Result<String, Failure> {
    let columns = rows
        .iter()
        .map(Vec::len)
        .max()
        .unwrap_or(0)
        .max(headers.len());
    let max = *table_columns_max();
    if u64::try_from(columns).unwrap_or(u64::MAX) > max {
        return Err(Failure::usage(vocabulary().marks.format(
            "edit_table_columns",
            &[("max", &max.to_string()), ("count", &columns.to_string())],
        )));
    }
    let mut table_rows = Vec::new();
    if !headers.is_empty() {
        table_rows.push(Row {
            cells: headers
                .iter()
                .map(|cell| table_cell(cell, "a table heading"))
                .collect::<Result<_, _>>()?,
            header: true,
        });
    }
    for cells in rows {
        table_rows.push(Row {
            cells: cells
                .iter()
                .map(|cell| table_cell(cell, "a table cell"))
                .collect::<Result<_, _>>()?,
            header: false,
        });
    }
    #[expect(
        clippy::cast_precision_loss,
        reason = "a column count is a small whole number, exactly representable"
    )]
    let column_twips = usable.max(columns as f64);
    Ok(table_xml(&table_rows, columns, column_twips, prefix))
}

/// The local name of the body's own block that begins at or after `at`: a table no other table
/// holds and a paragraph neither a table nor another paragraph holds. An empty `<w:p/>` is a block,
/// as Word writes them, so the paragraph filter keeps self-closing spans while the table filter
/// drops them.
fn next_block_kind(xml_text: &str, at: usize) -> Option<&'static str> {
    let prefix = super::fragment_prefix(xml_text);
    let spans = text::tag_spans(xml_text, &super::prefixed_tag_pattern(&prefix, "tbl"));
    let tables: Vec<text::TagSpan> = text::complete_spans(&spans)
        .filter(|span| span.depth == 1)
        .copied()
        .collect();
    let held = |span: &text::TagSpan| {
        tables
            .iter()
            .any(|table| table.start < span.start && span.end <= table.end)
    };
    let paragraphs = text::tag_spans(xml_text, &super::prefixed_tag_pattern(&prefix, "p"))
        .into_iter()
        .filter(|span| span.depth == 1 && !held(span));
    let mut blocks: Vec<(usize, &'static str)> = tables
        .iter()
        .map(|span| (span.start, "tbl"))
        .chain(paragraphs.map(|span| (span.start, "p")))
        .collect();
    blocks.sort_by_key(|(start, _)| *start);
    blocks
        .into_iter()
        .find(|(start, _)| *start >= at)
        .map(|(_, kind)| kind)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_table_keeps_a_non_w_prefix() {
        let table = docx_table(
            &[serde_json::json!("A")],
            &[vec![serde_json::json!("1")]],
            400.0,
            "x:",
        )
        .expect("a table");
        assert!(table.contains("<x:tbl"), "{table}");
        assert!(table.contains("x:val=\"single\""), "{table}");
        assert!(!table.contains("<w:"), "{table}");
    }

    #[test]
    fn the_next_drawing_id_reads_every_attribute_spelling() {
        let xml = concat!(
            r#"<wp:docPr id='3' name="A"/>"#,
            r#"<wp:docPr name="B" id = "7"/>"#,
            r#"<wp:docPr id="5"/>"#,
        );
        assert_eq!(next_drawing_id(xml), 8);
        let full = format!(r#"<wp:docPr id="{}"/><wp:docPr id="1"/>"#, u64::MAX);
        assert_eq!(next_drawing_id(&full), 2);
    }
}
