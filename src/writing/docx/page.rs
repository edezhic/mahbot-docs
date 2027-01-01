//! A Word section's page: its size, orientation, margins, columns and start type, stated by an edit
//! or by a created document.

use std::fmt::Write as _;

use serde_json::Value;

use super::super::{in_span, js_number, js_round, page as shared_page, span_bounds};
use super::blocks::{CREATED_HEADER_TWIPS, CREATED_LINE_PITCH_TWIPS, CREATED_PAGE, Page};
use crate::operation::Failure;
use crate::vocabulary::{Span, vocabulary};
use crate::writing::xml;

pub(super) use super::layout::read::StartType;

/// A section's columns.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub(super) struct ColumnsSetup {
    pub(super) count: Option<u64>,
    pub(super) space: Option<f64>,
    pub(super) separator: Option<bool>,
}

/// The page properties a request states; every field absent when it states none.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub(super) struct PageSetup {
    pub(super) width: Option<f64>,
    pub(super) height: Option<f64>,
    pub(super) orientation: Option<bool>,
    pub(super) top: Option<f64>,
    pub(super) bottom: Option<f64>,
    pub(super) left: Option<f64>,
    pub(super) right: Option<f64>,
    pub(super) header: Option<f64>,
    pub(super) footer: Option<f64>,
    pub(super) gutter: Option<f64>,
    pub(super) columns: Option<ColumnsSetup>,
    pub(super) start: Option<StartType>,
}

impl PageSetup {
    /// The page a created document lays down when it states none of its own.
    pub(super) fn created() -> Self {
        Self {
            width: Some(CREATED_PAGE.width),
            height: Some(CREATED_PAGE.height),
            orientation: None,
            top: Some(CREATED_PAGE.top),
            bottom: Some(CREATED_PAGE.bottom),
            left: Some(CREATED_PAGE.left),
            right: Some(CREATED_PAGE.right),
            header: Some(CREATED_HEADER_TWIPS),
            footer: Some(CREATED_HEADER_TWIPS),
            gutter: Some(0.0),
            columns: None,
            start: None,
        }
    }

    pub(super) fn merge(&mut self, stated: &Self) {
        if let Some(width) = stated.width {
            self.width = Some(width);
        }
        if let Some(height) = stated.height {
            self.height = Some(height);
        }
        if let Some(orientation) = stated.orientation {
            self.orientation = Some(orientation);
        }
        for (field, value) in [
            (&mut self.top, stated.top),
            (&mut self.bottom, stated.bottom),
            (&mut self.left, stated.left),
            (&mut self.right, stated.right),
            (&mut self.header, stated.header),
            (&mut self.footer, stated.footer),
            (&mut self.gutter, stated.gutter),
        ] {
            if let Some(value) = value {
                *field = Some(value);
            }
        }
        if let Some(columns) = stated.columns {
            self.columns = Some(columns);
        }
        if let Some(start) = stated.start {
            self.start = Some(start);
        }
    }

    /// The page these properties resolved over the created default state.
    pub(super) fn resolved(&self) -> Self {
        let mut resolved = Self::created();
        resolved.merge(self);
        resolved
    }

    /// The page's size and margins after orientation is applied, refusing one that leaves no text
    /// area.
    fn effective_size(&self) -> Result<(f64, f64, bool), Failure> {
        let (width, height, landscape) = self.sized();
        let left = self.left.unwrap_or(CREATED_PAGE.left);
        let right = self.right.unwrap_or(CREATED_PAGE.right);
        let gutter = self.gutter.unwrap_or(0.0);
        let top = self.top.unwrap_or(CREATED_PAGE.top);
        let bottom = self.bottom.unwrap_or(CREATED_PAGE.bottom);
        if width - left - right - gutter <= 0.0 || height - top - bottom <= 0.0 {
            return Err(Failure::usage(
                vocabulary().marks.get("edit_docx_page_no_area").to_string(),
            ));
        }
        Ok((width, height, landscape))
    }

    /// The page's size after orientation is applied.
    fn sized(&self) -> (f64, f64, bool) {
        let mut width = self.width.unwrap_or(CREATED_PAGE.width);
        let mut height = self.height.unwrap_or(CREATED_PAGE.height);
        let landscape = self.orientation.unwrap_or(width > height);
        if (landscape && width < height) || (!landscape && width > height) {
            std::mem::swap(&mut width, &mut height);
        }
        (width, height, landscape)
    }

    /// The page's size and margins, in twips, after orientation is applied.
    pub(super) fn page(&self) -> Page {
        let (width, height, _) = self.sized();
        Page {
            width,
            height,
            left: self.left.unwrap_or(CREATED_PAGE.left),
            right: self.right.unwrap_or(CREATED_PAGE.right),
            top: self.top.unwrap_or(CREATED_PAGE.top),
            bottom: self.bottom.unwrap_or(CREATED_PAGE.bottom),
        }
    }

    /// The text column these properties leave, in twips.
    pub(super) fn column_twips(&self) -> f64 {
        let page = self.page();
        page.width - page.left - page.right
    }
}

/// Refuse page properties that leave no text area.
pub(super) fn validate(setup: &PageSetup) -> Result<(), Failure> {
    setup.resolved().effective_size().map(|_| ())
}

/// The refusal a value that is not an object earns.
pub(super) fn shape_failure(what: &str) -> Failure {
    Failure::usage(
        vocabulary()
            .marks
            .format("edit_docx_page_shape", &[("what", what)]),
    )
}

/// A section's stated column count, held to the vocabulary's bound.
fn column_count(value: &Value) -> Result<u64, Failure> {
    let marks = &vocabulary().marks;
    let max = vocabulary().engine.stated_columns_max;
    let Some(count) = value.as_u64().filter(|count| *count >= 1) else {
        return Err(Failure::usage(marks.format(
            "edit_docx_page_columns",
            &[("value", &super::super::stringified(Some(value)))],
        )));
    };
    if count > u64::try_from(max).unwrap_or(u64::MAX) {
        return Err(Failure::usage(marks.format(
            "edit_docx_page_columns_max",
            &[("max", &max.to_string()), ("count", &count.to_string())],
        )));
    }
    Ok(count)
}

