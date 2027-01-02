//! Chart creation, change and removal on a slide.

use std::collections::{HashMap, HashSet};
use std::sync::{Arc, LazyLock};

use regex::Regex;
use serde_json::Value;

use super::super::chart::{
    ChartChange, ChartContent, GROUPING_KEY, Grouping, Kind, LiteralValue, SERIES_KEY, SeriesData,
    TITLE_KEY, TitleChange, anchor_name, build_chart_space, capped_chart_parts, chart_label,
    chart_missing_failure, chart_number, chart_part_count, edit_chart_space, existing_kind_failure,
    external_data_spot, next_chart_part, parse_chart_name, parse_chart_part, parse_grouping,
    parse_kind, parse_legend, parse_literal_source, parse_series_list, referencing_parts,
    request_chart_name, reserve_chart_name, slide_chart_data, validate_series_requests,
};
use super::super::text::tag_spans;
use super::super::{
    Dialect, Editor, edit_text, in_span, js_number, js_round, opc, span_bounds, stringified,
};
use super::draw::shape_tree_end;
use super::text::SLIDE_SHAPE_TREE;
use super::{addressed_slide, slide_parts, slide_size};
use crate::operation::Failure;
use crate::package::family::{
    CHART_CONTENT_TYPE, EMBEDDED_XLSX_CONTENT_TYPE, PPTX_CHARTS_PREFIX, PPTX_EMBEDDINGS_PREFIX,
    REL_BASE, REL_CHART, REL_CHART_EX, REL_PACKAGE,
};
use crate::package::rels::Relationship;
use crate::support::{neutralized_name, part_directory, rels_part_for, resolve_part};
use crate::vocabulary::{
    chart_default_height_fraction, chart_default_legend, chart_default_width_fraction,
    chart_default_x_fraction, chart_default_y_fraction, slide_position_fraction,
    slide_size_fraction, vocabulary,
};
use crate::writing::package::CONTENT_TYPES;
use crate::writing::xml;

const COUNT_KEY: &str = "count";

/// The directory a chart's user-shapes drawing part lives under.
const PPTX_DRAWINGS_PREFIX: &str = "ppt/drawings/";

/// A slide `<p:graphicFrame>` or a drawing graphic frame under any namespace prefix.
static GRAPHIC_FRAME: LazyLock<Arc<Regex>> =
    LazyLock::new(|| xml::local_tag_pattern("graphicFrame"));
/// The top-level shape element families a created slide holds, under any namespace prefix.
static SLIDE_SHAPES: LazyLock<Arc<Regex>> = LazyLock::new(|| {
    let names = "sp|graphicFrame|pic|grpSp|cxnSp";
    xml::tag_pattern(&format!(r"(?:[A-Za-z_][\w.-]*:)?(?:{names})"))
});

/// One chart frame a slide draws, in document order.
#[derive(Clone)]
struct ChartFrame {
    start: usize,
    end: usize,
    name: Option<String>,
    part: Option<String>,
}

/// `pptx_edit`'s `add_chart`: a new chart part with its embedded workbook, wired to the slide and
/// placed as the slide's last shape.
///
/// # Errors
///
/// A field is faulty, the slide or its shape tree is missing, or a bound is exceeded.
pub(super) fn add_chart(editor: &mut Editor, edit: &Value) -> Result<(), Failure> {
    add_chart_at(editor, edit, None)
}

