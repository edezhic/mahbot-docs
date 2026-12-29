//! A floating Word picture: its two anchor axes, its wrap, its distances from text and the
//! rectangle the page places it in.

use std::collections::HashMap;

use serde_json::Value;

use super::super::{
    Editor, js_number, js_round, quoted, refuse_unknown_properties, stringified, xml,
};
use super::blocks;
use super::target::Working;
use super::text;
use crate::operation::Failure;
use crate::reading::ooxml::PictureSpan;
use crate::vocabulary::{StoryKind, vocabulary};

const EMU_PER_POINT: f64 = 12_700.0;
/// Office's fixed coordinate space a tight or through wrap contour states its points in.
const WRAP_POLYGON_SIDE: i64 = 21_600;

/// One axis of an anchor: what it is measured from and its offset in points.
#[derive(Clone, Debug)]
pub(super) struct Axis {
    pub(super) relative: String,
    pub(super) offset_pt: f64,
}

/// How text flows around a floating picture, as the vocabulary states it.
#[derive(Clone, Debug)]
pub(super) struct WrapSpec {
    pub(super) element: String,
    pub(super) side: Option<String>,
    pub(super) contour: bool,
    pub(super) requires_behind: bool,
}

/// The distances from text around a floating picture, in points.
#[derive(Clone, Copy, Debug)]
pub(super) struct Distances {
    pub(super) left: f64,
    pub(super) right: f64,
    pub(super) top: f64,
    pub(super) bottom: f64,
}

impl Default for Distances {
    fn default() -> Self {
        let distance = *crate::vocabulary::anchor_distance_default();
        Self {
            left: distance,
            right: distance,
            top: distance,
            bottom: distance,
        }
    }
}

/// A floating picture's placement.
#[derive(Clone, Debug)]
pub(super) struct AnchorSpec {
    pub(super) horizontal: Axis,
    pub(super) vertical: Axis,
    pub(super) wrap: WrapSpec,
    pub(super) behind: bool,
    pub(super) distances: Distances,
}

// ── shared anchor geometry ───────────────────────────────────────────────────────────────────

/// A page and its text column, in points, as both the renderer and the writer answer see it.
#[derive(Clone, Copy, Debug)]
pub(crate) struct PageGeometry {
    pub(crate) width: f64,
    pub(crate) height: f64,
    pub(crate) left: f64,
    pub(crate) right: f64,
    pub(crate) top: f64,
    pub(crate) bottom: f64,
    /// The current text column's left edge and width; `None` when the caller cannot tell the
    /// current column (the writer's section answer does not choose one in a multi-column section).
    pub(crate) column_left: Option<f64>,
    pub(crate) column_width: Option<f64>,
    /// Whether the page is odd (recto), which mirrors inside/outside; `None` when the answer cannot
    /// tell without the page view.
    pub(crate) odd: Option<bool>,
}

/// The paragraph, line and run an anchor stands in, in points; `None` where the caller cannot
/// measure it.
#[derive(Clone, Copy, Debug, Default)]
pub(crate) struct AnchorMeasures {
    pub(crate) character_x: Option<f64>,
    pub(crate) paragraph_top: Option<f64>,
    pub(crate) paragraph_bottom: Option<f64>,
    pub(crate) line_top: Option<f64>,
    pub(crate) line_height: Option<f64>,
}

/// One anchor axis: what it is measured from, and the offset or alignment it states.
#[derive(Clone, Copy, Debug)]
pub(crate) struct AnchorAxis<'a> {
    pub(crate) relative: &'a str,
    pub(crate) offset_pt: Option<f64>,
    pub(crate) align: Option<&'a str>,
}

fn finite(value: Option<f64>) -> Option<f64> {
    value.filter(|value| value.is_finite())
}

fn axis_value(
    axis: Option<AnchorAxis<'_>>,
    horizontal: bool,
    page: PageGeometry,
    measures: AnchorMeasures,
    size: f64,
) -> Option<f64> {
    let axis = axis?;
    let left = page.left;
    let right = page.width - page.right;
    let top = page.top;
    let bottom = page.height - page.bottom;
    let across = (page.width - page.left - page.right).max(0.0);
    let down = (page.height - page.top - page.bottom).max(0.0);
    let origin = if horizontal {
        match axis.relative {
            "page" => Some(0.0),
            "margin" | "leftMargin" => Some(left),
            "rightMargin" => Some(right),
            "insideMargin" => page.odd.map(|odd| if odd { left } else { right }),
            "outsideMargin" => page.odd.map(|odd| if odd { right } else { left }),
            "column" | "paragraph" => page.column_left,
            "character" => measures.character_x,
            _ => None,
        }
    } else {
        match axis.relative {
            "page" => Some(0.0),
            "margin" | "topMargin" => Some(top),
            "bottomMargin" => Some(bottom),
            "insideMargin" => page.odd.map(|odd| if odd { top } else { bottom }),
            "outsideMargin" => page.odd.map(|odd| if odd { bottom } else { top }),
            "paragraph" => measures.paragraph_top,
            "line" => measures.line_top,
            _ => None,
        }
    };
    let origin = finite(origin)?;
    if let Some(offset) = axis.offset_pt {
        let offset = finite(Some(offset))?;
        let value = origin + offset;
        return value.is_finite().then(|| crate::writing::page::held(value));
    }
    let extent = if horizontal {
        match axis.relative {
            "page" => Some(page.width),
            "margin" | "leftMargin" => Some(across),
            "column" | "character" | "paragraph" => page.column_width,
            "rightMargin" | "insideMargin" | "outsideMargin" => Some(0.0),
            _ => None,
        }
    } else {
        match axis.relative {
            "page" => Some(page.height),
            "margin" | "topMargin" => Some(down),
            "bottomMargin" | "insideMargin" | "outsideMargin" => Some(0.0),
            "paragraph" => {
                let top = measures.paragraph_top?;
                let bottom = measures.paragraph_bottom?;
                (top.is_finite() && bottom.is_finite()).then(|| (bottom - top).max(0.0))
            }
            "line" => measures.line_height,
            _ => None,
        }
    };
    let extent = finite(extent)?;
    let align = match axis.align? {
        "inside" => {
            let odd = page.odd?;
            if horizontal {
                if odd { "left" } else { "right" }
            } else if odd {
                "top"
            } else {
                "bottom"
            }
        }
        "outside" => {
            let odd = page.odd?;
            if horizontal {
                if odd { "right" } else { "left" }
            } else if odd {
                "bottom"
            } else {
                "top"
            }
        }
        other => other,
    };
    let value = match align {
        "left" | "top" => origin,
        "center" => origin + (extent - size) / 2.0,
        "right" | "bottom" => origin + extent - size,
        _ => return None,
    };
    value.is_finite().then(|| crate::writing::page::held(value))
}

/// Place an anchor on `page` from its horizontal and vertical axes. Each axis is `None` when the
/// caller cannot measure what it is relative to; a resolved coordinate is held to the page bound.
pub(crate) fn resolve(
    page: PageGeometry,
    measures: AnchorMeasures,
    horizontal: Option<AnchorAxis<'_>>,
    vertical: Option<AnchorAxis<'_>>,
    size: (f64, f64),
) -> (Option<f64>, Option<f64>) {
    (
        axis_value(horizontal, true, page, measures, size.0),
        axis_value(vertical, false, page, measures, size.1),
    )
}

fn spec_axis(axis: &Axis) -> AnchorAxis<'_> {
    AnchorAxis {
        relative: &axis.relative,
        offset_pt: Some(axis.offset_pt),
        align: None,
    }
}

/// The writer's placement of an anchor on `geometry`: `None` on an axis the answer cannot place
/// without the page view.
pub(super) fn place(spec: &AnchorSpec, geometry: PageGeometry) -> (Option<f64>, Option<f64>) {
    resolve(
        geometry,
        AnchorMeasures::default(),
        Some(spec_axis(&spec.horizontal)),
        Some(spec_axis(&spec.vertical)),
        (0.0, 0.0),
    )
}

/// The geometry of a section's `w:sectPr`, in points: its page and, when it lays out one column,
/// that column. A multi-column section leaves the column unknown to the writer answer.
pub(super) fn section_geometry(section: &str) -> PageGeometry {
    let page = super::page::read_section(section).page();
    let column = super::page::section_column(&page, section);
    PageGeometry {
        width: page.width / 20.0,
        height: page.height / 20.0,
        left: page.left / 20.0,
        right: page.right / 20.0,
        top: page.top / 20.0,
        bottom: page.bottom / 20.0,
        column_left: column.map(|(left, _)| left),
        column_width: column.map(|(_, width)| width),
        odd: None,
    }
}

/// The geometry a created picture's anchor reports against: the stated page and its columns.
pub(super) fn create_geometry(page: blocks::Page, columns: u64) -> PageGeometry {
    let left = page.left / 20.0;
    let width = (page.width - page.left - page.right).max(0.0) / 20.0;
    let single = columns <= 1;
    PageGeometry {
        width: page.width / 20.0,
        height: page.height / 20.0,
        left,
        right: page.right / 20.0,
        top: page.top / 20.0,
        bottom: page.bottom / 20.0,
        column_left: single.then_some(left),
        column_width: single.then_some(width),
        odd: None,
    }
}

/// A picture's size in points from the pixel size its drawing states.
pub(super) fn pixel_points(width: f64, height: f64) -> (f64, f64) {
    (
        js_round(width * crate::writing::image::PX_TO_EMU) / EMU_PER_POINT,
        js_round(height * crate::writing::image::PX_TO_EMU) / EMU_PER_POINT,
    )
}

/// A drawing's extent in points from its `wp:extent` EMU values.
pub(super) fn emu_points(cx: &str, cy: &str) -> (f64, f64) {
    let value = |text: &str| {
        text.trim()
            .parse::<f64>()
            .ok()
            .filter(|value| value.is_finite() && *value >= 0.0)
            .unwrap_or(0.0)
            / EMU_PER_POINT
    };
    (value(cx), value(cy))
}

/// The rotation and flip an existing DrawingML picture states.
#[derive(Clone, Copy, Debug, Default)]
pub(super) struct PictureOrientation {
    pub(super) rotation_deg: f64,
    pub(super) flip_h: bool,
    pub(super) flip_v: bool,
}

/// The answer notes one anchored picture states: an unresolved note for each axis this half cannot
/// place, or the rectangle it lands in from the page's top-left corner.
pub(super) fn answer_notes(
    spec: &AnchorSpec,
    number: u64,
    geometry: PageGeometry,
    size: (f64, f64),
    orientation: PictureOrientation,
    unplaceable: bool,
) -> Vec<String> {
    let marks = &vocabulary().marks;
    if unplaceable {
        return vec![marks.format("note_docx_anchor_flow", &[])];
    }
    let (x, y) = place(spec, geometry);
    let mut notes = Vec::new();
    if x.is_none() {
        notes.push(marks.format(
            "note_docx_anchor_unresolved",
            &[
                ("axis", "horizontal"),
                ("relative", &spec.horizontal.relative),
            ],
        ));
    }
    if y.is_none() {
        notes.push(marks.format(
            "note_docx_anchor_unresolved",
            &[("axis", "vertical"), ("relative", &spec.vertical.relative)],
        ));
    }
    if let (Some(x), Some(y)) = (x, y) {
        let max = vocabulary().render.page_pt_max;
        let (x, y, width, height) = crate::writing::page::rotated_bounds(
            x,
            y,
            size.0.clamp(0.0, max),
            size.1.clamp(0.0, max),
            orientation.rotation_deg,
            orientation.flip_h,
            orientation.flip_v,
        );
        notes.push(marks.format(
            "note_docx_picture_rect",
            &[
                ("n", &number.to_string()),
                ("x", &js_number(x)),
                ("y", &js_number(y)),
                ("width", &js_number(width)),
                ("height", &js_number(height)),
            ],
        ));
    }
    notes
}

/// Whether the answer cannot place the picture on the page: an anchor in a note, comment or footer
/// story is laid out in a translated flow, and one in a table cell is drawn in the cell's flow.
pub(super) fn anchor_unplaceable(part_text: &str, anchor: (usize, usize)) -> bool {
    let note_or_footer = matches!(
        super::story_kind_of_root(xml::root_local(part_text).as_deref()),
        Some(StoryKind::Footnote | StoryKind::Endnote | StoryKind::Comment | StoryKind::Footer)
    );
    crate::writing::page::anchor_unresolved(note_or_footer, in_table_cell(part_text, anchor))
}

fn in_table_cell(part_text: &str, anchor: (usize, usize)) -> bool {
    text::tag_spans(part_text, &xml::local_tag_pattern("tc"))
        .into_iter()
        .any(|cell| !cell.self_closing && cell.start <= anchor.0 && anchor.1 <= cell.end)
}

// ── parsing ─────────────────────────────────────────────────────────────────────────────────

fn axis(value: &Value, axis: &str, allowed: &[String]) -> Result<Axis, Failure> {
    let marks = &vocabulary().marks;
    let Value::Object(object) = value else {
        return Err(Failure::usage(
            marks.format("edit_docx_anchor_axis", &[("axis", axis)]),
        ));
    };
    refuse_unknown_properties(object, &["relative", "offset"], "an anchor axis")?;
    let relative = object
        .get("relative")
        .filter(|value| !value.is_null())
        .and_then(Value::as_str)
        .filter(|relative| allowed.iter().any(|value| value == relative));
    let Some(relative) = relative else {
        return Err(Failure::usage(marks.format(
            "edit_docx_anchor_relative",
            &[
                ("axis", axis),
                ("values", &allowed.join(", ")),
                ("value", &stringified(object.get("relative"))),
            ],
        )));
    };
    let max = vocabulary().render.page_pt_max;
    let offset = object
        .get("offset")
        .filter(|value| !value.is_null())
        .and_then(Value::as_f64)
        .filter(|offset| offset.is_finite() && offset.abs() <= max);
    let Some(offset_pt) = offset else {
        return Err(Failure::usage(marks.format(
            "edit_docx_anchor_offset",
            &[
                ("axis", axis),
                ("min", &js_number(-max)),
                ("max", &js_number(max)),
                ("value", &stringified(object.get("offset"))),
            ],
        )));
    };
    Ok(Axis {
        relative: relative.to_string(),
        offset_pt,
    })
}