/// Parse the page properties a request states, reading only the page keys of `object`.
#[expect(
    clippy::too_many_lines,
    reason = "every page property is bounded in one place"
)]
pub(super) fn parse_page_fields(
    object: &serde_json::Map<String, Value>,
) -> Result<PageSetup, Failure> {
    let marks = &vocabulary().marks;
    let mut setup = PageSetup::default();
    let mut dimensions_stated = false;
    if let Some(value) = object.get("size").filter(|value| !value.is_null()) {
        match value {
            Value::String(name) => {
                let Some(paper) = shared_page::named(name) else {
                    return Err(Failure::usage(marks.format(
                        "edit_docx_page_size",
                        &[
                            ("value", &super::super::quoted(name)),
                            ("names", &shared_page::names()),
                        ],
                    )));
                };
                setup.width = Some(paper.width_twips());
                setup.height = Some(paper.height_twips());
                dimensions_stated = true;
            }
            Value::Object(size) => {
                super::super::refuse_unknown_properties(
                    size,
                    &["width", "height"],
                    "the page size",
                )?;
                let dimension = |key: &str| -> Result<f64, Failure> {
                    let value = size.get(key).filter(|value| !value.is_null());
                    let points = value.and_then(Value::as_f64).filter(|points| *points > 0.0);
                    let max = vocabulary().render.page_pt_max;
                    match points {
                        Some(points) if points <= max => Ok(points * 20.0),
                        _ => Err(Failure::usage(
                            marks.get("edit_docx_page_dimensions").to_string(),
                        )),
                    }
                };
                setup.width = Some(dimension("width")?);
                setup.height = Some(dimension("height")?);
                dimensions_stated = true;
            }
            _ => {
                return Err(Failure::usage(
                    marks.get("edit_docx_page_size_shape").to_string(),
                ));
            }
        }
    }
    if let Some(value) = object.get("orientation").filter(|value| !value.is_null()) {
        match value.as_str().and_then(shared_page::orientation_landscape) {
            Some(landscape) => setup.orientation = Some(landscape),
            None => {
                return Err(Failure::usage(marks.format(
                    "edit_docx_page_orientation",
                    &[("value", &super::super::stringified(Some(value)))],
                )));
            }
        }
    }
    if dimensions_stated
        && setup.orientation.is_none()
        && let (Some(width), Some(height)) = (setup.width, setup.height)
    {
        setup.orientation = Some(width > height);
    }
    if let Some(value) = object.get("margins").filter(|value| !value.is_null()) {
        let Value::Object(margins) = value else {
            return Err(shape_failure("margins"));
        };
        super::super::refuse_unknown_properties(
            margins,
            &[
                "unit", "top", "bottom", "left", "right", "header", "footer", "gutter",
            ],
            "the margins",
        )?;
        let units = shared_page::margin_unit_names(false);
        let unit = match margins.get("unit").filter(|value| !value.is_null()) {
            None => shared_page::default_margin_unit(false).to_string(),
            Some(Value::String(unit)) => unit.clone(),
            Some(other) => {
                return Err(Failure::usage(marks.format(
                    "edit_docx_page_unit",
                    &[
                        ("units", &units),
                        ("value", &super::super::stringified(Some(other))),
                    ],
                )));
            }
        };
        let Some(margin_unit) = shared_page::margin_unit(&unit, false) else {
            return Err(Failure::usage(marks.format(
                "edit_docx_page_unit",
                &[("units", &units), ("value", &super::super::quoted(&unit))],
            )));
        };
        let factor = margin_unit.twips;
        let max_amount = vocabulary().render.page_pt_max * 20.0 / factor;
        let max_text = js_number(js_round(max_amount * 10_000.0) / 10_000.0);
        for (key, field) in [
            ("top", &mut setup.top),
            ("bottom", &mut setup.bottom),
            ("left", &mut setup.left),
            ("right", &mut setup.right),
            ("header", &mut setup.header),
            ("footer", &mut setup.footer),
            ("gutter", &mut setup.gutter),
        ] {
            if let Some(value) = margins.get(key).filter(|value| !value.is_null()) {
                let Some(amount) = value
                    .as_f64()
                    .filter(|amount| amount.is_finite() && *amount >= 0.0 && *amount <= max_amount)
                else {
                    return Err(Failure::usage(marks.format(
                        "edit_docx_page_margin",
                        &[
                            ("side", key),
                            ("max", &max_text),
                            ("unit", &unit),
                            ("value", &super::super::stringified(Some(value))),
                        ],
                    )));
                };
                *field = Some(js_round(amount * factor));
            }
        }
    }
    if let Some(value) = object.get("columns").filter(|value| !value.is_null()) {
        let mut columns = ColumnsSetup::default();
        match value {
            Value::Number(_) => {
                columns.count = Some(column_count(value)?);
            }
            Value::Object(object) => {
                super::super::refuse_unknown_properties(
                    object,
                    &["count", "space", "separator"],
                    "the columns",
                )?;
                if let Some(value) = object.get("count").filter(|value| !value.is_null()) {
                    columns.count = Some(column_count(value)?);
                }
                if let Some(value) = object.get("space").filter(|value| !value.is_null()) {
                    let span = Span {
                        min: 0.0,
                        max: vocabulary().render.page_pt_max,
                        min_exclusive: false,
                    };
                    let Some(space) = value.as_f64().filter(|space| in_span(*space, &span)) else {
                        return Err(Failure::usage(marks.format(
                            "edit_docx_points",
                            &[
                                ("key", "column space"),
                                ("bounds", &span_bounds(&span)),
                                ("value", &super::super::stringified(Some(value))),
                            ],
                        )));
                    };
                    columns.space = Some(js_round(space * 20.0));
                }
                if let Some(value) = object.get("separator").filter(|value| !value.is_null()) {
                    let Some(on) = value.as_bool() else {
                        return Err(Failure::usage(
                            marks.format("edit_toggle_boolean", &[("toggle", "column separator")]),
                        ));
                    };
                    columns.separator = Some(on);
                }
            }
            _ => {
                return Err(Failure::usage(marks.format(
                    "edit_docx_page_columns",
                    &[("value", &super::super::stringified(Some(value)))],
                )));
            }
        }
        setup.columns = Some(columns);
    }
    if let Some(value) = object.get("start").filter(|value| !value.is_null()) {
        let Some(start) = value.as_str().and_then(StartType::parse) else {
            return Err(Failure::usage(marks.format(
                "edit_docx_page_start",
                &[
                    ("values", &StartType::values()),
                    ("value", &super::super::stringified(Some(value))),
                ],
            )));
        };
        setup.start = Some(start);
    }
    Ok(setup)
}

/// A section's element tree as the shared geometry reader sees it: only its direct children are
/// needed, and each child carries its open tag and no children of its own.
struct SectionXml {
    name: String,
    open: String,
    children: Vec<SectionXml>,
}

impl SectionXml {
    fn new(name: &str, element: &str) -> Self {
        let Some(parts) = xml::element_parts_local(element, xml::local_of(name)) else {
            return Self {
                name: name.to_string(),
                open: String::new(),
                children: Vec::new(),
            };
        };
        let children = xml::any_element_spans(&parts.body)
            .into_iter()
            .map(|(start, end, child)| {
                let text = &parts.body[start..end];
                let open = xml::open_tag_end(text).map_or(text, |at| &text[..at]);
                Self {
                    name: child,
                    open: open.to_string(),
                    children: Vec::new(),
                }
            })
            .collect();
        Self {
            name: name.to_string(),
            open: parts.open,
            children,
        }
    }
}

impl super::layout::read::Geometry for SectionXml {
    fn attribute(&self, name: &str) -> Option<&str> {
        xml::local_attribute_value(&self.open, xml::local_of(name))
    }

    fn child(&self, name: &str) -> Option<&Self> {
        let local = xml::local_of(name);
        self.children
            .iter()
            .find(|child| xml::local_of(&child.name) == local)
    }
}