/// [`add_chart`], inserting the frame after `insert_after` existing top-level shapes when a created
/// deck places it in its content order.
#[expect(
    clippy::too_many_lines,
    reason = "the chart, its frame and its embedded workbook are decoded, validated and written in one place"
)]
pub(super) fn add_chart_at(
    editor: &mut Editor,
    edit: &Value,
    insert_after: Option<usize>,
) -> Result<(), Failure> {
    let marks = &vocabulary().marks;
    let (_, slide_part) = addressed_slide(editor, edit.get("slide"))?;
    let kind = parse_kind(edit.get("kind"))?;
    let grouping = parse_grouping(edit.get(GROUPING_KEY), kind)?;
    let title = match edit.get(TITLE_KEY).filter(|value| !value.is_null()) {
        None => None,
        Some(value) => Some(edit_text(Some(value), TITLE_KEY)?),
    };
    let legend = parse_legend(edit.get("legend"))?.unwrap_or(*chart_default_legend());
    let stated_name = parse_chart_name(edit.get("name"))?;
    let count = chart_part_count(editor, PPTX_CHARTS_PREFIX).saturating_add(1);
    let max = vocabulary().limits.chart_parts_max;
    if count > max {
        return Err(Failure::usage(marks.format(
            "edit_chart_parts_count",
            &[(COUNT_KEY, &count.to_string()), ("max", &max.to_string())],
        )));
    }
    let existing_names = chart_anchor_names(editor)?;
    let name = reserve_chart_name(stated_name, &existing_names)?;
    let slide_xml = editor.read(&slide_part)?.unwrap_or_default();
    if shape_tree_end(&slide_xml).is_none() {
        return Err(Failure::usage(
            marks.get("edit_pptx_no_shape_tree_chart").to_string(),
        ));
    }
    let chart_part = next_chart_part(editor, PPTX_CHARTS_PREFIX)?;
    let dialect = Dialect::of(&slide_xml);
    let categories = chart_categories(kind, edit.get("categories"), "categories")?;
    let Some(series_value) = edit.get(SERIES_KEY).filter(|value| !value.is_null()) else {
        return Err(Failure::usage(
            marks.get("edit_chart_data_missing").to_string(),
        ));
    };
    let series = parse_series_list(Some(series_value), false)?;
    validate_series_requests(kind, categories.as_deref(), &series)?;
    let workbook = slide_chart_data(
        kind,
        if kind.uses_x() {
            None
        } else {
            categories.as_deref()
        },
        &series,
    )?;

    let position = slide_position_fraction();
    let size = slide_size_fraction();
    let x_fraction = chart_fraction(
        edit.get("x_fraction"),
        "x_fraction",
        position,
        *chart_default_x_fraction(),
    )?;
    let y_fraction = chart_fraction(
        edit.get("y_fraction"),
        "y_fraction",
        position,
        *chart_default_y_fraction(),
    )?;
    let width_fraction = chart_fraction(
        edit.get("width_fraction"),
        "width_fraction",
        size,
        *chart_default_width_fraction(),
    )?;
    let height_fraction = chart_fraction(
        edit.get("height_fraction"),
        "height_fraction",
        size,
        *chart_default_height_fraction(),
    )?;
    let slide = slide_size(editor);
    let placement = Placement {
        x: js_round(x_fraction * slide.0),
        y: js_round(y_fraction * slide.1),
        cx: js_round(width_fraction * slide.0).max(1.0),
        cy: js_round(height_fraction * slide.1).max(1.0),
    };

    let resolved = workbook.series;
    let workbook_bytes = workbook.bytes;
    let content = ChartContent {
        kind,
        grouping: grouping.unwrap_or(Grouping::Clustered),
        title,
        legend,
        series: resolved,
    };
    let chart_xml = chart_part_xml(&content, dialect);
    let embed_part = next_embedding_part(editor);
    let embedding = embed_part
        .strip_prefix(PPTX_EMBEDDINGS_PREFIX)
        .unwrap_or(&embed_part);
    let chart_rels_part = rels_part_for(&chart_part);
    let package_rel_type = dialect.relationship_type(&format!("{REL_BASE}{REL_PACKAGE}"));
    let rels_xml = opc::fresh_rels(&opc::relationship_element(
        "rId1",
        &package_rel_type,
        &format!("../embeddings/{embedding}"),
    ));
    editor.add(&chart_part, chart_xml)?;
    editor.add(&chart_rels_part, rels_xml)?;
    editor.add_bytes(&embed_part, workbook_bytes)?;
    editor.part_edit(CONTENT_TYPES, |xml_text| {
        let text = opc::with_override(xml_text, &chart_part, CHART_CONTENT_TYPE)?;
        opc::with_override(&text, &embed_part, EMBEDDED_XLSX_CONTENT_TYPE)
    })?;
    let rid = opc::add_relationship(
        editor,
        &slide_part,
        &format!("{REL_BASE}{REL_CHART}"),
        &chart_part,
    )?
    .id;
    editor.part_edit_with(&slide_part, |xml_text, editor| {
        let dialect = Dialect::of(xml_text);
        let requests = [
            ("p", dialect.uri("p")),
            ("a", dialect.uri("a")),
            ("c", dialect.uri("c")),
            ("r", dialect.relationship_ns()),
        ];
        let (namespaced, prefixes) =
            opc::with_namespaces_charged(editor, xml_text, "p:sld", &requests)?;
        let [p, a, c, r]: [opc::NamespaceUse; 4] = prefixes
            .try_into()
            .map_err(|_| Failure::engine())?;
        let declarations = format!(
            "{}{}{}{}",
            p.declaration(),
            a.declaration(),
            c.declaration(),
            r.declaration()
        );
        let Some(at) = chart_insertion(&namespaced, insert_after) else {
            return Err(Failure::usage(
                marks.get("edit_pptx_no_shape_tree_chart").to_string(),
            ));
        };
        let shape_id = xml::next_shape_id(&namespaced, "p");
        let name = crate::support::escaped_x_string_attribute(&name);
        let frame = format!(
            concat!(
                r#"<{p}:graphicFrame{declarations}><{p}:nvGraphicFramePr><{p}:cNvPr id="{id}" name="{name}"/>"#,
                r#"<{p}:cNvGraphicFramePr><{a}:graphicFrameLocks noGrp="1"/></{p}:cNvGraphicFramePr><{p}:nvPr/></{p}:nvGraphicFramePr>"#,
                r#"<{p}:xfrm><{a}:off x="{x}" y="{y}"/><{a}:ext cx="{cx}" cy="{cy}"/></{p}:xfrm>"#,
                r#"<{a}:graphic><{a}:graphicData uri="{uri}"><{c}:chart {r}:id="{rid}"/></{a}:graphicData></{a}:graphic>"#,
                r#"</{p}:graphicFrame>"#,
            ),
            p = p,
            a = a,
            c = c,
            r = r,
            declarations = declarations,
            id = shape_id,
            name = name,
            x = js_number(placement.x),
            y = js_number(placement.y),
            cx = js_number(placement.cx),
            cy = js_number(placement.cy),
            uri = dialect.uri("c"),
            rid = rid,
        );
        Ok(xml::replace_span(&namespaced, (at, at), &frame))
    })
}

