//! Drawing the neutral chart model onto a page: layout, axes, plot kinds, labels and legend.

use std::collections::BTreeSet;

use super::Notes;
use super::read::{
    Axis, AxisKind, AxisPos, Chart, Grouping, LabelFlags, LabelPos, LabelStyle, Marker,
    MarkerSymbol, OfPieKind, Plot, PlotKind, Series, TickLabels,
};
use crate::font::order::Direction;
use crate::font::set::{Faces, Named};
use crate::render::page::{
    BLACK, Colour, Fill, FillSpace, Frame, Ink, Item, Page, PathSegment, Shape, ShapePath, Stroke,
    Text, TextGeometry, TextStyle, Transform,
};
use crate::render::shape::held;
use crate::vocabulary::vocabulary;

/// The size of a chart title, in points.
const TITLE_SIZE: f64 = 12.0;
/// The size of an axis title, in points.
const AXIS_TITLE_SIZE: f64 = 8.0;
/// The size of a tick label, a legend entry and a data label, in points.
const LABEL_SIZE: f64 = 8.0;

/// Draw the chart `chart` into `frame`, returning whether any item reached the page.
pub(super) fn draw_chart(
    page: &mut Page,
    faces: &Faces,
    frame: Frame,
    chart: &Chart,
    notes: &mut Notes,
) -> bool {
    let frame = Frame {
        x: held(frame.x),
        y: held(frame.y),
        width: held(frame.width),
        height: held(frame.height),
    };
    if !frame.draws() {
        return false;
    }
    let space = FillSpace {
        frame,
        transform: Transform::default(),
    };
    let max_texts = vocabulary().render.chart_draw_texts_max;
    let mut painter = Painter {
        page,
        faces,
        notes,
        space,
        palette: &chart.palette,
        texts_left: max_texts,
        texts_max: max_texts,
        any: false,
    };
    if !matches!(chart.area_fill, Fill::None) {
        painter.push_rect(frame, chart.area_fill.clone(), None);
    }
    let entries = legend_entries(chart);
    let layout = layout(chart, frame, entries.len());
    if let Some(fill) = &chart.plot_fill
        && !matches!(fill, Fill::None)
    {
        painter.push_rect(layout.plot, fill.clone(), None);
    }
    if let Some(title) = &chart.title
        && !title.is_empty()
        && layout.title_band > 0.0
    {
        let style = chart.title_style.as_ref();
        painter.text(
            title,
            frame.x + frame.width / 2.0,
            frame.y + layout.title_band * 0.72,
            style.and_then(|style| style.size).unwrap_or(TITLE_SIZE),
            style.and_then(|style| style.colour).unwrap_or(BLACK),
            style.and_then(|style| style.bold).unwrap_or(true),
            Align::Center,
            None,
        );
    }
    draw_legend(&mut painter, chart, &layout, &entries);

    let mut infos = Vec::new();
    for plot in &chart.plots {
        infos.push(plot_info(chart, plot, layout.plot));
    }
    let mut grid_drawn = BTreeSet::new();
    for info in &infos {
        draw_gridlines(&mut painter, chart, info, &mut grid_drawn);
    }
    let mut pending = Vec::new();
    for info in &infos {
        draw_plot_data(&mut painter, chart, info, &mut pending);
    }
    let mut axes_drawn = BTreeSet::new();
    for info in &infos {
        draw_axes(&mut painter, chart, info, &mut axes_drawn);
    }
    draw_pending_labels(&mut painter, &pending);
    painter.any
}

/// A text alignment for a placed run.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Align {
    Left,
    Center,
    Right,
}

/// A data label waiting to be placed after the plot's marks and axes.
struct PendingLabel {
    text: String,
    x: f64,
    baseline: f64,
    align: Align,
    size: f64,
    colour: Colour,
    bold: bool,
    format: bool,
}

/// The painter: the page, the faces, the notes and the chart's shared geometry.
struct Painter<'a> {
    page: &'a mut Page,
    faces: &'a Faces,
    notes: &'a mut Notes,
    space: FillSpace,
    palette: &'a [Ink],
    texts_left: usize,
    texts_max: usize,
    any: bool,
}

impl Painter<'_> {
    /// The ink of the series at `index` in the default palette.
    fn series_ink(&self, index: usize) -> Ink {
        if self.palette.is_empty() {
            return Ink::opaque(BLACK);
        }
        self.palette[index % self.palette.len()]
    }

    /// The ink a series' markers draw with: its marker's own paint, then the series' own.
    fn marker_ink(&self, series: &Series, index: usize) -> Ink {
        if let Some(marker) = &series.marker {
            if let Some(Fill::Solid(ink)) = &marker.fill {
                return *ink;
            }
            if let Some(stroke) = &marker.stroke {
                return stroke.ink;
            }
        }
        if let Some(Fill::Solid(ink)) = &series.fill {
            return *ink;
        }
        if let Some(stroke) = &series.stroke {
            return stroke.ink;
        }
        self.series_ink(index)
    }

    /// Push a shape made of `paths`, ignoring empty ones.
    fn push_shape(&mut self, paths: Vec<ShapePath>) -> bool {
        let paths: Vec<ShapePath> = paths
            .into_iter()
            .filter_map(|mut path| {
                for segment in &mut path.segments {
                    segment.map(|x, y| (held(x), held(y)));
                }
                ((!matches!(path.fill, Fill::None) || path.stroke.is_some())
                    && !path.segments.is_empty())
                .then_some(path)
            })
            .collect();
        if paths.is_empty() {
            return false;
        }
        let pushed = self.page.push(Item::Shape(Shape {
            paths,
            effects: Vec::new(),
        }));
        self.any |= pushed;
        pushed
    }

    /// Push one filled and/or stroked rectangle.
    fn push_rect(&mut self, rect: Frame, fill: Fill, stroke: Option<Stroke>) -> bool {
        if matches!(fill, Fill::None) && stroke.is_none() {
            return false;
        }
        let space = self.space;
        self.push_shape(vec![rect_path(rect, fill, stroke, space)])
    }

    /// Push one text run, shaping it first when it is aligned or rotated.
    #[expect(
        clippy::too_many_arguments,
        reason = "a run's text, place, size, weight, alignment and rotation are all its own"
    )]
    fn text(
        &mut self,
        value: &str,
        x: f64,
        baseline: f64,
        size: f64,
        colour: Colour,
        bold: bool,
        align: Align,
        rotate: Option<f64>,
    ) -> bool {
        if value.is_empty() {
            return false;
        }
        let x = held(x);
        let baseline = held(baseline);
        if self.texts_left == 0 {
            self.notes.feature(super::feature_max(
                &vocabulary().render.chart_features.labels,
                self.texts_max,
            ));
            return false;
        }
        if self.page.full() {
            self.page.count_dropped(1);
            return false;
        }
        let mut text = Text {
            text: value.to_string(),
            geometry: TextGeometry {
                x_pt: x,
                baseline_pt: baseline,
                size_pt: size,
                transform: None,
            },
            style: TextStyle {
                bold,
                italic: false,
                colour,
                spaced: false,
                named: Named::default(),
                direction: Direction::Ltr,
                kerning: false,
                ligatures: false,
                letter_spacing_pt: 0.0,
            },
            shape: None,
            reported: None,
            clip_x: None,
            word: None,
            symbols: Vec::new(),
            quiet: false,
            missing: false,
            events: Vec::new(),
        };
        if rotate.is_some() || align != Align::Left {
            self.page.shape_text(self.faces, &mut text);
            let width = text.width();
            match align {
                Align::Center => text.geometry.x_pt -= width / 2.0,
                Align::Right => text.geometry.x_pt -= width,
                Align::Left => {}
            }
            if let Some(degrees) = rotate {
                let centre_x = text.geometry.x_pt + width / 2.0;
                let centre_y = text.geometry.baseline_pt - size * 0.35;
                text.geometry.transform = Some(Transform {
                    rotation_deg: degrees,
                    flip_h: false,
                    flip_v: false,
                    centre_x,
                    centre_y,
                    offset_x_pt: 0.0,
                    offset_y_pt: 0.0,
                });
            }
        }
        let before = self.page.items.len();
        self.page.push_text(self.faces, text);
        if self.page.items.len() > before {
            self.texts_left -= 1;
            self.any = true;
            true
        } else {
            false
        }
    }
}

/// A rectangle path, closed back to its start.
fn rect_path(rect: Frame, fill: Fill, stroke: Option<Stroke>, space: FillSpace) -> ShapePath {
    let left = rect.x;
    let top = rect.y;
    let right = rect.x + rect.width;
    let bottom = rect.y + rect.height;
    ShapePath {
        segments: vec![
            PathSegment::Move(left, top),
            PathSegment::Line(right, top),
            PathSegment::Line(right, bottom),
            PathSegment::Line(left, bottom),
            PathSegment::Line(left, top),
        ],
        fill,
        stroke,
        space,
    }
}

/// A line segment between two points.
fn line_path(from: (f64, f64), to: (f64, f64), stroke: Stroke, space: FillSpace) -> ShapePath {
    ShapePath {
        segments: vec![
            PathSegment::Move(from.0, from.1),
            PathSegment::Line(to.0, to.1),
        ],
        fill: Fill::None,
        stroke: Some(stroke),
        space,
    }
}

