//! The comparison's normalised painted model: filled areas and stroked paths, after the same
//! normalisation both sides pass through before they are compared.
//!
//! A rule, a border and a cell fill are one thing — a painted filled area — whatever a document
//! calls them. A stroked path is normalised the same way: adjacent collinear segments merge, an
//! axis-aligned stroke becomes the rectangle it paints, and a path that still carries geometry
//! (a curve or a diagonal) stays a path compared by its shape. A fill covering the page in the
//! paper's colour is the paper, not a fill; a full-page fill in any other colour is the page's
//! background and is compared as a paint of its own.
//!
//! A page's pixel class follows from what the record holds for it, so no page's class is a
//! person's judgement: a picture or chart image covering more than half the page is the picture
//! class, a page holding any painted area or stroke or a picture with no text is the shapes class,
//! and otherwise it is text.

use document_engine::reading::Picture;
use document_engine::test_support::drawn::{MarkedFill, MarkedPath, MarkedSegment};

use crate::oracle::compare::words::named_readable;
use crate::oracle::ink::BACKGROUND_FRACTION;
use crate::oracle::record::{PageRecord, PathSegmentRecord};

/// A painted filled area, in points from the page's top-left corner.
#[derive(Clone, Debug, PartialEq)]
pub struct Area {
    pub x: f64,
    pub y: f64,
    pub width: f64,
    pub height: f64,
    pub colour: [u8; 3],
    pub alpha: u8,
    /// Its geometry, in absolute page coordinates; an empty list is the bounding rectangle.
    pub segments: Vec<Segment>,
    pub order: u32,
}

/// One step of a stroked path, in absolute page coordinates (top-left origin, y down).
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Segment {
    Move(f64, f64),
    Line(f64, f64, f64, f64),
    Curve(f64, f64, f64, f64, f64, f64),
}

/// A stroked path whose geometry is not an axis-aligned rectangle paint.
#[derive(Clone, Debug, PartialEq)]
pub struct PathMark {
    pub segments: Vec<Segment>,
    pub width: f64,
    pub colour: [u8; 3],
    pub alpha: u8,
    pub order: u32,
}

/// A box in points, top-left origin, used for matching and overlap.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Box {
    pub x: f64,
    pub y: f64,
    pub width: f64,
    pub height: f64,
}

impl Box {
    #[must_use]
    pub fn overlaps(self, other: Self) -> bool {
        self.x < other.x + other.width
            && other.x < self.x + self.width
            && self.y < other.y + other.height
            && other.y < self.y + self.height
    }
}

named_readable! {
    /// A page's pixel class, derived from what the record holds: more than half the page covered
    /// by pictures is the picture class, painted areas or strokes or a picture on a page with no
    /// text is the shapes class, else text.
    OfficePixelClass {
        Text => "text",
        Shapes => "shapes",
        Picture => "picture",
    }
}

/// Quantise an engine colour to the eight-bit channel the record holds.
#[must_use]
pub fn quantise(colour: [f64; 3]) -> [u8; 3] {
    colour.map(|channel| (channel.clamp(0.0, 1.0) * 255.0).round() as u8)
}

/// Quantise an engine alpha to the eight-bit value the record holds.
#[must_use]
pub fn alpha_channel(alpha: f64) -> u8 {
    (alpha.clamp(0.0, 1.0) * 255.0).round() as u8
}

/// The four sides of a rectangle, in absolute page coordinates.
#[must_use]
pub fn rectangle_segments(x: f64, y: f64, width: f64, height: f64) -> Vec<Segment> {
    vec![
        Segment::Move(x, y),
        Segment::Line(x, y, x + width, y),
        Segment::Line(x + width, y, x + width, y + height),
        Segment::Line(x + width, y + height, x, y + height),
        Segment::Line(x, y + height, x, y),
    ]
}

/// Recorded path segments in absolute page coordinates, with a rectangle when none are stored.
fn recorded_segments(
    segments: &[PathSegmentRecord],
    x: f64,
    y: f64,
    width: f64,
    height: f64,
) -> Vec<Segment> {
    if segments.is_empty() {
        return rectangle_segments(x, y, width, height);
    }
    let mut out = Vec::with_capacity(segments.len());
    let mut current = (x, y);
    for segment in segments {
        match segment {
            PathSegmentRecord::Move { x_pt, y_pt } => {
                out.push(Segment::Move(*x_pt, *y_pt));
                current = (*x_pt, *y_pt);
            }
            PathSegmentRecord::Line { x_pt, y_pt } => {
                out.push(Segment::Line(current.0, current.1, *x_pt, *y_pt));
                current = (*x_pt, *y_pt);
            }
            PathSegmentRecord::Curve {
                x1_pt,
                y1_pt,
                x2_pt,
                y2_pt,
                x_pt,
                y_pt,
            } => {
                out.push(Segment::Curve(*x1_pt, *y1_pt, *x2_pt, *y2_pt, *x_pt, *y_pt));
                current = (*x_pt, *y_pt);
            }
        }
    }
    out
}

