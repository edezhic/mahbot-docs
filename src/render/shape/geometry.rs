//! Evaluates preset, custom and VML geometry into frame-local paths.
//!
//! Coordinates are in points relative to the frame's top-left corner. Angles are in 60 000ths of a
//! degree, and a positive sweep turns clockwise on the y-down page. A VML path without `coordsize`
//! states coordinates already in frame-local points.

use std::collections::BTreeMap;

use super::definitions::{self, Command, Definition, PathDef, RectDef, Value};
use super::{ANGLE_UNITS, FillShade, Geometry, GeometryPath, PERCENT_UNITS};
use crate::render::page::{Frame, PathSegment};
use crate::render::xml::Node;
use crate::vocabulary::vocabulary;

/// The coefficient 4/3 in the circular arc control-point formula.
const FOUR_THIRDS: f64 = 1.333_333_333_333_333_3;
/// The control factor of a quadratic Bézier rewritten as a cubic.
const TWO_THIRDS: f64 = 2.0 / 3.0;
/// The reciprocal of 65 536, the VML fixed-point divisor.
const FIXED_RECIPROCAL: f64 = 0.000_015_258_789_062_5;
/// The VML default round-rectangle corner fraction, 10 923/65 536.
const DEFAULT_ARCSIZE: f64 = 0.166_671_752_929_687_5;

/// Why a geometry could not be constructed.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Fault {
    /// No preset of that name stands in the table.
    UnknownGeometry,
    /// The markup, formula or coordinate could not be read.
    Malformed,
    /// The geometry holds more path commands than the vocabulary allows.
    TooLarge,
}

/// Construct a preset shape's geometry in a frame.
pub(crate) fn preset(
    name: &str,
    adjust: &[(String, f64)],
    frame: Frame,
) -> Result<Geometry, Fault> {
    let definition = definitions::get(name).ok_or(Fault::UnknownGeometry)?;
    evaluate(definition, adjust, frame)
}

/// Construct a custom geometry's geometry in a frame.
pub(crate) fn custom(node: &Node, frame: Frame) -> Result<Geometry, Fault> {
    let definition = definitions::custom_definition(node)?;
    evaluate(&definition, &[], frame)
}

/// Evaluate one definition with adjustment overrides in a frame.
fn evaluate(
    definition: &Definition,
    adjust: &[(String, f64)],
    frame: Frame,
) -> Result<Geometry, Fault> {
    let mut env = definitions::base_guides(frame.width, frame.height);
    for (name, value) in &definition.adjust {
        env.insert(name.clone(), *value);
    }
    for (name, value) in adjust {
        if definition.adjust.iter().any(|(default, _)| default == name) {
            env.insert(name.clone(), *value);
        }
    }
    for (name, formula) in &definition.guides {
        let value = formula.eval(&env)?;
        env.insert(name.clone(), value);
    }
    let text_rect = definition
        .text_rect
        .as_ref()
        .map(|rect| evaluate_rect(rect, &env))
        .transpose()?;
    let limit = vocabulary().render.shape_path_commands_max;
    let mut paths = Vec::new();
    let mut total_segments = 0_usize;
    for path in &definition.paths {
        let segments = evaluate_path(path, &env, frame, limit.saturating_sub(total_segments))?;
        total_segments += segments.len();
        paths.push(GeometryPath {
            segments,
            fill: path.fill,
            stroke: path.stroke,
            shade: path.shade,
        });
    }
    Ok(Geometry { paths, text_rect })
}

/// Evaluate a definition's text rectangle.
fn evaluate_rect(rect: &RectDef, env: &BTreeMap<String, f64>) -> Result<Frame, Fault> {
    let left = rect.l.eval(env)?;
    let top = rect.t.eval(env)?;
    let right = rect.r.eval(env)?;
    let bottom = rect.b.eval(env)?;
    let frame = Frame {
        x: left,
        y: top,
        width: right - left,
        height: bottom - top,
    };
    if [frame.x, frame.y, frame.width, frame.height]
        .iter()
        .all(|value| value.is_finite())
    {
        Ok(frame)
    } else {
        Err(Fault::Malformed)
    }
}

/// Evaluate one path into frame-local segments.
#[expect(
    clippy::too_many_lines,
    reason = "one arm for each DrawingML path command and the VML scaling, stated once here"
)]
fn evaluate_path(
    path: &PathDef,
    env: &BTreeMap<String, f64>,
    frame: Frame,
    limit: usize,
) -> Result<Vec<PathSegment>, Fault> {
    let mut segments = Vec::new();
    let mut current = (0.0, 0.0);
    let mut start: Option<(f64, f64)> = None;
    for command in &path.commands {
        match command {
            Command::Move(x, y) => {
                let point = point(x, y, env)?;
                segments.push(PathSegment::Move(point.0, point.1));
                current = point;
                start = Some(point);
            }
            Command::Line(x, y) => {
                let point = point(x, y, env)?;
                segments.push(PathSegment::Line(point.0, point.1));
                current = point;
            }
            Command::Cubic { first, second, end } => {
                let first = point(&first.0, &first.1, env)?;
                let second = point(&second.0, &second.1, env)?;
                let end = point(&end.0, &end.1, env)?;
                segments.push(PathSegment::Curve(
                    first.0, first.1, second.0, second.1, end.0, end.1,
                ));
                current = end;
            }
            Command::Quad { control, end } => {
                let control = point(&control.0, &control.1, env)?;
                let end = point(&end.0, &end.1, env)?;
                let first = (
                    current.0 + (control.0 - current.0) * TWO_THIRDS,
                    current.1 + (control.1 - current.1) * TWO_THIRDS,
                );
                let second = (
                    end.0 + (control.0 - end.0) * TWO_THIRDS,
                    end.1 + (control.1 - end.1) * TWO_THIRDS,
                );
                segments.push(PathSegment::Curve(
                    first.0, first.1, second.0, second.1, end.0, end.1,
                ));
                current = end;
            }
            Command::Arc {
                w_r,
                h_r,
                start: start_angle,
                sweep,
            } => {
                let w_r = w_r.eval(env)?;
                let h_r = h_r.eval(env)?;
                let start_radians = (start_angle.eval(env)? / ANGLE_UNITS).to_radians();
                let sweep_radians = (sweep.eval(env)? / ANGLE_UNITS).to_radians();
                let centre = (
                    current.0 - w_r * start_radians.cos(),
                    current.1 - h_r * start_radians.sin(),
                );
                let remaining = limit.saturating_sub(segments.len());
                current = arc_segments(
                    &mut segments,
                    current,
                    centre,
                    w_r,
                    h_r,
                    start_radians,
                    sweep_radians,
                    remaining,
                )?;
            }
            Command::Close => {
                if let Some(start) = start
                    && current != start
                {
                    segments.push(PathSegment::Line(start.0, start.1));
                    current = start;
                }
            }
        }
        if segments.len() > limit {
            return Err(Fault::TooLarge);
        }
    }
    let scale_x = match path.width {
        Some(width) if width != 0.0 => {
            let scale = frame.width / width;
            if scale.is_finite() {
                scale
            } else {
                return Err(Fault::Malformed);
            }
        }
        _ => 1.0,
    };
    let scale_y = match path.height {
        Some(height) if height != 0.0 => {
            let scale = frame.height / height;
            if scale.is_finite() {
                scale
            } else {
                return Err(Fault::Malformed);
            }
        }
        _ => 1.0,
    };
    checked_segments(
        segments
            .into_iter()
            .map(|segment| scale_segment(segment, scale_x, scale_y))
            .collect(),
    )
}