/// A marker's path at `(x, y)`.
fn marker_path(x: f64, y: f64, marker: &Marker, ink: Ink, space: FillSpace) -> Option<ShapePath> {
    let radius = marker.size.max(1.0) / 2.0;
    let fill = marker
        .fill
        .clone()
        .unwrap_or(Fill::Solid(Ink::opaque(ink.colour)));
    let stroke = marker
        .stroke
        .clone()
        .or_else(|| Some(Stroke::solid(Ink::opaque(ink.colour), 0.75)));
    let segments = match marker.symbol {
        MarkerSymbol::None => return None,
        MarkerSymbol::Circle | MarkerSymbol::Dot => {
            let r = if matches!(marker.symbol, MarkerSymbol::Dot) {
                radius * 0.5
            } else {
                radius
            };
            circle_segments(x, y, r)
        }
        MarkerSymbol::Square => vec![
            PathSegment::Move(x - radius, y - radius),
            PathSegment::Line(x + radius, y - radius),
            PathSegment::Line(x + radius, y + radius),
            PathSegment::Line(x - radius, y + radius),
            PathSegment::Line(x - radius, y - radius),
        ],
        MarkerSymbol::Diamond => vec![
            PathSegment::Move(x, y - radius),
            PathSegment::Line(x + radius, y),
            PathSegment::Line(x, y + radius),
            PathSegment::Line(x - radius, y),
            PathSegment::Line(x, y - radius),
        ],
        MarkerSymbol::Triangle => vec![
            PathSegment::Move(x, y - radius),
            PathSegment::Line(x + radius, y + radius),
            PathSegment::Line(x - radius, y + radius),
            PathSegment::Line(x, y - radius),
        ],
        MarkerSymbol::Star => {
            let mut segments = Vec::new();
            for step in 0..10 {
                let angle =
                    -std::f64::consts::FRAC_PI_2 + as_f64(step) * std::f64::consts::PI / 5.0;
                let r = if step % 2 == 0 { radius } else { radius * 0.4 };
                let px = x + r * angle.cos();
                let py = y + r * angle.sin();
                if step == 0 {
                    segments.push(PathSegment::Move(px, py));
                } else {
                    segments.push(PathSegment::Line(px, py));
                }
            }
            segments.push(PathSegment::Move(x, y - radius));
            segments
        }
        MarkerSymbol::X => vec![
            PathSegment::Move(x - radius, y - radius),
            PathSegment::Line(x + radius, y + radius),
            PathSegment::Move(x + radius, y - radius),
            PathSegment::Line(x - radius, y + radius),
        ],
        MarkerSymbol::Plus => vec![
            PathSegment::Move(x - radius, y),
            PathSegment::Line(x + radius, y),
            PathSegment::Move(x, y - radius),
            PathSegment::Line(x, y + radius),
        ],
        MarkerSymbol::Dash => vec![
            PathSegment::Move(x - radius, y),
            PathSegment::Line(x + radius, y),
        ],
    };
    let fill = if matches!(
        marker.symbol,
        MarkerSymbol::X | MarkerSymbol::Plus | MarkerSymbol::Dash
    ) {
        Fill::None
    } else {
        fill
    };
    Some(ShapePath {
        segments,
        fill,
        stroke,
        space,
    })
}

/// A circle as four cubic Bézier curves.
fn circle_segments(cx: f64, cy: f64, r: f64) -> Vec<PathSegment> {
    let k = 0.552_284_749_8 * r;
    vec![
        PathSegment::Move(cx + r, cy),
        PathSegment::Curve(cx + r, cy + k, cx + k, cy + r, cx, cy + r),
        PathSegment::Curve(cx - k, cy + r, cx - r, cy + k, cx - r, cy),
        PathSegment::Curve(cx - r, cy - k, cx - k, cy - r, cx, cy - r),
        PathSegment::Curve(cx + k, cy - r, cx + r, cy - k, cx + r, cy),
    ]
}

/// Append a circular arc to `segments` as cubic Béziers.
fn arc_into(segments: &mut Vec<PathSegment>, cx: f64, cy: f64, r: f64, start: f64, end: f64) {
    let total = end - start;
    #[expect(
        clippy::cast_possible_truncation,
        clippy::cast_sign_loss,
        reason = "a sector's sweep is at most a full turn and its step count is a small positive integer"
    )]
    let steps = ((total.abs() / std::f64::consts::FRAC_PI_2).ceil() as usize).max(1);
    let step = total / as_f64(steps);
    let mut from = start;
    for _ in 0..steps {
        let to = from + step;
        let k = (4.0 / 3.0) * ((to - from) / 4.0).tan() * r;
        let (sx, sy) = (cx + r * from.cos(), cy + r * from.sin());
        let (ex, ey) = (cx + r * to.cos(), cy + r * to.sin());
        let control_1 = (sx - k * from.sin(), sy + k * from.cos());
        let control_2 = (ex + k * to.sin(), ey - k * to.cos());
        segments.push(PathSegment::Curve(
            control_1.0,
            control_1.1,
            control_2.0,
            control_2.1,
            ex,
            ey,
        ));
        from = to;
    }
}

/// A usize as a point coordinate.
#[expect(
    clippy::cast_precision_loss,
    reason = "a chart's indices are bounded well below the precision of an f64"
)]
fn as_f64(value: usize) -> f64 {
    value as f64
}

/// The chart's layout: the plot rectangle, the title band and the reserved legend frame.
struct Layout {
    plot: Frame,
    title_band: f64,
    legend: Option<Frame>,
}

/// One legend entry: its name and swatch ink.
struct LegendEntry {
    name: String,
    ink: Ink,
}

/// The palette ink at `index`.
fn palette_ink(chart: &Chart, index: usize) -> Ink {
    if chart.palette.is_empty() {
        return Ink::opaque(BLACK);
    }
    chart.palette[index % chart.palette.len()]
}

/// A series' stated colour: its fill, its line, or the palette's.
fn series_ink(chart: &Chart, series: &Series, index: usize) -> Ink {
    if let Some(Fill::Solid(ink)) = &series.fill {
        return *ink;
    }
    if let Some(stroke) = &series.stroke {
        return stroke.ink;
    }
    palette_ink(chart, index)
}

/// One pie slice's swatch ink.
fn pie_slice_ink(chart: &Chart, plot: &Plot, series: &Series, index: usize) -> Ink {
    if let Some(style) = series.points.get(&index)
        && let Some(Fill::Solid(ink)) = &style.fill
    {
        return *ink;
    }
    if plot.vary_colors {
        return palette_ink(chart, index);
    }
    series_ink(chart, series, 0)
}

/// Collect the legend entries from every plot's series, or a pie plot's categories.
fn legend_entries(chart: &Chart) -> Vec<LegendEntry> {
    let mut entries = Vec::new();
    let mut index = 0_usize;
    for plot in &chart.plots {
        if matches!(
            plot.kind,
            PlotKind::Pie | PlotKind::Doughnut | PlotKind::OfPie(_)
        ) {
            let Some(series) = plot.series.first() else {
                continue;
            };
            for slice in 0..category_count(plot) {
                let name = series
                    .categories
                    .get(slice)
                    .cloned()
                    .flatten()
                    .filter(|name| !name.is_empty())
                    .unwrap_or_else(|| super::format_number(as_f64(slice + 1)));
                let ink = pie_slice_ink(chart, plot, series, slice);
                entries.push(LegendEntry { name, ink });
            }
            continue;
        }
        for series in &plot.series {
            let name = series
                .name
                .clone()
                .filter(|name| !name.is_empty())
                .unwrap_or_else(|| {
                    vocabulary().marks.format(
                        "render_chart_series_name",
                        &[("number", &(index + 1).to_string())],
                    )
                });
            entries.push(LegendEntry {
                name,
                ink: series_ink(chart, series, index),
            });
            index += 1;
        }
    }
    entries
}

/// Lay the chart's bands, legend frame and axis margins out inside `frame`.
#[expect(
    clippy::too_many_lines,
    reason = "the title, legend frame and axis margins lay out together"
)]
fn layout(chart: &Chart, frame: Frame, legend_entries: usize) -> Layout {
    let mut x = frame.x;
    let mut y = frame.y;
    let mut width = frame.width.max(1.0);
    let mut height = frame.height.max(1.0);
    let title_band = if chart.title.is_some() {
        20.0_f64.min(height * 0.25)
    } else {
        0.0
    };
    y += title_band;
    height -= title_band;
    let mut legend_frame = None;
    if let Some(legend) = &chart.legend
        && legend_entries > 0
        && !legend.overlay
        && legend.pos != super::read::LegendPos::TopRight
    {
        match legend.pos {
            super::read::LegendPos::Right | super::read::LegendPos::Left => {
                let band = (width * 0.28).clamp(0.0, 120.0).min(width * 0.4);
                if legend.pos == super::read::LegendPos::Right {
                    legend_frame = Some(Frame {
                        x: x + width - band,
                        y,
                        width: band,
                        height,
                    });
                    width -= band;
                } else {
                    legend_frame = Some(Frame {
                        x,
                        y,
                        width: band,
                        height,
                    });
                    x += band;
                    width -= band;
                }
            }
            super::read::LegendPos::Top | super::read::LegendPos::Bottom => {
                let band = (as_f64(legend_entries) * 12.0 + 6.0).min(height * 0.35);
                if legend.pos == super::read::LegendPos::Top {
                    legend_frame = Some(Frame {
                        x,
                        y,
                        width,
                        height: band,
                    });
                    y += band;
                    height -= band;
                } else {
                    legend_frame = Some(Frame {
                        x,
                        y: y + height - band,
                        width,
                        height: band,
                    });
                    height -= band;
                }
            }
            super::read::LegendPos::TopRight => {}
        }
    }
    let mut left: f64 = 6.0;
    let mut right: f64 = 6.0;
    let mut top: f64 = 6.0;
    let mut bottom: f64 = 6.0;
    for axis in &chart.axes {
        if axis.hidden {
            continue;
        }
        let side = axis.pos.unwrap_or(match axis.kind {
            AxisKind::Value => AxisPos::Left,
            _ => AxisPos::Bottom,
        });
        let title_extra = if axis.title.is_some() { 12.0 } else { 0.0 };
        match side {
            AxisPos::Left => left = left.max(36.0 + title_extra),
            AxisPos::Right => right = right.max(36.0 + title_extra),
            AxisPos::Bottom => bottom = bottom.max(24.0 + title_extra),
            AxisPos::Top => top = top.max(18.0 + title_extra),
        }
    }
    left = left.min(width * 0.35);
    right = right.min(width * 0.35);
    top = top.min(height * 0.3);
    bottom = bottom.min(height * 0.35);
    x += left;
    width -= left + right;
    y += top;
    height -= top + bottom;
    Layout {
        plot: Frame {
            x,
            y,
            width: width.max(1.0),
            height: height.max(1.0),
        },
        title_band,
        legend: legend_frame,
    }
}