/// Marked path segments made absolute, with a rectangle when none are stored.
fn marked_segments(
    segments: &[MarkedSegment],
    x: f64,
    y: f64,
    width: f64,
    height: f64,
) -> Vec<Segment> {
    if segments.is_empty() {
        return rectangle_segments(x, y, width, height);
    }
    let mut out = Vec::with_capacity(segments.len());
    let mut current = (0.0, 0.0);
    for segment in segments {
        match segment {
            MarkedSegment::Move(sx, sy) => {
                out.push(Segment::Move(x + sx, y + sy));
                current = (*sx, *sy);
            }
            MarkedSegment::Line(sx, sy) => {
                out.push(Segment::Line(x + current.0, y + current.1, x + sx, y + sy));
                current = (*sx, *sy);
            }
            MarkedSegment::Curve(x1, y1, x2, y2, sx, sy) => {
                out.push(Segment::Curve(
                    x + x1,
                    y + y1,
                    x + x2,
                    y + y2,
                    x + sx,
                    y + sy,
                ));
                current = (*sx, *sy);
            }
        }
    }
    out
}

/// Normalise one recorded page's fills and paths into the painted model.
#[must_use]
pub fn record_paint(page: &PageRecord) -> (Vec<Area>, Vec<PathMark>) {
    let page_area = page.width_pt * page.height_pt;
    let mut areas = Vec::new();
    let mut paths = Vec::new();
    for fill in &page.fills {
        push_area(
            bounds_of(Area {
                x: fill.x_pt,
                y: fill.y_pt,
                width: fill.width_pt,
                height: fill.height_pt,
                colour: fill.colour,
                alpha: fill.alpha,
                segments: recorded_segments(
                    &fill.segments,
                    fill.x_pt,
                    fill.y_pt,
                    fill.width_pt,
                    fill.height_pt,
                ),
                order: fill.order,
            }),
            page_area,
            false,
            &mut areas,
        );
    }
    for path in &page.paths {
        let mut segments = Vec::with_capacity(path.segments.len());
        let mut current = (0.0, 0.0);
        for segment in &path.segments {
            match segment {
                PathSegmentRecord::Move { x_pt, y_pt } => {
                    segments.push(Segment::Move(*x_pt, *y_pt));
                    current = (*x_pt, *y_pt);
                }
                PathSegmentRecord::Line { x_pt, y_pt } => {
                    segments.push(Segment::Line(current.0, current.1, *x_pt, *y_pt));
                    current = (*x_pt, *y_pt);
                }
                PathSegmentRecord::Curve {
                    x1_pt,
                    y1_pt,
                    x2_pt,
                    y2_pt,
                    x_pt,
                    y_pt,
                } => {
                    segments.push(Segment::Curve(*x1_pt, *y1_pt, *x2_pt, *y2_pt, *x_pt, *y_pt));
                    current = (*x_pt, *y_pt);
                }
            }
        }
        push_stroke(
            segments,
            path.width_pt,
            path.colour,
            path.alpha,
            path.order,
            page_area,
            false,
            &mut areas,
            &mut paths,
        );
    }
    (areas, paths)
}