/// The page properties a section element already states, reading its own direct children and
/// leaving a historical copy inside a property change alone.
pub(super) fn read_section(section_xml: &str) -> PageSetup {
    let mut setup = PageSetup::created();
    let section = SectionXml::new("w:sectPr", section_xml);
    let geometry = super::layout::read::section_geometry(Some(&section));
    if let Some(width) = geometry.width {
        setup.width = Some(width * 20.0);
    }
    if let Some(height) = geometry.height {
        setup.height = Some(height * 20.0);
    }
    setup.orientation = geometry.orientation;
    for (field, value) in [
        (&mut setup.top, geometry.top),
        (&mut setup.bottom, geometry.bottom),
        (&mut setup.left, geometry.left),
        (&mut setup.right, geometry.right),
        (&mut setup.header, geometry.header),
        (&mut setup.footer, geometry.footer),
        (&mut setup.gutter, geometry.gutter),
    ] {
        if let Some(value) = value {
            *field = Some(value * 20.0);
        }
    }
    setup
}

/// The first text column of a section whose page is already read, or `None` when it lays out more
/// than one column.
pub(super) fn section_column(page: &Page, section: &str) -> Option<(f64, f64)> {
    let left = page.left;
    let width = (page.width - page.left - page.right).max(0.0);
    let body = xml::element_parts_local(section, "sectPr")
        .map(|parts| parts.body)
        .unwrap_or_default();
    let Some(cols) = xml::direct_child(&body, "cols") else {
        return Some((left / 20.0, width / 20.0));
    };
    let count = xml::local_attribute_value(&cols.text, "num")
        .and_then(|value| value.trim().parse::<usize>().ok())
        .filter(|count| *count > 0)
        .unwrap_or_else(|| {
            xml::local_tag_pattern("col")
                .find_iter(&cols.text)
                .filter(|found| !found.as_str().starts_with("</"))
                .count()
                .max(1)
        })
        .min(vocabulary().engine.stated_columns_max);
    if count > 1 {
        return None;
    }
    let cols_body = xml::element_parts_local(&cols.text, "cols")
        .map(|parts| parts.body)
        .unwrap_or_default();
    let max = vocabulary().render.page_pt_max * 20.0;
    let explicit = xml::direct_child(&cols_body, "col")
        .and_then(|found| xml::local_attribute_value(&found.text, "w").map(str::to_string))
        .and_then(|value| value.trim().parse::<f64>().ok())
        .filter(|value| value.is_finite() && *value > 0.0 && *value <= max);
    let width = explicit.unwrap_or(width);
    Some((left / 20.0, width / 20.0))
}

/// `existing` rewritten with the columns `stated`: a stated count replaces the count and clears the
/// per-column widths the old count stated, and a stated space or separator changes only its own
/// attribute.
fn write_columns(existing: Option<&str>, stated: ColumnsSetup, prefix: &str) -> String {
    let mut element = existing.map_or_else(|| format!("<{prefix}cols/>"), str::to_string);
    let element_prefix = {
        let tag = xml::tag_prefix(&element);
        if tag.is_empty() {
            prefix.to_string()
        } else {
            tag
        }
    };
    if let Some(count) = stated.count {
        let existing_count = xml::local_attribute_value(&element, "num")
            .and_then(|value| value.trim().parse::<u64>().ok());
        if existing_count != Some(count) {
            element = xml::local_element_pattern("col")
                .replace_all(&element, "")
                .into_owned();
            element = xml::set_local_attribute(&element, "equalWidth", &element_prefix, None);
        }
        element =
            xml::set_local_attribute(&element, "num", &element_prefix, Some(&count.to_string()));
    }
    if let Some(space) = stated.space {
        element = xml::set_local_attribute(
            &element,
            "space",
            &element_prefix,
            Some(&js_number(js_round(space))),
        );
    }
    if let Some(separator) = stated.separator {
        element =
            xml::set_local_attribute(&element, "sep", &element_prefix, separator.then_some("1"));
    }
    element
}

/// A section's `<w:pgSz>` element.
fn page_size_xml(prefix: &str, width: f64, height: f64, landscape: bool) -> String {
    let orient = shared_page::orientation_word(landscape);
    format!(
        "<{prefix}pgSz {prefix}w=\"{}\" {prefix}h=\"{}\" {prefix}orient=\"{orient}\"/>",
        js_number(js_round(width).max(1.0)),
        js_number(js_round(height).max(1.0))
    )
}

/// A section's `<w:pgMar>` element. Strict CT_PageMar still spells its edges `w:left`/`w:right`,
/// so both dialects write them that way.
fn page_margins_xml(prefix: &str, setup: &PageSetup) -> String {
    format!(
        "<{prefix}pgMar {prefix}top=\"{}\" {prefix}right=\"{}\" {prefix}bottom=\"{}\" {prefix}left=\"{}\" {prefix}header=\"{}\" {prefix}footer=\"{}\" {prefix}gutter=\"{}\"/>",
        js_number(js_round(setup.top.unwrap_or(CREATED_PAGE.top))),
        js_number(js_round(setup.right.unwrap_or(CREATED_PAGE.right))),
        js_number(js_round(setup.bottom.unwrap_or(CREATED_PAGE.bottom))),
        js_number(js_round(setup.left.unwrap_or(CREATED_PAGE.left))),
        js_number(js_round(setup.header.unwrap_or(CREATED_HEADER_TWIPS))),
        js_number(js_round(setup.footer.unwrap_or(CREATED_HEADER_TWIPS))),
        js_number(js_round(setup.gutter.unwrap_or(0.0)))
    )
}

/// `section_xml` rewritten with `stated` applied over its own values.
pub(super) fn apply_to_section(
    section_xml: &str,
    stated: &PageSetup,
    dialect: super::Dialect,
) -> Result<String, Failure> {
    let mut setup = read_section(section_xml);
    setup.merge(stated);
    let (width, height, landscape) = setup.effective_size()?;
    let parts = xml::element_parts_local(section_xml, "sectPr").ok_or_else(Failure::engine)?;
    let root_prefix = xml::tag_prefix(&parts.open);
    let (prefix, open) = if root_prefix.is_empty() {
        let open = xml::set_xml_attribute(&parts.open, "xmlns:w", Some(dialect.word_ns()));
        ("w:".to_string(), open)
    } else {
        (root_prefix.clone(), parts.open)
    };
    let mut body = parts.body;
    if let Some(start) = setup.start {
        body = xml::replace_child_element(
            &body,
            "type",
            &format!("<{prefix}type {prefix}val=\"{}\"/>", start.as_ooxml()),
            SECTPR_ORDER,
        );
    }
    let size = page_size_xml(&prefix, width, height, landscape);
    body = xml::replace_child_element(&body, "pgSz", &size, SECTPR_ORDER);
    let margins = page_margins_xml(&prefix, &setup);
    body = xml::replace_child_element(&body, "pgMar", &margins, SECTPR_ORDER);
    if let Some(columns) = setup.columns {
        let existing = xml::direct_child(&body, "cols").map(|found| found.text);
        let element = write_columns(existing.as_deref(), columns, &prefix);
        body = xml::replace_child_element(&body, "cols", &element, SECTPR_ORDER);
    }
    Ok(format!("{open}{body}</{root_prefix}sectPr>"))
}

