//! The drawn elements of an engine page, for the page-layout comparison: what the neutral page holds
//! beside the lines and pictures the public answer states — its filled areas, its stroked paths,
//! the colour and extent of each line, and the order in which the page paints everything.

use std::path::Path;

use crate::render::{Faces, Item, Page, Rendered};

/// One unknown-symbol mark a line carries: its byte span in the line's text and the face and printed
/// code it names.
#[derive(Clone, Debug)]
pub struct MarkedSymbolMark {
    pub start: usize,
    pub end: usize,
    pub face: String,
    pub code: String,
}

/// One text line the renderer drew, with what the page itself holds for it.
#[derive(Clone, Debug)]
pub struct MarkedLine {
    pub text: String,
    pub x_pt: f64,
    pub y_pt: f64,
    pub size_pt: f64,
    pub width_pt: f64,
    pub colour: [f64; 3],
    pub order: u32,
    pub symbol_marks: Vec<MarkedSymbolMark>,
}

/// One picture the renderer drew, with its place in the page's paint order.
#[derive(Clone, Debug)]
pub struct MarkedPicture {
    pub x_pt: f64,
    pub y_pt: f64,
    pub width_pt: f64,
    pub height_pt: f64,
    /// Its turn about its own centre, in degrees, as the comparison records it.
    pub rotation_deg: f64,
    /// Whether the picture is mirrored horizontally after its turn.
    pub flip_h: bool,
    /// Whether the picture is mirrored vertically after its turn.
    pub flip_v: bool,
    pub order: u32,
}

/// One filled path the renderer drew, with its place in the page's paint order.
#[derive(Clone, Debug)]
pub struct MarkedFill {
    pub x_pt: f64,
    pub y_pt: f64,
    pub width_pt: f64,
    pub height_pt: f64,
    pub colour: [f64; 3],
    pub alpha: f64,
    /// Its geometry, relative to `(x_pt, y_pt)`, in points.
    pub segments: Vec<MarkedSegment>,
    pub order: u32,
}

/// One step of a stroked path, relative to the path's origin, in points.
#[derive(Clone, Copy, Debug)]
pub enum MarkedSegment {
    Move(f64, f64),
    Line(f64, f64),
    Curve(f64, f64, f64, f64, f64, f64),
}

/// One stroked path the renderer drew, with its place in the page's paint order.
#[derive(Clone, Debug)]
pub struct MarkedPath {
    pub x_pt: f64,
    pub y_pt: f64,
    pub width_pt: f64,
    pub colour: [f64; 3],
    pub alpha: f64,
    pub segments: Vec<MarkedSegment>,
    pub order: u32,
}

/// What one engine page drew, in paint order.
#[derive(Clone, Debug)]
pub struct PageMarks {
    pub number: usize,
    pub lines: Vec<MarkedLine>,
    pub pictures: Vec<MarkedPicture>,
    pub fills: Vec<MarkedFill>,
    pub paths: Vec<MarkedPath>,
    /// Whether the page has no picture because the picture byte budget did not reach it.
    pub picture_over_budget: bool,
}

/// Render `path` and return its answer beside the drawn marks of each page. The marks are empty for
/// a refused document and for a PDF, whose drawing the outside rasteriser judges.
#[must_use]
pub fn render_with_marks(
    path: &Path,
    file_name: &str,
    faces: &Faces,
) -> (Rendered, Vec<PageMarks>) {
    crate::contained::contain_panics(|| {
        let (rendered, pages, over_budget) =
            crate::render::office_marks(path, file_name, faces, &crate::FormulaInput::default());
        let marks = pages
            .iter()
            .enumerate()
            .map(|(index, page)| {
                marks_of(
                    page,
                    index,
                    over_budget.get(index).copied().unwrap_or(false),
                )
            })
            .collect();
        (rendered, marks)
    })
    .unwrap_or_else(|_| {
        (
            Rendered::Refused(crate::operation::Failure::internal(
                crate::contained::engine_failed(),
            )),
            Vec::new(),
        )
    })
}