/// Normalise one engine page's fills and paths into the same painted model.
#[must_use]
pub fn engine_paint(
    fills: &[MarkedFill],
    paths: &[MarkedPath],
    page_area: f64,
    keep_paper: bool,
) -> (Vec<Area>, Vec<PathMark>) {
    let mut areas = Vec::new();
    let mut out_paths = Vec::new();
    for fill in fills {
        push_area(
            bounds_of(Area {
                x: fill.x_pt,
                y: fill.y_pt,
                width: fill.width_pt,
                height: fill.height_pt,
                colour: quantise(fill.colour),
                alpha: alpha_channel(fill.alpha),
                segments: marked_segments(
                    &fill.segments,
                    fill.x_pt,
                    fill.y_pt,
                    fill.width_pt,
                    fill.height_pt,
                ),
                order: fill.order,
            }),
            page_area,
            keep_paper,
            &mut areas,
        );
    }
    for path in paths {
        let (ox, oy) = (path.x_pt, path.y_pt);
        let mut segments = Vec::with_capacity(path.segments.len());
        let mut current = (0.0, 0.0);
        for segment in &path.segments {
            match segment {
                MarkedSegment::Move(x, y) => {
                    segments.push(Segment::Move(ox + x, oy + y));
                    current = (*x, *y);
                }
                MarkedSegment::Line(x, y) => {
                    segments.push(Segment::Line(
                        ox + current.0,
                        oy + current.1,
                        ox + x,
                        oy + y,
                    ));
                    current = (*x, *y);
                }
                MarkedSegment::Curve(x1, y1, x2, y2, x, y) => {
                    segments.push(Segment::Curve(
                        ox + x1,
                        oy + y1,
                        ox + x2,
                        oy + y2,
                        ox + x,
                        oy + y,
                    ));
                    current = (*x, *y);
                }
            }
        }
        push_stroke(
            segments,
            path.width_pt,
            quantise(path.colour),
            alpha_channel(path.alpha),
            path.order,
            page_area,
            keep_paper,
            &mut areas,
            &mut out_paths,
        );
    }
    (areas, out_paths)
}

/// The bounds of a path's painted geometry, from its curves' true extrema rather than their control
/// points: a rounded curve stated by four cubic segments and one stated by twelve enclose the same
/// shape, though their control points reach differently far.
#[must_use]
pub fn geometry_bounds(segments: &[Segment]) -> Option<(f64, f64, f64, f64)> {
    let mut bounds: Option<(f64, f64, f64, f64)> = None;
    let mut include = |x: f64, y: f64| {
        if !x.is_finite() || !y.is_finite() {
            return;
        }
        bounds = Some(match bounds {
            Some((left, top, right, bottom)) => {
                (left.min(x), top.min(y), right.max(x), bottom.max(y))
            }
            None => (x, y, x, y),
        });
    };
    let mut current = (0.0, 0.0);
    for segment in segments {
        match *segment {
            Segment::Move(x, y) => {
                include(x, y);
                current = (x, y);
            }
            Segment::Line(x0, y0, x1, y1) => {
                include(x0, y0);
                include(x1, y1);
                current = (x1, y1);
            }
            Segment::Curve(x1, y1, x2, y2, x3, y3) => {
                let (x0, y0) = current;
                include(x0, y0);
                include(x3, y3);
                for axis in 0..2 {
                    let (p0, p1, p2, p3) = if axis == 0 {
                        (x0, x1, x2, x3)
                    } else {
                        (y0, y1, y2, y3)
                    };
                    let a = -p0 + 3.0 * p1 - 3.0 * p2 + p3;
                    let b = 2.0 * (p0 - 2.0 * p1 + p2);
                    let c = p1 - p0;
                    let mut roots = Vec::new();
                    if a.abs() <= f64::EPSILON {
                        if b.abs() > f64::EPSILON {
                            roots.push(-c / b);
                        }
                    } else {
                        let discriminant = b * b - 4.0 * a * c;
                        if discriminant >= 0.0 {
                            let root = discriminant.sqrt();
                            roots.push((-b + root) / (2.0 * a));
                            roots.push((-b - root) / (2.0 * a));
                        }
                    }
                    for t in roots {
                        if t > 0.0 && t < 1.0 {
                            let value = cubic(p0, p1, p2, p3, t);
                            if axis == 0 {
                                include(value, y0);
                            } else {
                                include(x0, value);
                            }
                        }
                    }
                }
                current = (x3, y3);
            }
        }
    }
    bounds
}

/// A cubic Bézier's coordinate at `t`.
fn cubic(p0: f64, p1: f64, p2: f64, p3: f64, t: f64) -> f64 {
    let u = 1.0 - t;
    u * u * u * p0 + 3.0 * u * u * t * p1 + 3.0 * u * t * t * p2 + t * t * t * p3
}