/// Parse an `anchor` value.
#[expect(
    clippy::too_many_lines,
    reason = "every anchor property is bounded in one place"
)]
pub(super) fn parse(value: &Value) -> Result<AnchorSpec, Failure> {
    let marks = &vocabulary().marks;
    let Value::Object(object) = value else {
        return Err(Failure::usage(
            marks.get("edit_docx_anchor_shape").to_string(),
        ));
    };
    refuse_unknown_properties(
        object,
        &[
            "horizontal",
            "vertical",
            "wrap",
            "behind",
            "side",
            "distance",
        ],
        "the anchor",
    )?;
    let horizontal = match object.get("horizontal").filter(|value| !value.is_null()) {
        Some(value) => axis(value, "horizontal", crate::vocabulary::anchor_horizontal())?,
        None => {
            return Err(Failure::usage(
                marks.format("edit_docx_anchor_axis", &[("axis", "horizontal")]),
            ));
        }
    };
    let vertical = match object.get("vertical").filter(|value| !value.is_null()) {
        Some(value) => axis(value, "vertical", crate::vocabulary::anchor_vertical())?,
        None => {
            return Err(Failure::usage(
                marks.format("edit_docx_anchor_axis", &[("axis", "vertical")]),
            ));
        }
    };
    let wraps = || {
        crate::vocabulary::anchor_wraps()
            .iter()
            .map(|wrap| wrap.word.as_str())
            .collect::<Vec<_>>()
            .join(", ")
    };
    let wrap_word = match object.get("wrap").filter(|value| !value.is_null()) {
        None => crate::vocabulary::anchor_wrap_default().clone(),
        Some(Value::String(word)) => word.clone(),
        Some(other) => {
            return Err(Failure::usage(marks.format(
                "edit_docx_anchor_wrap",
                &[("values", &wraps()), ("value", &stringified(Some(other)))],
            )));
        }
    };
    let Some(wrap) = crate::vocabulary::anchor_wraps()
        .iter()
        .find(|wrap| wrap.word == wrap_word)
    else {
        return Err(Failure::usage(marks.format(
            "edit_docx_anchor_wrap",
            &[("values", &wraps()), ("value", &quoted(&wrap_word))],
        )));
    };
    let sides = || {
        crate::vocabulary::anchor_sides()
            .iter()
            .map(|side| side.word.as_str())
            .collect::<Vec<_>>()
            .join(", ")
    };
    let side_stated = object.get("side").is_some_and(|value| !value.is_null());
    let side_word = match object.get("side").filter(|value| !value.is_null()) {
        None => crate::vocabulary::anchor_side_default().clone(),
        Some(Value::String(word)) => word.clone(),
        Some(other) => {
            return Err(Failure::usage(marks.format(
                "edit_docx_anchor_side",
                &[("values", &sides()), ("value", &stringified(Some(other)))],
            )));
        }
    };
    let Some(side) = crate::vocabulary::anchor_sides()
        .iter()
        .find(|side| side.word == side_word)
    else {
        return Err(Failure::usage(marks.format(
            "edit_docx_anchor_side",
            &[("values", &sides()), ("value", &quoted(&side_word))],
        )));
    };
    if side_stated && !wrap.side {
        return Err(Failure::usage(marks.format(
            "edit_docx_anchor_side_unused",
            &[("wrap", &wrap_word), ("value", &quoted(&side_word))],
        )));
    }
    let wrap = WrapSpec {
        element: wrap.element.clone(),
        side: wrap.side.then(|| side.wrap_text.clone()),
        contour: wrap.contour,
        requires_behind: wrap.requires_behind,
    };
    let behind_value = object.get("behind").filter(|value| !value.is_null());
    let behind = match behind_value {
        Some(value) => value.as_bool().ok_or_else(|| {
            Failure::usage(marks.format(
                "edit_docx_anchor_behind_kind",
                &[("value", &stringified(Some(value)))],
            ))
        })?,
        None if wrap.requires_behind => {
            return Err(Failure::usage(
                marks.get("edit_docx_anchor_behind").to_string(),
            ));
        }
        None => false,
    };
    let mut distances = Distances::default();
    if let Some(value) = object.get("distance").filter(|value| !value.is_null()) {
        let Value::Object(distance) = value else {
            return Err(Failure::usage(
                marks.get("edit_docx_anchor_distance_shape").to_string(),
            ));
        };
        refuse_unknown_properties(
            distance,
            &["left", "right", "top", "bottom"],
            "the distances",
        )?;
        let max = vocabulary().render.page_pt_max;
        for (key, field) in [
            ("left", &mut distances.left),
            ("right", &mut distances.right),
            ("top", &mut distances.top),
            ("bottom", &mut distances.bottom),
        ] {
            if let Some(value) = distance.get(key).filter(|value| !value.is_null()) {
                let Some(amount) = value
                    .as_f64()
                    .filter(|amount| amount.is_finite() && *amount >= 0.0 && *amount <= max)
                else {
                    return Err(Failure::usage(marks.format(
                        "edit_docx_anchor_distance",
                        &[
                            ("side", key),
                            ("max", &js_number(max)),
                            ("value", &stringified(Some(value))),
                        ],
                    )));
                };
                *field = amount;
            }
        }
    }
    Ok(AnchorSpec {
        horizontal,
        vertical,
        wrap,
        behind,
        distances,
    })
}

// ── the anchored drawing ─────────────────────────────────────────────────────────────────────

fn emu(points: f64) -> i64 {
    #[expect(
        clippy::cast_possible_truncation,
        reason = "EMU is a whole number Word rounds to"
    )]
    let value = js_round(points * EMU_PER_POINT) as i64;
    value
}

/// The inner payload of an anchored drawing, split at the wrap element: the extent and effect
/// extent before it, the docPr, graphic frame properties and graphic after it, each byte for byte.
#[derive(Clone, Debug, Default)]
pub(super) struct AnchorPayload {
    pub(super) before_wrap: String,
    pub(super) after_wrap: String,
}

/// The fields of a newly built picture payload.
pub(super) struct PictureFields<'a> {
    pub(super) cx: &'a str,
    pub(super) cy: &'a str,
    pub(super) id: &'a str,
    pub(super) relationship: &'a str,
    pub(super) name: &'a str,
    pub(super) description: Option<&'a str>,
    pub(super) title: Option<&'a str>,
    pub(super) src_rect: Option<&'a str>,
    pub(super) cstate: Option<&'a str>,
    pub(super) pic_id: &'a str,
    pub(super) pic_ns: &'a str,
    pub(super) a_ns: &'a str,
}

/// A newly built picture's payload in the shared anchored drawing: the one serialisation a created
/// picture, an added picture and a converted VML or inner picture use; an existing drawing keeps its
/// own payload.
pub(super) fn new_payload(fields: &PictureFields<'_>) -> AnchorPayload {
    let description = xml::escaped_text(fields.description.unwrap_or_default());
    let title = xml::escaped_text(fields.title.unwrap_or_default());
    let name = xml::escaped_text(fields.name);
    let cx = xml::escaped_text(fields.cx);
    let cy = xml::escaped_text(fields.cy);
    let id = xml::escaped_text(fields.id);
    let relationship = xml::escaped_text(fields.relationship);
    let src_rect = fields.src_rect.unwrap_or("<a:srcRect/>");
    let cstate = fields
        .cstate
        .map(|cstate| format!(" cstate=\"{}\"", xml::escaped_text(cstate)))
        .unwrap_or_default();
    let pic_id = xml::escaped_text(fields.pic_id);
    let pic_ns = xml::escaped_text(fields.pic_ns);
    let a_ns = xml::escaped_text(fields.a_ns);
    AnchorPayload {
        before_wrap: format!(
            "<wp:extent cx=\"{cx}\" cy=\"{cy}\"/><wp:effectExtent t=\"0\" r=\"0\" b=\"0\" l=\"0\"/>"
        ),
        after_wrap: format!(
            "<wp:docPr id=\"{id}\" name=\"{name}\" descr=\"{description}\" title=\"{title}\"/>\
             <wp:cNvGraphicFramePr><a:graphicFrameLocks xmlns:a=\"{a_ns}\" noChangeAspect=\"1\"/></wp:cNvGraphicFramePr>\
             <a:graphic xmlns:a=\"{a_ns}\"><a:graphicData uri=\"{pic_ns}\"><pic:pic xmlns:pic=\"{pic_ns}\">\
             <pic:nvPicPr><pic:cNvPr id=\"{pic_id}\" name=\"{name}\" descr=\"{description}\"/><pic:cNvPicPr><a:picLocks noChangeAspect=\"1\" noChangeArrowheads=\"1\"/></pic:cNvPicPr></pic:nvPicPr>\
             <pic:blipFill><a:blip r:embed=\"{relationship}\"{cstate}/>{src_rect}<a:stretch><a:fillRect/></a:stretch></pic:blipFill>\
             <pic:spPr bwMode=\"auto\"><a:xfrm><a:off x=\"0\" y=\"0\"/><a:ext cx=\"{cx}\" cy=\"{cy}\"/></a:xfrm><a:prstGeom prst=\"rect\"><a:avLst/></a:prstGeom></pic:spPr>\
             </pic:pic></a:graphicData></a:graphic>"
        ),
    }
}

/// The wrap element of a floating picture, with the picture's own box as a tight or through
/// contour in Office's fixed 21600 coordinate space.
fn wrap_xml(wrap: &WrapSpec) -> String {
    let element = &wrap.element;
    match &wrap.side {
        None => format!("<wp:{element}/>"),
        Some(side) if wrap.contour => format!(
            "<wp:{element} wrapText=\"{side}\"><wp:wrapPolygon edited=\"0\"><wp:start x=\"0\" y=\"0\"/><wp:lineTo x=\"{WRAP_POLYGON_SIDE}\" y=\"0\"/><wp:lineTo x=\"{WRAP_POLYGON_SIDE}\" y=\"{WRAP_POLYGON_SIDE}\"/><wp:lineTo x=\"0\" y=\"{WRAP_POLYGON_SIDE}\"/><wp:lineTo x=\"0\" y=\"0\"/></wp:wrapPolygon></wp:{element}>"
        ),
        Some(side) => format!("<wp:{element} wrapText=\"{side}\"/>"),
    }
}

/// The drawing namespaces a picture is written in: wordprocessing drawing, main, picture and
/// relationships.
pub(super) type DrawingNamespaces<'a> = (&'a str, &'a str, &'a str, &'a str);

/// A floating drawing's `<w:drawing>` string: one CT_Anchor wrapper around `payload`.
pub(super) fn anchored_drawing(
    word: &str,
    spec: &AnchorSpec,
    id: &str,
    payload: &AnchorPayload,
    namespaces: DrawingNamespaces<'_>,
) -> String {
    let (wp_ns, a_ns, pic_ns, rel_ns) = namespaces;
    let behind = if spec.behind { "1" } else { "0" };
    let relative_height = id.trim().parse::<u32>().unwrap_or(1);
    let dist_t = emu(spec.distances.top);
    let dist_b = emu(spec.distances.bottom);
    let dist_l = emu(spec.distances.left);
    let dist_r = emu(spec.distances.right);
    let pos_h = emu(spec.horizontal.offset_pt);
    let pos_v = emu(spec.vertical.offset_pt);
    let wrap = wrap_xml(&spec.wrap);
    format!(
        "<{word}drawing><wp:anchor xmlns:wp=\"{wp_ns}\" xmlns:a=\"{a_ns}\" xmlns:pic=\"{pic_ns}\" xmlns:r=\"{rel_ns}\" distT=\"{dist_t}\" distB=\"{dist_b}\" distL=\"{dist_l}\" distR=\"{dist_r}\" simplePos=\"0\" relativeHeight=\"{relative_height}\" behindDoc=\"{behind}\" locked=\"0\" layoutInCell=\"1\" allowOverlap=\"1\">\
         <wp:simplePos x=\"0\" y=\"0\"/>\
         <wp:positionH relativeFrom=\"{}\"><wp:posOffset>{pos_h}</wp:posOffset></wp:positionH>\
         <wp:positionV relativeFrom=\"{}\"><wp:posOffset>{pos_v}</wp:posOffset></wp:positionV>\
         {}\
         {wrap}\
         {}\
         </wp:anchor></{word}drawing>",
        spec.horizontal.relative, spec.vertical.relative, payload.before_wrap, payload.after_wrap
    )
}

/// An inline drawing's `<w:drawing>` string: one `wp:inline` wrapper around `payload`. The
/// namespace declarations are stated when `namespaces` is `Some`, for a fragment inserted into a
/// document whose root may not declare them; a created document's root declares them already.
pub(super) fn inline_drawing(
    word: &str,
    payload: &AnchorPayload,
    namespaces: Option<(&str, &str, &str, &str)>,
) -> String {
    let declarations = namespaces.map_or_else(String::new, |(wp_ns, a_ns, pic_ns, rel_ns)| {
        format!(
            " xmlns:wp=\"{wp_ns}\" xmlns:a=\"{a_ns}\" xmlns:pic=\"{pic_ns}\" xmlns:r=\"{rel_ns}\""
        )
    });
    format!(
        "<{word}drawing><wp:inline{declarations} distT=\"0\" distB=\"0\" distL=\"0\" distR=\"0\">{}{}</wp:inline></{word}drawing>",
        payload.before_wrap, payload.after_wrap
    )
}

/// The payload an existing drawing keeps byte for byte: its extent, effect extent, docPr, frame
/// properties and graphic.
fn existing_payload(drawing: &str, id: &str) -> AnchorPayload {
    let before_wrap = format!(
        "{}{}",
        first_local(drawing, "extent").unwrap_or_default(),
        first_local(drawing, "effectExtent").unwrap_or_default()
    );
    let doc_pr = first_local(drawing, "docPr").unwrap_or_else(|| {
        let id = xml::escaped_text(id);
        format!("<wp:docPr id=\"{id}\" name=\"Picture {id}\"/>")
    });
    let after_wrap = format!(
        "{}{}{}",
        doc_pr,
        first_local(drawing, "cNvGraphicFramePr").unwrap_or_default(),
        first_local(drawing, "graphic").unwrap_or_default()
    );
    AnchorPayload {
        before_wrap,
        after_wrap,
    }
}

fn drawing_id(drawing: &str) -> String {
    first_local(drawing, "docPr")
        .and_then(|found| xml::attribute_value(&found, "id").map(str::to_string))
        .unwrap_or_else(|| "1".to_string())
}

fn drawing_points(drawing: &str) -> (f64, f64) {
    let extent = first_local(drawing, "extent");
    let attribute = |name: &str| {
        extent
            .as_ref()
            .and_then(|found| xml::attribute_value(found, name))
            .unwrap_or("0")
    };
    emu_points(attribute("cx"), attribute("cy"))
}

/// The rotation and flip a drawing's picture states.
fn drawing_orientation(drawing: &str) -> PictureOrientation {
    let Some(transform) = first_local(drawing, "xfrm") else {
        return PictureOrientation::default();
    };
    let rotation_deg = xml::attribute_value(&transform, "rot")
        .and_then(|value| value.trim().parse::<f64>().ok())
        .filter(|value| value.is_finite())
        .map_or(0.0, |value| value / 60_000.0);
    PictureOrientation {
        rotation_deg,
        flip_h: xml::attribute_value(&transform, "flipH").is_some_and(crate::support::truthy),
        flip_v: xml::attribute_value(&transform, "flipV").is_some_and(crate::support::truthy),
    }
}

fn open_tag(text: &str) -> &str {
    let end = xml::open_tag_end(text).unwrap_or(text.len());
    &text[..end]
}

/// The first element whose local name is `local`, whatever namespace prefix it spells.
fn first_local(xml_text: &str, local: &str) -> Option<String> {
    xml::first_local_element(xml_text, local).map(|span| span.text)
}

struct VmlPicture {
    relationship: String,
    cx: String,
    cy: String,
    name: Option<String>,
    description: Option<String>,
    crop: Option<[f64; 4]>,
}