/// Draw the legend in its stated position.
fn draw_legend(painter: &mut Painter<'_>, chart: &Chart, layout: &Layout, entries: &[LegendEntry]) {
    let Some(legend) = &chart.legend else {
        return;
    };
    if entries.is_empty() {
        return;
    }
    let plot = layout.plot;
    let overlay = legend.overlay || legend.pos == super::read::LegendPos::TopRight;
    let (x, y, width, height) = if overlay {
        match legend.pos {
            super::read::LegendPos::Right | super::read::LegendPos::TopRight => (
                plot.x + plot.width - 100.0,
                plot.y + 4.0,
                100.0,
                plot.height - 8.0,
            ),
            super::read::LegendPos::Left => (plot.x + 4.0, plot.y + 4.0, 100.0, plot.height - 8.0),
            super::read::LegendPos::Top => (plot.x + 4.0, plot.y + 4.0, plot.width - 8.0, 16.0),
            super::read::LegendPos::Bottom => (
                plot.x + 4.0,
                plot.y + plot.height - 16.0,
                plot.width - 8.0,
                16.0,
            ),
        }
    } else {
        let Some(frame) = layout.legend else {
            return;
        };
        (frame.x, frame.y, frame.width, frame.height)
    };
    if width <= 0.0 || height <= 0.0 {
        return;
    }
    let horizontal = matches!(
        legend.pos,
        super::read::LegendPos::Top | super::read::LegendPos::Bottom
    ) && !overlay;
    let style = legend.style.as_ref();
    let size = style.and_then(|style| style.size).unwrap_or(LABEL_SIZE);
    let colour = style.and_then(|style| style.colour).unwrap_or(BLACK);
    let bold = style.and_then(|style| style.bold).unwrap_or(false);
    let swatch = 8.0;
    let row = 12.0;
    let mut cursor_x = x + 4.0;
    let mut cursor_y = y + row;
    for entry in entries {
        if horizontal {
            let advance = as_f64(entry.name.chars().count()) * 4.5 + swatch + 10.0;
            if cursor_x + advance > x + width {
                break;
            }
            painter.push_rect(
                Frame {
                    x: cursor_x,
                    y: cursor_y - swatch + 1.0,
                    width: swatch,
                    height: swatch,
                },
                Fill::Solid(entry.ink),
                None,
            );
            painter.text(
                &entry.name,
                cursor_x + swatch + 3.0,
                cursor_y,
                size,
                colour,
                bold,
                Align::Left,
                None,
            );
            cursor_x += advance;
        } else {
            if cursor_y > y + height + 4.0 {
                break;
            }
            painter.push_rect(
                Frame {
                    x: cursor_x,
                    y: cursor_y - swatch + 1.0,
                    width: swatch,
                    height: swatch,
                },
                Fill::Solid(entry.ink),
                None,
            );
            painter.text(
                &entry.name,
                cursor_x + swatch + 3.0,
                cursor_y,
                size,
                colour,
                bold,
                Align::Left,
                None,
            );
            cursor_y += row;
        }
    }
}

/// One plot's resolved geometry and scales.
struct PlotInfo<'a> {
    plot: &'a Plot,
    rect: Frame,
    cat_axis: Option<usize>,
    val_axis: Option<usize>,
    cat_reversed: bool,
    scale: Scale,
    x_scale: Option<Scale>,
    categories: Vec<String>,
}

/// A value axis' scale.
struct Scale {
    min: f64,
    max: f64,
    log_base: Option<f64>,
    reversed: bool,
    step: f64,
}

impl Scale {
    /// Build a scale from an axis' stated range and the data's own range.
    fn from_axis(
        axis: Option<&Axis>,
        data_min: f64,
        data_max: f64,
        include_zero: bool,
        percent: bool,
    ) -> Self {
        let log_base = axis
            .and_then(|axis| axis.log_base)
            .filter(|base| *base > 1.0);
        let reversed = axis.is_some_and(|axis| axis.reversed);
        let (mut min, mut max) = if percent {
            (0.0, 100.0)
        } else {
            let mut low = data_min;
            let mut high = data_max;
            if !low.is_finite() || !high.is_finite() {
                low = 0.0;
                high = 1.0;
            }
            if include_zero {
                low = low.min(0.0);
                high = high.max(0.0);
            }
            if (high - low).abs() < 1e-9 {
                let pad = if high.abs() < 1e-9 {
                    1.0
                } else {
                    high.abs() * 0.1
                };
                low -= pad;
                high += pad;
                if include_zero {
                    low = low.min(0.0);
                    high = high.max(0.0);
                }
            }
            let (low, high, _) = nice_bounds(low, high, 5);
            (low, high)
        };
        if let Some(stated) = axis.and_then(|axis| axis.min) {
            min = stated;
        }
        if let Some(stated) = axis.and_then(|axis| axis.max) {
            max = stated;
        }
        if (max - min).abs() < 1e-12 {
            max = min + 1.0;
        }
        let step = if percent {
            20.0
        } else {
            nice_step((max - min) / 5.0)
        };
        Self {
            min,
            max,
            log_base,
            reversed,
            step,
        }
    }

    /// A value's fraction of the axis range, `0.0` at the minimum and `1.0` at the maximum.
    fn fraction(&self, value: f64) -> f64 {
        let (value, min, max) = match self.log_base {
            Some(base) if self.min > 0.0 && self.max > 0.0 => {
                let convert = |v: f64| v.max(f64::MIN_POSITIVE).ln() / base.ln();
                (convert(value), convert(self.min), convert(self.max))
            }
            _ => (value, self.min, self.max),
        };
        let fraction = if (max - min).abs() < 1e-12 {
            0.5
        } else {
            (value - min) / (max - min)
        };
        let fraction = fraction.clamp(0.0, 1.0);
        if self.reversed {
            1.0 - fraction
        } else {
            fraction
        }
    }

    /// The major tick values of the axis.
    fn ticks(&self, major_unit: Option<f64>) -> Vec<f64> {
        if let Some(base) = self.log_base
            && self.min > 0.0
            && self.max > 0.0
        {
            let low = self.min.ln() / base.ln();
            let high = self.max.ln() / base.ln();
            let mut ticks = Vec::new();
            let mut exponent = low.floor();
            while exponent <= high.ceil() + 1e-9 && ticks.len() < 20 {
                let value = base.powf(exponent);
                if value >= self.min * 0.999 && value <= self.max * 1.001 {
                    ticks.push(value);
                }
                exponent += 1.0;
            }
            if ticks.len() >= 2 {
                return ticks;
            }
        }
        let step = major_unit.filter(|unit| *unit > 0.0).unwrap_or(self.step);
        if step <= 0.0 || !step.is_finite() {
            return vec![self.min, self.max];
        }
        let start = (self.min / step).ceil() * step;
        let mut ticks = Vec::new();
        let mut value = start;
        let mut count = 0;
        while value <= self.max + step * 1e-6 && count < 100 {
            if value >= self.min - step * 1e-6 {
                ticks.push(if value.abs() < step * 1e-9 {
                    0.0
                } else {
                    value
                });
            }
            value += step;
            count += 1;
        }
        if ticks.len() < 2 {
            vec![self.min, self.max]
        } else {
            ticks
        }
    }
}

/// A nice step near `raw`: one, two or five times a power of ten.
fn nice_step(raw: f64) -> f64 {
    if !raw.is_finite() || raw <= 0.0 {
        return 1.0;
    }
    let exponent = raw.log10().floor();
    let base = 10.0_f64.powf(exponent);
    let factor = raw / base;
    let nice = if factor <= 1.0 {
        1.0
    } else if factor <= 2.0 {
        2.0
    } else if factor <= 5.0 {
        5.0
    } else {
        10.0
    };
    nice * base
}

/// Nice bounds covering `min`..`max` with roughly `target` intervals.
fn nice_bounds(min: f64, max: f64, target: usize) -> (f64, f64, f64) {
    let raw = (max - min) / as_f64(target.max(1));
    let step = nice_step(raw);
    let low = (min / step).floor() * step;
    let high = (max / step).ceil() * step;
    (low, high, step)
}

/// The values a series draws: its `c:val` or its `c:yVal`.
fn series_values(series: &Series) -> &[Option<f64>] {
    if series.y_values.is_empty() {
        &series.values
    } else {
        &series.y_values
    }
}

/// The number of categories a plot lays out.
fn category_count(plot: &Plot) -> usize {
    plot.series
        .iter()
        .map(|series| {
            series
                .categories
                .len()
                .max(series.values.len())
                .max(series.x_values.len())
                .max(series.y_values.len())
        })
        .max()
        .unwrap_or(0)
}

/// Resolve a plot's axes by its stated ids or by the plot area's kinds.
fn resolve_axes(chart: &Chart, plot: &Plot) -> (Option<usize>, Option<usize>) {
    let scatter = matches!(plot.kind, PlotKind::Scatter | PlotKind::Bubble);
    if scatter {
        let mut x = None;
        let mut y = None;
        for id in &plot.axis_ids {
            if let Some((index, axis)) = chart
                .axes
                .iter()
                .enumerate()
                .find(|(_, axis)| axis.id == *id)
            {
                match axis.pos {
                    Some(AxisPos::Left | AxisPos::Right) if y.is_none() => y = Some(index),
                    _ if x.is_none() => x = Some(index),
                    _ if y.is_none() => y = Some(index),
                    _ => {}
                }
            }
        }
        if x.is_none() {
            x = chart
                .axes
                .iter()
                .position(|axis| matches!(axis.pos, Some(AxisPos::Bottom | AxisPos::Top)));
        }
        if y.is_none() {
            y = chart
                .axes
                .iter()
                .position(|axis| matches!(axis.pos, Some(AxisPos::Left | AxisPos::Right)));
        }
        if x.is_none() {
            x = chart
                .axes
                .iter()
                .position(|axis| axis.kind == AxisKind::Value);
        }
        if y.is_none() {
            y = chart
                .axes
                .iter()
                .enumerate()
                .position(|(index, axis)| axis.kind == AxisKind::Value && Some(index) != x);
        }
        return (x, y);
    }
    let mut cat = None;
    let mut val = None;
    for id in &plot.axis_ids {
        if let Some((index, axis)) = chart
            .axes
            .iter()
            .enumerate()
            .find(|(_, axis)| axis.id == *id)
        {
            if axis.kind == AxisKind::Value {
                if val.is_none() {
                    val = Some(index);
                }
            } else if cat.is_none() {
                cat = Some(index);
            }
        }
    }
    if cat.is_none() {
        cat = chart
            .axes
            .iter()
            .position(|axis| axis.kind != AxisKind::Value);
    }
    if val.is_none() {
        val = chart
            .axes
            .iter()
            .position(|axis| axis.kind == AxisKind::Value);
    }
    (cat, val)
}