/// One path's segments moved by `(dx, dy)`.
#[must_use]
pub fn shifted(segments: &[Segment], dx: f64, dy: f64) -> Vec<Segment> {
    segments
        .iter()
        .map(|segment| match *segment {
            Segment::Move(x, y) => Segment::Move(x + dx, y + dy),
            Segment::Line(x0, y0, x1, y1) => Segment::Line(x0 + dx, y0 + dy, x1 + dx, y1 + dy),
            Segment::Curve(x1, y1, x2, y2, x, y) => {
                Segment::Curve(x1 + dx, y1 + dy, x2 + dx, y2 + dy, x + dx, y + dy)
            }
        })
        .collect()
}

/// One area with its extent taken from its painted geometry's true bounds when a curve's control
/// points reach past the shape; a path of straight sides already has its bounds stored exactly.
fn bounds_of(mut area: Area) -> Area {
    if !area
        .segments
        .iter()
        .any(|segment| matches!(segment, Segment::Curve(..)))
    {
        return area;
    }
    if let Some((left, top, right, bottom)) = geometry_bounds(&area.segments) {
        area.x = left;
        area.y = top;
        area.width = right - left;
        area.height = bottom - top;
    }
    area
}

/// Add one filled area unless it is empty or, when `keep_paper` is false, the page's own paper. A
/// full-page fill in the paper's colour is the paper; one in another colour is the page's
/// background and is kept, and `keep_paper` keeps a full-page paper-coloured fill that is a chart
/// area rather than the paper.
fn push_area(area: Area, page_area: f64, keep_paper: bool, out: &mut Vec<Area>) {
    if area.width <= 0.0 || area.height <= 0.0 {
        return;
    }
    let paper = area.colour == [255, 255, 255] && area.alpha == 255;
    if !keep_paper
        && paper
        && page_area > 0.0
        && area.width * area.height >= BACKGROUND_FRACTION * page_area
    {
        return;
    }
    out.push(area);
}

/// The small separation under which two endpoints are the same point and two lines collinear.
const EPSILON: f64 = 1e-3;

/// Normalise one stroke: merge collinear segments, turn an axis-aligned stroke into the areas it
/// paints, and keep anything else as a stroked path.
#[expect(
    clippy::too_many_arguments,
    reason = "one stroke's geometry, paint and destination lists in one place"
)]
fn push_stroke(
    segments: Vec<Segment>,
    width: f64,
    colour: [u8; 3],
    alpha: u8,
    order: u32,
    page_area: f64,
    keep_paper: bool,
    areas: &mut Vec<Area>,
    paths: &mut Vec<PathMark>,
) {
    let merged = merge_collinear(segments);
    let straight = !merged.is_empty()
        && merged.iter().all(|segment| match segment {
            Segment::Move(_, _) => true,
            Segment::Line(x0, y0, x1, y1) => {
                let (dx, dy) = ((x1 - x0).abs(), (y1 - y0).abs());
                dx <= EPSILON || dy <= EPSILON
            }
            Segment::Curve(..) => false,
        });
    if straight && width > 0.0 {
        for segment in &merged {
            let Segment::Line(x0, y0, x1, y1) = *segment else {
                continue;
            };
            if (x1 - x0).abs() <= EPSILON && (y1 - y0).abs() <= EPSILON {
                continue;
            }
            let (x, y, extent_width, extent_height) = if (y1 - y0).abs() <= (x1 - x0).abs() {
                (
                    x0.min(x1),
                    (y0 + y1) / 2.0 - width / 2.0,
                    (x1 - x0).abs(),
                    width,
                )
            } else {
                (
                    (x0 + x1) / 2.0 - width / 2.0,
                    y0.min(y1),
                    width,
                    (y1 - y0).abs(),
                )
            };
            push_area(
                Area {
                    x,
                    y,
                    width: extent_width,
                    height: extent_height,
                    colour,
                    alpha,
                    segments: rectangle_segments(x, y, extent_width, extent_height),
                    order,
                },
                page_area,
                keep_paper,
                areas,
            );
        }
        return;
    }
    paths.push(PathMark {
        segments: merged,
        width,
        colour,
        alpha,
        order,
    });
}