fn vml_picture(element: &str) -> VmlPicture {
    let shape = first_local(element, "shape");
    let imagedata = first_local(element, "imagedata");
    let image_open = imagedata.as_deref().map(open_tag);
    let relationship = image_open
        .and_then(|open| {
            xml::local_attribute_value(open, "id")
                .or_else(|| xml::local_attribute_value(open, "relid"))
        })
        .unwrap_or_default()
        .to_string();
    let crop = image_open.and_then(|open| {
        crate::reading::pictures::crop_from_vml(
            xml::attribute_value(open, "cropleft"),
            xml::attribute_value(open, "croptop"),
            xml::attribute_value(open, "cropright"),
            xml::attribute_value(open, "cropbottom"),
        )
        .values
    });
    let shape_open = shape.as_deref().map(open_tag);
    let style = shape_open.and_then(|open| xml::attribute_value(open, "style"));
    let (width, height) =
        style
            .and_then(crate::support::vml_extent)
            .map_or((0.0, 0.0), |(width, height)| {
                (
                    crate::writing::page::held(width).max(0.0),
                    crate::writing::page::held(height).max(0.0),
                )
            });
    let cx = js_number(js_round(width * EMU_PER_POINT).max(1.0));
    let cy = js_number(js_round(height * EMU_PER_POINT).max(1.0));
    let alt = shape_open
        .and_then(|open| xml::attribute_value(open, "alt"))
        .or_else(|| image_open.and_then(|open| xml::local_attribute_value(open, "title")));
    let name = shape_open
        .and_then(|open| xml::attribute_value(open, "id"))
        .filter(|name| !name.is_empty())
        .or(alt);
    VmlPicture {
        relationship,
        cx,
        cy,
        name: name.map(str::to_string),
        description: alt.map(str::to_string),
        crop,
    }
}

fn crop_src_rect(crop: Option<[f64; 4]>) -> Option<String> {
    crop.map(|values| {
        let side = |value: f64| js_number(js_round(value * 100_000.0));
        format!(
            "<a:srcRect l=\"{}\" t=\"{}\" r=\"{}\" b=\"{}\"/>",
            side(values[0]),
            side(values[1]),
            side(values[2]),
            side(values[3])
        )
    })
}

// ── the story's pictures ─────────────────────────────────────────────────────────────────────

/// One picture of a story: the span an anchor replaces, its carrier, and the name the reading gives
/// its media part.
#[derive(Clone, Debug)]
pub(super) struct PictureRef {
    pub(super) span: (usize, usize),
    /// The enclosing drawing, pict or object.
    pub(super) carrier: (usize, usize),
    /// The picture's own inner element when its carrier holds several pictures.
    pub(super) inner: Option<(usize, usize)>,
    /// The picture's own markup: its inner element when closed, else the blip or imagedata tag.
    pub(super) own: (usize, usize),
    /// The media part's name, or `None` when the picture's relationship does not resolve.
    pub(super) name: Option<String>,
}

/// The pictures of the story `scope` names, from the reading walk's own picture spans: the
/// definition the scope falls inside in a notes or comments part, or the whole part when the story
/// is not a definition of one.
pub(super) fn story_pictures(
    part_text: &str,
    spans: &[PictureSpan],
    scope: Option<(usize, usize)>,
) -> Vec<PictureRef> {
    let mut found: Vec<PictureRef> = spans
        .iter()
        .map(|span| PictureRef {
            span: span.carrier,
            carrier: span.carrier,
            inner: span.inner,
            own: span.own,
            name: span.part.as_deref().map(|part| {
                crate::support::neutralized_name(crate::support::file_name_or_path(part))
            }),
        })
        .collect();
    let mut counts: HashMap<(usize, usize), usize> = HashMap::new();
    for picture in &found {
        *counts.entry(picture.carrier).or_default() += 1;
    }
    for picture in &mut found {
        if counts.get(&picture.carrier).copied().unwrap_or(0) > 1
            && let Some(inner) = picture.inner
        {
            picture.span = inner;
        }
    }
    let Some((start, end)) = story_span(part_text, scope) else {
        return found;
    };
    found
        .into_iter()
        .filter(|picture| picture.span.0 >= start && picture.span.1 <= end)
        .collect()
}

/// The definition element and reference elements of a notes or comments part, by local name.
fn note_part_tags(root: &str) -> Option<(&'static str, &'static [&'static str])> {
    let kind = super::story_kind_of_root(Some(root))?;
    Some((kind.definition_tag()?, kind.reference_tags()))
}

/// The definition span of a notes or comments story that contains `scope`, or `None` for a body,
/// header or footer part.
fn story_span(part_text: &str, scope: Option<(usize, usize)>) -> Option<(usize, usize)> {
    let root = xml::root_local(part_text)?;
    let (tag, _) = note_part_tags(&root)?;
    let at = scope?.0;
    text::tag_spans(part_text, &xml::local_tag_pattern(tag))
        .into_iter()
        .filter(|span| !span.self_closing && span.start <= at && at < span.end)
        .min_by_key(|span| span.end.saturating_sub(span.start))
        .map(|span| (span.start, span.end))
}

fn paragraph_containing(xml_text: &str, at: usize) -> Option<(usize, usize)> {
    text::docx_paragraphs(xml_text)
        .into_iter()
        .filter(|(start, end)| *start <= at && at < *end)
        .min_by_key(|(start, end)| end.saturating_sub(*start))
}

fn section_for_paragraph(
    sections: &[blocks::SectionSpan],
    paragraph: (usize, usize),
) -> Option<(usize, usize)> {
    for section in sections {
        if let Some((start, end)) = section.paragraph
            && (start >= paragraph.0 || (start <= paragraph.0 && paragraph.0 < end))
        {
            return Some(section.section);
        }
    }
    sections.last().map(|section| section.section)
}

fn section_references(
    document: &str,
    span: (usize, usize),
    rels: &HashMap<String, String>,
    part: &str,
) -> bool {
    let section = &document[span.0..span.1];
    let body = xml::element_parts_local(section, "sectPr")
        .map(|parts| parts.body)
        .unwrap_or_default();
    for (start, end, child) in xml::any_element_spans(&body) {
        if !matches!(xml::local_of(&child), "headerReference" | "footerReference") {
            continue;
        }
        let Some(id) = xml::local_attribute_value(&body[start..end], "id") else {
            continue;
        };
        if rels.get(id).is_some_and(|target| target == part) {
            return true;
        }
    }
    false
}

fn definition_id(part_text: &str, anchor: (usize, usize), tag: &str) -> Option<String> {
    let spans = text::tag_spans(part_text, &xml::local_tag_pattern(tag));
    let found = spans
        .iter()
        .filter(|span| span.start <= anchor.0 && anchor.1 <= span.end)
        .min_by_key(|span| span.end.saturating_sub(span.start))?;
    let element = &part_text[found.start..found.end];
    let open = open_tag(element);
    xml::local_attribute_value(open, "id").map(str::to_string)
}

fn reference_position(xml_text: &str, tags: &[&str], id: &str) -> Option<usize> {
    let mut best: Option<usize> = None;
    for tag in tags {
        for found in xml::local_tag_pattern(tag).find_iter(xml_text) {
            let open = found.as_str();
            if open.starts_with("</") {
                continue;
            }
            if xml::local_attribute_value(open, "id") == Some(id) {
                best = Some(best.map_or(found.start(), |at| at.min(found.start())));
                break;
            }
        }
    }
    best
}

fn note_reference_section(
    editor: &mut Editor,
    working: &mut Working,
    sections: &[blocks::SectionSpan],
    document: &str,
    part_text: &str,
    anchor: (usize, usize),
    rels: &HashMap<String, String>,
) -> Result<Option<String>, Failure> {
    let root = xml::root_local(part_text).unwrap_or_default();
    let Some((tag, reference_tags)) = note_part_tags(&root) else {
        return Ok(None);
    };
    let Some(id) = definition_id(part_text, anchor, tag) else {
        return Ok(None);
    };
    if let Some(at) = reference_position(document, reference_tags, &id) {
        let paragraph = paragraph_containing(document, at).unwrap_or((at, at));
        if let Some(span) = section_for_paragraph(sections, paragraph) {
            return Ok(Some(document[span.0..span.1].to_string()));
        }
    }
    for section in sections {
        let section_xml = &document[section.section.0..section.section.1];
        let Some(parts) = xml::element_parts_local(section_xml, "sectPr") else {
            continue;
        };
        for (start, end, child) in xml::any_element_spans(&parts.body) {
            if !matches!(xml::local_of(&child), "headerReference" | "footerReference") {
                continue;
            }
            let Some(rel_id) = xml::local_attribute_value(&parts.body[start..end], "id") else {
                continue;
            };
            let Some(part) = rels.get(rel_id) else {
                continue;
            };
            let Some(text) = working.scan_text(editor, part)? else {
                continue;
            };
            if reference_position(&text, reference_tags, &id).is_some() {
                return Ok(Some(section_xml.to_string()));
            }
        }
    }
    Ok(sections
        .first()
        .map(|section| document[section.section.0..section.section.1].to_string()))
}

fn anchor_section(
    editor: &mut Editor,
    working: &mut Working,
    part: &str,
    part_text: &str,
    document: &str,
    anchor: (usize, usize),
) -> Result<Option<String>, Failure> {
    let sections = blocks::document_sections(document);
    if part == super::DOCX_DOCUMENT {
        return Ok(section_for_paragraph(&sections, anchor)
            .map(|span| document[span.0..span.1].to_string()));
    }
    let kind = super::story_kind_of_root(xml::root_local(part_text).as_deref());
    let rels = working.relationship_map(editor, super::DOCX_DOCUMENT)?;
    if matches!(kind, Some(StoryKind::Header | StoryKind::Footer)) {
        if let Some(span) = sections
            .iter()
            .map(|section| section.section)
            .find(|span| section_references(document, *span, &rels, part))
        {
            return Ok(Some(document[span.0..span.1].to_string()));
        }
        return Ok(sections
            .first()
            .map(|section| document[section.section.0..section.section.1].to_string()));
    }
    if matches!(
        kind,
        Some(StoryKind::Footnote | StoryKind::Endnote | StoryKind::Comment)
    ) && let Some(section) = note_reference_section(
        editor, working, &sections, document, part_text, anchor, &rels,
    )? {
        return Ok(Some(section));
    }
    Ok(sections
        .first()
        .map(|section| document[section.section.0..section.section.1].to_string()))
}

/// The geometry an anchored picture's answer reports against: the section that carries the anchor.
pub(super) fn answer_geometry(
    editor: &mut Editor,
    working: &mut Working,
    part: &str,
    part_text: &str,
    document: &str,
    anchor: (usize, usize),
) -> Result<PageGeometry, Failure> {
    Ok(
        anchor_section(editor, working, part, part_text, document, anchor)?.map_or_else(
            || section_geometry(""),
            |section| section_geometry(&section),
        ),
    )
}

// ── anchor_image ────────────────────────────────────────────────────────────────────────────

/// Whether `span` lies inside `scope`, when one is stated.
fn within_scope(scope: Option<(usize, usize)>, span: (usize, usize)) -> bool {
    scope.is_none_or(|(start, end)| start <= span.0 && span.1 <= end)
}

/// `anchor_image` edit: anchor the `picture`-th picture of the story.
#[expect(
    clippy::too_many_lines,
    reason = "the edit resolves the picture, its anchor, its replacement and its answer in one place"
)]
#[expect(
    clippy::too_many_arguments,
    reason = "the edit carries its part, its scope and the document it belongs to"
)]
pub(super) fn anchor_image(
    part: &str,
    part_text: &str,
    xml_text: &str,
    scope: Option<(usize, usize)>,
    edit: &Value,
    miss: &str,
    editor: &mut Editor,
    working: &mut Working,
    document: &str,
) -> Result<String, Failure> {
    let marks = &vocabulary().marks;
    let number = edit
        .get("picture")
        .and_then(Value::as_u64)
        .filter(|number| *number >= 1)
        .ok_or_else(|| {
            Failure::usage(marks.format(
                "edit_docx_cell_number",
                &[
                    ("what", "picture"),
                    ("value", &stringified(edit.get("picture"))),
                ],
            ))
        })?;
    let branches = super::target::alternate_branches(editor, working, part, part_text)?;
    let found = story_pictures(part_text, &branches.pictures, scope);
    let resolved: Vec<&PictureRef> = found
        .iter()
        .filter(|picture| picture.name.is_some())
        .collect();
    let index = usize::try_from(number.saturating_sub(1)).unwrap_or(usize::MAX);
    let Some(&picture) = resolved.get(index) else {
        let listed = if resolved.is_empty() {
            "none".to_string()
        } else {
            resolved
                .iter()
                .enumerate()
                .map(|(at, picture)| {
                    format!(
                        "{}: {}",
                        at + 1,
                        picture.name.as_deref().unwrap_or_default()
                    )
                })
                .collect::<Vec<_>>()
                .join(", ")
        };
        return Err(Failure::usage(marks.format(
            "edit_docx_picture_missing",
            &[
                ("number", &number.to_string()),
                ("story", miss),
                ("count", &resolved.len().to_string()),
                ("s", crate::support::plural(resolved.len())),
                ("list", &listed),
            ],
        )));
    };
    if !within_scope(scope, picture.span) || !within_scope(scope, picture.carrier) {
        return Err(Failure::usage(marks.format(
            "edit_docx_picture_outside",
            &[("number", &number.to_string()), ("story", miss)],
        )));
    }
    let Some(anchor_value) = edit.get("anchor").filter(|value| !value.is_null()) else {
        return Err(Failure::usage(
            marks.get("edit_docx_anchor_shape").to_string(),
        ));
    };
    let spec = parse(anchor_value)?;
    let dialect = super::Dialect::of(part_text);
    let word = super::word_prefix(part_text, dialect);
    let (wp_ns, a_ns, pic_ns) = dialect.drawing_namespaces();
    let rel_ns = dialect.relationship_ns();
    let in_carrier = found
        .iter()
        .filter(|other| other.carrier == picture.carrier)
        .count()
        > 1;
    let removal = if picture.span == picture.carrier && in_carrier {
        picture.own
    } else {
        picture.span
    };
    let (size, replaced, replacement, orientation) = if removal == picture.carrier {
        let element = &part_text[removal.0..removal.1];
        if !balanced_root(element) {
            return Err(carrier_refusal(number, element));
        }
        let (rewritten, size, orientation) = if let Some(drawing) = first_local(element, "drawing")
        {
            let id = drawing_id(&drawing);
            let payload = existing_payload(&drawing, &id);
            let size = drawing_points(&drawing);
            let orientation = drawing_orientation(&drawing);
            let rewritten =
                anchored_drawing(&word, &spec, &id, &payload, (wp_ns, a_ns, pic_ns, rel_ns));
            (rewritten, size, orientation)
        } else {
            let (rewritten, size) = anchored_from_vml(element, part_text, &spec, dialect);
            (rewritten, size, PictureOrientation::default())
        };
        (size, removal, rewritten, orientation)
    } else {
        let carrier_span = picture.carrier;
        let carrier = &part_text[carrier_span.0..carrier_span.1];
        let inner = &part_text[removal.0..removal.1];
        let orientation = drawing_orientation(inner);
        let (rewritten, size) =
            anchored_from_drawing_picture(inner, carrier, &spec, dialect, &word)
                .unwrap_or_else(|| anchored_from_vml(inner, part_text, &spec, dialect));
        let replacement = split_around_picture(
            part_text,
            picture,
            number,
            carrier_span,
            removal,
            rewritten,
            &found,
            &branches.discarded,
        )?;
        (size, carrier_span, replacement, orientation)
    };
    let paragraph = paragraph_containing(part_text, picture.span.0).unwrap_or(picture.span);
    let geometry = answer_geometry(editor, working, part, part_text, document, paragraph)?;
    let unplaceable = anchor_unplaceable(part_text, paragraph);
    for note in answer_notes(&spec, number, geometry, size, orientation, unplaceable) {
        editor.note(note, false);
    }
    let base = scope.map_or(0, |(start, _)| start);
    let start = replaced.0.saturating_sub(base);
    let end = replaced.1.saturating_sub(base);
    Ok(format!(
        "{}{}{}",
        &xml_text[..start],
        replacement,
        &xml_text[end..]
    ))
}