/// `pptx_edit`'s `edit_chart`: change a chart's kind, grouping, title, legend or series data.
#[expect(
    clippy::too_many_lines,
    reason = "a chart change reads every field and applies the rebuilt part in one place"
)]
pub(super) fn edit_chart(editor: &mut Editor, edit: &Value) -> Result<(), Failure> {
    let marks = &vocabulary().marks;
    let (slide_index, slide_part) = addressed_slide(editor, edit.get("slide"))?;
    let slide_xml = editor.read(&slide_part)?.unwrap_or_default();
    let slide_rels = editor
        .read(&rels_part_for(&slide_part))?
        .unwrap_or_default();
    let frames = slide_chart_frames(&slide_xml, &slide_rels, part_directory(&slide_part));
    let capped = capped_chart_parts(editor, PPTX_CHARTS_PREFIX);
    let (index, frame, chart_part) =
        select_chart(edit.get("chart"), &frames, slide_index + 1, &capped)?;
    if !editor.holds(chart_part) {
        return Err(Failure::usage(
            marks.format("edit_chart_unreadable", &[("part", chart_part)]),
        ));
    }
    let Some(text) = editor.read(chart_part)? else {
        return Err(Failure::usage(
            marks.format("edit_chart_unreadable", &[("part", chart_part)]),
        ));
    };
    let chart = parse_chart_part(&text, chart_part)?;
    let chart_label = frame_label(frame, index);
    if chart.kind().is_none() {
        return Err(existing_kind_failure(&chart_label, chart.kind_word()));
    }
    let kind_change = match edit.get("kind").filter(|value| !value.is_null()) {
        None => None,
        Some(value) => Some(parse_kind(Some(value))?),
    };
    let categories_value = edit.get("categories").filter(|value| !value.is_null());
    let series_value = edit.get(SERIES_KEY).filter(|value| !value.is_null());
    let grouping_value = edit.get(GROUPING_KEY).filter(|value| !value.is_null());
    let data_stated = categories_value.is_some() || series_value.is_some();
    let kind_changes = kind_change.is_some() && kind_change != chart.kind();
    if chart.plots() > 1 && (kind_changes || data_stated || grouping_value.is_some()) {
        return Err(Failure::usage(
            marks.format("edit_chart_combo", &[("chart", &chart_label)]),
        ));
    }
    let grouping_change = if grouping_value.is_some() {
        let kind = kind_change.or(chart.kind()).ok_or_else(Failure::engine)?;
        parse_grouping(grouping_value, kind)?
    } else {
        None
    };
    let mut series_change: Option<Vec<SeriesData>> = None;
    let mut workbook_bytes: Option<Vec<u8>> = None;
    if data_stated {
        let missing = || Failure::usage(marks.get("edit_chart_data_missing").to_string());
        let kind = kind_change.or(chart.kind()).ok_or_else(Failure::engine)?;
        let Some(series_value) = series_value else {
            return Err(missing());
        };
        let categories = if kind.uses_x() {
            match categories_value {
                None => None,
                Some(value) => chart_categories(kind, Some(value), "categories")?,
            }
        } else {
            let Some(value) = categories_value else {
                return Err(missing());
            };
            chart_categories(kind, Some(value), "categories")?
        };
        let series = parse_series_list(Some(series_value), false)?;
        validate_series_requests(kind, categories.as_deref(), &series)?;
        let workbook = slide_chart_data(
            kind,
            if kind.uses_x() {
                None
            } else {
                categories.as_deref()
            },
            &series,
        )?;
        series_change = Some(workbook.series);
        workbook_bytes = Some(workbook.bytes);
    }
    let title_change = match edit.get(TITLE_KEY) {
        None => TitleChange::Unchanged,
        Some(Value::Null) => TitleChange::Remove,
        Some(value) => TitleChange::Set(edit_text(Some(value), TITLE_KEY)?),
    };
    let legend_change = parse_legend(edit.get("legend"))?;
    let change = ChartChange {
        kind: kind_change,
        grouping: grouping_change,
        title: title_change,
        legend: legend_change,
        series: series_change,
    };
    let edited = edit_chart_space(&text, chart_part, chart, &change)?;
    for loss in edited.losses {
        editor.note_for(chart_part, loss, true);
    }
    let chart_xml = if let Some(bytes) = workbook_bytes {
        apply_chart_workbook(editor, chart_part, &edited.xml, bytes)?
    } else {
        edited.xml
    };
    editor.rewrite(chart_part, &text, &chart_xml);
    Ok(())
}

