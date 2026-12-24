//! A sheet's drawing part: the text its shapes carry, its vector drawings and its diagrams, in
//! drawing order, each shape labelled by the anchor cell the drawing names or as unanchored.

use std::collections::HashSet;

use quick_xml::Reader;
use quick_xml::events::{BytesEnd, BytesStart, Event};

use super::xlsx::DrawingReads;
use super::{
    Alternates, DiagramCache, ObjectVisitor, OleAttrs, PictureCapture, Step, TextRuns, VectorSite,
    append_entity, attr, capture_picture_element, control_object_line, diagram_at,
    diagram_described_part, named_object_at, note, push_diagram_lines, resolve_part, step,
    vector_text_at, walk_object_subtree,
};
use crate::names::Scopes;
use crate::package::rels::Relationship;
use crate::reading::pictures::{self, Extent, Place, Placement};

/// What one drawing part's walk answered: its lines, and whether it stopped before its end.
pub(crate) struct DrawingRead {
    pub(crate) lines: Vec<String>,
    pub(crate) deep: bool,
    pub(crate) cut: bool,
    pub(crate) lost_chunk: bool,
}

/// One open anchor: the 0-based column and row its `xdr:from` names, when it names them, and the
/// cells its `xdr:to` names for a two-cell anchor.
#[derive(Default)]
struct Anchor {
    column: Option<usize>,
    row: Option<usize>,
    to_column: Option<usize>,
    to_row: Option<usize>,
    in_from: bool,
    in_to: bool,
    kind: AnchorKind,
    points: Option<(f64, f64)>,
}

#[derive(Clone, Copy, Default, PartialEq, Eq)]
enum AnchorKind {
    #[default]
    TwoCell,
    OneCell,
    Absolute,
}

/// The sheet drawing's context for one embedded object or control.
struct DrawingSite<'a> {
    rels: &'a [Relationship],
    base: &'a str,
    sheet: &'a str,
    pictures: &'a mut Vec<Placement>,
    named_objects: &'a mut HashSet<String>,
    content_types: &'a crate::package::content_types::ContentTypes,
}