/// The refusal naming the carrier whose shape cannot be rewritten safely.
fn carrier_refusal(number: u64, carrier: &str) -> Failure {
    let carrier = xml::tag_token_iter(carrier).next().map_or_else(
        || "picture carrier".to_string(),
        |token| xml::local_of(token.name).to_string(),
    );
    Failure::usage(vocabulary().marks.format(
        "edit_docx_picture_carrier",
        &[("number", &number.to_string()), ("carrier", &carrier)],
    ))
}

/// The carrier replaced by the anchored picture: the carrier's markup before and after the picture
/// kept as carriers of their own, the anchored drawing between them, and every emitted drawing given
/// a fresh id. A carrier whose shape cannot be split into balanced pieces is refused.
#[expect(
    clippy::too_many_arguments,
    reason = "a split carries its picture, its carrier, its siblings and the walk's discarded spans"
)]
#[expect(
    clippy::too_many_lines,
    reason = "one carrier's split validates its siblings, wrappers and boundaries in one place"
)]
fn split_around_picture(
    part_text: &str,
    picture: &PictureRef,
    number: u64,
    carrier_span: (usize, usize),
    removal: (usize, usize),
    rewritten: String,
    found: &[PictureRef],
    discarded: &[(usize, usize)],
) -> Result<String, Failure> {
    let carrier = &part_text[carrier_span.0..carrier_span.1];
    let refuse = || carrier_refusal(number, carrier);
    if !balanced_root(carrier)
        || discarded
            .iter()
            .any(|(start, end)| *start < carrier_span.1 && carrier_span.0 < *end)
    {
        return Err(refuse());
    }
    let mut siblings: Vec<(usize, usize)> = found
        .iter()
        .filter(|other| other.carrier == picture.carrier)
        .map(|other| other.own)
        .collect();
    siblings.sort_unstable();
    if !siblings.contains(&removal) {
        return Err(refuse());
    }
    let mut previous_end = 0usize;
    for &(start, end) in &siblings {
        if start < carrier_span.0 || end > carrier_span.1 || start < previous_end || start >= end {
            return Err(refuse());
        }
        previous_end = end;
    }
    let siblings: Vec<(usize, usize)> = siblings
        .into_iter()
        .map(|(start, end)| {
            (
                start.saturating_sub(carrier_span.0),
                end.saturating_sub(carrier_span.0),
            )
        })
        .collect();
    let removal = (
        removal.0.saturating_sub(carrier_span.0),
        removal.1.saturating_sub(carrier_span.0),
    );
    let tokens: Vec<xml::TagToken<'_>> = xml::tag_token_iter(carrier).collect();
    let mut stack: Vec<(String, usize, usize)> = Vec::new();
    let mut shared: Option<Vec<(String, usize, usize)>> = None;
    let mut at_sibling = 0usize;
    for token in &tokens {
        while at_sibling < siblings.len() && token.start >= siblings[at_sibling].0 {
            if token.start != siblings[at_sibling].0 {
                return Err(refuse());
            }
            match &shared {
                None => shared = Some(stack.clone()),
                Some(existing) if *existing != stack => return Err(refuse()),
                Some(_) => {}
            }
            at_sibling += 1;
        }
        match token.kind {
            xml::TagKind::Open => stack.push((token.name.to_string(), token.start, token.end)),
            xml::TagKind::Close => {
                if stack.pop().is_none_or(|(name, _, _)| name != token.name) {
                    return Err(refuse());
                }
            }
            xml::TagKind::Empty => {}
        }
    }
    if at_sibling != siblings.len() {
        return Err(refuse());
    }
    let ancestors = shared.ok_or_else(refuse)?;
    if ancestors.is_empty()
        || ancestors.iter().skip(1).any(|(name, _, _)| {
            !matches!(
                xml::local_of(name),
                "inline" | "anchor" | "graphic" | "graphicData"
            )
        })
    {
        return Err(refuse());
    }
    let ancestors_end = ancestors.last().map_or(0, |(_, _, end)| *end);
    let last_end = siblings.last().map_or(0, |(_, end)| *end);
    let mut expected = ancestors.iter().rev().map(|(name, _, _)| name.as_str());
    let mut closing_start = None;
    for token in tokens.iter().filter(|token| token.start >= last_end) {
        if closing_start.is_none() {
            closing_start = Some(token.start);
        }
        if token.kind != xml::TagKind::Close || expected.next() != Some(token.name) {
            return Err(refuse());
        }
    }
    if expected.next().is_some() {
        return Err(refuse());
    }
    let closing_start = closing_start.ok_or_else(refuse)?;
    let mut covered = ancestors_end;
    for &(start, end) in &siblings {
        if start < covered || end > closing_start || !carrier[covered..start].trim().is_empty() {
            return Err(refuse());
        }
        covered = end;
    }
    if !carrier[covered..closing_start].trim().is_empty() {
        return Err(refuse());
    }
    let inner_start = removal.0;
    let inner_end = removal.1;
    if inner_start < ancestors_end || inner_end > closing_start || inner_start > inner_end {
        return Err(refuse());
    }
    let opening = &carrier[..ancestors_end];
    let closing = &carrier[closing_start..];
    let before = &carrier[ancestors_end..inner_start];
    let after = &carrier[inner_end..closing_start];
    let mut pieces = Vec::new();
    if siblings.iter().any(|&(start, _)| start < removal.0) {
        let piece = format!("{opening}{before}{closing}");
        if !balanced_root(&piece) {
            return Err(refuse());
        }
        pieces.push(piece);
    }
    pieces.push(rewritten);
    if siblings.iter().any(|&(start, _)| start >= removal.1) {
        let piece = format!("{opening}{after}{closing}");
        if !balanced_root(&piece) {
            return Err(refuse());
        }
        pieces.push(piece);
    }
    let mut ids = blocks::DrawingIds::of(part_text);
    let mut out = String::new();
    for piece in pieces {
        out.push_str(&renumber_drawing(&piece, &mut ids));
    }
    Ok(out)
}

/// Whether `text` is one complete element whose open and close tags balance.
fn balanced_root(text: &str) -> bool {
    let mut stack: Vec<&str> = Vec::new();
    let mut roots = 0usize;
    for token in xml::tag_token_iter(text) {
        match token.kind {
            xml::TagKind::Open => {
                if stack.is_empty() {
                    roots += 1;
                }
                stack.push(token.name);
            }
            xml::TagKind::Close => {
                if stack.pop() != Some(token.name) {
                    return false;
                }
            }
            xml::TagKind::Empty => {
                if stack.is_empty() {
                    roots += 1;
                }
            }
        }
    }
    roots == 1 && stack.is_empty()
}

/// `carrier` with every `docPr` id set to a fresh one, so each piece a split emits draws under
/// distinct drawing ids.
fn renumber_drawing(carrier: &str, ids: &mut blocks::DrawingIds) -> String {
    let mut out = String::with_capacity(carrier.len());
    let mut last = 0usize;
    for found in xml::local_element_pattern("docPr").find_iter(carrier) {
        if found.as_str().starts_with("</") {
            continue;
        }
        out.push_str(&carrier[last..found.start()]);
        let id = ids.next().to_string();
        out.push_str(&xml::set_xml_attribute(found.as_str(), "id", Some(&id)));
        last = found.end();
    }
    out.push_str(&carrier[last..]);
    out
}

fn anchored_from_vml(
    element: &str,
    part_text: &str,
    spec: &AnchorSpec,
    dialect: super::Dialect,
) -> (String, (f64, f64)) {
    let (wp_ns, a_ns, pic_ns) = dialect.drawing_namespaces();
    let rel_ns = dialect.relationship_ns();
    let vml = vml_picture(element);
    let id = blocks::next_drawing_id(part_text).to_string();
    let name = vml.name.unwrap_or_else(|| format!("Picture {id}"));
    let src_rect = crop_src_rect(vml.crop);
    let fields = PictureFields {
        cx: &vml.cx,
        cy: &vml.cy,
        id: &id,
        relationship: &vml.relationship,
        name: &name,
        description: vml.description.as_deref(),
        title: None,
        src_rect: src_rect.as_deref(),
        cstate: Some("none"),
        pic_id: "0",
        pic_ns,
        a_ns,
    };
    let payload = new_payload(&fields);
    let size = emu_points(&vml.cx, &vml.cy);
    let word = super::word_prefix(part_text, dialect);
    (
        anchored_drawing(&word, spec, &id, &payload, (wp_ns, a_ns, pic_ns, rel_ns)),
        size,
    )
}