/// What one finished page holds, read from the items that are still in its paint list.
fn marks_of(page: &Page, index: usize, picture_over_budget: bool) -> PageMarks {
    let mut lines = Vec::new();
    let mut pictures = Vec::new();
    let mut fills = Vec::new();
    let mut paths = Vec::new();
    for (at, item) in page.items.iter().enumerate() {
        let order = at as u32;
        match item {
            Item::Rule(rule) => fills.push(MarkedFill {
                x_pt: rule.x_pt,
                y_pt: rule.y_pt,
                width_pt: rule.width_pt,
                height_pt: rule.height_pt,
                colour: rule.colour,
                alpha: 1.0,
                segments: rectangle_segments(rule.width_pt, rule.height_pt),
                order,
            }),
            Item::Path(path) => paths.push(MarkedPath {
                x_pt: path.x_pt,
                y_pt: path.y_pt,
                width_pt: path.width_pt,
                colour: path.colour,
                alpha: 1.0,
                segments: path.segments.iter().map(marked_segment).collect(),
                order,
            }),
            Item::Shape(shape) => mark_shape(shape, order, &mut fills, &mut pictures, &mut paths),
            _ => {}
        }
    }
    for detail in crate::render::detail_lines(&page.items) {
        lines.push(MarkedLine {
            text: detail.line.text,
            x_pt: detail.line.x_pt,
            y_pt: detail.line.y_pt,
            size_pt: detail.line.size_pt,
            width_pt: detail.width_pt,
            colour: detail.colour,
            order: detail.order,
            symbol_marks: detail
                .symbol_marks
                .into_iter()
                .map(|mark| MarkedSymbolMark {
                    start: mark.start,
                    end: mark.end,
                    face: mark.face,
                    code: mark.code,
                })
                .collect(),
        });
    }
    PageMarks {
        number: page.identity.number.unwrap_or(index + 1),
        lines,
        pictures,
        fills,
        paths,
        picture_over_budget,
    }
}

/// The four sides of a rectangle at the origin.
fn rectangle_segments(width: f64, height: f64) -> Vec<MarkedSegment> {
    vec![
        MarkedSegment::Move(0.0, 0.0),
        MarkedSegment::Line(width, 0.0),
        MarkedSegment::Line(width, height),
        MarkedSegment::Line(0.0, height),
        MarkedSegment::Line(0.0, 0.0),
    ]
}

/// The bounds of one path's points, as left, top, right and bottom.
fn bounds(segments: &[crate::render::PathSegment]) -> Option<(f64, f64, f64, f64)> {
    let mut bounds: Option<(f64, f64, f64, f64)> = None;
    let mut add = |x: f64, y: f64| {
        bounds = Some(match bounds {
            Some((left, top, right, bottom)) => {
                (left.min(x), top.min(y), right.max(x), bottom.max(y))
            }
            None => (x, y, x, y),
        });
    };
    for segment in segments {
        match segment {
            crate::render::PathSegment::Move(x, y) | crate::render::PathSegment::Line(x, y) => {
                add(*x, *y)
            }
            crate::render::PathSegment::Curve(x1, y1, x2, y2, x, y) => {
                add(*x1, *y1);
                add(*x2, *y2);
                add(*x, *y);
            }
        }
    }
    bounds
}

/// One path segment in points relative to the path's origin.
fn marked_segment(segment: &crate::render::PathSegment) -> MarkedSegment {
    match segment {
        crate::render::PathSegment::Move(x, y) => MarkedSegment::Move(*x, *y),
        crate::render::PathSegment::Line(x, y) => MarkedSegment::Line(*x, *y),
        crate::render::PathSegment::Curve(x1, y1, x2, y2, x, y) => {
            MarkedSegment::Curve(*x1, *y1, *x2, *y2, *x, *y)
        }
    }
}