/// Merge adjacent collinear line segments that share an endpoint, within [`EPSILON`]. A closed
/// subpath's last and first segments also merge when they meet collinearly at its start.
fn merge_collinear(segments: Vec<Segment>) -> Vec<Segment> {
    let mut linear: Vec<Segment> = Vec::with_capacity(segments.len());
    for segment in segments {
        match segment {
            Segment::Line(c, d, e, f) => {
                if let Some(Segment::Line(a, b, px, py)) = linear.last().copied()
                    && (px - c).abs() <= EPSILON
                    && (py - d).abs() <= EPSILON
                    && collinear((a, b), (px, py), (e, f))
                {
                    linear.pop();
                    linear.push(Segment::Line(a, b, e, f));
                    continue;
                }
                linear.push(Segment::Line(c, d, e, f));
            }
            other => linear.push(other),
        }
    }
    let mut out = Vec::with_capacity(linear.len());
    let mut subpath: Vec<Segment> = Vec::new();
    for segment in linear {
        if let Segment::Move(..) = segment {
            flush_subpath(&mut out, &mut subpath);
            out.push(segment);
        } else {
            subpath.push(segment);
        }
    }
    flush_subpath(&mut out, &mut subpath);
    out
}

/// Add one subpath's segments to `out`, merging its last and first lines when the subpath closes.
fn flush_subpath(out: &mut Vec<Segment>, subpath: &mut Vec<Segment>) {
    if subpath.len() >= 2
        && let (Some(Segment::Line(a, b, px, py)), Some(Segment::Line(c, d, ex, ey))) =
            (subpath.last().copied(), subpath.first().copied())
        && (px - c).abs() <= EPSILON
        && (py - d).abs() <= EPSILON
        && collinear((a, b), (px, py), (ex, ey))
    {
        subpath.pop();
        subpath[0] = Segment::Line(a, b, ex, ey);
    }
    out.append(subpath);
}

/// Whether the segments `a->b` and `c->d` lie on one line, where `b` and `c` meet.
fn collinear(a: (f64, f64), b: (f64, f64), d: (f64, f64)) -> bool {
    let (ux, uy) = (b.0 - a.0, b.1 - a.1);
    let (vx, vy) = (d.0 - b.0, d.1 - b.1);
    let cross = ux * vy - uy * vx;
    let scale = ux.hypot(uy).max(1.0) * vx.hypot(vy).max(1.0);
    cross.abs() <= EPSILON * scale
}

/// The box of a text line, from its start, baseline, size and width, used to test overlap.
#[must_use]
pub fn line_box(x: f64, baseline: f64, size: f64, width: f64) -> Box {
    Box {
        x,
        y: baseline - size,
        width: width.max(0.0),
        height: size * 1.25,
    }
}

/// The union area of a page's picture boxes clipped to the page: the area the picture class is
/// decided on.
#[must_use]
pub fn picture_area(page: &PageRecord) -> f64 {
    let (width, height) = (page.width_pt, page.height_pt);
    let rects: Vec<(f64, f64, f64, f64)> = page
        .pictures
        .iter()
        .filter_map(|picture| {
            let x0 = picture.x_pt.max(0.0).min(width);
            let y0 = picture.y_pt.max(0.0).min(height);
            let x1 = (picture.x_pt + picture.width_pt).max(0.0).min(width);
            let y1 = (picture.y_pt + picture.height_pt).max(0.0).min(height);
            (x1 > x0 && y1 > y0).then_some((x0, y0, x1, y1))
        })
        .collect();
    let mut xs: Vec<f64> = rects.iter().flat_map(|rect| [rect.0, rect.2]).collect();
    xs.sort_by(f64::total_cmp);
    xs.dedup_by(|a, b| (*a - *b).abs() <= 1e-9);
    let mut area = 0.0;
    for pair in xs.windows(2) {
        let (left, right) = (pair[0], pair[1]);
        if right <= left {
            continue;
        }
        let mut intervals: Vec<(f64, f64)> = rects
            .iter()
            .filter(|rect| rect.0 <= left && rect.2 >= right)
            .map(|rect| (rect.1, rect.3))
            .collect();
        intervals.sort_by(|a, b| a.0.total_cmp(&b.0));
        let mut covered = 0.0;
        let mut current: Option<(f64, f64)> = None;
        for (start, end) in intervals {
            current = match current {
                None => Some((start, end)),
                Some((top, bottom)) if start <= bottom => Some((top, bottom.max(end))),
                Some((top, bottom)) => {
                    covered += bottom - top;
                    Some((start, end))
                }
            };
        }
        if let Some((top, bottom)) = current {
            covered += bottom - top;
        }
        area += (right - left) * covered;
    }
    area
}