/// ECMA-376's `CT_SectPr` child order.
pub(super) const SECTPR_ORDER: &[&str] = &[
    "headerReference",
    "footerReference",
    "footnotePr",
    "endnotePr",
    "type",
    "pgSz",
    "pgMar",
    "paperSrc",
    "pgBorders",
    "lnNumType",
    "pgNumType",
    "cols",
    "formProt",
    "vAlign",
    "noEndnote",
    "titlePg",
    "textDirection",
    "bidi",
    "rtlGutter",
    "docGrid",
    "printerSettings",
    "sectPrChange",
];

/// `page_setup` edit: a named section's page properties.
pub(super) fn page_setup_edit(document: &str, edit: &Value) -> Result<String, Failure> {
    let marks = &vocabulary().marks;
    let section = match edit.get("section").filter(|value| !value.is_null()) {
        None => 1_u64,
        Some(value) => value
            .as_u64()
            .filter(|number| *number >= 1)
            .ok_or_else(|| {
                Failure::usage(marks.format(
                    "edit_number_minimum",
                    &[
                        ("what", "section"),
                        ("value", &super::super::stringified(Some(value))),
                    ],
                ))
            })?,
    };
    let Some(object) = edit.as_object() else {
        return Err(shape_failure("page setup"));
    };
    let setup = parse_page_fields(object)?;
    let spans = super::blocks::section_tag_spans(document);
    if spans.is_empty() {
        if section != 1 {
            return Err(Failure::usage(marks.format(
                "edit_docx_section_missing",
                &[("number", &section.to_string()), ("count", "1")],
            )));
        }
        let dialect = super::Dialect::of(document);
        let word = super::word_prefix(document, dialect);
        let empty = format!("<{word}sectPr></{word}sectPr>");
        let rewritten = apply_to_section(&empty, &setup, dialect)?;
        let Some(updated) = append_body(document, &rewritten) else {
            return Err(Failure::usage(
                vocabulary()
                    .marks
                    .format("edit_docx_story_no_body", &[("kind", "a section")]),
            ));
        };
        return Ok(updated);
    }
    let index = usize::try_from(section.saturating_sub(1)).unwrap_or(usize::MAX);
    let Some((start, end)) = spans.get(index).copied() else {
        return Err(Failure::usage(marks.format(
            "edit_docx_section_missing",
            &[
                ("number", &section.to_string()),
                ("count", &spans.len().to_string()),
            ],
        )));
    };
    let rewritten = apply_to_section(&document[start..end], &setup, super::Dialect::of(document))?;
    Ok(xml::replace_span(document, (start, end), &rewritten))
}

/// The body element's open-tag offset and edges, when `document` has one.
fn body_open(document: &str) -> Option<(usize, xml::ElementEdges<'_>)> {
    let open = xml::local_tag_pattern("body")
        .find_iter(document)
        .find(|found| !found.as_str().starts_with("</"))
        .map(|found| found.start())?;
    let edges = xml::element_edges_local(&document[open..], "body")?;
    Some((open, edges))
}

/// Whether `document` holds a body element with a place to write into.
pub(super) fn has_body(document: &str) -> bool {
    body_open(document).is_some_and(|(_, edges)| edges.self_closing || edges.close.is_some())
}

/// `document` with `inner` written at the body's end: a self-closing body is opened first, and
/// `None` when there is no body with a place to write it. A body with no `<w:sectPr>` is one the
/// reading and page view lay out as the default section, so a page setup or section break gives it
/// one.
pub(super) fn append_body(document: &str, inner: &str) -> Option<String> {
    let (open, edges) = body_open(document)?;
    if edges.self_closing {
        let close = xml::tag_prefix(edges.open);
        let replacement = format!("{}{inner}</{close}body>", xml::open_to_paired(edges.open));
        Some(xml::replace_span(
            document,
            (open, open.saturating_add(edges.body_start)),
            &replacement,
        ))
    } else {
        let at = open.checked_add(edges.close?)?;
        Some(format!("{}{inner}{}", &document[..at], &document[at..]))
    }
}

/// `section_break` edit: a paragraph-level section break after an anchor, with the new section's
/// stated properties.
pub(super) fn section_break_edit(document: &str, edit: &Value) -> Result<String, Failure> {
    let marks = &vocabulary().marks;
    let Some(object) = edit.as_object() else {
        return Err(shape_failure("section break"));
    };
    let setup = parse_page_fields(object)?;
    let after = super::edit_text(edit.get("after"), "after")?;
    if after.is_empty() {
        return Err(Failure::usage(
            marks.format("edit_docx_section_break_after", &[]),
        ));
    }
    let dialect = super::Dialect::of(document);
    let word = super::word_prefix(document, dialect);
    let anchor = super::blocks::anchor_after(
        document,
        &after,
        "section_break",
        &super::target::StoryKind::Body.with_article(),
        &word,
    )?;
    if anchor.in_table {
        return Err(Failure::usage(marks.format(
            "edit_docx_section_break_table",
            &[("after", &super::super::quoted(&after))],
        )));
    }
    let spans = super::blocks::section_tag_spans(document);
    let sections = super::blocks::document_sections(document);
    let anchor_end = anchor.span.1;
    let next_section = spans
        .iter()
        .copied()
        .find(|(start, _)| *start >= anchor_end);
    let ends_section = spans
        .iter()
        .any(|(start, end)| *start >= anchor.span.0 && *end <= anchor.span.1);
    let mut new_setup = setup;
    if new_setup.start.is_none() {
        new_setup.start = Some(StartType::NextPage);
    }
    let empty_section = format!("<{word}sectPr></{word}sectPr>");
    let body_section = |old: &str| -> Result<String, Failure> {
        let new_body = apply_to_section(old, &new_setup, dialect)?;
        append_body(document, &new_body).ok_or_else(|| {
            Failure::usage(
                vocabulary()
                    .marks
                    .format("edit_docx_story_no_body", &[("kind", "a section")]),
            )
        })
    };
    if ends_section && let Some((start, end)) = next_section {
        let rewritten = apply_to_section(&document[start..end], &new_setup, dialect)?;
        return Ok(xml::replace_span(document, (start, end), &rewritten));
    }
    if ends_section {
        return body_section(&empty_section);
    }
    if let Some(boundary) = next_section
        && is_empty_break_after(document, anchor_end, boundary, &sections)
    {
        if let Some((start, end)) = spans.iter().copied().find(|(start, _)| *start > boundary.0) {
            let rewritten = apply_to_section(&document[start..end], &new_setup, dialect)?;
            return Ok(xml::replace_span(document, (start, end), &rewritten));
        }
        return body_section(&empty_section);
    }
    let old_section = next_section.map_or_else(
        || empty_section.clone(),
        |(start, end)| document[start..end].to_string(),
    );
    let new_body = apply_to_section(&old_section, &new_setup, dialect)?;
    let break_paragraph = format!("<{word}p><{word}pPr>{old_section}</{word}pPr></{word}p>");
    if let Some((start, end)) = next_section {
        return Ok(format!(
            "{}{}{}{}{}",
            &document[..anchor_end],
            break_paragraph,
            &document[anchor_end..start],
            new_body,
            &document[end..]
        ));
    }
    let with_break = format!(
        "{}{}{}",
        &document[..anchor_end],
        break_paragraph,
        &document[anchor_end..]
    );
    append_body(&with_break, &new_body).ok_or_else(|| {
        Failure::usage(
            vocabulary()
                .marks
                .format("edit_docx_story_no_body", &[("kind", "a section")]),
        )
    })
}