fn anchored_from_drawing_picture(
    inner: &str,
    carrier: &str,
    spec: &AnchorSpec,
    dialect: super::Dialect,
    word: &str,
) -> Option<(String, (f64, f64))> {
    let blip = first_local(inner, "blip")?;
    let relationship = xml::local_attribute_value(&blip, "embed")?.to_string();
    let extent = first_local(carrier, "extent");
    let attribute = |name: &str| {
        extent
            .as_ref()
            .and_then(|found| xml::attribute_value(found, name))
            .unwrap_or("0")
            .to_string()
    };
    let cx = attribute("cx");
    let cy = attribute("cy");
    let id = drawing_id(carrier);
    let nv = first_local(inner, "cNvPr");
    let name = nv
        .as_ref()
        .and_then(|found| xml::attribute_value(found, "name"))
        .filter(|name| !name.is_empty())
        .map_or_else(|| format!("Picture {id}"), str::to_string);
    let description = nv
        .as_ref()
        .and_then(|found| xml::attribute_value(found, "descr"))
        .map(str::to_string);
    let src_rect = first_local(inner, "srcRect");
    let title = first_local(carrier, "docPr")
        .and_then(|found| xml::attribute_value(&found, "title").map(str::to_string));
    let cstate = xml::attribute_value(&blip, "cstate").map(str::to_string);
    let pic_id = nv
        .as_ref()
        .and_then(|found| xml::attribute_value(found, "id").map(str::to_string))
        .unwrap_or_else(|| "0".to_string());
    let (wp_ns, a_ns, pic_ns) = dialect.drawing_namespaces();
    let rel_ns = dialect.relationship_ns();
    let fields = PictureFields {
        cx: &cx,
        cy: &cy,
        id: &id,
        relationship: &relationship,
        name: &name,
        description: description.as_deref(),
        title: title.as_deref(),
        src_rect: src_rect.as_deref(),
        cstate: cstate.as_deref(),
        pic_id: &pic_id,
        pic_ns,
        a_ns,
    };
    let payload = new_payload(&fields);
    let size = emu_points(&cx, &cy);
    Some((
        anchored_drawing(word, spec, &id, &payload, (wp_ns, a_ns, pic_ns, rel_ns)),
        size,
    ))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testing::opened_edit_docx;
    use serde_json::json;

    macro_rules! doc_xml {
        ($($rest:tt)*) => {
            concat!(
                r#"<w:document "#, crate::docx_test_namespaces!(), r#"><w:body>"#,
                $($rest)*
            )
        };
    }

    fn geometry(odd: bool) -> PageGeometry {
        PageGeometry {
            width: 612.0,
            height: 792.0,
            left: 72.0,
            right: 72.0,
            top: 72.0,
            bottom: 72.0,
            column_left: Some(72.0),
            column_width: Some(468.0),
            odd: Some(odd),
        }
    }

    fn attr(xml_text: &str, element: &str, name: &str) -> Option<String> {
        xml::first_element(xml_text, element)
            .and_then(|found| xml::attribute_value(&found.text, name).map(str::to_string))
    }

    fn child_names(body: &str) -> Vec<String> {
        xml::any_element_spans(body)
            .into_iter()
            .map(|(_, _, name)| name)
            .collect()
    }

    #[test]
    fn wrap_none_needs_an_explicit_behind_choice() {
        let failure = parse(&json!({
            "horizontal": { "relative": "page", "offset": 0 },
            "vertical": { "relative": "page", "offset": 0 },
            "wrap": "none"
        }))
        .expect_err("no behind choice");
        assert!(failure.reason.contains("behind"), "{failure:?}");
        let spec = parse(&json!({
            "horizontal": { "relative": "page", "offset": 0 },
            "vertical": { "relative": "page", "offset": 0 },
            "wrap": "none",
            "behind": true
        }))
        .expect("behind stated");
        assert!(spec.behind);
    }

    #[test]
    fn a_negative_offset_places_into_the_margin() {
        let spec = parse(&json!({
            "horizontal": { "relative": "margin", "offset": -20 },
            "vertical": { "relative": "margin", "offset": 10 }
        }))
        .expect("a negative offset");
        let (x, y) = place(&spec, geometry(true));
        assert!((x.expect("x") - (72.0 - 20.0)).abs() < 0.001, "{x:?}");
        assert!((y.expect("y") - (72.0 + 10.0)).abs() < 0.001, "{y:?}");
    }

    #[test]
    fn an_anchor_relative_to_a_line_names_itself() {
        let spec = parse(&json!({
            "horizontal": { "relative": "column", "offset": 0 },
            "vertical": { "relative": "line", "offset": 0 }
        }))
        .expect("a line anchor");
        let (_, y) = place(&spec, geometry(true));
        assert_eq!(y, None);
    }

    #[test]
    fn non_string_wrap_and_side_are_refused() {
        let wrap = parse(&json!({
            "horizontal": { "relative": "page", "offset": 0 },
            "vertical": { "relative": "page", "offset": 0 },
            "wrap": 4
        }))
        .expect_err("a numeric wrap");
        assert!(wrap.reason.contains("wrap"), "{wrap:?}");
        let side = parse(&json!({
            "horizontal": { "relative": "page", "offset": 0 },
            "vertical": { "relative": "page", "offset": 0 },
            "wrap": "square",
            "side": true
        }))
        .expect_err("a boolean side");
        assert!(side.reason.contains("side"), "{side:?}");
    }

    #[test]
    fn a_side_on_a_wrap_that_takes_none_is_refused() {
        let failure = parse(&json!({
            "horizontal": { "relative": "page", "offset": 0 },
            "vertical": { "relative": "page", "offset": 0 },
            "wrap": "top_and_bottom",
            "side": "left"
        }))
        .expect_err("a side on a wrap that takes none");
        assert!(
            failure.reason.contains("wrap top_and_bottom takes no side"),
            "{failure:?}"
        );
    }

    #[test]
    fn inside_and_outside_mirror_by_page_parity() {
        let spec = parse(&json!({
            "horizontal": { "relative": "insideMargin", "offset": 0 },
            "vertical": { "relative": "outsideMargin", "offset": 0 }
        }))
        .expect("an inside anchor");
        let (odd_x, odd_y) = place(&spec, geometry(true));
        let (even_x, even_y) = place(&spec, geometry(false));
        assert_eq!((odd_x, odd_y), (Some(72.0), Some(720.0)));
        assert_eq!((even_x, even_y), (Some(540.0), Some(72.0)));
    }

    #[test]
    fn a_multi_column_section_leaves_the_column_unresolved() {
        let spec = parse(&json!({
            "horizontal": { "relative": "column", "offset": 0 },
            "vertical": { "relative": "page", "offset": 0 }
        }))
        .expect("a column anchor");
        let mut page = geometry(true);
        page.column_left = None;
        page.column_width = None;
        let (x, y) = place(&spec, page);
        assert_eq!(x, None);
        assert_eq!(y, Some(0.0));
        let notes = answer_notes(
            &spec,
            1,
            page,
            (10.0, 10.0),
            PictureOrientation::default(),
            false,
        );
        assert_eq!(notes.len(), 1);
        assert!(notes[0].contains("column"), "{notes:?}");
    }

    #[test]
    fn the_anchor_wrapper_orders_its_children_and_states_simple_pos() {
        let spec = parse(&json!({
            "horizontal": { "relative": "page", "offset": 10 },
            "vertical": { "relative": "page", "offset": -20 },
            "wrap": "tight",
            "behind": false
        }))
        .expect("an anchor");
        let payload = new_payload(&PictureFields {
            cx: "914400",
            cy: "457200",
            id: "1",
            relationship: "rId1",
            name: "Picture 1",
            description: None,
            title: None,
            src_rect: None,
            cstate: Some("none"),
            pic_id: "0",
            pic_ns: "pic-ns",
            a_ns: "a-ns",
        });
        let drawing = anchored_drawing(
            "w:",
            &spec,
            "1",
            &payload,
            ("wp-ns", "a-ns", "pic-ns", "r-ns"),
        );
        let anchor = xml::first_element(&drawing, "wp:anchor").expect("an anchor");
        assert_eq!(xml::attribute_value(&anchor.text, "simplePos"), Some("0"));
        assert_eq!(xml::attribute_value(&anchor.text, "behindDoc"), Some("0"));
        assert_eq!(xml::attribute_value(&anchor.text, "distT"), Some("0"));
        let parts = xml::element_parts(&anchor.text, "wp:anchor").expect("the anchor body");
        assert_eq!(
            child_names(&parts.body),
            [
                "wp:simplePos",
                "wp:positionH",
                "wp:positionV",
                "wp:extent",
                "wp:effectExtent",
                "wp:wrapTight",
                "wp:docPr",
                "wp:cNvGraphicFramePr",
                "a:graphic"
            ]
        );
        let offsets: Vec<String> = xml::any_element_spans(&parts.body)
            .into_iter()
            .filter(|(_, _, name)| matches!(name.as_str(), "wp:positionH" | "wp:positionV"))
            .filter_map(|(start, end, _)| {
                let element = &parts.body[start..end];
                let inner = xml::first_element(element, "wp:posOffset")?;
                let inner_parts = xml::element_parts(&inner.text, "wp:posOffset")?;
                Some(xml::element_text(&inner_parts.body).into_owned())
            })
            .collect();
        assert_eq!(offsets, ["127000", "-254000"]);
        let tight = xml::first_element(&parts.body, "wp:wrapTight").expect("a tight wrap");
        assert!(
            xml::first_element(&tight.text, "wp:lineTo")
                .and_then(|found| xml::attribute_value(&found.text, "x").map(str::to_string))
                .as_deref()
                == Some("21600"),
            "{drawing}"
        );
    }

    #[test]
    fn a_cropped_described_picture_keeps_its_payload() {
        let drawing = concat!(
            r#"<w:drawing><wp:inline><wp:extent cx="914400" cy="457200"/>"#,
            r#"<wp:effectExtent t="0" r="0" b="0" l="0"/>"#,
            r#"<wp:docPr id="7" name="Photo" descr="A described photo" title="Title"/>"#,
            r#"<wp:cNvGraphicFramePr><a:graphicFrameLocks noChangeAspect="1"/></wp:cNvGraphicFramePr>"#,
            r#"<a:graphic><a:graphicData uri="pic"><pic:pic>"#,
            r#"<pic:nvPicPr><pic:cNvPr id="0" name="Photo" descr="A described photo"/></pic:nvPicPr>"#,
            r#"<pic:blipFill><a:blip r:embed="rId7" cstate="print"/><a:srcRect l="1000" t="2000" r="3000" b="4000"/><a:stretch><a:fillRect/></a:stretch></pic:blipFill>"#,
            r#"<pic:spPr><a:xfrm><a:off x="0" y="0"/><a:ext cx="914400" cy="457200"/></a:xfrm></pic:spPr>"#,
            r#"</pic:pic></a:graphicData></a:graphic></wp:inline></w:drawing>"#,
        );
        let payload = existing_payload(drawing, "7");
        let after = &payload.after_wrap;
        assert_eq!(attr(after, "wp:docPr", "id").as_deref(), Some("7"));
        assert_eq!(attr(after, "wp:docPr", "name").as_deref(), Some("Photo"));
        assert_eq!(
            attr(after, "wp:docPr", "descr").as_deref(),
            Some("A described photo")
        );
        assert_eq!(attr(after, "wp:docPr", "title").as_deref(), Some("Title"));
        assert_eq!(attr(after, "pic:cNvPr", "id").as_deref(), Some("0"));
        assert_eq!(attr(after, "pic:cNvPr", "name").as_deref(), Some("Photo"));
        assert_eq!(attr(after, "a:blip", "cstate").as_deref(), Some("print"));
        assert_eq!(attr(after, "a:srcRect", "l").as_deref(), Some("1000"));
        assert_eq!(attr(after, "a:srcRect", "b").as_deref(), Some("4000"));
    }

    #[test]
    fn a_vml_picture_keeps_its_relationship_and_size() {
        let pict = concat!(
            r#"<w:pict><v:shape id="VmlName" alt="Vml alt" style="width:72pt;height:36pt">"#,
            r#"<v:imagedata r:id="rId3" o:title="Vml title"/></v:shape></w:pict>"#,
        );
        let vml = vml_picture(pict);
        assert_eq!(vml.relationship, "rId3");
        assert_eq!(vml.cx, "914400");
        assert_eq!(vml.cy, "457200");
        assert_eq!(vml.name.as_deref(), Some("VmlName"));
        assert_eq!(vml.description.as_deref(), Some("Vml alt"));
    }

    #[test]
    fn pictures_count_vml_and_the_chosen_alternate_content_branch() {
        let xml = doc_xml!(
            r#"<w:p><w:r><w:drawing><wp:inline><a:graphic><pic:pic>"#,
            r#"<a:blip r:embed="rId1"/></pic:pic></a:graphic></wp:inline></w:drawing></w:r></w:p>"#,
            r#"<w:p><w:r><w:pict><v:shape style="width:72pt;height:36pt"><v:imagedata r:id="rId2"/></v:shape></w:pict></w:r></w:p>"#,
            r#"<w:p><w:r><mc:AlternateContent>"#,
            r#"<mc:Choice Requires="wps"><w:drawing><wp:inline><a:graphic><pic:pic><a:blip r:embed="rId1"/></pic:pic></a:graphic></wp:inline></w:drawing><w:t>Choice</w:t></mc:Choice>"#,
            r#"<mc:Fallback><w:pict><v:shape><v:imagedata r:id="rId2"/></v:shape></w:pict></mc:Fallback>"#,
            r#"</mc:AlternateContent></w:r></w:p>"#,
            r#"</w:body></w:document>"#,
        );
        let rels = HashMap::from([
            ("rId1".to_string(), "word/media/image1.png".to_string()),
            ("rId2".to_string(), "word/media/image2.png".to_string()),
        ]);
        let found = pictures(xml, &rels);
        assert_eq!(
            found.len(),
            3,
            "{:?}",
            found.iter().map(|p| &p.name).collect::<Vec<_>>()
        );
        assert_eq!(found[0].name.as_deref(), Some("image1.png"));
        assert_eq!(found[1].name.as_deref(), Some("image2.png"));
        assert_eq!(found[2].name.as_deref(), Some("image1.png"));
    }

    fn picture_spans(xml_text: &str, rels: &HashMap<String, String>) -> Vec<PictureSpan> {
        use crate::reading::ooxml::{AddressPart, NoteKind};
        let kind = match xml::root_local(xml_text).as_deref() {
            Some("footnotes") => AddressPart::Definitions(NoteKind::Footnote),
            Some("endnotes") => AddressPart::Definitions(NoteKind::Endnote),
            Some("comments") => AddressPart::Definitions(NoteKind::Comment),
            _ => AddressPart::Body,
        };
        crate::reading::ooxml::picture_spans_with_rels(xml_text, rels, kind)
    }

    fn pictures(xml_text: &str, rels: &HashMap<String, String>) -> Vec<PictureRef> {
        story_pictures(xml_text, &picture_spans(xml_text, rels), None)
    }

    const SECTION: &str = r#"<w:sectPr><w:pgSz w:w="12240" w:h="15840"/><w:pgMar w:top="1440" w:right="1440" w:bottom="1440" w:left="1440"/></w:sectPr>"#;

    fn anchor_edit() -> Value {
        json!({
            "op": "anchor_image",
            "picture": 1,
            "anchor": {
                "horizontal": { "relative": "page", "offset": 0 },
                "vertical": { "relative": "page", "offset": 0 },
                "wrap": "none",
                "behind": false
            }
        })
    }

    #[test]
    fn answer_notes_state_the_page_corner_and_unresolved_axes() {
        let spec = parse(&json!({
            "horizontal": { "relative": "column", "offset": 10.5 },
            "vertical": { "relative": "margin", "offset": -5.25 }
        }))
        .expect("a column anchor");
        let notes = answer_notes(
            &spec,
            1,
            geometry(true),
            (100.0, 50.0),
            PictureOrientation::default(),
            false,
        );
        assert_eq!(notes.len(), 1, "{notes:?}");
        assert!(
            notes[0]
                .contains("(82.5, 66.75) points from the page's top-left corner, 100 by 50 points"),
            "{notes:?}"
        );
        for (horizontal, vertical) in [
            ("character", "page"),
            ("page", "paragraph"),
            ("page", "line"),
        ] {
            let spec = parse(&json!({
                "horizontal": { "relative": horizontal, "offset": 0 },
                "vertical": { "relative": vertical, "offset": 0 }
            }))
            .expect("an anchor");
            let notes = answer_notes(
                &spec,
                1,
                geometry(true),
                (10.0, 10.0),
                PictureOrientation::default(),
                false,
            );
            assert!(
                notes.iter().all(|note| !note.contains("lands at")),
                "{notes:?}"
            );
            assert_eq!(notes.len(), 1, "{notes:?}");
            assert!(
                notes[0].contains(if horizontal == "character" {
                    "character"
                } else {
                    vertical
                }),
                "{notes:?}"
            );
        }
    }

    #[test]
    fn anchor_image_keeps_a_cropped_described_picture_payload() {
        let (mut editor, _directory) = opened_edit_docx();
        let drawing = concat!(
            r#"<w:drawing><wp:inline><wp:extent cx="914400" cy="457200"/>"#,
            r#"<wp:effectExtent t="0" r="0" b="0" l="0"/>"#,
            r#"<wp:docPr id="7" name="Photo" descr="A described photo" title="Title"/>"#,
            r#"<wp:cNvGraphicFramePr><a:graphicFrameLocks noChangeAspect="1"/></wp:cNvGraphicFramePr>"#,
            r#"<a:graphic><a:graphicData uri="pic"><pic:pic>"#,
            r#"<pic:nvPicPr><pic:cNvPr id="0" name="Photo" descr="A described photo"/></pic:nvPicPr>"#,
            r#"<pic:blipFill><a:blip r:embed="rId7" cstate="print"/><a:srcRect l="1000" t="2000" r="3000" b="4000"/><a:stretch><a:fillRect/></a:stretch></pic:blipFill>"#,
            r#"<pic:spPr><a:xfrm><a:off x="0" y="0"/><a:ext cx="914400" cy="457200"/></a:xfrm></pic:spPr>"#,
            r#"</pic:pic></a:graphicData></a:graphic></wp:inline></w:drawing>"#,
        );
        let part_text = format!(
            doc_xml!(r#"<w:p><w:r>{drawing}</w:r></w:p>{SECTION}</w:body></w:document>"#),
            drawing = drawing,
            SECTION = SECTION
        );
        let out = anchor_image(
            "word/document.xml",
            &part_text,
            &part_text,
            None,
            &anchor_edit(),
            "the body",
            &mut editor,
            &mut Working::default(),
            &part_text,
        )
        .expect("an anchored picture");
        assert!(xml::first_element(&out, "wp:simplePos").is_some(), "{out}");
        assert_eq!(attr(&out, "wp:docPr", "id").as_deref(), Some("7"));
        assert_eq!(attr(&out, "wp:docPr", "title").as_deref(), Some("Title"));
        assert_eq!(
            attr(&out, "pic:cNvPr", "descr").as_deref(),
            Some("A described photo")
        );
        assert_eq!(attr(&out, "a:blip", "cstate").as_deref(), Some("print"));
        assert_eq!(attr(&out, "a:srcRect", "l").as_deref(), Some("1000"));
        assert_eq!(attr(&out, "a:srcRect", "r").as_deref(), Some("3000"));
    }

    #[test]
    fn a_document_drawing_id_is_escaped_in_generated_xml() {
        let (mut editor, _directory) = opened_edit_docx();
        let drawing = concat!(
            r#"<w:drawing><wp:inline><wp:extent cx="914400" cy="457200"/>"#,
            r#"<wp:docPr id="1&quot;&amp;x" name="Picture"/><a:graphic><a:graphicData uri="pic"><pic:pic>"#,
            r#"<pic:blipFill><a:blip r:embed="rId7"/></pic:blipFill></pic:pic>"#,
            r#"</a:graphicData></a:graphic></wp:inline></w:drawing>"#,
        );
        let part_text = format!(
            doc_xml!(r#"<w:p><w:r>{drawing}</w:r></w:p>{SECTION}</w:body></w:document>"#),
            drawing = drawing,
            SECTION = SECTION
        );
        let out = anchor_image(
            "word/document.xml",
            &part_text,
            &part_text,
            None,
            &anchor_edit(),
            "the body",
            &mut editor,
            &mut Working::default(),
            &part_text,
        )
        .expect("an anchored picture");
        assert_eq!(
            attr(&out, "wp:docPr", "id").as_deref(),
            Some("1&quot;&amp;x")
        );
        assert_eq!(
            attr(&out, "wp:anchor", "relativeHeight").as_deref(),
            Some("1")
        );
    }

    #[test]
    fn a_vml_picture_is_converted_to_an_anchored_drawing() {
        let (mut editor, _directory) = opened_edit_docx();
        let part_text = format!(
            doc_xml!(
                r#"<w:p><w:r><w:pict><v:shape id="VmlPic" alt="Alt text" style="width:72pt;height:36pt"><v:imagedata r:id="rId7"/></v:shape></w:pict></w:r></w:p>{SECTION}</w:body></w:document>"#
            ),
            SECTION = SECTION
        );
        let out = anchor_image(
            "word/document.xml",
            &part_text,
            &part_text,
            None,
            &anchor_edit(),
            "the body",
            &mut editor,
            &mut Working::default(),
            &part_text,
        )
        .expect("an anchored VML picture");
        assert!(xml::first_element(&out, "w:pict").is_none(), "{out}");
        assert!(xml::first_element(&out, "wp:anchor").is_some(), "{out}");
        assert_eq!(attr(&out, "a:blip", "r:embed").as_deref(), Some("rId7"));
        assert_eq!(attr(&out, "wp:extent", "cx").as_deref(), Some("914400"));
        assert_eq!(attr(&out, "wp:extent", "cy").as_deref(), Some("457200"));
        assert_eq!(attr(&out, "wp:docPr", "name").as_deref(), Some("VmlPic"));
        assert_eq!(attr(&out, "wp:docPr", "descr").as_deref(), Some("Alt text"));
    }

    #[test]
    fn a_cell_scoped_ordinal_is_story_wide_and_the_picture_must_be_in_the_cell() {
        let (mut editor, _directory) = opened_edit_docx();
        let drawing = concat!(
            r#"<w:drawing><wp:inline><wp:extent cx="914400" cy="457200"/>"#,
            r#"<wp:docPr id="1" name="Picture 1"/><a:graphic><a:graphicData uri="pic"><pic:pic>"#,
            r#"<pic:blipFill><a:blip r:embed="rId7"/></pic:blipFill></pic:pic>"#,
            r#"</a:graphicData></a:graphic></wp:inline></w:drawing>"#,
        );
        let part_text = format!(
            doc_xml!(
                r#"<w:p><w:r>{drawing}</w:r></w:p><w:tbl><w:tr><w:tc><w:p><w:r>{drawing}</w:r></w:p></w:tc></w:tr></w:tbl>{SECTION}</w:body></w:document>"#
            ),
            drawing = drawing,
            SECTION = SECTION
        );
        let spans = text::tag_spans(&part_text, &xml::tag_pattern("w:tc"));
        let cell = spans.first().expect("a cell");
        let scope = (cell.start, cell.end);
        let fragment = &part_text[scope.0..scope.1];
        let mut first = anchor_edit();
        first["picture"] = json!(1);
        let failure = anchor_image(
            "word/document.xml",
            &part_text,
            fragment,
            Some(scope),
            &first,
            "the body",
            &mut editor,
            &mut Working::default(),
            &part_text,
        )
        .expect_err("the first picture is outside the cell");
        assert!(
            failure.reason.contains("not inside the body"),
            "{failure:?}"
        );
        let mut second = anchor_edit();
        second["picture"] = json!(2);
        let out = anchor_image(
            "word/document.xml",
            &part_text,
            fragment,
            Some(scope),
            &second,
            "the body",
            &mut editor,
            &mut Working::default(),
            &part_text,
        )
        .expect("the second picture is in the cell");
        assert!(xml::first_element(&out, "wp:anchor").is_some(), "{out}");
        let mut missing = anchor_edit();
        missing["picture"] = json!(9);
        let failure = anchor_image(
            "word/document.xml",
            &part_text,
            &part_text,
            None,
            &missing,
            "the body",
            &mut editor,
            &mut Working::default(),
            &part_text,
        )
        .expect_err("no ninth picture");
        assert!(failure.reason.contains("image1.png"), "{failure:?}");
    }

    #[test]
    fn a_boxed_flow_leaves_paragraph_alignment_unresolved() {
        let page = geometry(true);
        let measures = AnchorMeasures {
            paragraph_top: Some(10.0),
            paragraph_bottom: Some(f64::INFINITY),
            ..AnchorMeasures::default()
        };
        let vertical = AnchorAxis {
            relative: "paragraph",
            offset_pt: None,
            align: Some("center"),
        };
        let (_, y) = resolve(page, measures, None, Some(vertical), (10.0, 10.0));
        assert_eq!(y, None);
    }

    #[test]
    fn page_margin_and_column_anchors_place_from_the_page_corner() {
        for (relative, offset, expected) in [
            ("page", 10.0, 10.0),
            ("margin", 10.0, 82.0),
            ("column", 10.0, 82.0),
        ] {
            let spec = parse(&json!({
                "horizontal": { "relative": relative, "offset": offset },
                "vertical": { "relative": "page", "offset": 0 }
            }))
            .expect("an anchor");
            let (x, y) = place(&spec, geometry(true));
            assert_eq!(x, Some(expected), "{relative}");
            assert_eq!(y, Some(0.0), "{relative}");
        }
    }

    #[test]
    fn an_anchor_uses_the_section_that_carries_it() {
        let (mut editor, _directory) = opened_edit_docx();
        let drawing = concat!(
            r#"<w:drawing><wp:inline><wp:extent cx="914400" cy="457200"/>"#,
            r#"<wp:docPr id="1" name="Picture 1"/><a:graphic><a:graphicData uri="pic"><pic:pic>"#,
            r#"<pic:blipFill><a:blip r:embed="rId7"/></pic:blipFill></pic:pic>"#,
            r#"</a:graphicData></a:graphic></wp:inline></w:drawing>"#,
        );
        let part_text = format!(
            doc_xml!(
                r#"<w:p><w:pPr><w:sectPr><w:pgSz w:w="12240" w:h="15840"/>"#,
                r#"<w:pgMar w:top="720" w:right="720" w:bottom="720" w:left="720"/></w:sectPr></w:pPr>"#,
                r#"<w:r>{drawing}</w:r></w:p>"#,
                r#"<w:p><w:r><w:t>next</w:t></w:r></w:p>"#,
                r#"<w:sectPr><w:pgSz w:w="12240" w:h="15840"/>"#,
                r#"<w:pgMar w:top="2880" w:right="2880" w:bottom="2880" w:left="2880"/></w:sectPr>"#,
                r#"</w:body></w:document>"#,
            ),
            drawing = drawing
        );
        let at = part_text.find("<w:drawing").expect("a drawing");
        let paragraph = paragraph_containing(&part_text, at).expect("a paragraph");
        let mut working = Working::default();
        let geometry = answer_geometry(
            &mut editor,
            &mut working,
            "word/document.xml",
            &part_text,
            &part_text,
            paragraph,
        )
        .expect("the section geometry");
        let spec = parse(&json!({
            "horizontal": { "relative": "margin", "offset": 0 },
            "vertical": { "relative": "margin", "offset": 0 }
        }))
        .expect("a margin anchor");
        let notes = answer_notes(
            &spec,
            1,
            geometry,
            (10.0, 10.0),
            PictureOrientation::default(),
            false,
        );
        assert_eq!(notes.len(), 1, "{notes:?}");
        assert!(notes[0].contains("(36, 36)"), "{notes:?}");
        let two = section_geometry(
            r#"<w:sectPr><w:pgSz w:w="12240" w:h="15840"/><w:cols w:num="2"/></w:sectPr>"#,
        );
        assert_eq!(two.column_left, None);
        assert_eq!(two.column_width, None);
    }

    #[test]
    fn inside_and_outside_are_unresolved_when_the_page_parity_is_unknown() {
        let spec = parse(&json!({
            "horizontal": { "relative": "insideMargin", "offset": 0 },
            "vertical": { "relative": "outsideMargin", "offset": 0 }
        }))
        .expect("an inside anchor");
        let mut page = geometry(true);
        page.odd = None;
        let (x, y) = place(&spec, page);
        assert_eq!((x, y), (None, None));
        let notes = answer_notes(
            &spec,
            1,
            page,
            (10.0, 10.0),
            PictureOrientation::default(),
            false,
        );
        assert!(
            notes.iter().any(|note| note.contains("insideMargin")),
            "{notes:?}"
        );
        assert!(
            notes.iter().any(|note| note.contains("outsideMargin")),
            "{notes:?}"
        );
    }

    #[test]
    fn an_offset_or_distance_beyond_the_page_bound_is_refused() {
        let offset = parse(&json!({
            "horizontal": { "relative": "page", "offset": 20000 },
            "vertical": { "relative": "page", "offset": 0 }
        }))
        .expect_err("an offset past the bound");
        assert!(
            offset.reason.contains("between -14400 and 14400"),
            "{offset:?}"
        );
        let distance = parse(&json!({
            "horizontal": { "relative": "page", "offset": 0 },
            "vertical": { "relative": "page", "offset": 0 },
            "distance": { "left": 20000 }
        }))
        .expect_err("a distance past the bound");
        assert!(
            distance.reason.contains("between 0 and 14400"),
            "{distance:?}"
        );
    }

    #[test]
    fn a_story_with_no_picture_says_it_has_none() {
        let (mut editor, _directory) = opened_edit_docx();
        let part_text = doc_xml!(r#"<w:p><w:r><w:t>Hi</w:t></w:r></w:p></w:body></w:document>"#);
        let edit = json!({
            "picture": 1,
            "anchor": {
                "horizontal": { "relative": "page", "offset": 0 },
                "vertical": { "relative": "page", "offset": 0 }
            }
        });
        let failure = anchor_image(
            "word/document.xml",
            part_text,
            part_text,
            None,
            &edit,
            "the body",
            &mut editor,
            &mut Working::default(),
            part_text,
        )
        .expect_err("no pictures");
        assert!(failure.reason.contains("0 pictures (none)"), "{failure:?}");
    }

    #[test]
    fn picture_ordinals_are_scoped_to_the_story_definition() {
        let xml = concat!(
            r#"<w:footnotes "#,
            crate::docx_test_namespaces!(),
            r#">"#,
            r#"<w:footnote w:id="1"><w:p><w:r><w:drawing><a:blip r:embed="rId1"/></w:drawing></w:r></w:p></w:footnote>"#,
            r#"<w:footnote w:id="2"><w:p><w:r><w:drawing><a:blip r:embed="rId2"/></w:drawing></w:r></w:p></w:footnote>"#,
            r#"</w:footnotes>"#,
        );
        let rels = HashMap::from([
            ("rId1".to_string(), "word/media/image1.png".to_string()),
            ("rId2".to_string(), "word/media/image2.png".to_string()),
        ]);
        let start = xml
            .find(r#"<w:footnote w:id="2""#)
            .expect("the second note");
        let end = xml.rfind("</w:footnote>").expect("its close") + "</w:footnote>".len();
        let found = story_pictures(xml, &picture_spans(xml, &rels), Some((start, end)));
        assert_eq!(found.len(), 1);
        assert_eq!(found[0].name.as_deref(), Some("image2.png"));
    }

    #[test]
    fn a_missing_axis_names_itself() {
        let failure = parse(&json!({
            "vertical": { "relative": "page", "offset": 0 }
        }))
        .expect_err("no horizontal axis");
        assert!(failure.reason.contains("horizontal"), "{failure:?}");
        let failure = parse(&json!({
            "horizontal": { "relative": "page", "offset": 0 }
        }))
        .expect_err("no vertical axis");
        assert!(failure.reason.contains("vertical"), "{failure:?}");
    }

    #[test]
    fn a_vml_crop_is_carried_into_the_src_rect() {
        let pict = concat!(
            r#"<w:pict><v:shape style="width:72pt;height:36pt">"#,
            r#"<v:imagedata r:id="rId3" cropleft="0.1" croptop="0.2" cropright="0.3" cropbottom="0.4"/>"#,
            r#"</v:shape></w:pict>"#,
        );
        let vml = vml_picture(pict);
        assert_eq!(vml.crop, Some([0.1, 0.2, 0.3, 0.4]));
        let rect = crop_src_rect(vml.crop).expect("a src rect");
        assert!(
            rect.contains(r#"l="10000""#)
                && rect.contains(r#"t="20000""#)
                && rect.contains(r#"r="30000""#)
                && rect.contains(r#"b="40000""#),
            "{rect}"
        );
    }

    #[test]
    fn two_pictures_in_one_carrier_take_their_own_spans() {
        let xml = doc_xml!(
            r#"<w:p><w:r><w:drawing><wp:inline><a:graphic><a:graphicData>"#,
            r#"<pic:pic><a:blip r:embed="rId1"/></pic:pic>"#,
            r#"<pic:pic><a:blip r:embed="rId2"/></pic:pic>"#,
            r#"</a:graphicData></a:graphic></wp:inline></w:drawing></w:r></w:p></w:body></w:document>"#,
        );
        let rels = HashMap::from([
            ("rId1".to_string(), "word/media/image1.png".to_string()),
            ("rId2".to_string(), "word/media/image2.png".to_string()),
        ]);
        let found = pictures(xml, &rels);
        assert_eq!(found.len(), 2, "{found:?}");
        assert_ne!(found[0].span, found[1].span);
        assert_eq!(found[0].span, found[0].inner.expect("an inner picture"));
        assert_eq!(found[0].carrier, found[1].carrier);
    }

    #[test]
    fn a_prefixed_vml_picture_is_converted_with_its_relationship_and_size() {
        let (mut editor, _directory) = opened_edit_docx();
        let part_text = format!(
            concat!(
                r#"<w:document "#,
                crate::docx_test_namespaces!(),
                r#" xmlns:x="urn:schemas-microsoft-com:vml"><w:body><w:p><w:r><w:pict><x:shape id="VmlPic" alt="Alt text" style="width:72pt;height:36pt"><x:imagedata r:id="rId7"/></x:shape></w:pict></w:r></w:p>{SECTION}</w:body></w:document>"#
            ),
            SECTION = SECTION
        );
        let out = anchor_image(
            "word/document.xml",
            &part_text,
            &part_text,
            None,
            &anchor_edit(),
            "the body",
            &mut editor,
            &mut Working::default(),
            &part_text,
        )
        .expect("an anchored VML picture");
        assert_eq!(attr(&out, "a:blip", "r:embed").as_deref(), Some("rId7"));
        assert_eq!(attr(&out, "wp:extent", "cx").as_deref(), Some("914400"));
        assert_eq!(attr(&out, "wp:extent", "cy").as_deref(), Some("457200"));
    }

    #[test]
    fn an_anchor_carrier_outside_the_cell_scope_is_refused() {
        let (mut editor, _directory) = opened_edit_docx();
        let part_text = format!(
            doc_xml!(
                r#"<w:p><w:r><w:pict><v:shape id="One"><v:imagedata r:id="rId7"/></v:shape><v:shape id="Two"><v:imagedata r:id="rId7"/></v:shape></w:pict></w:r></w:p>{SECTION}</w:body></w:document>"#
            ),
            SECTION = SECTION
        );
        let rels = HashMap::from([("rId7".to_string(), "word/media/image7.png".to_string())]);
        let found = story_pictures(&part_text, &picture_spans(&part_text, &rels), None);
        assert_eq!(found.len(), 2, "{found:?}");
        let span = found[0].span;
        let scope = Some(span);
        let failure = anchor_image(
            "word/document.xml",
            &part_text,
            &part_text[span.0..span.1],
            scope,
            &anchor_edit(),
            "the body",
            &mut editor,
            &mut Working::default(),
            &part_text,
        )
        .expect_err("a carrier outside the cell");
        assert!(
            failure.reason.contains("not inside the body"),
            "{failure:?}"
        );
    }

    #[test]
    fn a_rotated_picture_reports_the_box_the_page_places_it_in() {
        let spec = parse(&json!({
            "horizontal": { "relative": "page", "offset": 10 },
            "vertical": { "relative": "page", "offset": 20 }
        }))
        .expect("an anchor");
        let notes = answer_notes(
            &spec,
            1,
            geometry(true),
            (120.0, 60.0),
            PictureOrientation {
                rotation_deg: 90.0,
                ..PictureOrientation::default()
            },
            false,
        );
        assert_eq!(notes.len(), 1, "{notes:?}");
        assert!(notes[0].contains("(40, -10)"), "{notes:?}");
        assert!(notes[0].contains("60 by 120"), "{notes:?}");
        let huge = answer_notes(
            &spec,
            1,
            geometry(true),
            (f64::MAX, f64::MAX),
            PictureOrientation::default(),
            false,
        );
        assert!(huge.iter().all(|note| !note.contains("#NUM!")), "{huge:?}");
    }

    #[test]
    fn a_vml_picture_with_an_unbounded_extent_stays_within_the_page_bound() {
        let huge = r#"<w:pict><v:shape style="width:1e300pt;height:10pt"><v:imagedata r:id="rId7"/></v:shape></w:pict>"#;
        let vml = vml_picture(huge);
        assert_ne!(vml.cx, "#NUM!");
        let cx: f64 = vml.cx.parse().expect("a number");
        let max = vocabulary().render.page_pt_max * EMU_PER_POINT;
        assert!(cx <= max, "{cx} > {max}");
    }

    #[test]
    fn an_anchor_in_a_cell_is_not_reported_as_placed_on_the_page() {
        let (mut editor, _directory) = opened_edit_docx();
        let drawing = concat!(
            r#"<w:drawing><wp:inline><wp:extent cx="914400" cy="457200"/>"#,
            r#"<wp:docPr id="1" name="Picture 1"/><a:graphic><a:graphicData uri="pic"><pic:pic>"#,
            r#"<pic:blipFill><a:blip r:embed="rId7"/></pic:blipFill></pic:pic>"#,
            r#"</a:graphicData></a:graphic></wp:inline></w:drawing>"#,
        );
        let part_text = format!(
            doc_xml!(
                r#"<w:tbl><w:tr><w:tc><w:p><w:r>{drawing}</w:r></w:p></w:tc></w:tr></w:tbl>{SECTION}</w:body></w:document>"#
            ),
            drawing = drawing,
            SECTION = SECTION
        );
        let paragraph = paragraph_containing(&part_text, part_text.find("<w:drawing").unwrap())
            .expect("a paragraph");
        assert!(anchor_unplaceable(&part_text, paragraph));
        let notes = answer_notes(
            &parse(&json!({
                "horizontal": { "relative": "page", "offset": 10 },
                "vertical": { "relative": "page", "offset": 20 }
            }))
            .expect("an anchor"),
            1,
            geometry(true),
            (72.0, 36.0),
            PictureOrientation::default(),
            true,
        );
        assert!(
            notes
                .iter()
                .all(|note| !note.contains("lands at") && note.contains("cannot place")),
            "{notes:?}"
        );
        assert_eq!(notes.len(), 1, "{notes:?}");
        let note_part = concat!(
            r#"<w:footnotes "#,
            crate::docx_test_namespaces!(),
            r#"><w:footnote w:id="1"><w:p/></w:footnote></w:footnotes>"#
        );
        assert!(anchor_unplaceable(note_part, (0, note_part.len())));
        let mut edit = anchor_edit();
        edit["anchor"] = json!({
            "horizontal": { "relative": "page", "offset": 10 },
            "vertical": { "relative": "page", "offset": 20 }
        });
        anchor_image(
            "word/document.xml",
            &part_text,
            &part_text,
            None,
            &edit,
            "the body",
            &mut editor,
            &mut Working::default(),
            &part_text,
        )
        .expect("an anchored picture in a cell");
        let reported = editor.notes.join("\n");
        assert!(
            reported.contains("cannot place") && !reported.contains("lands at"),
            "{reported}"
        );
    }

    #[test]
    fn a_rotated_inner_picture_of_a_multi_picture_carrier_reports_its_rotated_box() {
        let (mut editor, _directory) = opened_edit_docx();
        let drawing = concat!(
            r#"<w:drawing><wp:inline><wp:extent cx="914400" cy="457200"/>"#,
            r#"<wp:docPr id="1" name="Picture 1"/><a:graphic><a:graphicData uri="pic">"#,
            r#"<pic:pic><pic:spPr><a:xfrm rot="5400000"><a:off x="0" y="0"/><a:ext cx="914400" cy="457200"/></a:xfrm></pic:spPr>"#,
            r#"<pic:blipFill><a:blip r:embed="rId7"/></pic:blipFill></pic:pic>"#,
            r#"<pic:pic><pic:spPr><a:xfrm><a:off x="0" y="0"/><a:ext cx="914400" cy="457200"/></a:xfrm></pic:spPr>"#,
            r#"<pic:blipFill><a:blip r:embed="rId7"/></pic:blipFill></pic:pic>"#,
            r#"</a:graphicData></a:graphic></wp:inline></w:drawing>"#,
        );
        let part_text = format!(
            doc_xml!(r#"<w:p><w:r>{drawing}</w:r></w:p>{SECTION}</w:body></w:document>"#),
            drawing = drawing,
            SECTION = SECTION
        );
        let mut edit = anchor_edit();
        edit["anchor"] = json!({
            "horizontal": { "relative": "page", "offset": 10 },
            "vertical": { "relative": "page", "offset": 20 }
        });
        anchor_image(
            "word/document.xml",
            &part_text,
            &part_text,
            None,
            &edit,
            "the body",
            &mut editor,
            &mut Working::default(),
            &part_text,
        )
        .expect("an anchored inner picture");
        let notes = editor.notes.join("\n");
        assert!(notes.contains("36 by 72"), "{notes}");
    }

    #[test]
    fn an_unclosed_inner_picture_keeps_its_carrier_span() {
        let xml = doc_xml!(
            r#"<w:p><w:r><w:drawing>"#,
            r#"<pic:pic><a:blip r:embed="rId1"/></pic:pic>"#,
            r#"<pic:pic><a:blip r:embed="rId2"/>"#,
            r#"</w:drawing></w:r></w:p></w:body></w:document>"#,
        );
        let rels = HashMap::from([
            ("rId1".to_string(), "word/media/image1.png".to_string()),
            ("rId2".to_string(), "word/media/image2.png".to_string()),
        ]);
        let found = pictures(xml, &rels);
        assert_eq!(found.len(), 2, "{found:?}");
        assert!(found[1].inner.is_none(), "{found:?}");
        assert_eq!(found[1].span, found[1].carrier);
    }

    #[test]
    fn anchoring_a_later_picture_keeps_the_earlier_pictures_before_it() {
        let (mut editor, _directory) = opened_edit_docx();
        let drawing = concat!(
            r#"<w:drawing><wp:inline><wp:extent cx="914400" cy="457200"/>"#,
            r#"<wp:docPr id="1" name="Picture 1"/><a:graphic><a:graphicData uri="pic">"#,
            r#"<pic:pic><pic:blipFill><a:blip r:embed="rId1"/></pic:blipFill></pic:pic>"#,
            r#"<pic:pic><pic:blipFill><a:blip r:embed="rId2"/></pic:blipFill></pic:pic>"#,
            r#"</a:graphicData></a:graphic></wp:inline></w:drawing>"#,
        );
        let part_text = format!(
            doc_xml!(r#"<w:p><w:r>{drawing}</w:r></w:p>{SECTION}</w:body></w:document>"#),
            drawing = drawing,
            SECTION = SECTION
        );
        let mut edit = anchor_edit();
        edit["picture"] = json!(2);
        let out = anchor_image(
            "word/document.xml",
            &part_text,
            &part_text,
            None,
            &edit,
            "the body",
            &mut editor,
            &mut Working::default(),
            &part_text,
        )
        .expect("an anchored second picture");
        let rels = HashMap::from([
            ("rId1".to_string(), "word/media/image1.png".to_string()),
            ("rId2".to_string(), "word/media/image2.png".to_string()),
        ]);
        let found = pictures(&out, &rels);
        assert_eq!(
            found
                .iter()
                .map(|picture| picture.name.as_deref())
                .collect::<Vec<_>>(),
            [Some("image1.png"), Some("image2.png")],
            "{found:?}"
        );
    }

    #[test]
    fn anchoring_the_middle_picture_keeps_the_trailing_picture_after_it() {
        let (mut editor, _directory) = opened_edit_docx();
        let drawing = concat!(
            r#"<w:drawing><wp:inline><wp:extent cx="914400" cy="457200"/>"#,
            r#"<wp:docPr id="1" name="Picture 1"/><a:graphic><a:graphicData uri="pic">"#,
            r#"<pic:pic><pic:blipFill><a:blip r:embed="rId1"/></pic:blipFill></pic:pic>"#,
            r#"<pic:pic><pic:blipFill><a:blip r:embed="rId2"/></pic:blipFill></pic:pic>"#,
            r#"<pic:pic><pic:blipFill><a:blip r:embed="rId3"/></pic:blipFill></pic:pic>"#,
            r#"</a:graphicData></a:graphic></wp:inline></w:drawing>"#,
        );
        let part_text = format!(
            doc_xml!(r#"<w:p><w:r>{drawing}</w:r></w:p>{SECTION}</w:body></w:document>"#),
            drawing = drawing,
            SECTION = SECTION
        );
        let mut edit = anchor_edit();
        edit["picture"] = json!(2);
        let out = anchor_image(
            "word/document.xml",
            &part_text,
            &part_text,
            None,
            &edit,
            "the body",
            &mut editor,
            &mut Working::default(),
            &part_text,
        )
        .expect("an anchored middle picture");
        let rels = HashMap::from([
            ("rId1".to_string(), "word/media/image1.png".to_string()),
            ("rId2".to_string(), "word/media/image2.png".to_string()),
            ("rId3".to_string(), "word/media/image3.png".to_string()),
        ]);
        let found = pictures(&out, &rels);
        assert_eq!(
            found
                .iter()
                .map(|picture| picture.name.as_deref())
                .collect::<Vec<_>>(),
            [Some("image1.png"), Some("image2.png"), Some("image3.png")],
            "{found:?}"
        );
        let ids: Vec<String> = xml::local_element_pattern("docPr")
            .find_iter(&out)
            .filter_map(|found| {
                xml::local_attribute_value(found.as_str(), "id").map(str::to_string)
            })
            .collect();
        let unique: std::collections::HashSet<&String> = ids.iter().collect();
        assert_eq!(unique.len(), ids.len(), "{ids:?}");
        assert_ne!(found[0].carrier, found[1].carrier, "{found:?}");
        assert_ne!(found[1].carrier, found[2].carrier, "{found:?}");
    }

    #[test]
    fn anchoring_any_picture_of_a_carrier_keeps_every_picture_once_in_order() {
        let (mut editor, _directory) = opened_edit_docx();
        let drawing = concat!(
            r#"<w:drawing><wp:inline><wp:extent cx="914400" cy="457200"/>"#,
            r#"<wp:docPr id="1" name="Picture 1"/><a:graphic><a:graphicData uri="pic">"#,
            r#"<pic:pic><pic:blipFill><a:blip r:embed="rId1"/></pic:blipFill></pic:pic>"#,
            r#"<pic:pic><pic:blipFill><a:blip r:embed="rId2"/></pic:blipFill></pic:pic>"#,
            r#"<pic:pic><pic:blipFill><a:blip r:embed="rId3"/></pic:blipFill></pic:pic>"#,
            r#"</a:graphicData></a:graphic></wp:inline></w:drawing>"#,
        );
        let part_text = format!(
            doc_xml!(r#"<w:p><w:r>{drawing}</w:r></w:p>{SECTION}</w:body></w:document>"#),
            drawing = drawing,
            SECTION = SECTION
        );
        let rels = HashMap::from([
            ("rId1".to_string(), "word/media/image1.png".to_string()),
            ("rId2".to_string(), "word/media/image2.png".to_string()),
            ("rId3".to_string(), "word/media/image3.png".to_string()),
        ]);
        for index in 1..=3 {
            let mut edit = anchor_edit();
            edit["picture"] = json!(index);
            let out = anchor_image(
                "word/document.xml",
                &part_text,
                &part_text,
                None,
                &edit,
                "the body",
                &mut editor,
                &mut Working::default(),
                &part_text,
            )
            .expect("an anchored picture");
            let found = pictures(&out, &rels);
            assert_eq!(
                found
                    .iter()
                    .map(|picture| picture.name.as_deref())
                    .collect::<Vec<_>>(),
                [Some("image1.png"), Some("image2.png"), Some("image3.png")],
                "picture {index}: {found:?}"
            );
            assert_eq!(found.len(), 3, "picture {index}: {found:?}");
            let ids: Vec<String> = xml::local_element_pattern("docPr")
                .find_iter(&out)
                .filter_map(|found| {
                    xml::local_attribute_value(found.as_str(), "id").map(str::to_string)
                })
                .collect();
            let unique: std::collections::HashSet<&String> = ids.iter().collect();
            assert_eq!(unique.len(), ids.len(), "picture {index}: {ids:?}");
        }
    }

    #[test]
    fn an_unclosed_sibling_picture_refuses_an_unsafe_split() {
        let (mut editor, _directory) = opened_edit_docx();
        let drawing = concat!(
            r#"<w:drawing><wp:inline><wp:extent cx="914400" cy="457200"/>"#,
            r#"<wp:docPr id="1" name="Picture 1"/><a:graphic><a:graphicData uri="pic">"#,
            r#"<pic:pic><pic:blipFill><a:blip r:embed="rId1"/></pic:blipFill></pic:pic>"#,
            r#"<pic:pic><pic:blipFill><a:blip r:embed="rId2"/>"#,
            r#"</a:graphicData></a:graphic></wp:inline></w:drawing>"#,
        );
        let part_text = format!(
            doc_xml!(r#"<w:p><w:r>{drawing}</w:r></w:p>{SECTION}</w:body></w:document>"#),
            drawing = drawing,
            SECTION = SECTION
        );
        let mut edit = anchor_edit();
        edit["picture"] = json!(1);
        let failure = anchor_image(
            "word/document.xml",
            &part_text,
            &part_text,
            None,
            &edit,
            "the body",
            &mut editor,
            &mut Working::default(),
            &part_text,
        )
        .expect_err("an unsafe split");
        assert!(
            failure.reason.contains("cannot be rewritten safely"),
            "{failure:?}"
        );
    }

    #[test]
    fn an_unclosed_carrier_refuses_an_unsafe_split() {
        let (mut editor, _directory) = opened_edit_docx();
        let drawing = concat!(
            r#"<w:drawing><wp:inline><wp:extent cx="914400" cy="457200"/>"#,
            r#"<wp:docPr id="1" name="Picture 1"/><a:graphic><a:graphicData uri="pic">"#,
            r#"<pic:pic><pic:blipFill><a:blip r:embed="rId1"/></pic:blipFill></pic:pic>"#,
            r#"<pic:pic><pic:blipFill><a:blip r:embed="rId2"/></pic:blipFill></pic:pic>"#,
            r#"<pic:pic><pic:blipFill><a:blip r:embed="rId3"/></pic:blipFill></pic:pic>"#,
        );
        let part_text = format!(
            doc_xml!(r#"<w:p><w:r>{drawing}</w:r></w:p>{SECTION}</w:body></w:document>"#),
            drawing = drawing,
            SECTION = SECTION
        );
        for index in 1..=3 {
            let mut edit = anchor_edit();
            edit["picture"] = json!(index);
            let failure = anchor_image(
                "word/document.xml",
                &part_text,
                &part_text,
                None,
                &edit,
                "the body",
                &mut editor,
                &mut Working::default(),
                &part_text,
            )
            .expect_err("an unsafe split");
            assert!(
                failure.reason.contains("cannot be rewritten safely"),
                "picture {index}: {failure:?}"
            );
        }
    }

    #[test]
    fn a_single_unclosed_carrier_is_refused() {
        let (mut editor, _directory) = opened_edit_docx();
        let drawing = concat!(
            r#"<w:drawing><wp:inline><wp:extent cx="914400" cy="457200"/>"#,
            r#"<wp:docPr id="1" name="Picture 1"/><a:graphic><a:graphicData uri="pic">"#,
            r#"<pic:pic><pic:blipFill><a:blip r:embed="rId1"/></pic:blipFill></pic:pic>"#,
            r#"</a:graphicData></a:graphic></wp:inline>"#,
        );
        let part_text = format!(
            doc_xml!(r#"<w:p><w:r>{drawing}</w:r></w:p>{SECTION}</w:body></w:document>"#),
            drawing = drawing,
            SECTION = SECTION
        );
        let failure = anchor_image(
            "word/document.xml",
            &part_text,
            &part_text,
            None,
            &anchor_edit(),
            "the body",
            &mut editor,
            &mut Working::default(),
            &part_text,
        )
        .expect_err("an unclosed carrier");
        assert!(
            failure.reason.contains("cannot be rewritten safely"),
            "{failure:?}"
        );
    }

    #[test]
    fn open_tag_ignores_an_angle_bracket_inside_a_quoted_attribute() {
        let pict = concat!(
            r#"<w:pict><v:shape id="VmlName" alt="a > b" style="width:72pt;height:36pt">"#,
            r#"<v:imagedata r:id="rId3"/></v:shape></w:pict>"#,
        );
        let vml = vml_picture(pict);
        assert_eq!(vml.relationship, "rId3");
        assert_eq!(vml.description.as_deref(), Some("a > b"));
        assert_eq!(vml.cx, "914400");
        assert_eq!(vml.cy, "457200");
    }

    #[test]
    fn definition_id_ignores_an_angle_bracket_inside_a_quoted_attribute() {
        let notes = concat!(
            r#"<w:footnotes "#,
            crate::docx_test_namespaces!(),
            r#">"#,
            r#"<w:footnote w:custom="a > b" w:id="7"><w:p/></w:footnote></w:footnotes>"#,
        );
        let span = text::tag_spans(notes, &xml::local_tag_pattern("footnote"))
            .into_iter()
            .find(|span| !span.self_closing)
            .expect("a definition");
        assert_eq!(
            definition_id(notes, (span.start, span.end), "footnote").as_deref(),
            Some("7")
        );
    }

    #[test]
    fn a_carrier_with_sibling_wrappers_refuses_an_unsafe_split() {
        let (mut editor, _directory) = opened_edit_docx();
        let drawing = concat!(
            r#"<w:drawing>"#,
            r#"<wp:inline><a:graphic><a:graphicData uri="pic"><pic:pic><pic:blipFill><a:blip r:embed="rId1"/></pic:blipFill></pic:pic></a:graphicData></a:graphic></wp:inline>"#,
            r#"<wp:inline><a:graphic><a:graphicData uri="pic"><pic:pic><pic:blipFill><a:blip r:embed="rId2"/></pic:blipFill></pic:pic></a:graphicData></a:graphic></wp:inline>"#,
            r#"</w:drawing>"#,
        );
        let part_text = format!(
            doc_xml!(r#"<w:p><w:r>{drawing}</w:r></w:p>{SECTION}</w:body></w:document>"#),
            drawing = drawing,
            SECTION = SECTION
        );
        let failure = anchor_image(
            "word/document.xml",
            &part_text,
            &part_text,
            None,
            &anchor_edit(),
            "the body",
            &mut editor,
            &mut Working::default(),
            &part_text,
        )
        .expect_err("an unsafe split");
        assert!(
            failure.reason.contains("cannot be rewritten safely"),
            "{failure:?}"
        );
    }

    #[test]
    fn a_carrier_with_trailing_markup_refuses_an_unsafe_split() {
        let (mut editor, _directory) = opened_edit_docx();
        let drawing = concat!(
            r#"<w:drawing><wp:inline><a:graphic><a:graphicData uri="pic">"#,
            r#"<pic:pic><pic:blipFill><a:blip r:embed="rId1"/></pic:blipFill></pic:pic>"#,
            r#"<pic:pic><pic:blipFill><a:blip r:embed="rId2"/></pic:blipFill></pic:pic>"#,
            r#"<a:extra/></a:graphicData></a:graphic></wp:inline></w:drawing>"#,
        );
        let part_text = format!(
            doc_xml!(r#"<w:p><w:r>{drawing}</w:r></w:p>{SECTION}</w:body></w:document>"#),
            drawing = drawing,
            SECTION = SECTION
        );
        let failure = anchor_image(
            "word/document.xml",
            &part_text,
            &part_text,
            None,
            &anchor_edit(),
            "the body",
            &mut editor,
            &mut Working::default(),
            &part_text,
        )
        .expect_err("an unsafe split");
        assert!(
            failure.reason.contains("cannot be rewritten safely"),
            "{failure:?}"
        );
    }

    #[test]
    fn balanced_root_compares_prefixes_too() {
        assert!(balanced_root("<w:drawing><w:p/></w:drawing>"));
        assert!(!balanced_root("<w:drawing><w:p/></x:drawing>"));
    }

    #[test]
    fn note_tags_and_ids_match_under_another_prefix() {
        let part = r#"<x:footnotes xmlns:x="http://schemas.openxmlformats.org/wordprocessingml/2006/main"><x:footnote x:id="7"><x:p/></x:footnote></x:footnotes>"#;
        let at = part.find("<x:p").expect("the note paragraph");
        assert_eq!(
            definition_id(part, (at, at + 1), "footnote").as_deref(),
            Some("7")
        );
        let body = r#"<x:document xmlns:x="http://schemas.openxmlformats.org/wordprocessingml/2006/main"><x:p><x:r><x:footnoteReference x:id="7"/></x:r></x:p></x:document>"#;
        assert!(reference_position(body, &["footnoteReference"], "7").is_some());
        let rels = HashMap::from([("rId1".to_string(), "word/media/image1.png".to_string())]);
        let prefixed = r#"<x:footnotes xmlns:x="http://schemas.openxmlformats.org/wordprocessingml/2006/main" xmlns:a="http://schemas.openxmlformats.org/drawingml/2006/main" xmlns:r="http://schemas.openxmlformats.org/officeDocument/2006/relationships"><x:footnote x:id="1"><x:p/></x:footnote><x:footnote x:id="2"><x:p><x:r><x:drawing><a:blip r:embed="rId1"/></x:drawing></x:r></x:p></x:footnote></x:footnotes>"#;
        let start = prefixed
            .find(r#"<x:footnote x:id="2""#)
            .expect("the second note");
        let end = prefixed.rfind("</x:footnote>").expect("its close") + "</x:footnote>".len();
        assert_eq!(
            story_pictures(
                prefixed,
                &picture_spans(prefixed, &rels),
                Some((start, end))
            )
            .len(),
            1
        );
    }

    #[test]
    fn note_anchor_lookups_read_either_quote_and_whitespace() {
        let part = r#"<x:footnotes xmlns:x="http://schemas.openxmlformats.org/wordprocessingml/2006/main"><x:footnote x:id = '7'><x:p/></x:footnote></x:footnotes>"#;
        let at = part.find("<x:p").expect("the note paragraph");
        assert_eq!(
            definition_id(part, (at, at + 1), "footnote").as_deref(),
            Some("7")
        );
        let body = r#"<x:document xmlns:x="http://schemas.openxmlformats.org/wordprocessingml/2006/main"><x:p><x:r><x:footnoteReference x:id = '7'/></x:r></x:p></x:document>"#;
        assert!(reference_position(body, &["footnoteReference"], "7").is_some());
    }

    #[test]
    fn anchoring_keeps_an_unresolvable_sibling_once_in_order() {
        let (mut editor, _directory) = opened_edit_docx();
        let drawing = concat!(
            r#"<w:drawing><wp:inline><wp:extent cx="914400" cy="457200"/>"#,
            r#"<wp:docPr id="1" name="Picture 1"/><a:graphic><a:graphicData uri="pic">"#,
            r#"<pic:pic><pic:blipFill><a:blip r:embed="rIdMissing1"/></pic:blipFill></pic:pic>"#,
            r#"<pic:pic><pic:blipFill><a:blip r:embed="rId1"/></pic:blipFill></pic:pic>"#,
            r#"<pic:pic><pic:blipFill><a:blip r:embed="rId2"/></pic:blipFill></pic:pic>"#,
            r#"<pic:pic><pic:blipFill><a:blip r:embed="rId3"/></pic:blipFill></pic:pic>"#,
            r#"<pic:pic><pic:blipFill><a:blip r:embed="rIdMissing2"/></pic:blipFill></pic:pic>"#,
            r#"</a:graphicData></a:graphic></wp:inline></w:drawing>"#,
        );
        let part_text = format!(
            doc_xml!(r#"<w:p><w:r>{drawing}</w:r></w:p>{SECTION}</w:body></w:document>"#),
            drawing = drawing,
            SECTION = SECTION
        );
        let mut edit = anchor_edit();
        edit["picture"] = json!(2);
        let out = anchor_image(
            "word/document.xml",
            &part_text,
            &part_text,
            None,
            &edit,
            "the body",
            &mut editor,
            &mut Working::default(),
            &part_text,
        )
        .expect("an anchored middle picture");
        let embeds = ["rIdMissing1", "rId1", "rId2", "rId3", "rIdMissing2"];
        let mut positions = Vec::new();
        for embed in embeds {
            let needle = format!(r#"r:embed="{embed}""#);
            assert_eq!(out.matches(&needle).count(), 1, "{embed}: {out}");
            positions.push(out.find(&needle).expect("the embed"));
        }
        assert!(
            positions.windows(2).all(|pair| pair[0] < pair[1]),
            "{positions:?}: {out}"
        );
        let ids: Vec<String> = xml::local_element_pattern("docPr")
            .find_iter(&out)
            .filter_map(|found| {
                xml::local_attribute_value(found.as_str(), "id").map(str::to_string)
            })
            .collect();
        let unique: std::collections::HashSet<&String> = ids.iter().collect();
        assert_eq!(unique.len(), ids.len(), "{ids:?}");
    }

    #[test]
    fn a_vml_carrier_wrapping_pictures_in_rects_refuses_an_unsafe_split() {
        let (mut editor, _directory) = opened_edit_docx();
        let part_text = doc_xml!(
            r#"<w:p><w:r><w:pict>"#,
            r#"<v:rect id="A"><v:imagedata r:id="rId7"/></v:rect>"#,
            r#"<v:rect id="B"><v:imagedata r:id="rId7"/></v:rect>"#,
            r#"</w:pict></w:r></w:p>"#,
            r#"<w:sectPr><w:pgSz w:w="12240" w:h="15840"/><w:pgMar w:top="1440" w:right="1440" w:bottom="1440" w:left="1440"/></w:sectPr></w:body></w:document>"#,
        );
        let failure = anchor_image(
            "word/document.xml",
            part_text,
            part_text,
            None,
            &anchor_edit(),
            "the body",
            &mut editor,
            &mut Working::default(),
            part_text,
        )
        .expect_err("an unsafe split");
        assert!(
            failure.reason.contains("cannot be rewritten safely"),
            "{failure:?}"
        );
    }

    #[test]
    fn a_carrier_with_a_discarded_alternate_branch_refuses_an_unsafe_split() {
        let (mut editor, _directory) = opened_edit_docx();
        let part_text = doc_xml!(
            r#"<w:p><w:r><w:drawing>"#,
            r#"<mc:AlternateContent><mc:Choice Requires="wps"><wp:inline><wp:extent cx="914400" cy="457200"/><wp:docPr id="1" name="Picture 1"/><a:graphic><a:graphicData uri="pic">"#,
            r#"<pic:pic><pic:blipFill><a:blip r:embed="rId7"/></pic:blipFill></pic:pic>"#,
            r#"<pic:pic><pic:blipFill><a:blip r:embed="rId7"/></pic:blipFill></pic:pic>"#,
            r#"</a:graphicData></a:graphic></wp:inline><w:t>Choice</w:t></mc:Choice>"#,
            r#"<mc:Fallback><w:pict><v:shape><v:imagedata r:id="rId7"/></v:shape></w:pict></mc:Fallback>"#,
            r#"</mc:AlternateContent></w:drawing></w:r></w:p>"#,
            r#"<w:sectPr><w:pgSz w:w="12240" w:h="15840"/><w:pgMar w:top="1440" w:right="1440" w:bottom="1440" w:left="1440"/></w:sectPr></w:body></w:document>"#,
        );
        let failure = anchor_image(
            "word/document.xml",
            part_text,
            part_text,
            None,
            &anchor_edit(),
            "the body",
            &mut editor,
            &mut Working::default(),
            part_text,
        )
        .expect_err("an unsafe split");
        assert!(
            failure.reason.contains("cannot be rewritten safely"),
            "{failure:?}"
        );
    }

    #[test]
    fn renumbering_a_piece_renumbers_every_drawing_id() {
        let mut ids = blocks::DrawingIds::of(r#"<wp:docPr id="5"/>"#);
        let out = renumber_drawing(r#"<wp:docPr id="1"/><wp:docPr id="1"/>"#, &mut ids);
        assert!(out.contains(r#"id="6""#), "{out}");
        assert!(out.contains(r#"id="7""#), "{out}");
    }

    #[test]
    fn a_picture_outside_a_story_scope_names_the_story() {
        let (mut editor, _directory) = opened_edit_docx();
        let part_text = format!(
            doc_xml!(
                r#"<w:p><w:r><w:pict><v:shape id="One"><v:imagedata r:id="rId7"/></v:shape><v:shape id="Two"><v:imagedata r:id="rId7"/></v:shape></w:pict></w:r></w:p>{SECTION}</w:body></w:document>"#
            ),
            SECTION = SECTION
        );
        let rels = HashMap::from([("rId7".to_string(), "word/media/image7.png".to_string())]);
        let found = story_pictures(&part_text, &picture_spans(&part_text, &rels), None);
        let span = found[0].span;
        let failure = anchor_image(
            "word/document.xml",
            &part_text,
            &part_text[span.0..span.1],
            Some(span),
            &anchor_edit(),
            "footnote 1",
            &mut editor,
            &mut Working::default(),
            &part_text,
        )
        .expect_err("a carrier outside the story");
        assert!(
            failure
                .reason
                .contains("picture 1 is not inside footnote 1"),
            "{failure:?}"
        );
    }
}