/// Build a plot's layout and scales.
fn plot_info<'a>(chart: &'a Chart, plot: &'a Plot, rect: Frame) -> PlotInfo<'a> {
    let (cat_axis, val_axis) = resolve_axes(chart, plot);
    let cat_reversed = cat_axis.is_some_and(|index| chart.axes[index].reversed);
    let count = category_count(plot);
    let categories: Vec<String> = (0..count)
        .map(|index| {
            plot.series
                .iter()
                .find_map(|series| series.categories.get(index).cloned().flatten())
                .filter(|label| !label.is_empty())
                .unwrap_or_else(|| super::format_number(as_f64(index + 1)))
        })
        .collect();
    let scatter = matches!(plot.kind, PlotKind::Scatter | PlotKind::Bubble);
    if scatter {
        let (mut x_min, mut x_max) = (f64::INFINITY, f64::NEG_INFINITY);
        let (mut y_min, mut y_max) = (f64::INFINITY, f64::NEG_INFINITY);
        for series in &plot.series {
            let xs = &series.x_values;
            let ys = series_values(series);
            let count = xs.len().max(ys.len());
            for index in 0..count {
                let x = xs.get(index).copied().flatten().unwrap_or(as_f64(index));
                if let Some(y) = ys.get(index).copied().flatten() {
                    x_min = x_min.min(x);
                    x_max = x_max.max(x);
                    y_min = y_min.min(y);
                    y_max = y_max.max(y);
                }
            }
        }
        let x_scale = Scale::from_axis(
            cat_axis.map(|index| &chart.axes[index]),
            x_min,
            x_max,
            false,
            false,
        );
        let y_scale = Scale::from_axis(
            val_axis.map(|index| &chart.axes[index]),
            y_min,
            y_max,
            false,
            false,
        );
        return PlotInfo {
            plot,
            rect,
            cat_axis,
            val_axis,
            cat_reversed,
            scale: y_scale,
            x_scale: Some(x_scale),
            categories,
        };
    }
    let grouping = match plot.kind {
        PlotKind::Bar { grouping, .. }
        | PlotKind::Line { grouping }
        | PlotKind::Area { grouping } => grouping,
        _ => Grouping::Clustered,
    };
    let percent = grouping == Grouping::PercentStacked;
    let include_zero = matches!(
        plot.kind,
        PlotKind::Bar { .. } | PlotKind::Area { .. } | PlotKind::Radar
    ) || grouping != Grouping::Clustered;
    let (data_min, data_max) = value_range(plot, grouping);
    let scale = Scale::from_axis(
        val_axis.map(|index| &chart.axes[index]),
        data_min,
        data_max,
        include_zero,
        percent,
    );
    PlotInfo {
        plot,
        rect,
        cat_axis,
        val_axis,
        cat_reversed,
        scale,
        x_scale: None,
        categories,
    }
}

/// The data range a plot's value axis covers.
fn value_range(plot: &Plot, grouping: Grouping) -> (f64, f64) {
    let mut min = f64::INFINITY;
    let mut max = f64::NEG_INFINITY;
    if matches!(grouping, Grouping::Stacked | Grouping::PercentStacked) {
        let count = category_count(plot);
        for index in 0..count {
            let mut positive = 0.0;
            let mut negative = 0.0;
            for series in &plot.series {
                if let Some(value) = series_values(series).get(index).copied().flatten() {
                    if value >= 0.0 {
                        positive += value;
                    } else {
                        negative += value;
                    }
                }
            }
            if positive.is_finite() {
                max = max.max(positive);
            }
            if negative.is_finite() {
                min = min.min(negative);
            }
        }
    } else {
        for series in &plot.series {
            for value in series_values(series).iter().flatten() {
                min = min.min(*value);
                max = max.max(*value);
            }
        }
    }
    if !min.is_finite() || !max.is_finite() {
        return (0.0, 1.0);
    }
    (min, max)
}

/// Whether a plot's value axis is horizontal.
fn value_horizontal(plot: &Plot) -> bool {
    matches!(
        plot.kind,
        PlotKind::Bar {
            horizontal: true,
            ..
        }
    )
}

/// The side a value axis stands on.
fn value_side(plot: &Plot, axis: &Axis) -> AxisPos {
    axis.pos.unwrap_or(if value_horizontal(plot) {
        AxisPos::Bottom
    } else {
        AxisPos::Left
    })
}

/// The side a category axis stands on.
fn category_side(plot: &Plot, axis: &Axis) -> AxisPos {
    axis.pos.unwrap_or(if value_horizontal(plot) {
        AxisPos::Left
    } else {
        AxisPos::Bottom
    })
}

/// Where category `index` of `count` stands along a category axis: first at the left for a
/// horizontal axis and at the bottom for a vertical one, reversed by `a:orientation maxMin`.
fn category_position(
    rect: Frame,
    index: usize,
    count: usize,
    vertical: bool,
    reversed: bool,
) -> f64 {
    let fraction = (as_f64(index) + 0.5) / as_f64(count.max(1));
    let fraction = if reversed { 1.0 - fraction } else { fraction };
    if vertical {
        rect.y + (1.0 - fraction) * rect.height
    } else {
        rect.x + fraction * rect.width
    }
}

/// Draw an axis' gridlines.
fn draw_gridlines(
    painter: &mut Painter<'_>,
    chart: &Chart,
    info: &PlotInfo<'_>,
    drawn: &mut BTreeSet<usize>,
) {
    if matches!(
        info.plot.kind,
        PlotKind::Pie | PlotKind::Doughnut | PlotKind::OfPie(_) | PlotKind::Radar
    ) {
        return;
    }
    let scatter = matches!(info.plot.kind, PlotKind::Scatter | PlotKind::Bubble);
    if scatter {
        if let (Some(index), Some(x_scale)) = (info.cat_axis, info.x_scale.as_ref())
            && drawn.insert(index)
        {
            let axis = &chart.axes[index];
            if !axis.hidden {
                let side = axis.pos.unwrap_or(AxisPos::Bottom);
                draw_axis_grid(painter, axis, info.rect, x_scale, side);
            }
        }
        if let Some(index) = info.val_axis
            && drawn.insert(index)
        {
            let axis = &chart.axes[index];
            if !axis.hidden {
                let side = axis.pos.unwrap_or(AxisPos::Left);
                draw_axis_grid(painter, axis, info.rect, &info.scale, side);
            }
        }
        return;
    }
    if let Some(index) = info.val_axis
        && drawn.insert(index)
    {
        let axis = &chart.axes[index];
        if !axis.hidden {
            let side = value_side(info.plot, axis);
            draw_axis_grid(painter, axis, info.rect, &info.scale, side);
        }
    }
}

/// Draw one value axis' gridlines.
fn draw_axis_grid(
    painter: &mut Painter<'_>,
    axis: &Axis,
    rect: Frame,
    scale: &Scale,
    side: AxisPos,
) {
    let vertical = matches!(side, AxisPos::Left | AxisPos::Right);
    if let Some(stroke) = &axis.major_grid {
        for tick in scale.ticks(axis.major_unit) {
            let path = if vertical {
                let y = rect.y + rect.height - scale.fraction(tick) * rect.height;
                line_path(
                    (rect.x, y),
                    (rect.x + rect.width, y),
                    stroke.clone(),
                    painter.space,
                )
            } else {
                let x = rect.x + scale.fraction(tick) * rect.width;
                line_path(
                    (x, rect.y),
                    (x, rect.y + rect.height),
                    stroke.clone(),
                    painter.space,
                )
            };
            painter.push_shape(vec![path]);
        }
    }
    if let Some(stroke) = &axis.minor_grid {
        let step = axis
            .major_unit
            .filter(|unit| *unit > 0.0)
            .unwrap_or(scale.step)
            / 2.0;
        let mut tick = scale.min;
        let mut count = 0;
        while tick <= scale.max + step * 1e-6 && count < 200 {
            let path = if vertical {
                let y = rect.y + rect.height - scale.fraction(tick) * rect.height;
                line_path(
                    (rect.x, y),
                    (rect.x + rect.width, y),
                    stroke.clone(),
                    painter.space,
                )
            } else {
                let x = rect.x + scale.fraction(tick) * rect.width;
                line_path(
                    (x, rect.y),
                    (x, rect.y + rect.height),
                    stroke.clone(),
                    painter.space,
                )
            };
            painter.push_shape(vec![path]);
            tick += step;
            count += 1;
        }
    }
}

/// Draw every plot's marks and collect its pending labels.
fn draw_plot_data(
    painter: &mut Painter<'_>,
    chart: &Chart,
    info: &PlotInfo<'_>,
    pending: &mut Vec<PendingLabel>,
) {
    match info.plot.kind {
        PlotKind::Bar { grouping, .. } => draw_bars(painter, info, grouping, pending),
        PlotKind::Line { grouping } => draw_lines(painter, info, grouping, pending, false),
        PlotKind::Area { grouping } => draw_lines(painter, info, grouping, pending, true),
        PlotKind::Pie => draw_pie(painter, info, pending, false),
        PlotKind::Doughnut => draw_pie(painter, info, pending, true),
        PlotKind::OfPie(kind) => {
            let features = &vocabulary().render.chart_features;
            let feature = match kind {
                OfPieKind::Pie => features.pie_of_pie.clone(),
                OfPieKind::Bar => features.bar_of_pie.clone(),
            };
            painter.notes.feature(feature);
            draw_pie(painter, info, pending, false);
        }
        PlotKind::Scatter => draw_scatter(painter, info, pending, false),
        PlotKind::Bubble => draw_scatter(painter, info, pending, true),
        PlotKind::Radar => draw_radar(painter, chart, info, pending),
        PlotKind::Stock | PlotKind::Surface => {
            draw_lines(painter, info, Grouping::Clustered, pending, false);
        }
    }
}