/// Read one drawing part in document order.
///
/// # Errors
///
/// The part is not readable XML, with the reason the reader found.
#[expect(
    clippy::too_many_lines,
    reason = "one streaming walk of a drawing part, with a branch for each element kind"
)]
pub(crate) fn drawing_lines(
    xml: &[u8],
    rels: &[Relationship],
    base: &str,
    sheet: &str,
    reads: &mut DrawingReads<'_>,
) -> Result<DrawingRead, String> {
    let DrawingReads {
        diagrams,
        vector,
        pictures,
        named_objects,
        content_types,
        notes,
        described,
        ..
    } = reads;
    let mut site = DrawingSite {
        rels,
        base,
        sheet,
        pictures,
        named_objects,
        content_types,
    };
    let mut reader = Reader::from_reader(xml);
    let mut buffer = Vec::new();
    let mut scopes = Scopes::new();
    let mut runs = TextRuns::default();
    let mut lines: Vec<String> = Vec::new();
    let mut anchors: Vec<Anchor> = Vec::new();
    let mut shapes: Vec<Vec<String>> = Vec::new();
    let mut pics: Vec<HashSet<String>> = Vec::new();
    let mut pic_captures: Vec<PictureCapture> = Vec::new();
    let mut alternates = Alternates::first_choice();
    let mut described_here: HashSet<String> = HashSet::new();
    let mut cell_part: Option<(bool, String)> = None;
    let mut saw_root = false;
    let mut cut = false;
    let mut lost_chunk = false;
    loop {
        let event = match step(&mut reader, &mut buffer) {
            Step::Event(event) => event,
            Step::LostChunk => {
                lost_chunk = true;
                continue;
            }
            Step::Cut => {
                cut = true;
                break;
            }
            Step::Malformed(reason) => return Err(reason),
        };
        if let Err(fault) = scopes.advance(&event)
            && let Some(reason) = crate::support::scope_fault(&fault)
        {
            return Err(reason);
        }
        if let Event::Start(start) | Event::Empty(start) = &event
            && matches!(start.local_name().as_ref(), "oleObj" | "OLEObject")
        {
            let mut attrs = OleAttrs::default();
            attrs.read(start, &scopes);
            if matches!(&event, Event::Empty(_)) {
                let cell = anchor_cell(anchors.last());
                lines.push(named_object_at(
                    &attrs,
                    false,
                    Some(site.rels),
                    site.base,
                    site.content_types,
                    site.named_objects,
                    cell.as_deref(),
                ));
                buffer.clear();
                continue;
            }
            lost_chunk |= drawing_object(
                &mut site,
                attrs,
                &mut reader,
                &mut buffer,
                &mut scopes,
                anchors.last(),
                &mut lines,
            )?;
            buffer.clear();
            continue;
        }
        let ended = runs.note(&event, &scopes, false);
        if let Event::Start(start) | Event::Empty(start) = &event
            && matches!(
                (
                    scopes.namespace(start.name().as_ref()),
                    start.local_name().as_ref()
                ),
                (Some("a"), "blip") | (Some("asvg"), "svgBlip")
            )
            && !pics.is_empty()
        {
            if let Some(capture) = pic_captures.last_mut() {
                capture_picture_element(start, &scopes, Some(rels), base, capture);
            }
            let mut site = VectorSite {
                rels,
                base,
                vector,
                notes,
                lines: &mut lines,
                seen: pics.last_mut(),
            };
            vector_text_at(start, &scopes, &mut site);
        }
        match &event {
            Event::Start(start) => {
                let namespace = scopes.namespace(start.name().as_ref());
                let local = start.local_name();
                let local = local.as_ref();
                let skip = alternates.start(start, &scopes);
                if skip {
                    match super::skip_subtree(&mut reader, &mut buffer, &mut scopes) {
                        Ok((_, holed)) => lost_chunk |= holed,
                        Err(fault) => {
                            if let Some(reason) = crate::support::scope_fault(&fault) {
                                return Err(reason);
                            }
                        }
                    }
                    buffer.clear();
                    continue;
                }
                match (namespace, local) {
                    (Some("xdr"), "wsDr") => saw_root = true,
                    (Some("xdr"), "twoCellAnchor") => anchors.push(Anchor {
                        kind: AnchorKind::TwoCell,
                        ..Anchor::default()
                    }),
                    (Some("xdr"), "oneCellAnchor") => anchors.push(Anchor {
                        kind: AnchorKind::OneCell,
                        ..Anchor::default()
                    }),
                    (Some("xdr"), "absoluteAnchor") => anchors.push(Anchor {
                        kind: AnchorKind::Absolute,
                        ..Anchor::default()
                    }),
                    (Some("xdr"), "from") => {
                        if let Some(anchor) = anchors.last_mut() {
                            anchor.in_from = true;
                        }
                    }
                    (Some("xdr"), "to") => {
                        if let Some(anchor) = anchors.last_mut() {
                            anchor.in_to = true;
                        }
                    }
                    (Some("xdr"), "ext") => {
                        if let Some(anchor) = anchors.last_mut() {
                            anchor.points = pictures::extent_points(
                                attr(&scopes, start, "cx").as_deref(),
                                attr(&scopes, start, "cy").as_deref(),
                            );
                        }
                    }
                    (Some("xdr"), "col") => cell_part = Some((true, String::new())),
                    (Some("xdr"), "row") => cell_part = Some((false, String::new())),
                    (Some("xdr"), "sp" | "cxnSp") => shapes.push(Vec::new()),
                    (Some("xdr"), "control") => {
                        drawing_control(&mut site, start, &scopes, anchors.last(), &mut lines);
                    }
                    (Some("xdr"), "pic") => {
                        pics.push(HashSet::new());
                        pic_captures.push(PictureCapture::default());
                    }
                    (Some("a"), "srcRect" | "xfrm" | "ext") => {
                        if let Some(capture) = pic_captures.last_mut() {
                            capture_picture_element(start, &scopes, Some(rels), base, capture);
                        }
                    }
                    (Some("dgm"), "relIds") => {
                        diagram(
                            start,
                            &scopes,
                            rels,
                            base,
                            diagrams,
                            &mut lines,
                            &mut described_here,
                        );
                    }
                    _ => {}
                }
            }
            Event::Empty(start) => match (
                scopes.namespace(start.name().as_ref()),
                start.local_name().as_ref(),
            ) {
                (Some("xdr"), "wsDr") => saw_root = true,
                (Some("xdr"), "ext") => {
                    if let Some(anchor) = anchors.last_mut() {
                        anchor.points = pictures::extent_points(
                            attr(&scopes, start, "cx").as_deref(),
                            attr(&scopes, start, "cy").as_deref(),
                        );
                    }
                }
                (Some("xdr"), "control") => {
                    drawing_control(&mut site, start, &scopes, anchors.last(), &mut lines);
                }
                (Some("a"), "srcRect" | "xfrm" | "ext") => {
                    if let Some(capture) = pic_captures.last_mut() {
                        capture_picture_element(start, &scopes, Some(rels), base, capture);
                    }
                }
                (Some("dgm"), "relIds") => {
                    diagram(
                        start,
                        &scopes,
                        rels,
                        base,
                        diagrams,
                        &mut lines,
                        &mut described_here,
                    );
                }
                _ => {}
            },
            Event::Text(text) => {
                if let Some((_, value)) = cell_part.as_mut() {
                    value.push_str(&text.xml10_content());
                }
            }
            Event::GeneralRef(reference) => {
                if let Some((_, value)) = cell_part.as_mut() {
                    let mut text = String::new();
                    append_entity(&mut text, reference);
                    value.push_str(&text);
                }
            }
            Event::End(end) => {
                alternates.end(end, &scopes);
                match (
                    scopes.namespace(end.name().as_ref()),
                    end.local_name().as_ref(),
                ) {
                    (Some("xdr"), "from") => {
                        if let Some(anchor) = anchors.last_mut() {
                            anchor.in_from = false;
                        }
                    }
                    (Some("xdr"), "to") => {
                        if let Some(anchor) = anchors.last_mut() {
                            anchor.in_to = false;
                        }
                    }
                    (Some("xdr"), "col" | "row") => {
                        if let Some((is_column, value)) = cell_part.take()
                            && let Some(anchor) = anchors.last_mut()
                            && let Ok(number) = value.trim().parse::<usize>()
                        {
                            if anchor.in_from {
                                if is_column {
                                    anchor.column = Some(number);
                                } else {
                                    anchor.row = Some(number);
                                }
                            } else if anchor.in_to {
                                if is_column {
                                    anchor.to_column = Some(number);
                                } else {
                                    anchor.to_row = Some(number);
                                }
                            }
                        }
                    }
                    (Some("xdr"), "sp" | "cxnSp") => {
                        if let Some(shape) = shapes.pop() {
                            let text = shape
                                .iter()
                                .map(|line| line.trim())
                                .filter(|line| !line.is_empty())
                                .collect::<Vec<_>>()
                                .join(" ");
                            if !text.is_empty() {
                                lines.push(shape_line(anchors.last(), &text));
                            }
                        }
                    }
                    (Some("xdr"), "pic") => {
                        pics.pop();
                        finish_drawing_picture(
                            pic_captures.pop(),
                            anchors.last(),
                            sheet,
                            site.pictures,
                        );
                    }
                    (Some("xdr"), "twoCellAnchor" | "oneCellAnchor" | "absoluteAnchor") => {
                        anchors.pop();
                    }
                    _ => {}
                }
            }
            Event::Eof => break,
            _ => {}
        }
        if ended {
            if let Some(shape) = shapes.last_mut() {
                runs.lines(shape);
            } else {
                runs.discard();
            }
        }
        buffer.clear();
    }
    if !saw_root {
        return Err("the part holds no drawing element".to_owned());
    }
    described.extend(described_here);
    Ok(DrawingRead {
        lines,
        deep: scopes.too_deep(),
        cut: crate::support::cut_short(cut, &scopes, lost_chunk),
        lost_chunk,
    })
}