/// Evaluate a pair of coordinates.
fn point(x: &Value, y: &Value, env: &BTreeMap<String, f64>) -> Result<(f64, f64), Fault> {
    Ok((x.eval(env)?, y.eval(env)?))
}

/// Scale one path segment's coordinates.
fn scale_segment(segment: PathSegment, scale_x: f64, scale_y: f64) -> PathSegment {
    match segment {
        PathSegment::Move(x, y) => PathSegment::Move(x * scale_x, y * scale_y),
        PathSegment::Line(x, y) => PathSegment::Line(x * scale_x, y * scale_y),
        PathSegment::Curve(x1, y1, x2, y2, x, y) => PathSegment::Curve(
            x1 * scale_x,
            y1 * scale_y,
            x2 * scale_x,
            y2 * scale_y,
            x * scale_x,
            y * scale_y,
        ),
    }
}

/// Refuse segments holding a non-finite coordinate, which an overflowed scale or arc produces.
fn checked_segments(segments: Vec<PathSegment>) -> Result<Vec<PathSegment>, Fault> {
    let finite = |segment: &PathSegment| match *segment {
        PathSegment::Move(x, y) | PathSegment::Line(x, y) => x.is_finite() && y.is_finite(),
        PathSegment::Curve(x1, y1, x2, y2, x, y) => {
            [x1, y1, x2, y2, x, y].iter().all(|value| value.is_finite())
        }
    };
    if segments.iter().all(finite) {
        Ok(segments)
    } else {
        Err(Fault::Malformed)
    }
}

/// Append cubic Béziers for one elliptical arc and return its end point.
///
/// Segments are at most a quarter turn each; the control factor is `4/3 tan(delta/4)` on the
/// ellipse `centre + (w_r cos θ, h_r sin θ)`.
#[expect(
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    clippy::cast_precision_loss,
    clippy::too_many_arguments,
    reason = "the segment count is checked against the vocabulary bound before the cast, and the \
              arc states its own start, centre, radii, angles and bound"
)]
fn arc_segments(
    segments: &mut Vec<PathSegment>,
    start: (f64, f64),
    centre: (f64, f64),
    w_r: f64,
    h_r: f64,
    start_angle: f64,
    sweep: f64,
    limit: usize,
) -> Result<(f64, f64), Fault> {
    if sweep == 0.0 {
        return Ok(start);
    }
    let count_f = (sweep.abs() / std::f64::consts::FRAC_PI_2).ceil();
    if !count_f.is_finite() || count_f > limit as f64 {
        return Err(Fault::TooLarge);
    }
    let step = sweep / count_f;
    let factor = FOUR_THIRDS * (step / 4.0).tan();
    let mut theta = start_angle;
    let mut previous = start;
    for _ in 0..count_f as usize {
        let next_theta = theta + step;
        let end = (
            centre.0 + w_r * next_theta.cos(),
            centre.1 + h_r * next_theta.sin(),
        );
        let d_start = (-w_r * theta.sin(), h_r * theta.cos());
        let d_end = (-w_r * next_theta.sin(), h_r * next_theta.cos());
        let first = (
            previous.0 + factor * d_start.0,
            previous.1 + factor * d_start.1,
        );
        let second = (end.0 - factor * d_end.0, end.1 - factor * d_end.1);
        segments.push(PathSegment::Curve(
            first.0, first.1, second.0, second.1, end.0, end.1,
        ));
        previous = end;
        theta = next_theta;
    }
    Ok(previous)
}

/// Construct a VML shape's geometry in a frame.
pub(crate) fn vml(
    element: &Node,
    shapetype: Option<&Node>,
    frame: Frame,
) -> Result<Geometry, Fault> {
    let name = element
        .name
        .strip_prefix("{}")
        .unwrap_or(element.name.as_str());
    let local = name.strip_prefix("v:").unwrap_or(name);
    match local {
        "shape" => vml_shape(element, shapetype, frame),
        "rect" => Ok(rectangle_geometry(frame)),
        "roundrect" => vml_roundrect(element, frame),
        "oval" => vml_oval(frame),
        "line" => vml_line(element, frame),
        "polyline" => vml_polyline(element, frame),
        "curve" => vml_curve(element, frame),
        "arc" => vml_arc(element, frame),
        _ => Err(Fault::Malformed),
    }
}

/// Construct one path geometry with the standard paint flags.
fn one_path(segments: Vec<PathSegment>, fill: bool, stroke: bool) -> Geometry {
    Geometry {
        paths: vec![GeometryPath {
            segments,
            fill,
            stroke,
            shade: FillShade::Normal,
        }],
        text_rect: None,
    }
}

/// The frame rectangle's closed path.
fn rectangle_segments(width: f64, height: f64) -> Vec<PathSegment> {
    vec![
        PathSegment::Move(0.0, 0.0),
        PathSegment::Line(width, 0.0),
        PathSegment::Line(width, height),
        PathSegment::Line(0.0, height),
        PathSegment::Line(0.0, 0.0),
    ]
}

/// A rectangle filling the frame.
pub(crate) fn rectangle_geometry(frame: Frame) -> Geometry {
    one_path(rectangle_segments(frame.width, frame.height), true, true)
}

/// The VML path's paths, with `coordsize` mapping its coordinate space onto the frame.
fn vml_shape(element: &Node, shapetype: Option<&Node>, frame: Frame) -> Result<Geometry, Fault> {
    let inherited = |name: &str| {
        element
            .attribute(name)
            .or_else(|| shapetype?.attribute(name))
    };
    let path = inherited("path").ok_or(Fault::Malformed)?;
    let (scale_x, scale_y) = match inherited("coordsize") {
        None => (1.0, 1.0),
        Some(text) => {
            let (width, height) = parse_pair(text)?;
            let scale_x = frame.width / width;
            let scale_y = frame.height / height;
            if width == 0.0 || height == 0.0 || !scale_x.is_finite() || !scale_y.is_finite() {
                return Err(Fault::Malformed);
            }
            (scale_x, scale_y)
        }
    };
    let paths = parse_vml_path(path, scale_x, scale_y)?;
    Ok(Geometry {
        paths,
        text_rect: None,
    })
}

/// A VML oval filling the frame.
fn vml_oval(frame: Frame) -> Result<Geometry, Fault> {
    let limit = vocabulary().render.shape_path_commands_max;
    let segments = ellipse_segments(frame.width, frame.height, limit)?;
    Ok(one_path(segments, true, true))
}

/// A VML rounded rectangle with its `arcsize` or `adj` fraction.
fn vml_roundrect(element: &Node, frame: Frame) -> Result<Geometry, Fault> {
    let fraction = parse_arcsize(element)?;
    let shortest = frame.width.min(frame.height);
    let radius = (shortest * fraction).min(shortest * 0.5);
    let limit = vocabulary().render.shape_path_commands_max;
    let segments = rounded_rect_segments(frame.width, frame.height, radius, limit)?;
    Ok(one_path(segments, true, true))
}