/// The fill a series draws with.
fn series_fill(painter: &Painter<'_>, series: &Series, index: usize) -> Fill {
    match &series.fill {
        Some(fill) => fill.clone(),
        None => Fill::Solid(painter.series_ink(index)),
    }
}

/// A point's fill, honouring a per-point override.
fn point_fill(painter: &Painter<'_>, series: &Series, index: usize, point: usize) -> Fill {
    if let Some(style) = series.points.get(&point)
        && let Some(fill) = &style.fill
    {
        return fill.clone();
    }
    series_fill(painter, series, index)
}

/// A point's stroke, honouring a per-point override.
fn point_stroke(series: &Series, point: usize) -> Option<Stroke> {
    if let Some(style) = series.points.get(&point)
        && style.stroke.is_some()
    {
        return style.stroke.clone();
    }
    series.stroke.clone()
}

/// The stroke a line series draws with.
fn line_stroke(painter: &Painter<'_>, series: &Series, index: usize) -> Stroke {
    if let Some(stroke) = &series.stroke {
        return stroke.clone();
    }
    let ink = match &series.fill {
        Some(Fill::Solid(ink)) => *ink,
        _ => painter.series_ink(index),
    };
    Stroke::solid(ink, 2.0)
}

/// The running totals and accumulators a stacked bar, line or area plot needs.
struct Stacking {
    totals: Vec<f64>,
    positive: Vec<f64>,
    negative: Vec<f64>,
}

impl Stacking {
    /// The totals and empty accumulators for `count` categories.
    fn new(plot: &Plot, count: usize) -> Self {
        let totals = (0..count)
            .map(|index| {
                plot.series
                    .iter()
                    .filter_map(|series| {
                        series_values(series)
                            .get(index)
                            .copied()
                            .flatten()
                            .map(f64::abs)
                    })
                    .sum()
            })
            .collect();
        Self {
            totals,
            positive: vec![0.0; count],
            negative: vec![0.0; count],
        }
    }

    /// The base, top and percent values of `value` at `index`, or `None` when a percent-stacked
    /// category has no total to divide by.
    fn step(
        &mut self,
        index: usize,
        value: f64,
        grouping: Grouping,
    ) -> Option<(f64, f64, Option<f64>)> {
        match grouping {
            Grouping::Clustered => Some((0.0, value, None)),
            Grouping::Stacked => {
                let accumulator = if value >= 0.0 {
                    &mut self.positive[index]
                } else {
                    &mut self.negative[index]
                };
                let base = *accumulator;
                *accumulator += value;
                Some((base, *accumulator, None))
            }
            Grouping::PercentStacked => {
                let total = self.totals[index];
                if total <= 0.0 {
                    return None;
                }
                let fraction = value / total * 100.0;
                let accumulator = if fraction >= 0.0 {
                    &mut self.positive[index]
                } else {
                    &mut self.negative[index]
                };
                let base = *accumulator;
                *accumulator += fraction;
                Some((base, *accumulator, Some(fraction)))
            }
        }
    }
}

/// Draw a bar or column plot.
fn draw_bars(
    painter: &mut Painter<'_>,
    info: &PlotInfo<'_>,
    grouping: Grouping,
    pending: &mut Vec<PendingLabel>,
) {
    let plot = info.plot;
    let rect = info.rect;
    let horizontal = matches!(
        plot.kind,
        PlotKind::Bar {
            horizontal: true,
            ..
        }
    );
    let count = info.categories.len();
    let series_count = plot.series.len();
    if count == 0 || series_count == 0 {
        return;
    }
    let band = if horizontal {
        rect.height / as_f64(count)
    } else {
        rect.width / as_f64(count)
    };
    let gap = (plot.gap_width / 100.0).max(0.0);
    let overlap = (plot.overlap / 100.0).clamp(0.0, 1.0);
    let slot = band / (1.0 + gap);
    let stacked = grouping != Grouping::Clustered;
    let bar_width = if stacked {
        slot
    } else {
        slot / (as_f64(series_count) - as_f64(series_count - 1) * overlap).max(1.0)
    };
    let mut stacking = Stacking::new(plot, count);
    for (series_index, series) in plot.series.iter().enumerate() {
        let values = series_values(series);
        for index in 0..count {
            let Some(value) = values.get(index).copied().flatten() else {
                continue;
            };
            let Some((base_value, top_value, percent)) = stacking.step(index, value, grouping)
            else {
                continue;
            };
            let category_centre =
                category_position(rect, index, count, horizontal, info.cat_reversed);
            let offset = if stacked {
                0.0
            } else {
                (as_f64(series_index) - as_f64(series_count - 1) / 2.0)
                    * bar_width
                    * (1.0 - overlap)
            };
            let centre = category_centre + offset;
            let fill = point_fill(painter, series, series_index, index);
            let stroke = point_stroke(series, index);
            let shape = if horizontal {
                let start = rect.x + info.scale.fraction(base_value) * rect.width;
                let end = rect.x + info.scale.fraction(top_value) * rect.width;
                Frame {
                    x: start.min(end),
                    y: centre - bar_width / 2.0,
                    width: (end - start).abs(),
                    height: bar_width,
                }
            } else {
                let start = rect.y + rect.height - info.scale.fraction(base_value) * rect.height;
                let end = rect.y + rect.height - info.scale.fraction(top_value) * rect.height;
                Frame {
                    x: centre - bar_width / 2.0,
                    y: start.min(end),
                    width: bar_width,
                    height: (end - start).abs(),
                }
            };
            painter.push_rect(shape, fill, stroke);
            if !labels_full(pending, painter.notes)
                && let Some(label) = label_for(
                    series,
                    index,
                    Some(value),
                    info.categories.get(index),
                    percent,
                    &mut *painter.notes,
                )
            {
                let (x, baseline, align) =
                    bar_label_place(shape, value, label.position, horizontal);
                push_label(pending, label, x, baseline, align);
            }
        }
    }
}

/// Draw a line or area plot, including stacked and percent-stacked forms.
fn draw_lines(
    painter: &mut Painter<'_>,
    info: &PlotInfo<'_>,
    grouping: Grouping,
    pending: &mut Vec<PendingLabel>,
    filled: bool,
) {
    let plot = info.plot;
    let rect = info.rect;
    let count = info.categories.len();
    if count == 0 {
        return;
    }
    let mut stacking = Stacking::new(plot, count);
    for (series_index, series) in plot.series.iter().enumerate() {
        let values = series_values(series);
        let mut points: Vec<(f64, f64, f64, f64, f64)> = Vec::new();
        for index in 0..count {
            let Some(value) = values.get(index).copied().flatten() else {
                continue;
            };
            let Some((base_value, top_value, percent)) = stacking.step(index, value, grouping)
            else {
                continue;
            };
            let x = rect.x + (as_f64(index) + 0.5) * rect.width / as_f64(count);
            let top = rect.y + rect.height - info.scale.fraction(top_value) * rect.height;
            let base = rect.y + rect.height - info.scale.fraction(base_value) * rect.height;
            points.push((x, top, base, value, percent.unwrap_or_default()));
            if !labels_full(pending, painter.notes)
                && let Some(label) = label_for(
                    series,
                    index,
                    Some(value),
                    info.categories.get(index),
                    percent,
                    &mut *painter.notes,
                )
            {
                let (lx, baseline, align) = point_label_place(x, top, label.position, 4.0);
                push_label(pending, label, lx, baseline, align);
            }
        }
        if filled {
            if points.len() >= 2 {
                let mut segments = Vec::new();
                segments.push(PathSegment::Move(points[0].0, points[0].2));
                for point in &points {
                    segments.push(PathSegment::Line(point.0, point.1));
                }
                for point in points.iter().rev() {
                    segments.push(PathSegment::Line(point.0, point.2));
                }
                segments.push(PathSegment::Line(points[0].0, points[0].2));
                let fill = series_fill(painter, series, series_index);
                let stroke = series.stroke.clone();
                let space = painter.space;
                painter.push_shape(vec![ShapePath {
                    segments,
                    fill,
                    stroke,
                    space,
                }]);
            }
        } else if points.len() >= 2 {
            let mut segments = Vec::new();
            segments.push(PathSegment::Move(points[0].0, points[0].1));
            for point in &points[1..] {
                segments.push(PathSegment::Line(point.0, point.1));
            }
            let stroke = line_stroke(painter, series, series_index);
            let space = painter.space;
            painter.push_shape(vec![ShapePath {
                segments,
                fill: Fill::None,
                stroke: Some(stroke),
                space,
            }]);
        }
        if let Some(marker) = &series.marker {
            let ink = painter.marker_ink(series, series_index);
            for point in &points {
                if let Some(path) = marker_path(point.0, point.1, marker, ink, painter.space) {
                    painter.push_shape(vec![path]);
                }
            }
        }
    }
}