/// Name an ActiveX control where it sits on a sheet.
fn drawing_control(
    site: &mut DrawingSite<'_>,
    elem: &BytesStart<'_>,
    scopes: &Scopes,
    anchor: Option<&Anchor>,
    lines: &mut Vec<String>,
) {
    let cell = anchor_cell(anchor);
    lines.push(control_object_line(
        elem,
        scopes,
        Some(site.rels),
        site.base,
        site.content_types,
        site.named_objects,
        cell.as_deref(),
    ));
}

/// The cell an anchor names, as `A1`.
fn anchor_cell(anchor: Option<&Anchor>) -> Option<String> {
    let anchor = anchor?;
    Some(pictures::cell_address(anchor.column?, anchor.row?))
}

struct DrawingObjectVisitor<'a, 'b, 'c> {
    site: &'a mut DrawingSite<'b>,
    anchor: Option<&'c Anchor>,
    attrs: OleAttrs,
    capture: Option<PictureCapture>,
}

impl ObjectVisitor for DrawingObjectVisitor<'_, '_, '_> {
    type Error = String;

    fn start(
        &mut self,
        event: &Event,
        start: &BytesStart<'_>,
        scopes: &Scopes,
    ) -> Result<(), Self::Error> {
        if matches!(start.local_name().as_ref(), "oleObj" | "OLEObject") {
            self.attrs.read(start, scopes);
        }
        let namespace = scopes.namespace(start.name().as_ref());
        let local = start.local_name();
        if namespace == Some("xdr") && local.as_ref() == "pic" && matches!(event, Event::Start(_)) {
            self.capture = Some(PictureCapture::default());
        }
        if let Some(capture) = self.capture.as_mut() {
            capture_picture_element(start, scopes, Some(self.site.rels), self.site.base, capture);
        }
        Ok(())
    }

    fn end(
        &mut self,
        _event: &Event,
        end: &BytesEnd<'_>,
        scopes: &Scopes,
    ) -> Result<(), Self::Error> {
        let namespace = scopes.namespace(end.name().as_ref());
        let local = end.local_name();
        if namespace == Some("xdr") && local.as_ref() == "pic" {
            finish_drawing_picture(
                self.capture.take(),
                self.anchor,
                self.site.sheet,
                self.site.pictures,
            );
        }
        Ok(())
    }

    fn fault(&mut self, fault: crate::names::Fault) -> Result<(), Self::Error> {
        match crate::support::scope_fault(&fault) {
            Some(reason) => Err(reason),
            None => Ok(()),
        }
    }
}