/// The pixel class a recorded page falls into, derived once from what the record holds.
#[must_use]
pub fn class_of(page: &PageRecord, areas: &[Area], paths: &[PathMark]) -> OfficePixelClass {
    let page_area = page.width_pt * page.height_pt;
    if page_area > 0.0 && picture_area(page) > 0.5 * page_area {
        return OfficePixelClass::Picture;
    }
    if !areas.is_empty()
        || !paths.is_empty()
        || (page.lines.is_empty() && !page.pictures.is_empty())
    {
        return OfficePixelClass::Shapes;
    }
    OfficePixelClass::Text
}

/// The pixel class a page's record implies: a picture or chart image covering most of the page,
/// otherwise any painted area, stroke or textless picture, otherwise text.
#[must_use]
pub fn page_class(page: &PageRecord) -> OfficePixelClass {
    let (areas, paths) = record_paint(page);
    class_of(page, &areas, &paths)
}

/// Why two page pictures cannot be measured against each other.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PixelError {
    /// Their dimensions differ, so the pixels do not correspond.
    Dimensions {
        /// The first picture's width and height.
        first: (u32, u32),
        /// The second picture's width and height.
        second: (u32, u32),
    },
    /// A picture's RGBA buffer does not hold `width * height` pixels.
    Malformed,
}

impl std::fmt::Display for PixelError {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Dimensions { first, second } => write!(
                formatter,
                "the two page pictures have different pixel dimensions ({} by {} against {} by {})",
                first.0, first.1, second.0, second.1
            ),
            Self::Malformed => {
                formatter.write_str("a page picture does not hold width * height RGBA pixels")
            }
        }
    }
}

/// The fraction of pixels whose colour differs by more than `channel_threshold` in any channel,
/// and the pixel counts, for two pictures of equal size.
///
/// # Errors
///
/// Their dimensions differ, or either picture's RGBA buffer does not hold its pixels.
pub fn pixel_fraction(
    first: &Picture,
    second: &Picture,
    channel_threshold: u8,
) -> Result<(u64, u64), PixelError> {
    if first.width != second.width || first.height != second.height {
        return Err(PixelError::Dimensions {
            first: (first.width, first.height),
            second: (second.width, second.height),
        });
    }
    let total = u64::from(first.width) * u64::from(first.height);
    if total == 0
        || first.rgba.len() != total as usize * 4
        || second.rgba.len() != total as usize * 4
    {
        return Err(PixelError::Malformed);
    }
    let changed = first
        .rgba
        .as_chunks::<4>()
        .0
        .iter()
        .zip(second.rgba.as_chunks::<4>().0.iter())
        .filter(|(one, other)| {
            (0..3).any(|channel| one[channel].abs_diff(other[channel]) > channel_threshold)
        })
        .count() as u64;
    Ok((changed, total))
}

/// Resample a picture to another pixel grid by taking the nearest source pixel, so two pictures
/// rasterised at the same long side with a one-pixel rounding difference on the short side can be
/// compared.
///
/// # Errors
///
/// The target dimensions are zero, or the source buffer does not hold its pixels.
pub fn resample(picture: &Picture, width: u32, height: u32) -> Result<Picture, PixelError> {
    if width == 0 || height == 0 || picture.width == 0 || picture.height == 0 {
        return Err(PixelError::Malformed);
    }
    let source_pixels = (picture.width as usize)
        .checked_mul(picture.height as usize)
        .and_then(|pixels| pixels.checked_mul(4))
        .ok_or(PixelError::Malformed)?;
    if picture.rgba.len() != source_pixels {
        return Err(PixelError::Malformed);
    }
    if picture.width == width && picture.height == height {
        return Ok(picture.clone());
    }
    let target_len = (width as usize)
        .checked_mul(height as usize)
        .and_then(|pixels| pixels.checked_mul(4))
        .ok_or(PixelError::Malformed)?;
    let mut rgba = vec![0_u8; target_len];
    for y in 0..height {
        let source_y = (u64::from(y) * u64::from(picture.height) / u64::from(height)) as usize;
        for x in 0..width {
            let source_x = (u64::from(x) * u64::from(picture.width) / u64::from(width)) as usize;
            let source = (source_y * picture.width as usize + source_x) * 4;
            let target = (y as usize * width as usize + x as usize) * 4;
            rgba[target..target + 4].copy_from_slice(&picture.rgba[source..source + 4]);
        }
    }
    Ok(Picture {
        width,
        height,
        rgba,
    })
}