/// The VML round-rectangle corner fraction, clamped to a half.
fn parse_arcsize(element: &Node) -> Result<f64, Fault> {
    let fraction = if let Some(adjust) = element.attribute("adj") {
        parse_number(adjust)? / PERCENT_UNITS
    } else if let Some(text) = element.attribute("arcsize") {
        let text = text.trim();
        if let Some(percent) = text.strip_suffix('%') {
            parse_number(percent)? * 0.01
        } else if let Some(fixed) = text.strip_suffix('f').or_else(|| text.strip_suffix('F')) {
            parse_number(fixed)? * FIXED_RECIPROCAL
        } else if let Some((numerator, denominator)) = text.split_once('/') {
            let numerator = parse_number(numerator)?;
            let denominator = parse_number(denominator)?;
            if denominator == 0.0 {
                return Err(Fault::Malformed);
            }
            numerator / denominator
        } else {
            parse_number(text)?
        }
    } else {
        DEFAULT_ARCSIZE
    };
    if !fraction.is_finite() {
        return Err(Fault::Malformed);
    }
    Ok(fraction.clamp(0.0, 0.5))
}

/// The ellipse's closed path filling the frame.
fn ellipse_segments(width: f64, height: f64, limit: usize) -> Result<Vec<PathSegment>, Fault> {
    let w_r = width / 2.0;
    let h_r = height / 2.0;
    let centre = (w_r, h_r);
    let start = (0.0, h_r);
    let mut segments = vec![PathSegment::Move(start.0, start.1)];
    let mut current = start;
    let mut theta = std::f64::consts::PI;
    for _ in 0..4 {
        let remaining = limit.saturating_sub(segments.len());
        current = arc_segments(
            &mut segments,
            current,
            centre,
            w_r,
            h_r,
            theta,
            std::f64::consts::FRAC_PI_2,
            remaining,
        )?;
        theta += std::f64::consts::FRAC_PI_2;
    }
    if current != start {
        segments.push(PathSegment::Line(start.0, start.1));
    }
    Ok(segments)
}

/// A rounded rectangle's closed path.
fn rounded_rect_segments(
    width: f64,
    height: f64,
    radius: f64,
    limit: usize,
) -> Result<Vec<PathSegment>, Fault> {
    if radius <= 0.0 {
        return Ok(rectangle_segments(width, height));
    }
    let start = (0.0, radius);
    let mut segments = vec![PathSegment::Move(start.0, start.1)];
    let mut current = start;
    let arc = |segments: &mut Vec<PathSegment>,
               current: &mut (f64, f64),
               centre: (f64, f64),
               theta: f64|
     -> Result<(), Fault> {
        let remaining = limit.saturating_sub(segments.len());
        *current = arc_segments(
            segments,
            *current,
            centre,
            radius,
            radius,
            theta,
            std::f64::consts::FRAC_PI_2,
            remaining,
        )?;
        Ok(())
    };
    arc(
        &mut segments,
        &mut current,
        (radius, radius),
        std::f64::consts::PI,
    )?;
    segments.push(PathSegment::Line(width - radius, 0.0));
    current = (width - radius, 0.0);
    arc(
        &mut segments,
        &mut current,
        (width - radius, radius),
        std::f64::consts::PI + std::f64::consts::FRAC_PI_2,
    )?;
    segments.push(PathSegment::Line(width, height - radius));
    current = (width, height - radius);
    arc(
        &mut segments,
        &mut current,
        (width - radius, height - radius),
        0.0,
    )?;
    segments.push(PathSegment::Line(radius, height));
    current = (radius, height);
    arc(
        &mut segments,
        &mut current,
        (radius, height - radius),
        std::f64::consts::FRAC_PI_2,
    )?;
    if current != start {
        segments.push(PathSegment::Line(start.0, start.1));
    }
    Ok(segments)
}

/// A VML line from its `from` point to its `to` point.
fn vml_line(element: &Node, _frame: Frame) -> Result<Geometry, Fault> {
    let from = parse_pair(element.attribute("from").ok_or(Fault::Malformed)?)?;
    let to = parse_pair(element.attribute("to").ok_or(Fault::Malformed)?)?;
    Ok(one_path(
        vec![
            PathSegment::Move(from.0, from.1),
            PathSegment::Line(to.0, to.1),
        ],
        false,
        true,
    ))
}

/// A VML polyline through its `points`.
fn vml_polyline(element: &Node, _frame: Frame) -> Result<Geometry, Fault> {
    let limit = vocabulary().render.shape_path_commands_max;
    let points = parse_pairs_bounded(element.attribute("points").ok_or(Fault::Malformed)?, limit)?;
    let Some((first, rest)) = points.split_first() else {
        return Err(Fault::Malformed);
    };
    let mut segments = vec![PathSegment::Move(first.0, first.1)];
    for point in rest {
        push_segment(&mut segments, PathSegment::Line(point.0, point.1), limit)?;
    }
    Ok(one_path(segments, true, true))
}

/// A VML cubic curve from its `from` point through two controls to its `to` point.
fn vml_curve(element: &Node, _frame: Frame) -> Result<Geometry, Fault> {
    let from = parse_pair(element.attribute("from").ok_or(Fault::Malformed)?)?;
    let to = parse_pair(element.attribute("to").ok_or(Fault::Malformed)?)?;
    let first = parse_pair(element.attribute("control1").ok_or(Fault::Malformed)?)?;
    let second = parse_pair(element.attribute("control2").ok_or(Fault::Malformed)?)?;
    Ok(one_path(
        vec![
            PathSegment::Move(from.0, from.1),
            PathSegment::Curve(first.0, first.1, second.0, second.1, to.0, to.1),
        ],
        true,
        true,
    ))
}

/// A VML arc of the frame's ellipse between its start and end angles.
fn vml_arc(element: &Node, frame: Frame) -> Result<Geometry, Fault> {
    let start_degrees = match element
        .attribute("startangle")
        .or_else(|| element.attribute("start"))
    {
        Some(text) => parse_number(text)?,
        None => 0.0,
    };
    let end_degrees = match element
        .attribute("endangle")
        .or_else(|| element.attribute("end"))
    {
        Some(text) => parse_number(text)?,
        None => 90.0,
    };
    let w_r = frame.width / 2.0;
    let h_r = frame.height / 2.0;
    let centre = (w_r, h_r);
    let theta = (start_degrees - 90.0).to_radians();
    let start = (centre.0 + w_r * theta.cos(), centre.1 + h_r * theta.sin());
    let mut sweep = (end_degrees - start_degrees).rem_euclid(360.0);
    if sweep == 0.0 {
        sweep = 360.0;
    }
    let limit = vocabulary().render.shape_path_commands_max;
    let mut segments = vec![PathSegment::Move(start.0, start.1)];
    let remaining = limit.saturating_sub(segments.len());
    arc_segments(
        &mut segments,
        start,
        centre,
        w_r,
        h_r,
        theta,
        sweep.to_radians(),
        remaining,
    )?;
    Ok(one_path(segments, false, true))
}

/// Parse one finite number.
fn parse_number(text: &str) -> Result<f64, Fault> {
    crate::render::parsed(text).ok_or(Fault::Malformed)
}

/// The coordinate tokens of a comma- or whitespace-separated list.
fn vml_numbers(text: &str) -> impl Iterator<Item = &str> {
    text.split(|character: char| character == ',' || character.is_whitespace())
        .filter(|token| !token.is_empty())
}

/// Parse one `x,y` pair.
fn parse_pair(text: &str) -> Result<(f64, f64), Fault> {
    let mut tokens = vml_numbers(text);
    let first = parse_number(tokens.next().ok_or(Fault::Malformed)?)?;
    let second = parse_number(tokens.next().ok_or(Fault::Malformed)?)?;
    if tokens.next().is_some() {
        return Err(Fault::Malformed);
    }
    Ok((first, second))
}