/// Walk an embedded object's subtree on a sheet: name its kind where it sits, mark its embedded
/// part as named, and record the preview picture it carries as an ordinary picture.
fn drawing_object(
    site: &mut DrawingSite<'_>,
    attrs: OleAttrs,
    reader: &mut Reader<&[u8]>,
    buffer: &mut Vec<u8>,
    scopes: &mut Scopes,
    anchor: Option<&Anchor>,
    lines: &mut Vec<String>,
) -> Result<bool, String> {
    let mut visitor = DrawingObjectVisitor {
        site,
        anchor,
        attrs,
        capture: None,
    };
    let lost_chunk = walk_object_subtree(reader, buffer, scopes, &mut visitor)?;
    let DrawingObjectVisitor {
        site,
        anchor,
        attrs,
        capture,
    } = visitor;
    if capture.is_some() {
        finish_drawing_picture(capture, anchor, site.sheet, site.pictures);
    }
    let cell = anchor_cell(anchor);
    lines.push(named_object_at(
        &attrs,
        false,
        Some(site.rels),
        site.base,
        site.content_types,
        site.named_objects,
        cell.as_deref(),
    ));
    Ok(lost_chunk)
}

/// Finish the picture a `xdr:pic` element stated, recording its placement on the sheet.
fn finish_drawing_picture(
    capture: Option<PictureCapture>,
    anchor: Option<&Anchor>,
    sheet: &str,
    pictures: &mut Vec<Placement>,
) {
    let Some(capture) = capture else {
        return;
    };
    let capture_points = capture.extent.points;
    let absolute = |points| {
        (
            Place::SheetAbsolute {
                sheet: sheet.to_owned(),
            },
            Extent {
                points,
                cells: None,
            },
        )
    };
    let (place, mut extent) = match anchor {
        Some(anchor) if anchor.kind == AnchorKind::TwoCell => {
            if let (Some(from_column), Some(from_row)) = (anchor.column, anchor.row) {
                let to_column = anchor.to_column.unwrap_or(from_column);
                let to_row = anchor.to_row.unwrap_or(from_row);
                let range = pictures::cell_range(from_column, from_row, to_column, to_row);
                (
                    Place::SheetRange {
                        sheet: sheet.to_owned(),
                        range: range.clone(),
                    },
                    Extent {
                        points: None,
                        cells: Some(range),
                    },
                )
            } else {
                absolute(anchor.points)
            }
        }
        Some(anchor) if anchor.kind == AnchorKind::OneCell => {
            if let (Some(column), Some(row)) = (anchor.column, anchor.row) {
                let cell = pictures::cell_address(column, row);
                (
                    Place::SheetCell {
                        sheet: sheet.to_owned(),
                        cell,
                    },
                    Extent {
                        points: anchor.points,
                        cells: None,
                    },
                )
            } else {
                absolute(anchor.points)
            }
        }
        other => absolute(other.and_then(|anchor| anchor.points)),
    };
    if extent.points.is_none() && !matches!(place, Place::SheetRange { .. }) {
        extent.points = capture_points;
    }
    if let Some(placement) = capture.placement(place, extent) {
        pictures.push(placement);
    }
}