/// `pptx_edit`'s `remove_chart`: detach one chart frame from its slide, removing its part and
/// embedded workbook when nothing else in the package references them.
pub(super) fn remove_chart(editor: &mut Editor, edit: &Value) -> Result<(), Failure> {
    let marks = &vocabulary().marks;
    let (slide_index, slide_part) = addressed_slide(editor, edit.get("slide"))?;
    let slide_xml = editor.read(&slide_part)?.unwrap_or_default();
    let rels_part = rels_part_for(&slide_part);
    let slide_rels_text = editor.read(&rels_part)?;
    let slide_rels = slide_rels_text.as_deref().unwrap_or_default();
    let frames = slide_chart_frames(&slide_xml, slide_rels, part_directory(&slide_part));
    let capped = capped_chart_parts(editor, PPTX_CHARTS_PREFIX);
    let (index, frame, chart_part) =
        select_chart(edit.get("chart"), &frames, slide_index + 1, &capped)?;
    let removed_spans: Vec<(usize, usize)> = frames
        .iter()
        .filter(|candidate| candidate.part.as_deref() == Some(chart_part))
        .map(|candidate| (candidate.start, candidate.end))
        .collect();
    let removed_slide = remove_spans(&slide_xml, &removed_spans);
    editor.rewrite(&slide_part, &slide_xml, &removed_slide);
    let base = part_directory(&slide_part);
    if let Some(rels_text) = slide_rels_text {
        let updated = opc::without_relationships(&rels_text, |rel: &Relationship| {
            !rel.external
                && (rel.kind.ends_with(REL_CHART) || rel.kind.ends_with(REL_CHART_EX))
                && resolve_part(base, &rel.target) == chart_part
        });
        opc::store_relationships(editor, &rels_part, &rels_text, &updated);
    }
    if !editor.holds(chart_part) {
        return Ok(());
    }
    let owners = referencing_parts(editor, chart_part, &[])?;
    if !owners.is_empty() {
        let labels = owner_labels(editor, &owners);
        let where_label = xml::listed(&labels, "and");
        editor.note_for(
            chart_part,
            marks.format(
                "edit_chart_shared",
                &[
                    ("chart", &frame_label(frame, index)),
                    ("where", &where_label),
                ],
            ),
            false,
        );
        return Ok(());
    }
    let chart_rels_part = rels_part_for(chart_part);
    let chart_rels_text = editor.read(&chart_rels_part)?.unwrap_or_default();
    let chart_rels = opc::relationships(&chart_rels_text);
    let base = part_directory(chart_part);
    let mut removed: HashSet<String> = HashSet::new();
    removed.insert(chart_part.to_string());
    for rel in &chart_rels {
        if rel.external {
            continue;
        }
        let target = resolve_part(base, &rel.target);
        if is_chart_side_part(rel, &target)
            && !referenced_elsewhere(editor, &target, &chart_rels_part)?
        {
            removed.insert(target.clone());
        }
    }
    for part in &removed {
        editor.remove(part);
        let rels = rels_part_for(part);
        if rels != chart_rels_part {
            editor.remove(&rels);
        }
    }
    editor.remove(&chart_rels_part);
    let removed: Vec<String> = removed.into_iter().collect();
    opc::remove_overrides(editor, &removed)?;
    opc::prune_default(editor, "xlsx")?;
    Ok(())
}