/// Draw a pie, doughnut or of-pie plot.
fn draw_pie(
    painter: &mut Painter<'_>,
    info: &PlotInfo<'_>,
    pending: &mut Vec<PendingLabel>,
    doughnut: bool,
) {
    let plot = info.plot;
    let Some(series) = plot.series.first() else {
        return;
    };
    let values = series_values(series);
    let total: f64 = values.iter().filter_map(|value| *value).map(f64::abs).sum();
    if total <= 0.0 {
        return;
    }
    let rect = info.rect;
    let cx = rect.x + rect.width / 2.0;
    let cy = rect.y + rect.height / 2.0;
    let radius = (rect.width.min(rect.height) / 2.0) * 0.85;
    if radius <= 0.0 {
        return;
    }
    let inner = if doughnut {
        radius * (plot.hole_size / 100.0).clamp(0.0, 0.95)
    } else {
        0.0
    };
    let mut angle = -std::f64::consts::FRAC_PI_2 + plot.first_slice_ang.to_radians();
    for (index, value) in values.iter().enumerate() {
        let Some(value) = *value else {
            continue;
        };
        let fraction = value.abs() / total;
        if fraction <= 0.0 {
            continue;
        }
        let sweep = fraction * std::f64::consts::TAU;
        let end = angle + sweep;
        let mid = angle + sweep / 2.0;
        let explosion = series
            .points
            .get(&index)
            .and_then(|point| point.explosion)
            .or(series.explosion)
            .unwrap_or(0.0);
        let offset = radius * (explosion / 100.0).clamp(0.0, 1.0);
        let pcx = cx + mid.cos() * offset;
        let pcy = cy + mid.sin() * offset;
        let fill = match series
            .points
            .get(&index)
            .and_then(|point| point.fill.clone())
        {
            Some(fill) => fill,
            None => pie_fill(painter, series, plot.vary_colors, index),
        };
        let stroke = series
            .points
            .get(&index)
            .and_then(|point| point.stroke.clone())
            .or_else(|| series.stroke.clone());
        let mut segments = Vec::new();
        let outer_start = (pcx + radius * angle.cos(), pcy + radius * angle.sin());
        if inner > 0.0 {
            segments.push(PathSegment::Move(outer_start.0, outer_start.1));
            arc_into(&mut segments, pcx, pcy, radius, angle, end);
            let inner_end = (pcx + inner * end.cos(), pcy + inner * end.sin());
            segments.push(PathSegment::Line(inner_end.0, inner_end.1));
            arc_into(&mut segments, pcx, pcy, inner, end, angle);
            segments.push(PathSegment::Line(outer_start.0, outer_start.1));
        } else {
            segments.push(PathSegment::Move(pcx, pcy));
            segments.push(PathSegment::Line(outer_start.0, outer_start.1));
            arc_into(&mut segments, pcx, pcy, radius, angle, end);
            segments.push(PathSegment::Line(pcx, pcy));
        }
        let space = painter.space;
        painter.push_shape(vec![ShapePath {
            segments,
            fill,
            stroke,
            space,
        }]);
        if !labels_full(pending, painter.notes)
            && let Some(label) = label_for(
                series,
                index,
                Some(value),
                info.categories.get(index),
                Some(fraction * 100.0),
                &mut *painter.notes,
            )
        {
            let label_radius = pie_label_radius(radius, inner, label.position);
            push_label(
                pending,
                label,
                pcx + mid.cos() * label_radius,
                pcy + mid.sin() * label_radius + 3.0,
                Align::Center,
            );
        }
        angle = end;
    }
}

/// One pie slice's fill, varying colours by slice when the plot states it.
fn pie_fill(painter: &Painter<'_>, series: &Series, vary_colors: bool, index: usize) -> Fill {
    if vary_colors {
        Fill::Solid(painter.series_ink(index))
    } else {
        match &series.fill {
            Some(fill) => fill.clone(),
            None => Fill::Solid(painter.series_ink(0)),
        }
    }
}

/// Draw a scatter or bubble plot.
fn draw_scatter(
    painter: &mut Painter<'_>,
    info: &PlotInfo<'_>,
    pending: &mut Vec<PendingLabel>,
    bubble: bool,
) {
    let plot = info.plot;
    let rect = info.rect;
    let Some(x_scale) = info.x_scale.as_ref() else {
        return;
    };
    let max_bubble = plot
        .series
        .iter()
        .flat_map(|series| series.bubble_sizes.iter().flatten())
        .map(|size| size.abs())
        .fold(0.0_f64, f64::max)
        .max(1e-9);
    let base_radius = (rect.width.min(rect.height) * 0.08).clamp(3.0, 30.0);
    let style = plot.scatter_style.as_str();
    for (series_index, series) in plot.series.iter().enumerate() {
        let xs = &series.x_values;
        let ys = series_values(series);
        let count = xs.len().max(ys.len()).max(series.categories.len());
        let mut points = Vec::new();
        for index in 0..count {
            let Some(y) = ys.get(index).copied().flatten() else {
                continue;
            };
            let x = xs.get(index).copied().flatten().unwrap_or(as_f64(index));
            let x_px = rect.x + x_scale.fraction(x) * rect.width;
            let y_px = rect.y + rect.height - info.scale.fraction(y) * rect.height;
            let size = series.bubble_sizes.get(index).copied().flatten();
            points.push((x_px, y_px, y, size, index));
        }
        let line = !bubble
            && (matches!(style, "line" | "lineMarker" | "smooth" | "smoothMarker")
                || series.smooth
                || series.stroke.is_some());
        if line && points.len() >= 2 {
            let mut segments = Vec::new();
            segments.push(PathSegment::Move(points[0].0, points[0].1));
            for point in &points[1..] {
                segments.push(PathSegment::Line(point.0, point.1));
            }
            let stroke = line_stroke(painter, series, series_index);
            let space = painter.space;
            painter.push_shape(vec![ShapePath {
                segments,
                fill: Fill::None,
                stroke: Some(stroke),
                space,
            }]);
        }
        let marker = if bubble {
            None
        } else if let Some(marker) = &series.marker {
            (marker.symbol != MarkerSymbol::None).then(|| marker.clone())
        } else if matches!(style, "line" | "smooth" | "none") {
            None
        } else {
            Some(Marker {
                symbol: MarkerSymbol::Circle,
                size: 5.0,
                fill: None,
                stroke: None,
            })
        };
        let ink = painter.marker_ink(series, series_index);
        for (x_px, y_px, value, size, index) in points {
            if bubble {
                let radius = match size {
                    Some(size) if size > 0.0 => base_radius * (size / max_bubble).sqrt(),
                    _ => base_radius * 0.5,
                };
                let fill = point_fill(painter, series, series_index, index);
                let stroke = point_stroke(series, index);
                let space = painter.space;
                painter.push_shape(vec![ShapePath {
                    segments: circle_segments(x_px, y_px, radius.max(1.0)),
                    fill,
                    stroke,
                    space,
                }]);
            } else if let Some(ref marker) = marker
                && let Some(path) = marker_path(x_px, y_px, marker, ink, painter.space)
            {
                painter.push_shape(vec![path]);
            }
            if !labels_full(pending, painter.notes)
                && let Some(label) = label_for(
                    series,
                    index,
                    Some(value),
                    info.categories.get(index),
                    None,
                    &mut *painter.notes,
                )
            {
                let (lx, baseline, align) = point_label_place(x_px, y_px, label.position, 5.0);
                push_label(pending, label, lx, baseline, align);
            }
        }
    }
}

/// Draw a radar plot.
#[expect(
    clippy::too_many_lines,
    reason = "a radar's spokes, grid polygons, series polygons, markers and labels are one walk"
)]
fn draw_radar(
    painter: &mut Painter<'_>,
    chart: &Chart,
    info: &PlotInfo<'_>,
    pending: &mut Vec<PendingLabel>,
) {
    let rect = info.rect;
    let plot = info.plot;
    let count = info.categories.len().max(1);
    let cx = rect.x + rect.width / 2.0;
    let cy = rect.y + rect.height / 2.0;
    let radius = (rect.width.min(rect.height) / 2.0) * 0.8;
    if radius <= 0.0 {
        return;
    }
    let value_axis = info.val_axis.map(|index| &chart.axes[index]);
    let category_axis = info.cat_axis.map(|index| &chart.axes[index]);
    if let Some(axis) = value_axis
        && !axis.hidden
    {
        let ticks = info.scale.ticks(axis.major_unit);
        for tick in ticks {
            let r = info.scale.fraction(tick) * radius;
            let mut segments = Vec::new();
            for index in 0..count {
                let angle = -std::f64::consts::FRAC_PI_2
                    + as_f64(index) * std::f64::consts::TAU / as_f64(count);
                let x = cx + r * angle.cos();
                let y = cy + r * angle.sin();
                if index == 0 {
                    segments.push(PathSegment::Move(x, y));
                } else {
                    segments.push(PathSegment::Line(x, y));
                }
            }
            let first = angle_point(cx, cy, r, 0, count);
            segments.push(PathSegment::Line(first.0, first.1));
            let space = painter.space;
            painter.push_shape(vec![ShapePath {
                segments,
                fill: Fill::None,
                stroke: Some(Stroke::solid(Ink::opaque([0.82, 0.82, 0.82]), 0.5)),
                space,
            }]);
        }
    }
    if let Some(axis) = category_axis
        && !axis.hidden
    {
        for index in 0..count {
            let angle = -std::f64::consts::FRAC_PI_2
                + as_f64(index) * std::f64::consts::TAU / as_f64(count);
            let end = (cx + radius * angle.cos(), cy + radius * angle.sin());
            let stroke = axis
                .line
                .clone()
                .unwrap_or_else(|| Stroke::solid(Ink::opaque([0.35, 0.35, 0.35]), 0.75));
            let path = line_path((cx, cy), end, stroke, painter.space);
            painter.push_shape(vec![path]);
            if axis.tick_labels != TickLabels::None
                && let Some(category) = info.categories.get(index)
            {
                let label_x = cx + (radius + 8.0) * angle.cos();
                let label_y = cy + (radius + 8.0) * angle.sin() + 3.0;
                painter.text(
                    category,
                    label_x,
                    label_y,
                    LABEL_SIZE,
                    BLACK,
                    false,
                    Align::Center,
                    None,
                );
            }
        }
    }
    let filled = plot.radar_style == "filled";
    let markers = plot.radar_style == "marker";
    for (series_index, series) in plot.series.iter().enumerate() {
        let values = series_values(series);
        let mut points = Vec::new();
        for index in 0..count {
            let Some(value) = values.get(index).copied().flatten() else {
                continue;
            };
            let angle = -std::f64::consts::FRAC_PI_2
                + as_f64(index) * std::f64::consts::TAU / as_f64(count);
            let r = info.scale.fraction(value) * radius;
            points.push((cx + r * angle.cos(), cy + r * angle.sin(), value, index));
        }
        if points.len() >= 2 {
            let mut segments = Vec::new();
            segments.push(PathSegment::Move(points[0].0, points[0].1));
            for point in &points[1..] {
                segments.push(PathSegment::Line(point.0, point.1));
            }
            segments.push(PathSegment::Line(points[0].0, points[0].1));
            let fill = if filled {
                match &series.fill {
                    Some(fill) => fill.clone(),
                    None => Fill::Solid(Ink {
                        colour: painter.series_ink(series_index).colour,
                        alpha: 0.4,
                    }),
                }
            } else {
                Fill::None
            };
            let stroke = Some(line_stroke(painter, series, series_index));
            let space = painter.space;
            painter.push_shape(vec![ShapePath {
                segments,
                fill,
                stroke,
                space,
            }]);
        }
        if markers || series.marker.is_some() {
            let marker = series.marker.clone().unwrap_or(Marker {
                symbol: MarkerSymbol::Circle,
                size: 5.0,
                fill: None,
                stroke: None,
            });
            let ink = painter.marker_ink(series, series_index);
            for point in &points {
                if let Some(path) = marker_path(point.0, point.1, &marker, ink, painter.space) {
                    painter.push_shape(vec![path]);
                }
            }
        }
        for point in &points {
            if !labels_full(pending, painter.notes)
                && let Some(label) = label_for(
                    series,
                    point.3,
                    Some(point.2),
                    info.categories.get(point.3),
                    None,
                    &mut *painter.notes,
                )
            {
                let (lx, baseline, align) =
                    point_label_place(point.0, point.1, label.position, 5.0);
                push_label(pending, label, lx, baseline, align);
            }
        }
    }
}