/// The label one shape's text prints under: its anchor cell, or the unanchored mark.
fn shape_line(anchor: Option<&Anchor>, text: &str) -> String {
    match anchor {
        Some(Anchor {
            column: Some(column),
            row: Some(row),
            ..
        }) => note(
            "xlsx_shape_anchored",
            &[
                ("cell", &pictures::cell_address(*column, *row)),
                ("text", text),
            ],
        ),
        _ => note("xlsx_shape_unanchored", &[("text", text)]),
    }
}

/// Print the diagram text a `dgm:relIds` names where the diagram sits.
fn diagram(
    elem: &BytesStart<'_>,
    scopes: &Scopes,
    rels: &[Relationship],
    base: &str,
    diagrams: &DiagramCache,
    lines: &mut Vec<String>,
    described: &mut HashSet<String>,
) {
    let (part, read) = diagram_at(
        attr(scopes, elem, "r:dm"),
        |id| {
            rels.iter()
                .find(|rel| rel.id == id)
                .map(|rel| resolve_part(base, &rel.target))
        },
        diagrams,
    );
    if let Some(part) = diagram_described_part(part.as_deref(), &read) {
        described.insert(part);
    }
    push_diagram_lines(lines, std::iter::once(&read));
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::package::content_types::ContentTypes;
    use crate::reading::ooxml::VectorTexts;
    use crate::unshown::Unshown;

    #[test]
    fn a_self_closing_sheet_object_is_named_at_its_cell() {
        let xml = r#"<xdr:wsDr xmlns:xdr="http://schemas.openxmlformats.org/drawingml/2006/spreadsheetDrawing" xmlns:a="http://schemas.openxmlformats.org/drawingml/2006/main" xmlns:r="http://schemas.openxmlformats.org/officeDocument/2006/relationships"><xdr:twoCellAnchor><xdr:from><xdr:col>0</xdr:col><xdr:colOff>0</xdr:colOff><xdr:row>0</xdr:row><xdr:rowOff>0</xdr:rowOff></xdr:from><xdr:to><xdr:col>1</xdr:col><xdr:colOff>0</xdr:colOff><xdr:row>1</xdr:row><xdr:rowOff>0</xdr:rowOff></xdr:to><xdr:oleObj progId="Word.Document.12" r:id="rId2"/></xdr:twoCellAnchor></xdr:wsDr>"#;
        let diagrams = DiagramCache::default();
        let mut vector = VectorTexts::default();
        let mut pictures = Vec::new();
        let mut named_objects = HashSet::new();
        let content_types = ContentTypes {
            overrides: Vec::new(),
            defaults: Vec::new(),
        };
        let mut notes = Vec::new();
        let mut unshown = Unshown::default();
        let mut described = HashSet::new();
        let mut seen = HashSet::new();
        let mut reads = DrawingReads {
            diagrams: &diagrams,
            vector: &mut vector,
            pictures: &mut pictures,
            named_objects: &mut named_objects,
            content_types: &content_types,
            notes: &mut notes,
            unshown: &mut unshown,
            described: &mut described,
            seen: &mut seen,
        };
        let result = drawing_lines(
            xml.as_bytes(),
            &[],
            "xl/drawings/drawing1.xml",
            "Sheet1",
            &mut reads,
        )
        .expect("a readable drawing");
        assert!(
            result
                .lines
                .iter()
                .any(|line| line.contains("Embedded object (Word.Document.12) at A1")),
            "{:?}",
            result.lines
        );
    }
}