/// Whether the section `boundary` ends an empty paragraph that stands immediately after the
/// paragraph ending at `anchor_end`.
fn is_empty_break_after(
    document: &str,
    anchor_end: usize,
    boundary: (usize, usize),
    sections: &[super::blocks::SectionSpan],
) -> bool {
    let Some(section) = sections.iter().find(|section| section.section == boundary) else {
        return false;
    };
    let Some(paragraph) = section.paragraph else {
        return false;
    };
    if paragraph.0 < anchor_end || !document[anchor_end..paragraph.0].trim().is_empty() {
        return false;
    }
    let element = &document[paragraph.0..paragraph.1];
    let Some(edges) = xml::element_edges_local(element, "p") else {
        return false;
    };
    if edges.self_closing {
        return false;
    }
    let close = edges.close.unwrap_or(element.len());
    let body = &element[edges.body_start..close];
    let mut cursor = 0usize;
    let mut properties = 0usize;
    for (start, end, child) in xml::any_element_spans(body) {
        if !body[cursor..start].trim().is_empty() {
            return false;
        }
        if xml::local_of(&child) != "pPr" {
            return false;
        }
        properties = properties.saturating_add(1);
        cursor = end;
    }
    properties == 1 && body[cursor..].trim().is_empty()
}

/// Build a section's `<w:sectPr>` from a stated page setup, with the header and footer references
/// a created document states.
pub(super) fn sectpr_xml(
    setup: &PageSetup,
    header: Option<&str>,
    footer: Option<&str>,
    first: bool,
) -> Result<String, Failure> {
    let resolved = setup.resolved();
    let (width, height, landscape) = resolved.effective_size()?;
    let mut out = String::from("<w:sectPr>");
    if let Some(id) = header {
        let _ = write!(out, "<w:headerReference w:type=\"default\" r:id=\"{id}\"/>");
    }
    if let Some(id) = footer {
        let _ = write!(out, "<w:footerReference w:type=\"default\" r:id=\"{id}\"/>");
    }
    if let Some(start) = resolved.start.filter(|_| !first) {
        let _ = write!(out, "<w:type w:val=\"{}\"/>", start.as_ooxml());
    }
    out.push_str(&page_size_xml("w:", width, height, landscape));
    out.push_str(&page_margins_xml("w:", &resolved));
    if let Some(columns) = resolved.columns {
        let columns = ColumnsSetup {
            count: Some(columns.count.unwrap_or(1)),
            ..columns
        };
        out.push_str(&write_columns(None, columns, "w:"));
    }
    let _ = write!(
        out,
        "<w:pgNumType/><w:docGrid w:linePitch=\"{}\"/></w:sectPr>",
        js_number(js_round(CREATED_LINE_PITCH_TWIPS))
    );
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    const DOC: &str = concat!(
        r#"<w:document xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main"><w:body>"#,
        r#"<w:p><w:r><w:t>Hi</w:t></w:r></w:p>"#,
        r#"<w:sectPr><w:pgSz w:w="11906" w:h="16838"/>"#,
        r#"<w:pgMar w:top="1440" w:right="1440" w:bottom="1440" w:left="1440" w:header="708" w:footer="708" w:gutter="0"/>"#,
        r#"</w:sectPr></w:body></w:document>"#,
    );

    /// Every live section's page setup, read back from the document.
    fn live_sections(xml_text: &str) -> Vec<PageSetup> {
        super::super::blocks::section_tag_spans(xml_text)
            .into_iter()
            .map(|(start, end)| read_section(&xml_text[start..end]))
            .collect()
    }

    /// The live section's `<w:cols>` attributes and explicit column widths, read back.
    fn columns_of(xml_text: &str) -> (Option<String>, Option<String>, Option<String>, Vec<String>) {
        let spans = super::super::blocks::section_tag_spans(xml_text);
        let body = xml::element_parts(&xml_text[spans[0].0..spans[0].1], "w:sectPr")
            .map(|parts| parts.body)
            .unwrap_or_default();
        let Some(cols) = xml::direct_child(&body, "w:cols") else {
            return (None, None, None, Vec::new());
        };
        let attr = |name: &str| xml::attribute_value(&cols.text, name).map(str::to_string);
        let widths = xml::tag_pattern("w:col")
            .find_iter(&cols.text)
            .filter(|found| !found.as_str().starts_with("</"))
            .filter_map(|found| xml::attribute_value(found.as_str(), "w:w").map(str::to_string))
            .collect();
        (attr("w:num"), attr("w:space"), attr("w:equalWidth"), widths)
    }

    #[test]
    fn page_setup_states_orientation_and_margins() {
        let edit = json!({
            "op": "page_setup",
            "orientation": "landscape",
            "margins": { "unit": "in", "left": 0.5 }
        });
        let out = page_setup_edit(DOC, &edit).expect("a page setup");
        let setup = live_sections(&out)[0];
        assert_eq!(setup.width, Some(16_838.0));
        assert_eq!(setup.height, Some(11_906.0));
        assert_eq!(setup.orientation, Some(true));
        assert_eq!(setup.left, Some(720.0));
        assert_eq!(setup.right, Some(1440.0));
    }

    #[test]
    fn margins_that_leave_no_text_area_are_refused() {
        let edit = json!({
            "op": "page_setup",
            "margins": { "left": 600, "right": 600 }
        });
        let failure = page_setup_edit(DOC, &edit).expect_err("no text area");
        assert!(failure.reason.contains("no text area"), "{failure:?}");
    }

    #[test]
    fn a_section_is_named_by_its_number() {
        let edit = json!({ "op": "page_setup", "section": 2 });
        let failure = page_setup_edit(DOC, &edit).expect_err("no second section");
        assert!(failure.reason.contains("no section 2"), "{failure:?}");
    }

    #[test]
    fn page_setup_gives_a_document_without_a_section_its_default_one() {
        let document = format!(
            r#"<w:document xmlns:w="{}"><w:body><w:p><w:r><w:t>One</w:t></w:r></w:p></w:body></w:document>"#,
            super::super::Dialect::Transitional.word_ns()
        );
        let edit = json!({ "op": "page_setup", "size": "Letter" });
        let out = page_setup_edit(&document, &edit).expect("a page setup");
        let sections = live_sections(&out);
        assert_eq!(sections.len(), 1);
        assert_eq!(sections[0].width, Some(12_240.0));
        assert_eq!(sections[0].height, Some(15_840.0));
        let failure = page_setup_edit(&document, &json!({ "op": "page_setup", "section": 2 }))
            .expect_err("only the default section exists");
        assert!(failure.reason.contains("no section 2"), "{failure:?}");
    }

    #[test]
    fn a_paper_name_or_dimensions_state_the_size() {
        let by_name = parse_page_fields(json!({ "size": "Letter" }).as_object().unwrap())
            .expect("a paper name");
        assert_eq!(by_name.width, Some(12_240.0));
        let by_size = parse_page_fields(
            json!({ "size": { "width": 500, "height": 700 } })
                .as_object()
                .unwrap(),
        )
        .expect("dimensions");
        assert_eq!(by_size.width, Some(10_000.0));
    }

    #[test]
    fn an_unknown_paper_name_is_refused() {
        let failure = parse_page_fields(json!({ "size": "A0" }).as_object().unwrap())
            .expect_err("an unknown paper");
        assert!(failure.reason.contains("unknown paper size"), "{failure:?}");
    }

    const SELF_CLOSING: &str = concat!(
        r#"<w:document xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main"><w:body>"#,
        r#"<w:p><w:r><w:t>One</w:t></w:r></w:p>"#,
        r#"<w:sectPr/></w:body></w:document>"#,
    );

    #[test]
    fn page_setup_expands_a_self_closing_section() {
        let edit = json!({
            "op": "page_setup",
            "size": "Letter",
            "orientation": "landscape"
        });
        let out = page_setup_edit(SELF_CLOSING, &edit).expect("a page setup");
        let sections = live_sections(&out);
        assert_eq!(sections.len(), 1);
        assert_eq!(sections[0].width, Some(15_840.0));
        assert_eq!(sections[0].height, Some(12_240.0));
        assert_eq!(sections[0].orientation, Some(true));
        assert_eq!(sections[0].left, Some(1440.0));
    }

    #[test]
    fn section_break_after_a_self_closing_section_keeps_one_body_section() {
        let edit = json!({
            "op": "section_break",
            "after": "One",
            "size": "Letter",
            "orientation": "landscape"
        });
        let out = section_break_edit(SELF_CLOSING, &edit).expect("a section break");
        let sections = super::super::blocks::document_sections(&out);
        assert_eq!(sections.len(), 2);
        assert!(sections[0].paragraph.is_some());
        assert!(sections[1].paragraph.is_none());
        let tail = read_section(&out[sections[1].section.0..sections[1].section.1]);
        assert_eq!(tail.width, Some(15_840.0));
        assert_eq!(tail.height, Some(12_240.0));
        assert_eq!(tail.orientation, Some(true));
    }

    #[test]
    fn a_historical_section_inside_a_property_change_is_left_alone() {
        let doc = concat!(
            r#"<w:document xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main"><w:body>"#,
            r#"<w:p><w:r><w:t>Hi</w:t></w:r></w:p>"#,
            r#"<w:sectPr><w:pgSz w:w="11906" w:h="16838"/>"#,
            r#"<w:pgMar w:top="1440" w:right="1440" w:bottom="1440" w:left="1440" w:header="708" w:footer="708" w:gutter="0"/>"#,
            r#"<w:sectPrChange w:id="1" w:author="A"><w:sectPr>"#,
            r#"<w:pgSz w:w="12240" w:h="15840"/>"#,
            r#"<w:pgMar w:top="720" w:right="720" w:bottom="720" w:left="720" w:header="708" w:footer="708" w:gutter="0"/>"#,
            r#"</w:sectPr></w:sectPrChange></w:sectPr></w:body></w:document>"#,
        );
        let out = page_setup_edit(
            doc,
            &json!({ "op": "page_setup", "orientation": "landscape" }),
        )
        .expect("a page setup");
        let live = live_sections(&out);
        assert_eq!(live.len(), 1);
        assert_eq!(live[0].width, Some(16_838.0));
        assert_eq!(live[0].height, Some(11_906.0));
        let change = xml::first_element(&out, "w:sectPrChange").expect("the historical change");
        let historical = xml::first_element(&change.text, "w:sectPr").expect("its section");
        let historical = read_section(&historical.text);
        assert_eq!(historical.width, Some(12_240.0));
        assert_eq!(historical.height, Some(15_840.0));
        let failure = page_setup_edit(doc, &json!({ "op": "page_setup", "section": 2 }))
            .expect_err("one live section");
        assert!(failure.reason.contains("the document has 1"), "{failure:?}");
    }

    #[test]
    fn a_page_setup_keeps_the_columns_it_does_not_state() {
        let doc = concat!(
            r#"<w:document xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main"><w:body>"#,
            r#"<w:p><w:r><w:t>Hi</w:t></w:r></w:p>"#,
            r#"<w:sectPr><w:pgSz w:w="11906" w:h="16838"/>"#,
            r#"<w:pgMar w:top="1440" w:right="1440" w:bottom="1440" w:left="1440" w:header="708" w:footer="708" w:gutter="0"/>"#,
            r#"<w:cols w:num="2" w:space="720" w:equalWidth="0"><w:col w:w="5300"/><w:col w:w="3000"/></w:cols>"#,
            r#"</w:sectPr></w:body></w:document>"#,
        );
        let out = page_setup_edit(
            doc,
            &json!({ "op": "page_setup", "orientation": "landscape" }),
        )
        .expect("a page setup");
        assert_eq!(
            columns_of(&out),
            (
                Some("2".to_string()),
                Some("720".to_string()),
                Some("0".to_string()),
                vec!["5300".to_string(), "3000".to_string()]
            )
        );
        let spaced = page_setup_edit(
            doc,
            &json!({ "op": "page_setup", "columns": { "space": 100 } }),
        )
        .expect("a column space");
        assert_eq!(
            columns_of(&spaced),
            (
                Some("2".to_string()),
                Some("2000".to_string()),
                Some("0".to_string()),
                vec!["5300".to_string(), "3000".to_string()]
            )
        );
        let counted = page_setup_edit(
            doc,
            &json!({ "op": "page_setup", "columns": { "count": 3 } }),
        )
        .expect("a column count");
        assert_eq!(
            columns_of(&counted),
            (
                Some("3".to_string()),
                Some("720".to_string()),
                None,
                Vec::new()
            )
        );
    }

    #[test]
    fn stating_dimensions_alone_chooses_the_orientation() {
        let doc = concat!(
            r#"<w:document xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main"><w:body>"#,
            r#"<w:p><w:r><w:t>Hi</w:t></w:r></w:p>"#,
            r#"<w:sectPr><w:pgSz w:w="11906" w:h="16838" w:orient="portrait"/>"#,
            r#"<w:pgMar w:top="1440" w:right="1440" w:bottom="1440" w:left="1440" w:header="708" w:footer="708" w:gutter="0"/>"#,
            r#"</w:sectPr></w:body></w:document>"#,
        );
        let out = page_setup_edit(
            doc,
            &json!({ "op": "page_setup", "size": { "width": 792, "height": 612 } }),
        )
        .expect("a dimensioned page");
        let setup = live_sections(&out)[0];
        assert_eq!(setup.width, Some(15_840.0));
        assert_eq!(setup.height, Some(12_240.0));
        assert_eq!(setup.orientation, Some(true));
    }

    #[test]
    fn a_section_break_after_a_section_ending_paragraph_adds_no_empty_section() {
        let doc = concat!(
            r#"<w:document xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main"><w:body>"#,
            r#"<w:p><w:pPr><w:sectPr><w:pgSz w:w="11906" w:h="16838"/><w:pgMar w:top="1440" w:right="1440" w:bottom="1440" w:left="1440"/></w:sectPr></w:pPr><w:r><w:t>One</w:t></w:r></w:p>"#,
            r#"<w:p><w:r><w:t>Two</w:t></w:r></w:p>"#,
            r#"<w:sectPr><w:pgSz w:w="11906" w:h="16838"/><w:pgMar w:top="1440" w:right="1440" w:bottom="1440" w:left="1440"/></w:sectPr>"#,
            r#"</w:body></w:document>"#,
        );
        let out = section_break_edit(
            doc,
            &json!({ "op": "section_break", "after": "One", "orientation": "landscape" }),
        )
        .expect("a section break");
        let sections = super::super::blocks::document_sections(&out);
        assert_eq!(sections.len(), 2);
        let paragraphs: Vec<String> = super::super::text::docx_paragraph_texts(&out)
            .expect("the paragraphs")
            .into_iter()
            .map(|paragraph| paragraph.text)
            .collect();
        assert_eq!(paragraphs, ["One", "Two"]);
        let second = read_section(&out[sections[1].section.0..sections[1].section.1]);
        assert_eq!(second.width, Some(16_838.0));
        assert_eq!(second.height, Some(11_906.0));
        assert_eq!(second.orientation, Some(true));
    }

    #[test]
    fn a_section_break_after_a_section_ending_paragraph_without_a_body_section_adds_none() {
        let doc = concat!(
            r#"<w:document xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main"><w:body>"#,
            r#"<w:p><w:pPr><w:sectPr><w:pgSz w:w="11906" w:h="16838"/><w:pgMar w:top="1440" w:right="1440" w:bottom="1440" w:left="1440"/></w:sectPr></w:pPr><w:r><w:t>One</w:t></w:r></w:p>"#,
            r#"</w:body></w:document>"#,
        );
        let out = section_break_edit(
            doc,
            &json!({ "op": "section_break", "after": "One", "orientation": "landscape" }),
        )
        .expect("a section break");
        let sections = super::super::blocks::document_sections(&out);
        assert_eq!(sections.len(), 2);
        assert!(sections[0].paragraph.is_some());
        assert!(sections[1].paragraph.is_none());
        let paragraphs: Vec<String> = super::super::text::docx_paragraph_texts(&out)
            .expect("the paragraphs")
            .into_iter()
            .map(|paragraph| paragraph.text)
            .collect();
        assert_eq!(paragraphs, ["One"]);
        let second = read_section(&out[sections[1].section.0..sections[1].section.1]);
        assert_eq!(second.width, Some(16_838.0));
        assert_eq!(second.height, Some(11_906.0));
        assert_eq!(second.orientation, Some(true));
    }

    #[test]
    fn a_section_break_reuses_a_final_empty_break_paragraph() {
        let doc = concat!(
            r#"<w:document xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main"><w:body>"#,
            r#"<w:p><w:r><w:t>One</w:t></w:r></w:p>"#,
            r#"<w:p><w:pPr><w:sectPr><w:pgSz w:w="11906" w:h="16838"/><w:pgMar w:top="1440" w:right="1440" w:bottom="1440" w:left="1440"/></w:sectPr></w:pPr></w:p>"#,
            r#"</w:body></w:document>"#,
        );
        let out = section_break_edit(
            doc,
            &json!({ "op": "section_break", "after": "One", "orientation": "landscape" }),
        )
        .expect("a section break");
        let sections = super::super::blocks::document_sections(&out);
        assert_eq!(sections.len(), 2);
        let paragraphs: Vec<String> = super::super::text::docx_paragraph_texts(&out)
            .expect("the paragraphs")
            .into_iter()
            .map(|paragraph| paragraph.text)
            .collect();
        assert_eq!(paragraphs, ["One", ""]);
        let second = read_section(&out[sections[1].section.0..sections[1].section.1]);
        assert_eq!(second.width, Some(16_838.0));
        assert_eq!(second.height, Some(11_906.0));
        assert_eq!(second.orientation, Some(true));
    }

    #[test]
    fn a_section_break_after_the_last_content_paragraph_reuses_the_break_paragraph() {
        let doc = concat!(
            r#"<w:document xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main"><w:body>"#,
            r#"<w:p><w:r><w:t>One</w:t></w:r></w:p>"#,
            r#"<w:p><w:pPr><w:sectPr><w:pgSz w:w="11906" w:h="16838"/><w:pgMar w:top="1440" w:right="1440" w:bottom="1440" w:left="1440"/></w:sectPr></w:pPr></w:p>"#,
            r#"<w:p><w:r><w:t>Two</w:t></w:r></w:p>"#,
            r#"<w:sectPr><w:pgSz w:w="11906" w:h="16838"/><w:pgMar w:top="1440" w:right="1440" w:bottom="1440" w:left="1440"/></w:sectPr>"#,
            r#"</w:body></w:document>"#,
        );
        let out = section_break_edit(
            doc,
            &json!({ "op": "section_break", "after": "One", "orientation": "landscape" }),
        )
        .expect("a section break");
        let sections = super::super::blocks::document_sections(&out);
        assert_eq!(sections.len(), 2);
        assert!(sections[0].paragraph.is_some());
        assert!(sections[1].paragraph.is_none());
        let paragraphs: Vec<String> = super::super::text::docx_paragraph_texts(&out)
            .expect("the paragraphs")
            .into_iter()
            .map(|paragraph| paragraph.text)
            .collect();
        assert_eq!(paragraphs, ["One", "", "Two"]);
        let second = read_section(&out[sections[1].section.0..sections[1].section.1]);
        assert_eq!(second.width, Some(16_838.0));
        assert_eq!(second.height, Some(11_906.0));
        assert_eq!(second.orientation, Some(true));
    }

    #[test]
    fn a_reused_section_break_takes_the_default_next_page_start() {
        let doc = concat!(
            r#"<w:document xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main"><w:body>"#,
            r#"<w:p><w:pPr><w:sectPr><w:pgSz w:w="11906" w:h="16838"/><w:pgMar w:top="1440" w:right="1440" w:bottom="1440" w:left="1440"/></w:sectPr></w:pPr><w:r><w:t>One</w:t></w:r></w:p>"#,
            r#"<w:p><w:r><w:t>Two</w:t></w:r></w:p>"#,
            r#"<w:sectPr><w:type w:val="continuous"/><w:pgSz w:w="11906" w:h="16838"/><w:pgMar w:top="1440" w:right="1440" w:bottom="1440" w:left="1440"/></w:sectPr>"#,
            r#"</w:body></w:document>"#,
        );
        let out = section_break_edit(
            doc,
            &json!({ "op": "section_break", "after": "One", "orientation": "landscape" }),
        )
        .expect("a section break");
        let sections = super::super::blocks::document_sections(&out);
        let second_xml = &out[sections[1].section.0..sections[1].section.1];
        assert!(
            xml::local_element_pattern("type")
                .find_iter(second_xml)
                .any(|found| {
                    xml::local_attribute_value(found.as_str(), "val") == Some("nextPage")
                }),
            "{second_xml}"
        );
        let second = read_section(second_xml);
        assert_eq!(second.orientation, Some(true));
    }

    #[test]
    fn a_reused_break_paragraph_takes_the_default_next_page_start() {
        let doc = concat!(
            r#"<w:document xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main"><w:body>"#,
            r#"<w:p><w:r><w:t>One</w:t></w:r></w:p>"#,
            r#"<w:p><w:pPr><w:sectPr><w:pgSz w:w="11906" w:h="16838"/><w:pgMar w:top="1440" w:right="1440" w:bottom="1440" w:left="1440"/></w:sectPr></w:pPr></w:p>"#,
            r#"<w:p><w:r><w:t>Two</w:t></w:r></w:p>"#,
            r#"<w:sectPr><w:type w:val="continuous"/><w:pgSz w:w="11906" w:h="16838"/><w:pgMar w:top="1440" w:right="1440" w:bottom="1440" w:left="1440"/></w:sectPr>"#,
            r#"</w:body></w:document>"#,
        );
        let out = section_break_edit(
            doc,
            &json!({ "op": "section_break", "after": "One", "orientation": "landscape" }),
        )
        .expect("a section break");
        let sections = super::super::blocks::document_sections(&out);
        let second_xml = &out[sections[1].section.0..sections[1].section.1];
        assert!(
            xml::local_element_pattern("type")
                .find_iter(second_xml)
                .any(|found| {
                    xml::local_attribute_value(found.as_str(), "val") == Some("nextPage")
                }),
            "{second_xml}"
        );
        assert_eq!(read_section(second_xml).orientation, Some(true));
    }

    #[test]
    fn a_prefixed_section_keeps_its_prefix() {
        let doc = concat!(
            r#"<x:document xmlns:x="urn:w" xmlns:r="urn:rel"><x:body>"#,
            r#"<x:p><x:r><x:t>Hi</x:t></x:r></x:p>"#,
            r#"<x:sectPr><x:pgSz x:w="11906" x:h="16838"/>"#,
            r#"<x:pgMar x:top="1440" x:right="1440" x:bottom="1440" x:left="1440"/>"#,
            r#"</x:sectPr></x:body></x:document>"#,
        );
        let out = page_setup_edit(
            doc,
            &json!({ "op": "page_setup", "orientation": "landscape" }),
        )
        .expect("a page setup");
        assert!(!out.contains("<w:"), "{out}");
        let setup = live_sections(&out)[0];
        assert_eq!(setup.width, Some(16_838.0));
        assert_eq!(setup.height, Some(11_906.0));
        assert_eq!(setup.orientation, Some(true));
    }

    #[test]
    fn a_column_count_removes_paired_column_elements() {
        let doc = concat!(
            r#"<w:document xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main"><w:body>"#,
            r#"<w:p><w:r><w:t>Hi</w:t></w:r></w:p>"#,
            r#"<w:sectPr><w:pgSz w:w="11906" w:h="16838"/>"#,
            r#"<w:pgMar w:top="1440" w:right="1440" w:bottom="1440" w:left="1440" w:header="708" w:footer="708" w:gutter="0"/>"#,
            r#"<w:cols w:num="2" w:equalWidth="0"><w:col w:w="5300"></w:col><w:col w:w="3000"></w:col></w:cols>"#,
            r#"</w:sectPr></w:body></w:document>"#,
        );
        let out = page_setup_edit(
            doc,
            &json!({ "op": "page_setup", "columns": { "count": 3 } }),
        )
        .expect("a column count");
        assert_eq!(
            columns_of(&out),
            (Some("3".to_string()), None, None, Vec::new())
        );
    }

    #[test]
    fn a_single_explicit_column_width_is_read() {
        let section = concat!(
            r#"<w:sectPr><w:pgSz w:w="11906" w:h="16838"/>"#,
            r#"<w:pgMar w:top="1440" w:right="1440" w:bottom="1440" w:left="1440"/>"#,
            r#"<w:cols w:num="1"><w:col w:w="4000"/></w:cols></w:sectPr>"#,
        );
        let page = read_section(section).page();
        assert_eq!(section_column(&page, section), Some((72.0, 200.0)));
    }

    #[test]
    fn a_named_paper_size_chooses_orientation_like_dimensions() {
        let doc = concat!(
            r#"<w:document xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main"><w:body>"#,
            r#"<w:p><w:r><w:t>Hi</w:t></w:r></w:p>"#,
            r#"<w:sectPr><w:pgSz w:w="16838" w:h="11906" w:orient="landscape"/>"#,
            r#"<w:pgMar w:top="1440" w:right="1440" w:bottom="1440" w:left="1440" w:header="708" w:footer="708" w:gutter="0"/>"#,
            r#"</w:sectPr></w:body></w:document>"#,
        );
        let named = page_setup_edit(doc, &json!({ "op": "page_setup", "size": "Letter" }))
            .expect("a named paper");
        let dimensions = page_setup_edit(
            doc,
            &json!({ "op": "page_setup", "size": { "width": 612, "height": 792 } }),
        )
        .expect("dimensioned paper");
        assert_eq!(live_sections(&named), live_sections(&dimensions));
    }

    #[test]
    fn an_unbounded_size_falls_back_and_a_tiny_size_is_not_zero_rounded() {
        let huge = r#"<w:sectPr><w:pgSz w:w="1e300" w:h="1e300"/></w:sectPr>"#;
        let setup = read_section(huge);
        assert_eq!(setup.width, Some(CREATED_PAGE.width));
        let malformed = r#"<w:sectPr><w:pgSz w:w="0" w:h="-100"/></w:sectPr>"#;
        let setup = read_section(malformed);
        assert_eq!(setup.width, Some(0.0));
        assert_eq!(setup.height, Some(-100.0));
        let section = super::SectionXml::new("w:sectPr", malformed);
        let defaults = super::super::layout::read::Page::defaults();
        let (page, _) = super::super::layout::read::page_of(Some(&section), defaults);
        assert_eq!(page.width, 0.0);
        assert_eq!(page.height, -5.0);
        let tiny = page_size_xml("w:", 0.1, 0.1, false);
        assert!(tiny.contains("w:w=\"1\""), "{tiny}");
        assert!(tiny.contains("w:h=\"1\""), "{tiny}");
    }

    #[test]
    fn an_unprefixed_section_keeps_its_own_root_name() {
        let section = r#"<sectPr><pgSz w:w="11906" w:h="16838"/></sectPr>"#;
        let setup = PageSetup {
            orientation: Some(true),
            ..PageSetup::default()
        };
        let out = apply_to_section(section, &setup, super::super::Dialect::Transitional)
            .expect("a section");
        assert!(out.starts_with("<sectPr"), "{out}");
        assert!(out.ends_with("</sectPr>"), "{out}");
        assert!(xml::element_parts_local(&out, "sectPr").is_some(), "{out}");
    }
}