/// A deliberately perturbed copy of a picture's pixels: each colour channel has its high bit
/// toggled, so every channel differs by 128 and the metric's perturbed control must see it.
#[must_use]
pub fn perturb(picture: &Picture) -> Picture {
    let mut rgba = picture.rgba.clone();
    for pixel in rgba.as_chunks_mut::<4>().0 {
        pixel[0] ^= 0x80;
        pixel[1] ^= 0x80;
        pixel[2] ^= 0x80;
    }
    Picture {
        width: picture.width,
        height: picture.height,
        rgba,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::oracle::record::{FillRecord, PathRecord};

    fn empty_page() -> PageRecord {
        PageRecord {
            page: 1,
            width_pt: 100.0,
            height_pt: 100.0,
            kind: None,
            chart_frame: None,
            faces: Vec::new(),
            lines: Vec::new(),
            pictures: Vec::new(),
            fills: Vec::new(),
            paths: Vec::new(),
        }
    }

    #[test]
    fn an_axis_aligned_stroke_becomes_the_area_it_paints() {
        let mut page = empty_page();
        page.paths.push(PathRecord {
            segments: vec![
                PathSegmentRecord::Move {
                    x_pt: 10.0,
                    y_pt: 20.0,
                },
                PathSegmentRecord::Line {
                    x_pt: 40.0,
                    y_pt: 20.0,
                },
            ],
            width_pt: 2.0,
            colour: [255, 0, 0],
            alpha: 255,
            order: 3,
        });
        let (areas, paths) = record_paint(&page);
        assert!(paths.is_empty());
        assert_eq!(areas.len(), 1);
        assert!((areas[0].x - 10.0).abs() < 1e-6);
        assert!((areas[0].y - 19.0).abs() < 1e-6);
        assert!((areas[0].width - 30.0).abs() < 1e-6);
        assert!((areas[0].height - 2.0).abs() < 1e-6);
        assert_eq!(areas[0].colour, [255, 0, 0]);
        assert_eq!(areas[0].order, 3);
    }

    #[test]
    fn collinear_segments_merge_before_an_area_is_made() {
        let merged = merge_collinear(vec![
            Segment::Move(0.0, 0.0),
            Segment::Line(0.0, 0.0, 10.0, 0.0),
            Segment::Line(10.0, 0.0, 25.0, 0.0),
            Segment::Line(25.0, 0.0, 25.0, 10.0),
        ]);
        assert_eq!(merged.len(), 3);
    }

    #[test]
    fn the_paper_and_the_geometric_path_are_not_filled_areas() {
        let mut page = empty_page();
        page.fills.push(FillRecord {
            x_pt: 0.0,
            y_pt: 0.0,
            width_pt: 100.0,
            height_pt: 100.0,
            colour: [255, 255, 255],
            alpha: 255,
            segments: Vec::new(),
            order: 0,
        });
        page.paths.push(PathRecord {
            segments: vec![
                PathSegmentRecord::Move {
                    x_pt: 10.0,
                    y_pt: 10.0,
                },
                PathSegmentRecord::Curve {
                    x1_pt: 20.0,
                    y1_pt: 10.0,
                    x2_pt: 30.0,
                    y2_pt: 20.0,
                    x_pt: 30.0,
                    y_pt: 30.0,
                },
            ],
            width_pt: 1.0,
            colour: [0, 0, 0],
            alpha: 255,
            order: 1,
        });
        let (areas, paths) = record_paint(&page);
        assert!(areas.is_empty(), "the page-covering white fill is paper");
        assert_eq!(paths.len(), 1, "the curve stays a stroked path");
    }

    #[test]
    fn a_coloured_full_page_fill_is_the_page_background() {
        let mut page = empty_page();
        page.fills.push(FillRecord {
            x_pt: 0.0,
            y_pt: 0.0,
            width_pt: 100.0,
            height_pt: 100.0,
            colour: [20, 30, 40],
            alpha: 255,
            segments: Vec::new(),
            order: 0,
        });
        let (areas, _) = record_paint(&page);
        assert_eq!(
            areas.len(),
            1,
            "the page's background is a paint of its own"
        );
        assert_eq!(areas[0].colour, [20, 30, 40]);
    }

    #[test]
    fn a_fill_with_no_stored_geometry_is_its_bounding_rectangle() {
        let mut page = empty_page();
        page.fills.push(FillRecord {
            x_pt: 10.0,
            y_pt: 20.0,
            width_pt: 30.0,
            height_pt: 40.0,
            colour: [0, 0, 0],
            alpha: 255,
            segments: Vec::new(),
            order: 0,
        });
        let (areas, _) = record_paint(&page);
        assert_eq!(areas.len(), 1);
        assert_eq!(
            areas[0].segments,
            rectangle_segments(10.0, 20.0, 30.0, 40.0)
        );
    }

    #[test]
    fn pixel_classes_follow_from_what_the_record_holds() {
        let page = empty_page();
        assert_eq!(class_of(&page, &[], &[]), OfficePixelClass::Text);
        let mut with_fill = empty_page();
        with_fill.fills.push(FillRecord {
            x_pt: 10.0,
            y_pt: 10.0,
            width_pt: 20.0,
            height_pt: 20.0,
            colour: [0, 0, 0],
            alpha: 255,
            segments: Vec::new(),
            order: 0,
        });
        let (areas, paths) = record_paint(&with_fill);
        assert_eq!(
            class_of(&with_fill, &areas, &paths),
            OfficePixelClass::Shapes
        );

        let mut with_picture = empty_page();
        with_picture
            .pictures
            .push(crate::oracle::record::PictureRecord {
                x_pt: 0.0,
                y_pt: 0.0,
                width_pt: 80.0,
                height_pt: 80.0,
                rotation_deg: 0.0,
                flip_h: false,
                flip_v: false,
                order: 0,
            });
        assert_eq!(class_of(&with_picture, &[], &[]), OfficePixelClass::Picture);

        let mut with_small_picture = empty_page();
        with_small_picture
            .pictures
            .push(crate::oracle::record::PictureRecord {
                x_pt: 10.0,
                y_pt: 10.0,
                width_pt: 20.0,
                height_pt: 20.0,
                rotation_deg: 0.0,
                flip_h: false,
                flip_v: false,
                order: 0,
            });
        assert_eq!(
            class_of(&with_small_picture, &[], &[]),
            OfficePixelClass::Shapes
        );
        with_small_picture
            .lines
            .push(crate::oracle::record::LineRecord {
                text: "Caption".to_string(),
                runs: vec![crate::oracle::record::RunRecord {
                    text: "Caption".to_string(),
                    face: "Carlito".to_string(),
                }],
                x_pt: 10.0,
                y_pt: 40.0,
                size_pt: 12.0,
                colour: [0, 0, 0],
                width_pt: 40.0,
                order: 1,
            });
        assert_eq!(
            class_of(&with_small_picture, &[], &[]),
            OfficePixelClass::Text
        );
    }

    #[test]
    fn resampling_puts_a_rounding_short_side_on_the_other_grid() {
        let one = Picture {
            width: 2,
            height: 1,
            rgba: vec![0, 0, 0, 255, 255, 0, 0, 255],
        };
        let two = resample(&one, 2, 2).expect("a valid picture resamples");
        assert_eq!((two.width, two.height), (2, 2));
        assert_eq!(
            two.rgba,
            vec![0, 0, 0, 255, 255, 0, 0, 255, 0, 0, 0, 255, 255, 0, 0, 255]
        );
    }

    #[test]
    fn resampling_checks_the_source_even_when_the_grid_matches() {
        let bad = Picture {
            width: 2,
            height: 1,
            rgba: vec![0; 4],
        };
        assert_eq!(resample(&bad, 2, 1), Err(PixelError::Malformed));
        assert_eq!(resample(&bad, 0, 0), Err(PixelError::Malformed));
    }

    #[test]
    fn the_pixel_fraction_sees_only_differences_beyond_the_channel_threshold() {
        let one = Picture {
            width: 2,
            height: 1,
            rgba: vec![0, 0, 0, 255, 100, 100, 100, 255],
        };
        let mut two = one.clone();
        two.rgba[4] = 116;
        assert_eq!(pixel_fraction(&one, &two, 16), Ok((0, 2)));
        two.rgba[4] = 117;
        assert_eq!(pixel_fraction(&one, &two, 16), Ok((1, 2)));
        let perturbed = perturb(&one);
        assert_eq!(pixel_fraction(&one, &perturbed, 16), Ok((2, 2)));
        let grey = Picture {
            width: 1,
            height: 1,
            rgba: vec![127, 127, 127, 255],
        };
        assert_eq!(pixel_fraction(&grey, &perturb(&grey), 16), Ok((1, 1)));
        let mut short = one.clone();
        short.rgba.truncate(4);
        assert_eq!(pixel_fraction(&one, &short, 16), Err(PixelError::Malformed));
    }
}