/// Parse a list of coordinate pairs, refusing more than `limit` of them without allocating them.
fn parse_pairs_bounded(text: &str, limit: usize) -> Result<Vec<(f64, f64)>, Fault> {
    let mut pairs = Vec::new();
    let mut pending = None;
    let mut excess = 0_usize;
    for token in vml_numbers(text) {
        let value = parse_number(token)?;
        if let Some(first) = pending.take() {
            if pairs.len() < limit {
                pairs.push((first, value));
            } else {
                excess += 1;
            }
        } else {
            pending = Some(value);
        }
    }
    if pending.is_some() {
        return Err(Fault::Malformed);
    }
    if excess > 0 {
        return Err(Fault::TooLarge);
    }
    Ok(pairs)
}

/// One token of a VML path string.
#[derive(Clone, Copy)]
enum VmlToken<'a> {
    /// A command letter or word.
    Command(&'a str),
    /// A coordinate literal.
    Number(f64),
}

/// A streaming lexer over a VML path string, holding at most one token ahead.
struct VmlLexer<'a> {
    text: &'a str,
    index: usize,
    peeked: Option<VmlToken<'a>>,
}

impl<'a> VmlLexer<'a> {
    fn new(text: &'a str) -> Self {
        Self {
            text,
            index: 0,
            peeked: None,
        }
    }

    fn next(&mut self) -> Result<Option<VmlToken<'a>>, Fault> {
        match self.peeked.take() {
            Some(token) => Ok(Some(token)),
            None => self.lex(),
        }
    }

    fn peek(&mut self) -> Result<Option<VmlToken<'a>>, Fault> {
        if self.peeked.is_none() {
            self.peeked = self.lex()?;
        }
        Ok(self.peeked)
    }

    fn number(&mut self) -> Result<Option<f64>, Fault> {
        match self.peek()? {
            Some(VmlToken::Number(value)) => {
                self.peeked = None;
                Ok(Some(value))
            }
            _ => Ok(None),
        }
    }

    fn pair(&mut self) -> Result<Option<(f64, f64)>, Fault> {
        Ok(read_group::<2>(self)?.map(|[first, second]| (first, second)))
    }

    fn lex(&mut self) -> Result<Option<VmlToken<'a>>, Fault> {
        let bytes = self.text.as_bytes();
        while self.index < bytes.len() {
            let character = self.text[self.index..]
                .chars()
                .next()
                .ok_or(Fault::Malformed)?;
            if character.is_whitespace() || character == ',' {
                self.index += character.len_utf8();
                continue;
            }
            if character.is_ascii_alphabetic() {
                let start = self.index;
                while self.index < bytes.len() && bytes[self.index].is_ascii_alphabetic() {
                    self.index += 1;
                }
                return Ok(Some(VmlToken::Command(&self.text[start..self.index])));
            }
            if character == '-'
                || character == '+'
                || character.is_ascii_digit()
                || character == '.'
            {
                let start = self.index;
                if character == '-' || character == '+' {
                    self.index += 1;
                }
                let mut digits = false;
                while self.index < bytes.len() && bytes[self.index].is_ascii_digit() {
                    self.index += 1;
                    digits = true;
                }
                if self.index < bytes.len() && bytes[self.index] == b'.' {
                    self.index += 1;
                    while self.index < bytes.len() && bytes[self.index].is_ascii_digit() {
                        self.index += 1;
                        digits = true;
                    }
                }
                if !digits {
                    return Err(Fault::Malformed);
                }
                if self.index < bytes.len()
                    && (bytes[self.index] == b'e' || bytes[self.index] == b'E')
                {
                    let mut probe = self.index + 1;
                    if probe < bytes.len() && (bytes[probe] == b'+' || bytes[probe] == b'-') {
                        probe += 1;
                    }
                    let mut exponent_digits = false;
                    while probe < bytes.len() && bytes[probe].is_ascii_digit() {
                        probe += 1;
                        exponent_digits = true;
                    }
                    if exponent_digits {
                        self.index = probe;
                    }
                }
                let literal = &self.text[start..self.index];
                return Ok(Some(VmlToken::Number(parse_number(literal)?)));
            }
            return Err(Fault::Malformed);
        }
        Ok(None)
    }
}

/// Read the next fixed-size group of consecutive numbers.
fn read_group<const N: usize>(lexer: &mut VmlLexer<'_>) -> Result<Option<[f64; N]>, Fault> {
    let Some(first) = lexer.number()? else {
        return Ok(None);
    };
    let mut values = [0.0; N];
    values[0] = first;
    for value in &mut values[1..] {
        *value = lexer.number()?.ok_or(Fault::Malformed)?;
    }
    Ok(Some(values))
}

/// Append one segment unless the path is already at its command bound.
fn push_segment(
    segments: &mut Vec<PathSegment>,
    segment: PathSegment,
    limit: usize,
) -> Result<(), Fault> {
    if segments.len() >= limit {
        return Err(Fault::TooLarge);
    }
    segments.push(segment);
    Ok(())
}