/// `xml_text` without the byte spans `spans`.
#[must_use]
fn remove_spans(xml_text: &str, spans: &[(usize, usize)]) -> String {
    let mut ordered = spans.to_vec();
    ordered.sort_by_key(|(start, _)| *start);
    let mut out = String::with_capacity(xml_text.len());
    let mut cursor = 0usize;
    for (start, end) in ordered {
        if start >= cursor && end >= start && end <= xml_text.len() {
            out.push_str(&xml_text[cursor..start]);
            cursor = end;
        }
    }
    out.push_str(&xml_text[cursor..]);
    out
}

/// Whether a chart part's relationship target is a side part of that chart.
#[must_use]
fn is_chart_side_part(rel: &Relationship, target: &str) -> bool {
    let kind = rel.kind.to_ascii_lowercase();
    let lower = target.to_ascii_lowercase();
    rel.kind.ends_with(REL_PACKAGE)
        || kind.ends_with("/drawing")
        || kind.contains("style")
        || kind.contains("color")
        || kind.contains("usershape")
        || target.starts_with(PPTX_CHARTS_PREFIX)
        || target.starts_with(PPTX_EMBEDDINGS_PREFIX)
        || lower.starts_with(PPTX_DRAWINGS_PREFIX)
}

/// Write the workbook bytes a data edit resolved and keep the chart's `/package` relationship and
/// `c:externalData` wired to the workbook this chart owns.
fn apply_chart_workbook(
    editor: &mut Editor,
    chart_part: &str,
    chart_xml: &str,
    bytes: Vec<u8>,
) -> Result<String, Failure> {
    let rels_part = rels_part_for(chart_part);
    let rels_text = editor.read(&rels_part)?.unwrap_or_default();
    let package_rel = opc::relationships(&rels_text)
        .into_iter()
        .find(|rel| !rel.external && rel.kind.ends_with(REL_PACKAGE));
    if let Some(rel) = package_rel {
        let target = resolve_part(part_directory(chart_part), &rel.target);
        let held = editor.holds(&target);
        if held && !referenced_elsewhere(editor, &target, &rels_part)? {
            editor.add_bytes(&target, bytes)?;
            return ensure_external_data(chart_xml, &rel.id, chart_part);
        }
        let workbook_part = next_embedding_part(editor);
        editor.add_bytes(&workbook_part, bytes)?;
        editor.part_edit(CONTENT_TYPES, |xml_text| {
            opc::with_override(xml_text, &workbook_part, EMBEDDED_XLSX_CONTENT_TYPE)
        })?;
        let target = opc::relative_target(part_directory(chart_part), &workbook_part);
        let updated = opc::with_relationship_target_id(&rels_text, &rel.id, &target);
        editor.rewrite(&rels_part, &rels_text, &updated);
        return ensure_external_data(chart_xml, &rel.id, chart_part);
    }
    let workbook_part = next_embedding_part(editor);
    editor.add_bytes(&workbook_part, bytes)?;
    editor.part_edit(CONTENT_TYPES, |xml_text| {
        opc::with_override(xml_text, &workbook_part, EMBEDDED_XLSX_CONTENT_TYPE)
    })?;
    let relationship = opc::add_relationship(
        editor,
        chart_part,
        &format!("{REL_BASE}{REL_PACKAGE}"),
        &workbook_part,
    )?;
    ensure_external_data(chart_xml, &relationship.id, chart_part)
}

