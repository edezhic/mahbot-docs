//! A sheet's drawing part: the text its shapes carry, its vector drawings and its diagrams, in
//! drawing order, each shape labelled by the anchor cell the drawing names or as unanchored.

use std::collections::HashSet;

use quick_xml::Reader;
use quick_xml::events::{BytesStart, Event};

use super::{
    Alternates, DiagramCache, Step, TextRuns, VectorSite, VectorTexts, append_entity, attr,
    diagram_at, diagram_described_part, note, push_diagram_lines, resolve_part, step,
    vector_text_at,
};
use crate::names::Scopes;
use crate::package::rels::Relationship;
use crate::support::column_letters;

/// What one drawing part's walk answered: its lines, and whether it stopped before its end.
pub(crate) struct DrawingRead {
    pub(crate) lines: Vec<String>,
    pub(crate) deep: bool,
    pub(crate) cut: bool,
    pub(crate) lost_chunk: bool,
}

/// One open anchor: the 0-based column and row its `xdr:from` names, when it names them.
#[derive(Default)]
struct Anchor {
    column: Option<usize>,
    row: Option<usize>,
    in_from: bool,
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
    diagrams: &DiagramCache,
    vector: &mut VectorTexts,
    notes: &mut Vec<String>,
    described: &mut HashSet<String>,
) -> Result<DrawingRead, String> {
    let mut reader = Reader::from_reader(xml);
    let mut buffer = Vec::new();
    let mut scopes = Scopes::new();
    let mut runs = TextRuns::default();
    let mut lines: Vec<String> = Vec::new();
    let mut anchors: Vec<Anchor> = Vec::new();
    let mut shapes: Vec<Vec<String>> = Vec::new();
    let mut pics: Vec<HashSet<String>> = Vec::new();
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
        if let Event::Start(start) = &event
            && matches!(start.local_name().as_ref(), "oleObj" | "OLEObject")
        {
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
                    (Some("xdr"), "twoCellAnchor" | "oneCellAnchor" | "absoluteAnchor") => {
                        anchors.push(Anchor::default());
                    }
                    (Some("xdr"), "from") => {
                        if let Some(anchor) = anchors.last_mut() {
                            anchor.in_from = true;
                        }
                    }
                    (Some("xdr"), "col") => cell_part = Some((true, String::new())),
                    (Some("xdr"), "row") => cell_part = Some((false, String::new())),
                    (Some("xdr"), "sp" | "cxnSp") => shapes.push(Vec::new()),
                    (Some("xdr"), "pic") => pics.push(HashSet::new()),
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
                    (Some("xdr"), "col" | "row") => {
                        if let Some((is_column, value)) = cell_part.take()
                            && let Some(anchor) = anchors.last_mut()
                            && anchor.in_from
                            && let Ok(number) = value.trim().parse::<usize>()
                        {
                            if is_column {
                                anchor.column = Some(number);
                            } else {
                                anchor.row = Some(number);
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
                (
                    "cell",
                    &format!("{}{}", column_letters(*column), row.saturating_add(1)),
                ),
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