/// The point on a radar spoke at `index`.
fn angle_point(cx: f64, cy: f64, r: f64, index: usize, count: usize) -> (f64, f64) {
    let angle =
        -std::f64::consts::FRAC_PI_2 + as_f64(index) * std::f64::consts::TAU / as_f64(count.max(1));
    (cx + r * angle.cos(), cy + r * angle.sin())
}

/// Where a tick label stands on its axis' side, or on the opposite side for `high`.
fn tick_label_place(
    side: AxisPos,
    placement: TickLabels,
    rect: Frame,
    position: f64,
) -> (f64, f64, Align) {
    let next = match side {
        AxisPos::Left => (rect.x - 4.0, position + 3.0, Align::Right),
        AxisPos::Right => (rect.x + rect.width + 4.0, position + 3.0, Align::Left),
        AxisPos::Bottom => (position, rect.y + rect.height + 10.0, Align::Center),
        AxisPos::Top => (position, rect.y - 4.0, Align::Center),
    };
    match (placement, side) {
        (TickLabels::High, AxisPos::Left) => {
            (rect.x + rect.width + 4.0, position + 3.0, Align::Left)
        }
        (TickLabels::High, AxisPos::Right) => (rect.x - 4.0, position + 3.0, Align::Right),
        (TickLabels::High, AxisPos::Bottom) => (position, rect.y - 4.0, Align::Center),
        (TickLabels::High, AxisPos::Top) => (position, rect.y + rect.height + 10.0, Align::Center),
        (TickLabels::Low, AxisPos::Top) => (position, rect.y + 10.0, Align::Center),
        _ => next,
    }
}

/// Draw an axis title on its stated side in its stated style.
fn draw_axis_title(painter: &mut Painter<'_>, axis: &Axis, rect: Frame, side: AxisPos) {
    let Some(title) = &axis.title else {
        return;
    };
    let style = axis.title_style.as_ref();
    let font_size = style
        .and_then(|style| style.size)
        .unwrap_or(AXIS_TITLE_SIZE);
    let colour = style.and_then(|style| style.colour).unwrap_or(BLACK);
    let bold = style.and_then(|style| style.bold).unwrap_or(false);
    match side {
        AxisPos::Left => painter.text(
            title,
            rect.x - 30.0,
            rect.y + rect.height / 2.0 + 3.0,
            font_size,
            colour,
            bold,
            Align::Center,
            Some(-90.0),
        ),
        AxisPos::Right => painter.text(
            title,
            rect.x + rect.width + 30.0,
            rect.y + rect.height / 2.0 + 3.0,
            font_size,
            colour,
            bold,
            Align::Center,
            Some(-90.0),
        ),
        AxisPos::Bottom => painter.text(
            title,
            rect.x + rect.width / 2.0,
            rect.y + rect.height + 22.0,
            font_size,
            colour,
            bold,
            Align::Center,
            None,
        ),
        AxisPos::Top => painter.text(
            title,
            rect.x + rect.width / 2.0,
            rect.y - 14.0,
            font_size,
            colour,
            bold,
            Align::Center,
            None,
        ),
    };
}

/// Draw every plot's axes, each axis once.
fn draw_axes(
    painter: &mut Painter<'_>,
    chart: &Chart,
    info: &PlotInfo<'_>,
    drawn: &mut BTreeSet<usize>,
) {
    if matches!(
        info.plot.kind,
        PlotKind::Pie | PlotKind::Doughnut | PlotKind::OfPie(_) | PlotKind::Radar
    ) {
        return;
    }
    let scatter = matches!(info.plot.kind, PlotKind::Scatter | PlotKind::Bubble);
    if scatter {
        if let (Some(index), Some(x_scale)) = (info.cat_axis, info.x_scale.as_ref())
            && drawn.insert(index)
        {
            let axis = &chart.axes[index];
            let side = axis.pos.unwrap_or(AxisPos::Bottom);
            draw_value_axis(painter, axis, info.rect, x_scale, side);
        }
        if let Some(index) = info.val_axis
            && drawn.insert(index)
        {
            let axis = &chart.axes[index];
            let side = axis.pos.unwrap_or(AxisPos::Left);
            draw_value_axis(painter, axis, info.rect, &info.scale, side);
        }
        return;
    }
    if let Some(index) = info.cat_axis
        && drawn.insert(index)
    {
        let axis = &chart.axes[index];
        let side = category_side(info.plot, axis);
        draw_category_axis(painter, axis, info.rect, &info.categories, side);
    }
    if let Some(index) = info.val_axis
        && drawn.insert(index)
    {
        let axis = &chart.axes[index];
        let side = value_side(info.plot, axis);
        draw_value_axis(painter, axis, info.rect, &info.scale, side);
    }
}

/// Draw a value axis: its line, ticks, labels and title.
fn draw_value_axis(
    painter: &mut Painter<'_>,
    axis: &Axis,
    rect: Frame,
    scale: &Scale,
    side: AxisPos,
) {
    if axis.hidden {
        return;
    }
    let vertical = matches!(side, AxisPos::Left | AxisPos::Right);
    let axis_stroke = axis
        .line
        .clone()
        .unwrap_or_else(|| Stroke::solid(Ink::opaque([0.35, 0.35, 0.35]), 0.75));
    let (line_start, line_end) = match side {
        AxisPos::Left => ((rect.x, rect.y), (rect.x, rect.y + rect.height)),
        AxisPos::Right => (
            (rect.x + rect.width, rect.y),
            (rect.x + rect.width, rect.y + rect.height),
        ),
        AxisPos::Bottom => (
            (rect.x, rect.y + rect.height),
            (rect.x + rect.width, rect.y + rect.height),
        ),
        AxisPos::Top => ((rect.x, rect.y), (rect.x + rect.width, rect.y)),
    };
    if axis.line.is_some() {
        let path = line_path(line_start, line_end, axis_stroke.clone(), painter.space);
        painter.push_shape(vec![path]);
    }
    let ticks = scale.ticks(axis.major_unit);
    for tick in ticks {
        let position = if vertical {
            rect.y + rect.height - scale.fraction(tick) * rect.height
        } else {
            rect.x + scale.fraction(tick) * rect.width
        };
        let (tick_start, tick_end) = match side {
            AxisPos::Left => ((rect.x, position), (rect.x - 3.0, position)),
            AxisPos::Right => (
                (rect.x + rect.width, position),
                (rect.x + rect.width + 3.0, position),
            ),
            AxisPos::Bottom => (
                (position, rect.y + rect.height),
                (position, rect.y + rect.height + 3.0),
            ),
            AxisPos::Top => ((position, rect.y), (position, rect.y - 3.0)),
        };
        if axis.line.is_some() {
            let path = line_path(tick_start, tick_end, axis_stroke.clone(), painter.space);
            painter.push_shape(vec![path]);
        }
        if axis.tick_labels == TickLabels::None {
            continue;
        }
        let text = super::format_number(tick);
        let (x, baseline, align) = tick_label_place(side, axis.tick_labels, rect, position);
        painter.text(&text, x, baseline, LABEL_SIZE, BLACK, false, align, None);
    }
    draw_axis_title(painter, axis, rect, side);
}

/// Draw a category axis: its line, ticks, labels and title.
fn draw_category_axis(
    painter: &mut Painter<'_>,
    axis: &Axis,
    rect: Frame,
    categories: &[String],
    side: AxisPos,
) {
    if axis.hidden {
        return;
    }
    let vertical = matches!(side, AxisPos::Left | AxisPos::Right);
    let axis_stroke = axis
        .line
        .clone()
        .unwrap_or_else(|| Stroke::solid(Ink::opaque([0.35, 0.35, 0.35]), 0.75));
    let (line_start, line_end) = match side {
        AxisPos::Left => ((rect.x, rect.y), (rect.x, rect.y + rect.height)),
        AxisPos::Right => (
            (rect.x + rect.width, rect.y),
            (rect.x + rect.width, rect.y + rect.height),
        ),
        AxisPos::Bottom => (
            (rect.x, rect.y + rect.height),
            (rect.x + rect.width, rect.y + rect.height),
        ),
        AxisPos::Top => ((rect.x, rect.y), (rect.x + rect.width, rect.y)),
    };
    if axis.line.is_some() {
        let path = line_path(line_start, line_end, axis_stroke.clone(), painter.space);
        painter.push_shape(vec![path]);
    }
    let count = categories.len();
    if count == 0 {
        return;
    }
    for (index, label) in categories.iter().enumerate() {
        let centre = category_position(rect, index, count, vertical, axis.reversed);
        let (tick_start, tick_end) = match side {
            AxisPos::Left => ((rect.x, centre), (rect.x - 3.0, centre)),
            AxisPos::Right => (
                (rect.x + rect.width, centre),
                (rect.x + rect.width + 3.0, centre),
            ),
            AxisPos::Bottom => (
                (centre, rect.y + rect.height),
                (centre, rect.y + rect.height + 3.0),
            ),
            AxisPos::Top => ((centre, rect.y), (centre, rect.y - 3.0)),
        };
        if axis.line.is_some() {
            let path = line_path(tick_start, tick_end, axis_stroke.clone(), painter.space);
            painter.push_shape(vec![path]);
        }
        if axis.tick_labels == TickLabels::None {
            continue;
        }
        let (x, baseline, align) = tick_label_place(side, axis.tick_labels, rect, centre);
        painter.text(label, x, baseline, LABEL_SIZE, BLACK, false, align, None);
    }
    draw_axis_title(painter, axis, rect, side);
}