/// One path's absolute segments moved to the origin `(origin_x, origin_y)`.
fn shifted_segments(
    segments: &[crate::render::PathSegment],
    origin_x: f64,
    origin_y: f64,
) -> Vec<MarkedSegment> {
    segments
        .iter()
        .map(|segment| match segment {
            crate::render::PathSegment::Move(x, y) => {
                MarkedSegment::Move(x - origin_x, y - origin_y)
            }
            crate::render::PathSegment::Line(x, y) => {
                MarkedSegment::Line(x - origin_x, y - origin_y)
            }
            crate::render::PathSegment::Curve(x1, y1, x2, y2, x, y) => MarkedSegment::Curve(
                x1 - origin_x,
                y1 - origin_y,
                x2 - origin_x,
                y2 - origin_y,
                x - origin_x,
                y - origin_y,
            ),
        })
        .collect()
}

/// Add the paint a shape actually draws: its solid filled paths and its outlined paths. A picture
/// fill is one picture however many sub-paths its geometry has, at the same frame the public answer
/// reports.
fn mark_shape(
    shape: &crate::render::Shape,
    order: u32,
    fills: &mut Vec<MarkedFill>,
    pictures: &mut Vec<MarkedPicture>,
    paths: &mut Vec<MarkedPath>,
) {
    for (_, picture_paths) in crate::render::shape::pictures(shape) {
        let Some(frame) = crate::render::picture_frame(&picture_paths) else {
            continue;
        };
        let path = picture_paths[0];
        let (rotation_deg, flip_h, flip_v) = crate::render::canonical_orientation(
            path.space.transform.rotation_deg,
            path.space.transform.flip_h,
            path.space.transform.flip_v,
        );
        pictures.push(MarkedPicture {
            x_pt: frame.x,
            y_pt: frame.y,
            width_pt: frame.width,
            height_pt: frame.height,
            rotation_deg,
            flip_h,
            flip_v,
            order,
        });
    }
    for path in &shape.paths {
        let Some((left, top, right, bottom)) = bounds(&path.segments) else {
            continue;
        };
        let segments = shifted_segments(&path.segments, left, top);
        let fill_ink = match &path.fill {
            crate::render::shape::Fill::Solid(ink) => Some(*ink),
            crate::render::shape::Fill::Gradient(gradient) => {
                gradient.stops.first().map(|(_, ink)| *ink)
            }
            _ => None,
        };
        if let Some(ink) = fill_ink {
            fills.push(MarkedFill {
                x_pt: left,
                y_pt: top,
                width_pt: right - left,
                height_pt: bottom - top,
                colour: ink.colour,
                alpha: ink.alpha,
                segments: segments.clone(),
                order,
            });
        }
        if let Some(stroke) = &path.stroke {
            paths.push(MarkedPath {
                x_pt: left,
                y_pt: top,
                width_pt: stroke.width_pt,
                colour: stroke.ink.colour,
                alpha: stroke.ink.alpha,
                segments,
                order,
            });
        }
    }
    for effect in &shape.effects {
        let crate::render::shape::Effect::Shadow {
            ink,
            offset_x_pt,
            offset_y_pt,
        } = effect
        else {
            continue;
        };
        for path in &shape.paths {
            let segments: Vec<crate::render::PathSegment> = path
                .segments
                .iter()
                .map(|segment| {
                    let mut moved = *segment;
                    moved.map(|x, y| (x + offset_x_pt, y + offset_y_pt));
                    moved
                })
                .collect();
            let Some((left, top, right, bottom)) = bounds(&segments) else {
                continue;
            };
            fills.push(MarkedFill {
                x_pt: left,
                y_pt: top,
                width_pt: right - left,
                height_pt: bottom - top,
                colour: ink.colour,
                alpha: ink.alpha,
                segments: shifted_segments(&segments, left, top),
                order,
            });
        }
    }
}