/// Ensure the chart's `c:externalData` names relationship `rid`.
fn ensure_external_data(chart_xml: &str, rid: &str, chart_part: &str) -> Result<String, Failure> {
    let unreadable = || {
        Failure::usage(
            vocabulary()
                .marks
                .format("edit_chart_unreadable", &[("part", chart_part)]),
        )
    };
    let expected = Dialect::of(chart_xml).relationship_ns();
    let layer = xml::root_element(chart_xml)
        .map_or_else(Vec::new, |root| xml::namespace_layer(root.edges.open));
    let mut prefix = layer
        .iter()
        .rev()
        .find(|(bound, uri)| !bound.is_empty() && uri == expected)
        .map(|(bound, _)| bound.clone());
    let mut declaration = None;
    if prefix.is_none() {
        let mut candidate = "r".to_string();
        let mut number = 1u64;
        while layer.iter().any(|(bound, _)| *bound == candidate) {
            candidate = format!("r{number}");
            number = number.saturating_add(1);
        }
        prefix = Some(candidate.clone());
        declaration = Some(format!(" xmlns:{candidate}=\"{expected}\""));
    }
    let rel_prefix = format!("{}:", prefix.unwrap_or_default());
    let base = if let Some(declaration) = declaration {
        let token = xml::tag_token_iter(chart_xml)
            .find(|token| !matches!(token.kind, xml::TagKind::Close))
            .ok_or_else(unreadable)?;
        let open = &chart_xml[token.start..token.end];
        let at = if open.ends_with("/>") {
            token.end.saturating_sub(2)
        } else {
            token.end.saturating_sub(1)
        };
        xml::replace_span(chart_xml, (at, at), &declaration)
    } else {
        chart_xml.to_string()
    };
    let spot = external_data_spot(&base, chart_part).map_err(|_| unreadable())?;
    if let Some((start, end)) = spot.existing {
        let element = &base[start..end];
        let mut walk =
            xml::ScopeWalk::of_layers(&[xml::root_open_layer(&base)]).map_err(|_| unreadable())?;
        let open = xml::open_of_local(element, "externalData");
        walk.enter(xml::namespace_layer(open))
            .map_err(|_| unreadable())?;
        if xml::attribute_in_namespace(element, &walk, "id", "r").as_deref() == Some(rid) {
            return Ok(base);
        }
        let updated =
            xml::set_attribute_in_namespace(element, &walk, "id", "r", &rel_prefix, Some(rid));
        return Ok(xml::replace_span(&base, (start, end), &updated));
    }
    let at = spot.insert_at.ok_or_else(unreadable)?;
    let chart_prefix = xml::root_prefix(&base);
    let element = xml::qualified_local(&chart_prefix, "externalData");
    let inserted = format!("<{element} {rel_prefix}id=\"{rid}\"/>");
    Ok(xml::replace_span(&base, (at, at), &inserted))
}

/// A placement in EMU.
struct Placement {
    x: f64,
    y: f64,
    cx: f64,
    cy: f64,
}

/// One fraction field a request states, checked against its span and defaulted when absent.
pub(super) fn chart_fraction(
    value: Option<&Value>,
    name: &str,
    span: &crate::vocabulary::Span,
    default: f64,
) -> Result<f64, Failure> {
    let Some(value) = value.filter(|value| !value.is_null()) else {
        return Ok(default);
    };
    value
        .as_f64()
        .filter(|number| in_span(*number, span))
        .ok_or_else(|| {
            Failure::usage(vocabulary().marks.format(
                "edit_pptx_fraction",
                &[
                    ("name", name),
                    ("bounds", &span_bounds(span)),
                    ("value", &stringified(Some(value))),
                ],
            ))
        })
}

/// Every chart anchor name the presentation's slides state, in slide order.
fn chart_anchor_names(editor: &mut Editor) -> Result<Vec<String>, Failure> {
    let capped = capped_chart_parts(editor, PPTX_CHARTS_PREFIX);
    let mut names: Vec<String> = Vec::new();
    let mut seen: HashSet<String> = HashSet::new();
    for part in slide_parts(editor).into_iter().flatten() {
        let Some(text) = editor.scan(&part)? else {
            continue;
        };
        let rels = editor.scan(&rels_part_for(&part))?.unwrap_or_default();
        let frames = slide_chart_frames(&text, &rels, part_directory(&part));
        for (frame, _) in unique_chart_frames(&frames, &capped) {
            if let Some(name) = frame.name.as_ref()
                && seen.insert(name.clone())
            {
                names.push(name.clone());
            }
        }
    }
    Ok(names)
}