/// Draw the pending data labels, nudging each to avoid an easy overlap.
fn draw_pending_labels(painter: &mut Painter<'_>, pending: &[PendingLabel]) {
    let mut placed: Vec<(f64, f64, f64, f64)> = Vec::new();
    for label in pending {
        let width = as_f64(label.text.chars().count()) * label.size * 0.55;
        let height = label.size;
        let mut baseline = label.baseline;
        for _ in 0..4 {
            let (left, right) = match label.align {
                Align::Left => (label.x, label.x + width),
                Align::Center => (label.x - width / 2.0, label.x + width / 2.0),
                Align::Right => (label.x - width, label.x),
            };
            let rect = (left, baseline - height, right, baseline);
            let overlaps = placed.iter().any(|other| {
                rect.0 < other.2 && rect.2 > other.0 && rect.1 < other.3 && rect.3 > other.1
            });
            if !overlaps {
                break;
            }
            baseline -= height * 1.1;
        }
        let (left, right) = match label.align {
            Align::Left => (label.x, label.x + width),
            Align::Center => (label.x - width / 2.0, label.x + width / 2.0),
            Align::Right => (label.x - width, label.x),
        };
        if painter.text(
            &label.text,
            label.x,
            baseline,
            label.size,
            label.colour,
            label.bold,
            label.align,
            None,
        ) {
            if label.format {
                painter
                    .notes
                    .feature(vocabulary().render.chart_features.label_format.clone());
            }
            placed.push((left, baseline - height, right, baseline));
        }
    }
}

/// A resolved data label: its text, position and style.
struct ResolvedLabel {
    text: String,
    position: LabelPos,
    style: LabelStyle,
    format: bool,
}

/// Merge a point's text style over the label block's style.
fn merge_style(base: Option<&LabelStyle>, over: Option<&LabelStyle>) -> LabelStyle {
    let base = base.cloned().unwrap_or_default();
    let Some(over) = over else {
        return base;
    };
    LabelStyle {
        size: over.size.or(base.size),
        bold: over.bold.or(base.bold),
        colour: over.colour.or(base.colour),
    }
}

/// Whether the chart's pending labels have reached the chart text bound, noting the feature once.
fn labels_full(pending: &[PendingLabel], notes: &mut Notes) -> bool {
    let max = vocabulary().render.chart_draw_texts_max;
    if pending.len() >= max {
        notes.feature(super::feature_max(
            &vocabulary().render.chart_features.labels,
            max,
        ));
        true
    } else {
        false
    }
}

/// Queue a data label with its resolved style.
fn push_label(
    pending: &mut Vec<PendingLabel>,
    label: ResolvedLabel,
    x: f64,
    baseline: f64,
    align: Align,
) {
    pending.push(PendingLabel {
        text: label.text,
        x,
        baseline,
        align,
        size: label.style.size.unwrap_or(LABEL_SIZE),
        colour: label.style.colour.unwrap_or(BLACK),
        bold: label.style.bold.unwrap_or(false),
        format: label.format,
    });
}

/// Place a bar label by its stated position relative to the bar rectangle.
fn bar_label_place(
    shape: Frame,
    value: f64,
    position: LabelPos,
    horizontal: bool,
) -> (f64, f64, Align) {
    let centre_x = shape.x + shape.width / 2.0;
    let centre_y = shape.y + shape.height / 2.0;
    let positive = value >= 0.0;
    let end = if horizontal {
        if positive {
            shape.x + shape.width
        } else {
            shape.x
        }
    } else if positive {
        shape.y
    } else {
        shape.y + shape.height
    };
    let base = if horizontal {
        if positive {
            shape.x
        } else {
            shape.x + shape.width
        }
    } else if positive {
        shape.y + shape.height
    } else {
        shape.y
    };
    match position {
        LabelPos::Center => (centre_x, centre_y + 3.0, Align::Center),
        LabelPos::InsideEnd => {
            if horizontal {
                if positive {
                    (end - 3.0, centre_y + 3.0, Align::Right)
                } else {
                    (end + 3.0, centre_y + 3.0, Align::Left)
                }
            } else if positive {
                (centre_x, end + 10.0, Align::Center)
            } else {
                (centre_x, end - 3.0, Align::Center)
            }
        }
        LabelPos::InsideBase => {
            if horizontal {
                if positive {
                    (base + 3.0, centre_y + 3.0, Align::Left)
                } else {
                    (base - 3.0, centre_y + 3.0, Align::Right)
                }
            } else if positive {
                (centre_x, base - 3.0, Align::Center)
            } else {
                (centre_x, base + 10.0, Align::Center)
            }
        }
        LabelPos::Left => (shape.x - 3.0, centre_y + 3.0, Align::Right),
        LabelPos::Right => (shape.x + shape.width + 3.0, centre_y + 3.0, Align::Left),
        LabelPos::Above => (centre_x, shape.y - 3.0, Align::Center),
        LabelPos::Below => (centre_x, shape.y + shape.height + 10.0, Align::Center),
        LabelPos::OutsideEnd | LabelPos::BestFit | LabelPos::Auto => {
            if horizontal {
                if positive {
                    (end + 3.0, centre_y + 3.0, Align::Left)
                } else {
                    (end - 3.0, centre_y + 3.0, Align::Right)
                }
            } else if positive {
                (centre_x, end - 3.0, Align::Center)
            } else {
                (centre_x, end + 10.0, Align::Center)
            }
        }
    }
}

/// Place a label around a point, keeping the default above it when no position is stated.
fn point_label_place(x: f64, y: f64, position: LabelPos, above: f64) -> (f64, f64, Align) {
    match position {
        LabelPos::Center => (x, y + 3.0, Align::Center),
        LabelPos::Below => (x, y + 10.0, Align::Center),
        LabelPos::Left => (x - 4.0, y + 3.0, Align::Right),
        LabelPos::Right => (x + 4.0, y + 3.0, Align::Left),
        _ => (x, y - above, Align::Center),
    }
}

/// The radius a pie label sits at for its stated position.
fn pie_label_radius(radius: f64, inner: f64, position: LabelPos) -> f64 {
    let midpoint = if inner > 0.0 {
        f64::midpoint(radius, inner)
    } else {
        radius * 0.62
    };
    match position {
        LabelPos::Center => {
            if inner > 0.0 {
                f64::midpoint(radius, inner)
            } else {
                radius * 0.5
            }
        }
        LabelPos::InsideEnd => {
            if inner > 0.0 {
                inner + (radius - inner) * 0.8
            } else {
                radius * 0.8
            }
        }
        LabelPos::InsideBase => {
            if inner > 0.0 {
                inner + (radius - inner) * 0.2
            } else {
                radius * 0.3
            }
        }
        LabelPos::Auto => midpoint,
        LabelPos::OutsideEnd
        | LabelPos::BestFit
        | LabelPos::Above
        | LabelPos::Below
        | LabelPos::Left
        | LabelPos::Right => radius * 1.15,
    }
}

/// Build a data label from the series' label block and the point's own override.
fn label_for(
    series: &Series,
    index: usize,
    value: Option<f64>,
    category: Option<&String>,
    percent: Option<f64>,
    notes: &mut Notes,
) -> Option<ResolvedLabel> {
    let spec = series.labels.as_ref()?;
    if !spec.present {
        return None;
    }
    let point = spec.per_point.get(&index);
    if point.is_some_and(|point| point.delete) {
        return None;
    }
    let point_flags = point.and_then(|point| point.flags.as_ref());
    let (text, format) = if let Some(custom) = point.and_then(|point| point.custom_text.as_deref())
    {
        (custom.to_string(), false)
    } else {
        let flags = point_flags
            .filter(|flags| flags.present)
            .unwrap_or(&spec.flags);
        (
            label_content(flags, series, value, category, percent, notes)?,
            spec.flags.format || point_flags.is_some_and(|flags| flags.format),
        )
    };
    let position = match point_flags.map(|flags| flags.position) {
        Some(position) if position != LabelPos::Auto => position,
        _ => spec.flags.position,
    };
    let style = merge_style(
        spec.flags.style.as_ref(),
        point_flags.and_then(|flags| flags.style.as_ref()),
    );
    Some(ResolvedLabel {
        text,
        position,
        style,
        format,
    })
}

/// Format a label from its flags.
fn label_content(
    flags: &LabelFlags,
    series: &Series,
    value: Option<f64>,
    category: Option<&String>,
    percent: Option<f64>,
    notes: &mut Notes,
) -> Option<String> {
    if !flags.present {
        return None;
    }
    let mut parts = Vec::new();
    if flags.show_val
        && let Some(value) = value
    {
        parts.push(super::format_number(value));
    }
    if flags.show_cat
        && let Some(category) = category
        && !category.is_empty()
    {
        parts.push(category.clone());
    }
    if flags.show_ser
        && let Some(name) = &series.name
        && !name.is_empty()
    {
        parts.push(name.clone());
    }
    if flags.show_percent
        && let Some(percent) = percent
    {
        parts.push(format!("{}%", super::format_number(percent)));
    }
    if flags.show_legend_key {
        notes.feature(vocabulary().render.chart_features.legend_keys.clone());
    }
    if parts.is_empty() {
        return None;
    }
    Some(parts.join(&flags.separator))
}