/// Parse a VML path string into paths scaled onto the frame.
#[expect(
    clippy::too_many_lines,
    reason = "one arm for each command in the VML path language, stated once here"
)]
fn parse_vml_path(text: &str, scale_x: f64, scale_y: f64) -> Result<Vec<GeometryPath>, Fault> {
    let mut lexer = VmlLexer::new(text);
    let limit = vocabulary().render.shape_path_commands_max;
    let mut paths = Vec::new();
    let mut segments = Vec::new();
    let mut fill = true;
    let mut stroke = true;
    let mut current = (0.0, 0.0);
    let mut start: Option<(f64, f64)> = None;
    let mut emitted = 0_usize;
    while let Some(token) = lexer.next()? {
        let VmlToken::Command(word) = token else {
            return Err(Fault::Malformed);
        };
        let word = word.to_ascii_lowercase();
        match word.as_str() {
            "m" => {
                let Some(first) = lexer.pair()? else {
                    return Err(Fault::Malformed);
                };
                push_segment(
                    &mut segments,
                    PathSegment::Move(first.0, first.1),
                    limit.saturating_sub(emitted),
                )?;
                current = first;
                start = Some(first);
                while let Some(point) = lexer.pair()? {
                    push_segment(
                        &mut segments,
                        PathSegment::Line(point.0, point.1),
                        limit.saturating_sub(emitted),
                    )?;
                    current = point;
                }
            }
            "t" => {
                let Some(first) = lexer.pair()? else {
                    return Err(Fault::Malformed);
                };
                let moved = (current.0 + first.0, current.1 + first.1);
                push_segment(
                    &mut segments,
                    PathSegment::Move(moved.0, moved.1),
                    limit.saturating_sub(emitted),
                )?;
                current = moved;
                start = Some(moved);
                while let Some(delta) = lexer.pair()? {
                    let next = (current.0 + delta.0, current.1 + delta.1);
                    push_segment(
                        &mut segments,
                        PathSegment::Line(next.0, next.1),
                        limit.saturating_sub(emitted),
                    )?;
                    current = next;
                }
            }
            "l" => {
                let mut any = false;
                while let Some(point) = lexer.pair()? {
                    any = true;
                    push_segment(
                        &mut segments,
                        PathSegment::Line(point.0, point.1),
                        limit.saturating_sub(emitted),
                    )?;
                    current = point;
                }
                if !any {
                    return Err(Fault::Malformed);
                }
            }
            "r" => {
                let mut any = false;
                while let Some(delta) = lexer.pair()? {
                    any = true;
                    let next = (current.0 + delta.0, current.1 + delta.1);
                    push_segment(
                        &mut segments,
                        PathSegment::Line(next.0, next.1),
                        limit.saturating_sub(emitted),
                    )?;
                    current = next;
                }
                if !any {
                    return Err(Fault::Malformed);
                }
            }
            "c" => {
                let mut any = false;
                while let Some([x1, y1, x2, y2, x, y]) = read_group::<6>(&mut lexer)? {
                    any = true;
                    let segment = PathSegment::Curve(x1, y1, x2, y2, x, y);
                    push_segment(&mut segments, segment, limit.saturating_sub(emitted))?;
                    current = (x, y);
                }
                if !any {
                    return Err(Fault::Malformed);
                }
            }
            "v" => {
                let mut any = false;
                while let Some([x1, y1, x2, y2, x, y]) = read_group::<6>(&mut lexer)? {
                    any = true;
                    let base = current;
                    let segment = PathSegment::Curve(
                        base.0 + x1,
                        base.1 + y1,
                        base.0 + x2,
                        base.1 + y2,
                        base.0 + x,
                        base.1 + y,
                    );
                    push_segment(&mut segments, segment, limit.saturating_sub(emitted))?;
                    current = (base.0 + x, base.1 + y);
                }
                if !any {
                    return Err(Fault::Malformed);
                }
            }
            "q" => {
                let mut any = false;
                while let Some([cx, cy, x, y]) = read_group::<4>(&mut lexer)? {
                    any = true;
                    let end = (x, y);
                    quad_segment(
                        &mut segments,
                        current,
                        (cx, cy),
                        end,
                        limit.saturating_sub(emitted),
                    )?;
                    current = end;
                }
                if !any {
                    return Err(Fault::Malformed);
                }
            }
            "qb" => {
                let capacity = limit.saturating_sub(emitted + segments.len());
                let max_pairs = capacity.saturating_add(1);
                let mut pairs = Vec::new();
                let mut excess = false;
                while let Some(pair) = lexer.pair()? {
                    if pairs.len() < max_pairs {
                        pairs.push(pair);
                    } else {
                        excess = true;
                    }
                }
                if excess {
                    return Err(Fault::TooLarge);
                }
                let Some((end, controls)) = pairs.split_last() else {
                    return Err(Fault::Malformed);
                };
                if controls.is_empty() {
                    return Err(Fault::Malformed);
                }
                for (position, control) in controls.iter().enumerate() {
                    let target = match controls.get(position + 1) {
                        Some(next) => (
                            f64::midpoint(control.0, next.0),
                            f64::midpoint(control.1, next.1),
                        ),
                        None => *end,
                    };
                    quad_segment(
                        &mut segments,
                        current,
                        *control,
                        target,
                        limit.saturating_sub(emitted),
                    )?;
                    current = target;
                }
            }
            "qx" | "qy" => {
                let mut any = false;
                while let Some(end) = lexer.pair()? {
                    any = true;
                    let (centre, w_r, h_r, theta, sweep) = if word == "qx" {
                        (
                            (current.0, end.1),
                            end.0 - current.0,
                            current.1 - end.1,
                            std::f64::consts::FRAC_PI_2,
                            -std::f64::consts::FRAC_PI_2,
                        )
                    } else {
                        (
                            (end.0, current.1),
                            current.0 - end.0,
                            end.1 - current.1,
                            0.0,
                            std::f64::consts::FRAC_PI_2,
                        )
                    };
                    let remaining = limit.saturating_sub(emitted + segments.len());
                    current = arc_segments(
                        &mut segments,
                        current,
                        centre,
                        w_r,
                        h_r,
                        theta,
                        sweep,
                        remaining,
                    )?;
                }
                if !any {
                    return Err(Fault::Malformed);
                }
            }
            "x" => {
                if let Some(target) = start
                    && current != target
                {
                    push_segment(
                        &mut segments,
                        PathSegment::Line(target.0, target.1),
                        limit.saturating_sub(emitted),
                    )?;
                    current = target;
                }
            }
            "e" => {
                emitted += segments.len();
                flush_set(&mut paths, &mut segments, fill, stroke);
                fill = true;
                stroke = true;
                current = (0.0, 0.0);
                start = None;
            }
            "nf" => fill = false,
            "ns" => stroke = false,
            _ => return Err(Fault::Malformed),
        }
    }
    flush_set(&mut paths, &mut segments, fill, stroke);
    for path in &mut paths {
        let scaled: Vec<PathSegment> = path
            .segments
            .iter()
            .map(|segment| scale_segment(*segment, scale_x, scale_y))
            .collect();
        path.segments = checked_segments(scaled)?;
    }
    Ok(paths)
}

/// Append a quadratic Bézier as an equivalent cubic.
fn quad_segment(
    segments: &mut Vec<PathSegment>,
    start: (f64, f64),
    control: (f64, f64),
    end: (f64, f64),
    limit: usize,
) -> Result<(), Fault> {
    let first = (
        start.0 + (control.0 - start.0) * TWO_THIRDS,
        start.1 + (control.1 - start.1) * TWO_THIRDS,
    );
    let second = (
        end.0 + (control.0 - end.0) * TWO_THIRDS,
        end.1 + (control.1 - end.1) * TWO_THIRDS,
    );
    push_segment(
        segments,
        PathSegment::Curve(first.0, first.1, second.0, second.1, end.0, end.1),
        limit,
    )
}