/// The categories a request states for a kind, refused when a category kind states none or an
/// empty list.
fn chart_categories(
    kind: Kind,
    value: Option<&Value>,
    what: &str,
) -> Result<Option<Vec<LiteralValue>>, Failure> {
    let value = value.filter(|value| !value.is_null());
    if kind.uses_x() {
        let Some(value) = value else {
            return Ok(None);
        };
        return Err(Failure::usage(vocabulary().marks.format(
            "edit_chart_categories_unexpected",
            &[
                ("kind", kind.as_str()),
                ("value", &stringified(Some(value))),
            ],
        )));
    }
    let Some(value) = value else {
        return Err(Failure::usage(
            vocabulary()
                .marks
                .get("edit_chart_data_missing")
                .to_string(),
        ));
    };
    let values = parse_literal_source(Some(value), what)?;
    if values.is_empty() {
        return Err(Failure::usage(
            vocabulary()
                .marks
                .get("edit_chart_data_missing")
                .to_string(),
        ));
    }
    Ok(Some(values))
}

/// Replace a chart's missing `c:chartSpace` close with the `c:externalData` relation to its
/// embedded workbook.
#[must_use]
fn chart_part_xml(content: &ChartContent, dialect: Dialect) -> String {
    let mut text = build_chart_space(content, dialect);
    if let Some(at) = text.rfind("</c:chartSpace>") {
        text.insert_str(at, "<c:externalData r:id=\"rId1\"/>");
    }
    text
}

/// The lowest free embedded workbook part name.
#[must_use]
fn next_embedding_part(editor: &Editor) -> String {
    let mut number = 1u64;
    loop {
        let candidate = format!("{PPTX_EMBEDDINGS_PREFIX}Microsoft_Excel_Worksheet{number}.xlsx");
        if !editor.holds(&candidate) {
            return candidate;
        }
        number = number.saturating_add(1);
    }
}

/// Where a new frame goes in a slide: before the shape tree's trailing extension list, or before
/// the `insert_after`-th top-level shape when a created slide keeps its content order.
#[must_use]
fn chart_insertion(xml_text: &str, insert_after: Option<usize>) -> Option<usize> {
    let end = shape_tree_end(xml_text)?;
    let Some(after) = insert_after else {
        return Some(end);
    };
    let tree = tag_spans(xml_text, &SLIDE_SHAPE_TREE)
        .into_iter()
        .find(|span| !span.self_closing)?;
    let mut shapes: Vec<(usize, usize)> = tag_spans(xml_text, &SLIDE_SHAPES)
        .into_iter()
        .filter(|span| span.depth == 1 && tree.start < span.start && span.end <= tree.end)
        .map(|span| (span.start, span.end))
        .collect();
    shapes.sort_by_key(|(start, _)| *start);
    Some(shapes.get(after).map_or(end, |(start, _)| *start))
}

/// The unique chart parts a slide draws that the reading numbers, in reading order, each with its
/// first frame.
#[must_use]
fn unique_chart_frames<'a>(
    frames: &'a [ChartFrame],
    capped: &HashSet<String>,
) -> Vec<(&'a ChartFrame, &'a str)> {
    let mut seen: HashSet<&str> = HashSet::new();
    let mut unique: Vec<(&ChartFrame, &str)> = Vec::new();
    for frame in frames {
        let Some(part) = frame.part.as_deref() else {
            continue;
        };
        if !capped.contains(part) && seen.insert(part) {
            unique.push((frame, part));
        }
    }
    unique
}

/// The chart frames of a slide, in document order, each with its anchor name and resolved chart
/// part.
#[must_use]
fn slide_chart_frames(xml_text: &str, rels: &str, base: &str) -> Vec<ChartFrame> {
    let relationships = opc::relationships(rels);
    let mut rels_by_id: HashMap<String, &Relationship> = HashMap::new();
    for relationship in &relationships {
        rels_by_id
            .entry(relationship.id.clone())
            .or_insert(relationship);
    }
    let spans: Vec<(usize, usize)> = tag_spans(xml_text, &GRAPHIC_FRAME)
        .into_iter()
        .filter(|span| !span.self_closing)
        .map(|span| (span.start, span.end))
        .collect();
    let chart_starts = xml::chart_element_starts(xml_text);
    let mut frames: Vec<Option<ChartFrame>> = vec![None; spans.len()];
    let mut anchor: Option<String> = None;
    let mut at = 0usize;
    let Ok(mut walk) = xml::ScopeWalk::of_layers(&[]) else {
        return Vec::new();
    };
    for token in xml::tag_token_iter(xml_text) {
        if matches!(token.kind, xml::TagKind::Close) {
            walk.leave();
            continue;
        }
        let open = &xml_text[token.start..token.end];
        if walk.enter(xml::namespace_layer(open)).is_err() {
            break;
        }
        while at < spans.len() && token.start >= spans[at].1 {
            at += 1;
        }
        let local = xml::local_of(token.name);
        if at >= spans.len() || token.start < spans[at].0 {
            if xml::is_anchor_local(local) {
                anchor = None;
            }
            if matches!(token.kind, xml::TagKind::Empty) {
                walk.leave();
            }
            continue;
        }
        let prefix = token.name.split_once(':').map_or("", |(prefix, _)| prefix);
        let namespace = walk.uri(prefix).and_then(crate::names::name_of);
        if xml::is_anchor_local(local) {
            anchor = None;
        } else if crate::support::anchor_name_element(local, namespace) {
            anchor = xml::attribute_value(open, "name").and_then(anchor_name);
        } else if local == "chart"
            && chart_starts.binary_search(&token.start).is_ok()
            && frames[at].is_none()
        {
            let part = xml::attribute_in_namespace(open, &walk, "id", "r").and_then(|id| {
                rels_by_id
                    .get(&id)
                    .filter(|rel| {
                        !rel.external
                            && (rel.kind.ends_with(REL_CHART) || rel.kind.ends_with(REL_CHART_EX))
                    })
                    .map(|rel| resolve_part(base, &rel.target))
            });
            frames[at] = Some(ChartFrame {
                start: spans[at].0,
                end: spans[at].1,
                name: anchor.clone(),
                part,
            });
        }
        if matches!(token.kind, xml::TagKind::Empty) {
            walk.leave();
        }
    }
    frames.into_iter().flatten().collect()
}

/// One chart frame addressed by number or anchor name, or the refusal listing the slide's charts.
fn select_chart<'a>(
    value: Option<&Value>,
    frames: &'a [ChartFrame],
    slide: usize,
    capped: &HashSet<String>,
) -> Result<(usize, &'a ChartFrame, &'a str), Failure> {
    let unique = unique_chart_frames(frames, capped);
    let number = chart_number(value).filter(|number| *number >= 1);
    if let Some(number) = number
        && let Ok(index) = usize::try_from(number - 1)
        && let Some(&(frame, part)) = unique.get(index)
    {
        return Ok((index, frame, part));
    } else if let Some(name) = value.and_then(Value::as_str)
        && let Some(wanted) = request_chart_name(name)
        && let Some((index, &(frame, part))) = unique
            .iter()
            .enumerate()
            .find(|(_, (frame, _))| frame.name.as_deref() == Some(wanted.as_str()))
    {
        return Ok((index, frame, part));
    }
    let labels: Vec<String> = unique
        .iter()
        .enumerate()
        .map(|(index, (frame, _))| frame_label(frame, index))
        .collect();
    Err(chart_missing_failure(
        value,
        &labels,
        &format!("slide {slide}"),
    ))
}

/// One chart frame's own label: its number, and its quoted anchor name when it has one.
#[must_use]
fn frame_label(frame: &ChartFrame, index: usize) -> String {
    chart_label(index, frame.name.as_deref())
}

/// Whether a relationship part other than `skip` references `target`.
fn referenced_elsewhere(editor: &mut Editor, target: &str, skip: &str) -> Result<bool, Failure> {
    Ok(!referencing_parts(editor, target, &[skip.to_string()])?.is_empty())
}

/// The other slides (or parts) that still reference a chart, for the shared removal note.
#[must_use]
fn owner_labels(editor: &Editor, owners: &[String]) -> Vec<String> {
    let slides = slide_parts(editor);
    owners
        .iter()
        .map(|owner| {
            slides
                .iter()
                .position(|slide| slide.as_deref() == Some(owner.as_str()))
                .map_or_else(
                    || neutralized_name(owner),
                    |index| format!("slide {}", index + 1),
                )
        })
        .collect()
}