/// Flush one VML subpath set into the paths list.
fn flush_set(
    paths: &mut Vec<GeometryPath>,
    segments: &mut Vec<PathSegment>,
    fill: bool,
    stroke: bool,
) {
    if segments.is_empty() {
        return;
    }
    paths.push(GeometryPath {
        segments: std::mem::take(segments),
        fill,
        stroke,
        shade: FillShade::Normal,
    });
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::render::xml::tree;

    fn rect(width: f64, height: f64) -> Frame {
        Frame {
            x: 0.0,
            y: 0.0,
            width,
            height,
        }
    }

    fn near(a: f64, b: f64) -> bool {
        (a - b).abs() < 1e-6
    }

    #[test]
    fn every_preset_evaluates_in_two_frames_with_finite_coordinates() {
        for name in definitions::names() {
            for (width, height) in [(100.0, 60.0), (60.0, 100.0)] {
                let geometry = preset(name, &[], rect(width, height))
                    .unwrap_or_else(|fault| panic!("{name} failed: {fault:?}"));
                assert!(!geometry.paths.is_empty(), "{name} has paths");
                for path in &geometry.paths {
                    for segment in &path.segments {
                        let points: Vec<(f64, f64)> = match *segment {
                            PathSegment::Move(x, y) | PathSegment::Line(x, y) => vec![(x, y)],
                            PathSegment::Curve(x1, y1, x2, y2, x, y) => {
                                vec![(x1, y1), (x2, y2), (x, y)]
                            }
                        };
                        for (x, y) in points {
                            assert!(x.is_finite() && y.is_finite(), "{name} finite");
                            assert!(
                                (-width..=width * 2.0).contains(&x)
                                    && (-height..=height * 2.0).contains(&y),
                                "{name} at {width}x{height}: ({x}, {y})"
                            );
                        }
                    }
                }
                if let Some(rect) = geometry.text_rect {
                    assert!(
                        rect.x.is_finite()
                            && rect.y.is_finite()
                            && rect.width.is_finite()
                            && rect.height.is_finite(),
                        "{name} has a finite text rectangle"
                    );
                }
            }
        }
    }

    #[test]
    fn rect_and_line_follow_their_definitions() {
        let geometry = preset("rect", &[], rect(100.0, 60.0)).expect("rect");
        let path = &geometry.paths[0];
        assert_eq!(path.segments.len(), 5, "four edges and the close line");
        assert!(matches!(path.segments[0], PathSegment::Move(0.0, 0.0)));
        assert!(matches!(path.segments[1], PathSegment::Line(100.0, 0.0)));
        assert!(matches!(path.segments[2], PathSegment::Line(100.0, 60.0)));
        assert!(matches!(path.segments[3], PathSegment::Line(0.0, 60.0)));
        assert!(matches!(path.segments[4], PathSegment::Line(0.0, 0.0)));
        let text = geometry.text_rect.expect("rect text rect");
        assert!(near(text.x, 0.0) && near(text.y, 0.0), "rect text origin");
        assert!(
            near(text.width, 100.0) && near(text.height, 60.0),
            "rect text size"
        );
        assert!(path.fill && path.stroke, "rect is filled and stroked");

        let line = preset("line", &[], rect(100.0, 60.0)).expect("line");
        assert_eq!(line.paths[0].segments.len(), 2, "one move and one line");
        assert!(matches!(
            line.paths[0].segments[0],
            PathSegment::Move(0.0, 0.0)
        ));
        assert!(matches!(
            line.paths[0].segments[1],
            PathSegment::Line(100.0, 60.0)
        ));
        assert!(line.text_rect.is_none(), "line states no text rect");
    }

    #[test]
    fn ellipse_has_four_quarter_curves_and_its_text_rect() {
        let geometry = preset("ellipse", &[], rect(200.0, 100.0)).expect("ellipse");
        let segments = &geometry.paths[0].segments;
        assert!(matches!(segments[0], PathSegment::Move(x, y) if near(x, 0.0) && near(y, 50.0)));
        let curves: Vec<_> = segments
            .iter()
            .filter_map(|segment| match *segment {
                PathSegment::Curve(x1, y1, x2, y2, x, y) => Some((x1, y1, x2, y2, x, y)),
                _ => None,
            })
            .collect();
        assert_eq!(curves.len(), 4, "four quarter curves");
        let k = 0.552_284_749_8;
        let expected = [
            (0.0, 50.0 - 50.0 * k, 100.0 - 100.0 * k, 0.0, 100.0, 0.0),
            (100.0 + 100.0 * k, 0.0, 200.0, 50.0 - 50.0 * k, 200.0, 50.0),
            (
                200.0,
                50.0 + 50.0 * k,
                100.0 + 100.0 * k,
                100.0,
                100.0,
                100.0,
            ),
            (100.0 - 100.0 * k, 100.0, 0.0, 50.0 + 50.0 * k, 0.0, 50.0),
        ];
        for (curve, wanted) in curves.iter().zip(expected) {
            for (got, want) in [
                (curve.0, wanted.0),
                (curve.1, wanted.1),
                (curve.2, wanted.2),
                (curve.3, wanted.3),
                (curve.4, wanted.4),
                (curve.5, wanted.5),
            ] {
                assert!(near(got, want), "ellipse control {got} against {want}");
            }
        }
        let text = geometry.text_rect.expect("ellipse text rect");
        let inset_x = 100.0 - 100.0 * std::f64::consts::FRAC_1_SQRT_2;
        let inset_y = 50.0 - 50.0 * std::f64::consts::FRAC_1_SQRT_2;
        assert!(near(text.x, inset_x) && near(text.width, 200.0 - 2.0 * inset_x));
        assert!(near(text.y, inset_y) && near(text.height, 100.0 - 2.0 * inset_y));
    }

    #[test]
    fn round_rect_uses_its_default_radius_and_text_rect() {
        let geometry = preset("roundRect", &[], rect(100.0, 100.0)).expect("roundRect");
        let segments = &geometry.paths[0].segments;
        let radius = 100.0 * 16667.0 / PERCENT_UNITS;
        assert!(
            matches!(segments[0], PathSegment::Move(x, y) if near(x, 0.0) && near(y, radius)),
            "the first corner starts at the radius"
        );
        let curves = segments
            .iter()
            .filter(|segment| matches!(segment, PathSegment::Curve(..)))
            .count();
        assert_eq!(curves, 4, "four rounded corners");
        let text = geometry.text_rect.expect("roundRect text rect");
        let inset = radius * 29289.0 / PERCENT_UNITS;
        assert!(
            near(text.x, inset) && near(text.y, inset),
            "text rect inset"
        );
        assert!(near(text.width, 100.0 - 2.0 * inset), "text rect width");
        assert!(near(text.height, 100.0 - 2.0 * inset), "text rect height");
    }

    #[test]
    fn triangle_right_arrow_and_chevron_have_their_stated_vertices() {
        let triangle = preset("triangle", &[], rect(100.0, 100.0)).expect("triangle");
        let segments = &triangle.paths[0].segments;
        assert!(matches!(segments[0], PathSegment::Move(x, y) if near(x, 0.0) && near(y, 100.0)));
        assert!(matches!(segments[1], PathSegment::Line(x, y) if near(x, 50.0) && near(y, 0.0)));
        assert!(matches!(segments[2], PathSegment::Line(x, y) if near(x, 100.0) && near(y, 100.0)));
        assert!(matches!(segments[3], PathSegment::Line(x, y) if near(x, 0.0) && near(y, 100.0)));
        let text = triangle.text_rect.expect("triangle text rect");
        assert!(near(text.x, 25.0) && near(text.y, 50.0));
        assert!(near(text.width, 50.0) && near(text.height, 50.0));

        let arrow = preset("rightArrow", &[], rect(100.0, 100.0)).expect("rightArrow");
        let points: Vec<(f64, f64)> = arrow.paths[0]
            .segments
            .iter()
            .map(|segment| match *segment {
                PathSegment::Move(x, y) | PathSegment::Line(x, y) => (x, y),
                PathSegment::Curve(x1, y1, _, _, _, _) => (x1, y1),
            })
            .collect();
        let expected = [
            (0.0, 25.0),
            (50.0, 25.0),
            (50.0, 0.0),
            (100.0, 50.0),
            (50.0, 100.0),
            (50.0, 75.0),
            (0.0, 75.0),
            (0.0, 25.0),
        ];
        assert_eq!(points.len(), expected.len(), "rightArrow vertices");
        for (got, want) in points.iter().zip(expected) {
            assert!(near(got.0, want.0) && near(got.1, want.1), "arrow vertex");
        }

        let chevron = preset("chevron", &[], rect(100.0, 100.0)).expect("chevron");
        let points: Vec<(f64, f64)> = chevron.paths[0]
            .segments
            .iter()
            .map(|segment| match *segment {
                PathSegment::Move(x, y) | PathSegment::Line(x, y) => (x, y),
                PathSegment::Curve(x1, y1, _, _, _, _) => (x1, y1),
            })
            .collect();
        let expected = [
            (0.0, 0.0),
            (50.0, 0.0),
            (100.0, 50.0),
            (50.0, 100.0),
            (0.0, 100.0),
            (50.0, 50.0),
            (0.0, 0.0),
        ];
        assert_eq!(points.len(), expected.len(), "chevron vertices");
        for (got, want) in points.iter().zip(expected) {
            assert!(near(got.0, want.0) && near(got.1, want.1), "chevron vertex");
        }
    }

    #[test]
    fn a_preset_adjustment_override_changes_the_geometry() {
        let overridden = preset(
            "triangle",
            &[("adj".to_string(), PERCENT_UNITS)],
            rect(100.0, 100.0),
        )
        .expect("triangle");
        let segments = &overridden.paths[0].segments;
        assert!(matches!(segments[1], PathSegment::Line(x, y) if near(x, 100.0) && near(y, 0.0)));
        let unknown = preset("rect", &[("nope".to_string(), 4.0)], rect(10.0, 10.0))
            .expect("unknown adjustment ignored");
        assert_eq!(unknown.paths[0].segments.len(), 5);
        assert_eq!(
            preset("notAShape", &[], rect(10.0, 10.0)).expect_err("unknown preset"),
            Fault::UnknownGeometry
        );
    }

    #[test]
    fn custom_geometry_uses_its_adjustments_guides_and_rect() {
        let xml = r#"<a:custGeom xmlns:a="http://schemas.openxmlformats.org/drawingml/2006/main">
            <a:avLst><a:gd name="adj" fmla="val 25000"/></a:avLst>
            <a:gdLst><a:gd name="x" fmla="*/ w adj 100000"/></a:gdLst>
            <a:rect l="x" t="0" r="w" b="h"/>
            <a:pathLst><a:path>
                <a:moveTo><a:pt x="0" y="0"/></a:moveTo>
                <a:lnTo><a:pt x="x" y="h"/></a:lnTo>
                <a:quadBezTo><a:pt x="w" y="h"/><a:pt x="w" y="0"/></a:quadBezTo>
                <a:close/>
            </a:path></a:pathLst>
        </a:custGeom>"#;
        let (root, _) = tree(xml.as_bytes()).expect("custom tree");
        let geometry = custom(&root, rect(100.0, 50.0)).expect("custom geometry");
        let segments = &geometry.paths[0].segments;
        assert!(matches!(segments[0], PathSegment::Move(x, y) if near(x, 0.0) && near(y, 0.0)));
        assert!(matches!(segments[1], PathSegment::Line(x, y) if near(x, 25.0) && near(y, 50.0)));
        match segments[2] {
            PathSegment::Curve(x1, y1, x2, y2, x, y) => {
                assert!(near(x1, 75.0) && near(y1, 50.0), "quadratic first control");
                assert!(
                    near(x2, 100.0) && near(y2, 100.0 / 3.0),
                    "quadratic second control"
                );
                assert!(near(x, 100.0) && near(y, 0.0), "quadratic end");
            }
            _ => panic!("the quadratic is a curve"),
        }
        assert!(matches!(segments[3], PathSegment::Line(x, y) if near(x, 0.0) && near(y, 0.0)));
        let text = geometry.text_rect.expect("custom text rect");
        assert!(near(text.x, 25.0) && near(text.width, 75.0));
    }

    #[test]
    fn a_custom_path_with_extent_scales_to_the_frame() {
        let xml = r#"<a:custGeom xmlns:a="http://schemas.openxmlformats.org/drawingml/2006/main">
            <a:pathLst><a:path w="10" h="10">
                <a:moveTo><a:pt x="0" y="0"/></a:moveTo>
                <a:lnTo><a:pt x="10" y="10"/></a:lnTo>
            </a:path></a:pathLst>
        </a:custGeom>"#;
        let (root, _) = tree(xml.as_bytes()).expect("custom tree");
        let geometry = custom(&root, rect(100.0, 50.0)).expect("custom geometry");
        assert!(matches!(
            geometry.paths[0].segments[1],
            PathSegment::Line(x, y) if near(x, 100.0) && near(y, 50.0)
        ));
    }

    #[test]
    fn custom_path_fill_and_stroke_flags_follow_the_path() {
        for (fill, stroke, expected_fill, expected_stroke) in [
            ("none", "false", false, false),
            ("darken", "true", true, true),
        ] {
            let xml = format!(
                r#"<a:custGeom xmlns:a="http://schemas.openxmlformats.org/drawingml/2006/main">
                    <a:pathLst><a:path fill="{fill}" stroke="{stroke}">
                        <a:moveTo><a:pt x="0" y="0"/></a:moveTo>
                    </a:path></a:pathLst>
                </a:custGeom>"#
            );
            let (root, _) = tree(xml.as_bytes()).expect("custom tree");
            let geometry = custom(&root, rect(10.0, 10.0)).expect("custom geometry");
            assert_eq!(geometry.paths[0].fill, expected_fill);
            assert_eq!(geometry.paths[0].stroke, expected_stroke);
        }
    }

    #[test]
    fn vml_path_maps_its_coordinate_space_and_closes() {
        let xml = r#"<v:shape xmlns:v="urn:schemas-microsoft-com:vml"
            coordsize="10,10" path="m 0,0 l 10,0 10,10 0,10 x e"/>"#;
        let (root, _) = tree(xml.as_bytes()).expect("vml tree");
        let geometry = vml(&root, None, rect(100.0, 50.0)).expect("vml geometry");
        let segments = &geometry.paths[0].segments;
        let points: Vec<(f64, f64)> = segments
            .iter()
            .map(|segment| match *segment {
                PathSegment::Move(x, y) | PathSegment::Line(x, y) => (x, y),
                PathSegment::Curve(..) => panic!("unexpected curve"),
            })
            .collect();
        let expected = [
            (0.0, 0.0),
            (100.0, 0.0),
            (100.0, 50.0),
            (0.0, 50.0),
            (0.0, 0.0),
        ];
        assert_eq!(points.len(), expected.len(), "closed rectangle");
        for (got, want) in points.iter().zip(expected) {
            assert!(near(got.0, want.0) && near(got.1, want.1), "vml point");
        }
        assert!(geometry.paths[0].fill && geometry.paths[0].stroke);
    }

    #[test]
    fn vml_path_flags_and_quadratics_are_understood() {
        let xml = r#"<v:shape xmlns:v="urn:schemas-microsoft-com:vml"
            coordsize="100,100" path="nf m 0,0 q 50,0 100,0 ns e"/>"#;
        let (root, _) = tree(xml.as_bytes()).expect("vml tree");
        let geometry = vml(&root, None, rect(100.0, 100.0)).expect("vml geometry");
        assert!(!geometry.paths[0].fill, "nf disables fill");
        assert!(!geometry.paths[0].stroke, "ns disables stroke");
        assert!(matches!(
            geometry.paths[0].segments[1],
            PathSegment::Curve(..)
        ));
        let bad = r#"<v:shape xmlns:v="urn:schemas-microsoft-com:vml"
            path="m 0,0 z e"/>"#;
        let (root, _) = tree(bad.as_bytes()).expect("vml tree");
        assert_eq!(
            vml(&root, None, rect(10.0, 10.0)).expect_err("unknown command"),
            Fault::Malformed
        );
    }

    #[test]
    fn vml_oval_and_round_rect_fill_the_frame() {
        let xml = r#"<v:oval xmlns:v="urn:schemas-microsoft-com:vml"/>"#;
        let (root, _) = tree(xml.as_bytes()).expect("vml tree");
        let oval = vml(&root, None, rect(100.0, 50.0)).expect("oval");
        let segments = &oval.paths[0].segments;
        assert!(matches!(segments[0], PathSegment::Move(x, y) if near(x, 0.0) && near(y, 25.0)));
        let curves = segments
            .iter()
            .filter(|segment| matches!(segment, PathSegment::Curve(..)))
            .count();
        assert_eq!(curves, 4, "four oval quadrants");
        assert!(oval.paths[0].fill && oval.paths[0].stroke);

        let xml = r#"<v:roundrect xmlns:v="urn:schemas-microsoft-com:vml" arcsize="20%"/>"#;
        let (root, _) = tree(xml.as_bytes()).expect("vml tree");
        let round = vml(&root, None, rect(100.0, 50.0)).expect("roundrect");
        let segments = &round.paths[0].segments;
        assert!(
            matches!(segments[0], PathSegment::Move(x, y) if near(x, 0.0) && near(y, 10.0)),
            "radius is twenty percent of the shorter side"
        );
        let curves = segments
            .iter()
            .filter(|segment| matches!(segment, PathSegment::Curve(..)))
            .count();
        assert_eq!(curves, 4, "four corners");

        assert_eq!(
            vml(
                &tree(b"<v:bogus xmlns:v=\"urn:schemas-microsoft-com:vml\"/>")
                    .expect("tree")
                    .0,
                None,
                rect(10.0, 10.0)
            )
            .expect_err("unknown element"),
            Fault::Malformed
        );
    }

    #[test]
    fn vml_line_polyline_curve_rect_and_arc_construct_geometry() {
        let (root, _) =
            tree(br#"<v:line xmlns:v="urn:schemas-microsoft-com:vml" from="0,0" to="10,20"/>"#)
                .expect("line tree");
        let line = vml(&root, None, rect(100.0, 100.0)).expect("line");
        assert!(
            matches!(line.paths[0].segments[1], PathSegment::Line(x, y) if near(x, 10.0) && near(y, 20.0))
        );

        let (root, _) = tree(
            br#"<v:polyline xmlns:v="urn:schemas-microsoft-com:vml" points="0,0 10,0 10,10"/>"#,
        )
        .expect("polyline tree");
        let polyline = vml(&root, None, rect(100.0, 100.0)).expect("polyline");
        assert_eq!(polyline.paths[0].segments.len(), 3);

        let (root, _) = tree(
            br#"<v:curve xmlns:v="urn:schemas-microsoft-com:vml" from="0,0" to="10,10" control1="3,0" control2="7,10"/>"#,
        )
        .expect("curve tree");
        let curve = vml(&root, None, rect(100.0, 100.0)).expect("curve");
        assert!(matches!(curve.paths[0].segments[1], PathSegment::Curve(..)));

        let (root, _) =
            tree(br#"<v:rect xmlns:v="urn:schemas-microsoft-com:vml"/>"#).expect("rect tree");
        let rectangle = vml(&root, None, rect(40.0, 20.0)).expect("rect");
        assert_eq!(rectangle.paths[0].segments.len(), 5);

        let (root, _) = tree(
            br#"<v:arc xmlns:v="urn:schemas-microsoft-com:vml" startangle="0" endangle="90"/>"#,
        )
        .expect("arc tree");
        let arc = vml(&root, None, rect(100.0, 100.0)).expect("arc");
        assert!(
            matches!(arc.paths[0].segments[0], PathSegment::Move(x, y) if near(x, 50.0) && near(y, 0.0))
        );
        assert!(matches!(arc.paths[0].segments[1], PathSegment::Curve(..)));
        assert!(!arc.paths[0].fill && arc.paths[0].stroke);
    }

    #[test]
    fn geometry_past_a_vocabulary_bound_is_refused() {
        let limit = vocabulary().render.shape_path_commands_max;
        let mut xml = String::from(
            r#"<a:custGeom xmlns:a="http://schemas.openxmlformats.org/drawingml/2006/main"><a:pathLst><a:path><a:moveTo><a:pt x="0" y="0"/></a:moveTo>"#,
        );
        for _ in 0..=limit {
            xml.push_str(r#"<a:lnTo><a:pt x="0" y="0"/></a:lnTo>"#);
        }
        xml.push_str("</a:path></a:pathLst></a:custGeom>");
        let (root, _) = tree(xml.as_bytes()).expect("custom tree");
        assert_eq!(
            custom(&root, rect(10.0, 10.0)).expect_err("too many commands"),
            Fault::TooLarge
        );

        let mut empty = String::from(
            r#"<a:custGeom xmlns:a="http://schemas.openxmlformats.org/drawingml/2006/main"><a:pathLst>"#,
        );
        for _ in 0..=limit {
            empty.push_str("<a:path/>");
        }
        empty.push_str("</a:pathLst></a:custGeom>");
        let (root, _) = tree(empty.as_bytes()).expect("custom tree");
        assert_eq!(
            custom(&root, rect(10.0, 10.0)).expect_err("too many paths"),
            Fault::TooLarge
        );

        let depth = vocabulary().render.shape_formula_depth_max;
        let mut formula = String::from("1");
        for _ in 0..=depth {
            formula = format!("sin {formula} 0");
        }
        let xml = format!(
            r#"<a:custGeom xmlns:a="http://schemas.openxmlformats.org/drawingml/2006/main">
                <a:gdLst><a:gd name="deep" fmla="{formula}"/></a:gdLst>
                <a:pathLst><a:path><a:moveTo><a:pt x="0" y="0"/></a:moveTo></a:path></a:pathLst>
            </a:custGeom>"#
        );
        let (root, _) = tree(xml.as_bytes()).expect("custom tree");
        assert_eq!(
            custom(&root, rect(10.0, 10.0)).expect_err("deep formula"),
            Fault::Malformed
        );
    }
    #[test]
    fn a_vml_path_past_the_bound_across_separated_sets_is_refused() {
        let limit = vocabulary().render.shape_path_commands_max;
        let mut path = String::new();
        for _ in 0..=limit / 2 {
            path.push_str("m 0 0 l 1 1 e ");
        }
        let xml = format!(r#"<v:shape xmlns:v="urn:schemas-microsoft-com:vml" path="{path}"/>"#);
        let (root, _) = tree(xml.as_bytes()).expect("shape tree");
        assert_eq!(
            vml(&root, None, rect(10.0, 10.0)).expect_err("too many VML segments"),
            Fault::TooLarge
        );
    }

    #[test]
    fn a_vml_command_or_polyline_past_the_bound_is_refused() {
        let limit = vocabulary().render.shape_path_commands_max;
        let mut path = String::from("l ");
        for _ in 0..=limit {
            path.push_str("0 0 ");
        }
        let xml = format!(r#"<v:shape xmlns:v="urn:schemas-microsoft-com:vml" path="{path}"/>"#);
        let (root, _) = tree(xml.as_bytes()).expect("shape tree");
        assert_eq!(
            vml(&root, None, rect(10.0, 10.0)).expect_err("too many VML segments"),
            Fault::TooLarge
        );
        let mut points = String::new();
        for _ in 0..=limit {
            points.push_str("0,0 ");
        }
        let xml =
            format!(r#"<v:polyline xmlns:v="urn:schemas-microsoft-com:vml" points="{points}"/>"#);
        let (root, _) = tree(xml.as_bytes()).expect("polyline tree");
        assert_eq!(
            vml(&root, None, rect(10.0, 10.0)).expect_err("too many VML points"),
            Fault::TooLarge
        );
    }

    #[test]
    fn a_vml_coordinate_space_that_overflows_its_frame_is_refused() {
        let xml = r#"<v:shape xmlns:v="urn:schemas-microsoft-com:vml" coordsize="1e-320,10" path="m 0,0 l 1,1"/>"#;
        let (root, _) = tree(xml.as_bytes()).expect("shape tree");
        assert_eq!(
            vml(&root, None, rect(100.0, 100.0)).expect_err("overflowing scale"),
            Fault::Malformed
        );
    }

    #[test]
    fn every_published_preset_constructs_a_path() {
        for name in super::definitions::names() {
            let geometry = preset(name, &[], rect(120.0, 80.0))
                .unwrap_or_else(|fault| panic!("{name}: {fault:?}"));
            assert!(!geometry.paths.is_empty(), "{name} states no path");
        }
    }
}
