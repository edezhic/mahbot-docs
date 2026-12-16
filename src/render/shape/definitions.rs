//! The DrawingML preset shape definitions and the guide-formula language they state.
//!
//! The published table is parsed once into a map of neutral definitions: default adjustments,
//! ordered guide formulas, paths and the text rectangle. Formulas are prefix expressions with
//! angles in 60 000ths of a degree; the built-in guides are the standard's own names over the
//! shape's frame in points.

use std::collections::BTreeMap;
use std::iter::Peekable;
use std::str::SplitWhitespace;
use std::sync::LazyLock;

use super::geometry::Fault;
use super::{ANGLE_UNITS, FillShade};
use crate::render::xml::{Node, tree};
use crate::vocabulary::vocabulary;

/// One parsed preset shape definition.
#[derive(Clone, Debug)]
pub(crate) struct Definition {
    /// Default adjustment values, in document order.
    pub(crate) adjust: Vec<(String, f64)>,
    /// Guide formulas, in evaluation order.
    pub(crate) guides: Vec<(String, Formula)>,
    /// Paths, each with its coordinate space and paint flags.
    pub(crate) paths: Vec<PathDef>,
    /// The text rectangle, when the definition states one.
    pub(crate) text_rect: Option<RectDef>,
}

/// One path of a definition.
#[derive(Clone, Debug)]
pub(crate) struct PathDef {
    /// The path's x coordinate extent, when its coordinates are scaled to the frame.
    pub(crate) width: Option<f64>,
    /// The path's y coordinate extent, when its coordinates are scaled to the frame.
    pub(crate) height: Option<f64>,
    /// Whether the path is filled.
    pub(crate) fill: bool,
    /// Whether the path is stroked.
    pub(crate) stroke: bool,
    /// The shade the path's fill takes.
    pub(crate) shade: FillShade,
    /// The path commands.
    pub(crate) commands: Vec<Command>,
}

/// One path command.
#[derive(Clone, Debug)]
pub(crate) enum Command {
    /// Start a subpath at a point.
    Move(Value, Value),
    /// A straight line to a point.
    Line(Value, Value),
    /// A cubic Bézier through two controls to an end.
    Cubic {
        /// The first control point.
        first: (Value, Value),
        /// The second control point.
        second: (Value, Value),
        /// The end point.
        end: (Value, Value),
    },
    /// A quadratic Bézier through one control to an end.
    Quad {
        /// The control point.
        control: (Value, Value),
        /// The end point.
        end: (Value, Value),
    },
    /// An elliptical arc: radii, start angle and sweep angle in 60 000ths of a degree.
    Arc {
        /// The x radius.
        w_r: Value,
        /// The y radius.
        h_r: Value,
        /// The start angle.
        start: Value,
        /// The sweep angle.
        sweep: Value,
    },
    /// Close the current subpath.
    Close,
}

/// The text rectangle's four edges.
#[derive(Clone, Debug)]
pub(crate) struct RectDef {
    /// The left edge.
    pub(crate) l: Value,
    /// The top edge.
    pub(crate) t: Value,
    /// The right edge.
    pub(crate) r: Value,
    /// The bottom edge.
    pub(crate) b: Value,
}

/// A numeric literal or a guide name.
#[derive(Clone, Debug)]
pub(crate) enum Value {
    /// A literal number.
    Number(f64),
    /// A guide's name.
    Guide(String),
}

impl Value {
    /// Parse one token as a number or a guide name.
    pub(crate) fn parse(text: &str) -> Result<Self, Fault> {
        let text = text.trim();
        if text.is_empty() || text.chars().any(char::is_whitespace) {
            return Err(Fault::Malformed);
        }
        if let Ok(number) = text.parse::<f64>()
            && number.is_finite()
        {
            return Ok(Self::Number(number));
        }
        Ok(Self::Guide(text.to_string()))
    }

    /// Evaluate the value against a guide environment.
    pub(crate) fn eval(&self, env: &BTreeMap<String, f64>) -> Result<f64, Fault> {
        match self {
            Self::Number(number) => Ok(*number),
            Self::Guide(name) => env.get(name).copied().ok_or(Fault::Malformed),
        }
    }
}

/// A parsed guide formula.
#[derive(Clone, Debug)]
pub(crate) enum Formula {
    /// A literal number.
    Number(f64),
    /// A reference to an earlier guide or an adjustment.
    Guide(String),
    /// An operator applied to its operands.
    Apply(Operator, Vec<Formula>),
}

/// The guide-formula operators.
#[derive(Clone, Copy, Debug)]
pub(crate) enum Operator {
    /// The operand itself.
    Val,
    /// Clamp the middle operand between the outer two.
    Pin,
    /// Alternating multiply and divide over the operands.
    MulDiv,
    /// Alternating add and subtract over the operands.
    AddSub,
    /// The sum of the first two divided by the third.
    PlusDiv,
    /// Choose the second operand when the first is positive, the third otherwise.
    If,
    /// Scale by the sine of an angle.
    Sin,
    /// Scale by the cosine of an angle.
    Cos,
    /// Scale by the tangent of an angle.
    Tan,
    /// The angle of a vector in 60 000ths of a degree.
    At2,
    /// A radius scaled by the cosine of atan2 of the last two operands.
    Cat2,
    /// A radius scaled by the sine of atan2 of the last two operands.
    Sat2,
    /// The larger of two operands.
    Max,
    /// The smaller of two operands.
    Min,
    /// The absolute value.
    Abs,
    /// The square root, zero when the operand is negative.
    Sqrt,
    /// The Euclidean norm of the three operands.
    Mod,
}

impl Formula {
    /// Parse a prefix formula, bounded by the vocabulary's nesting depth.
    pub(crate) fn parse(text: &str) -> Result<Self, Fault> {
        let mut tokens = text.split_whitespace().peekable();
        let formula = parse_expr(&mut tokens, 0_usize)?;
        if tokens.next().is_some() {
            return Err(Fault::Malformed);
        }
        Ok(formula)
    }

    /// Evaluate the formula against a guide environment.
    pub(crate) fn eval(&self, env: &BTreeMap<String, f64>) -> Result<f64, Fault> {
        let value = match self {
            Self::Number(number) => *number,
            Self::Guide(name) => env.get(name).copied().ok_or(Fault::Malformed)?,
            Self::Apply(operator, args) => eval_operator(*operator, args, env)?,
        };
        if !value.is_finite() {
            return Err(Fault::Malformed);
        }
        Ok(value)
    }
}

/// Parse one prefix expression at a nesting level.
fn parse_expr(tokens: &mut Peekable<SplitWhitespace<'_>>, level: usize) -> Result<Formula, Fault> {
    let token = tokens.next().ok_or(Fault::Malformed)?;
    if let Some(operator) = operator_of(token) {
        if level >= vocabulary().render.shape_formula_depth_max {
            return Err(Fault::Malformed);
        }
        let mut args = Vec::new();
        match operator {
            Operator::MulDiv | Operator::AddSub => {
                while tokens.peek().is_some() {
                    args.push(parse_expr(tokens, level + 1)?);
                }
                if args.len() < 3 {
                    return Err(Fault::Malformed);
                }
            }
            _ => {
                let count = fixed_arity(operator).ok_or(Fault::Malformed)?;
                for _ in 0..count {
                    args.push(parse_expr(tokens, level + 1)?);
                }
            }
        }
        return Ok(Formula::Apply(operator, args));
    }
    if let Ok(number) = token.parse::<f64>()
        && number.is_finite()
    {
        return Ok(Formula::Number(number));
    }
    Ok(Formula::Guide(token.to_string()))
}

/// The fixed number of operands an operator takes; `None` for the variable-arity operators.
fn fixed_arity(operator: Operator) -> Option<usize> {
    Some(match operator {
        Operator::Val | Operator::Abs | Operator::Sqrt => 1,
        Operator::Sin
        | Operator::Cos
        | Operator::Tan
        | Operator::At2
        | Operator::Max
        | Operator::Min => 2,
        Operator::Pin
        | Operator::PlusDiv
        | Operator::If
        | Operator::Cat2
        | Operator::Sat2
        | Operator::Mod => 3,
        Operator::MulDiv | Operator::AddSub => return None,
    })
}

/// Match an operator spelling.
fn operator_of(token: &str) -> Option<Operator> {
    Some(match token {
        "val" => Operator::Val,
        "pin" => Operator::Pin,
        "*/" => Operator::MulDiv,
        "+-" => Operator::AddSub,
        "+/" => Operator::PlusDiv,
        "?:" => Operator::If,
        "sin" => Operator::Sin,
        "cos" => Operator::Cos,
        "tan" => Operator::Tan,
        "at2" => Operator::At2,
        "cat2" => Operator::Cat2,
        "sat2" => Operator::Sat2,
        "max" => Operator::Max,
        "min" => Operator::Min,
        "abs" => Operator::Abs,
        "sqrt" => Operator::Sqrt,
        "mod" => Operator::Mod,
        _ => return None,
    })
}

/// Evaluate one operator's operands.
#[expect(
    clippy::too_many_lines,
    reason = "one arm for each operator in the formula language, stated once here"
)]
fn eval_operator(
    operator: Operator,
    args: &[Formula],
    env: &BTreeMap<String, f64>,
) -> Result<f64, Fault> {
    match operator {
        Operator::Val => {
            let [a] = args else {
                return Err(Fault::Malformed);
            };
            a.eval(env)
        }
        Operator::Pin => {
            let [low, value, high] = args else {
                return Err(Fault::Malformed);
            };
            let low = low.eval(env)?;
            let value = value.eval(env)?;
            let high = high.eval(env)?;
            Ok(if value < low {
                low
            } else if value > high {
                high
            } else {
                value
            })
        }
        Operator::MulDiv => {
            let mut result = 0.0;
            for (index, arg) in args.iter().enumerate() {
                let value = arg.eval(env)?;
                if index == 0 {
                    result = value;
                } else if index % 2 == 0 {
                    if value == 0.0 {
                        result = 0.0;
                    } else {
                        result /= value;
                    }
                } else {
                    result *= value;
                }
            }
            Ok(result)
        }
        Operator::AddSub => {
            let mut result = 0.0;
            for (index, arg) in args.iter().enumerate() {
                let value = arg.eval(env)?;
                if index == 0 {
                    result = value;
                } else if index % 2 == 0 {
                    result -= value;
                } else {
                    result += value;
                }
            }
            Ok(result)
        }
        Operator::PlusDiv => {
            let [a, b, c] = args else {
                return Err(Fault::Malformed);
            };
            let a = a.eval(env)?;
            let b = b.eval(env)?;
            let c = c.eval(env)?;
            Ok(if c == 0.0 { 0.0 } else { (a + b) / c })
        }
        Operator::If => {
            let [condition, then_value, else_value] = args else {
                return Err(Fault::Malformed);
            };
            if condition.eval(env)? > 0.0 {
                then_value.eval(env)
            } else {
                else_value.eval(env)
            }
        }
        Operator::Sin | Operator::Cos | Operator::Tan => {
            let [scale, angle] = args else {
                return Err(Fault::Malformed);
            };
            let scale = scale.eval(env)?;
            let radians = (angle.eval(env)? / ANGLE_UNITS).to_radians();
            Ok(match operator {
                Operator::Sin => scale * radians.sin(),
                Operator::Cos => scale * radians.cos(),
                _ => scale * radians.tan(),
            })
        }
        Operator::At2 => {
            let [x, y] = args else {
                return Err(Fault::Malformed);
            };
            let x = x.eval(env)?;
            let y = y.eval(env)?;
            Ok(y.atan2(x).to_degrees() * ANGLE_UNITS)
        }
        Operator::Cat2 | Operator::Sat2 => {
            let [radius, y, z] = args else {
                return Err(Fault::Malformed);
            };
            let radius = radius.eval(env)?;
            let y = y.eval(env)?;
            let z = z.eval(env)?;
            let angle = z.atan2(y);
            Ok(if matches!(operator, Operator::Cat2) {
                radius * angle.cos()
            } else {
                radius * angle.sin()
            })
        }
        Operator::Max | Operator::Min => {
            let [a, b] = args else {
                return Err(Fault::Malformed);
            };
            let a = a.eval(env)?;
            let b = b.eval(env)?;
            Ok(if matches!(operator, Operator::Max) {
                a.max(b)
            } else {
                a.min(b)
            })
        }
        Operator::Abs => {
            let [a] = args else {
                return Err(Fault::Malformed);
            };
            Ok(a.eval(env)?.abs())
        }
        Operator::Sqrt => {
            let [a] = args else {
                return Err(Fault::Malformed);
            };
            let value = a.eval(env)?;
            Ok(if value <= 0.0 { 0.0 } else { value.sqrt() })
        }
        Operator::Mod => {
            let [x, y, z] = args else {
                return Err(Fault::Malformed);
            };
            let x = x.eval(env)?;
            let y = y.eval(env)?;
            let z = z.eval(env)?;
            Ok((x * x + y * y + z * z).sqrt())
        }
    }
}

/// The built-in guide names for a frame in points.
pub(crate) fn base_guides(width: f64, height: f64) -> BTreeMap<String, f64> {
    let mut env = BTreeMap::new();
    let shortest = width.min(height);
    let longest = width.max(height);
    let mut insert = |name: &str, value: f64| {
        env.insert(name.to_string(), value);
    };
    insert("l", 0.0);
    insert("t", 0.0);
    insert("r", width);
    insert("b", height);
    insert("w", width);
    insert("h", height);
    insert("hc", width / 2.0);
    insert("vc", height / 2.0);
    insert("ss", shortest);
    insert("ls", longest);
    for (name, divisor) in [
        ("wd2", 2.0),
        ("wd3", 3.0),
        ("wd4", 4.0),
        ("wd5", 5.0),
        ("wd6", 6.0),
        ("wd8", 8.0),
        ("wd10", 10.0),
        ("wd12", 12.0),
        ("wd32", 32.0),
    ] {
        insert(name, width / divisor);
    }
    for (name, divisor) in [
        ("hd2", 2.0),
        ("hd3", 3.0),
        ("hd4", 4.0),
        ("hd5", 5.0),
        ("hd6", 6.0),
        ("hd8", 8.0),
        ("hd10", 10.0),
        ("hd12", 12.0),
        ("hd32", 32.0),
    ] {
        insert(name, height / divisor);
    }
    for (name, divisor) in [
        ("ssd2", 2.0),
        ("ssd4", 4.0),
        ("ssd6", 6.0),
        ("ssd8", 8.0),
        ("ssd16", 16.0),
        ("ssd32", 32.0),
    ] {
        insert(name, shortest / divisor);
    }
    for (name, value) in [
        ("cd2", 10_800_000.0),
        ("cd4", 5_400_000.0),
        ("cd8", 2_700_000.0),
        ("3cd4", 16_200_000.0),
        ("3cd8", 8_100_000.0),
        ("5cd8", 13_500_000.0),
        ("7cd8", 18_900_000.0),
    ] {
        insert(name, value);
    }
    env
}

/// The embedded preset definitions, parsed once; an unreadable embedded table leaves no presets
/// rather than panicking in the renderer.
static DEFINITIONS: LazyLock<BTreeMap<String, Definition>> =
    LazyLock::new(|| embedded_definitions().unwrap_or_default());

/// Parse the embedded preset shape definitions.
fn embedded_definitions() -> Option<BTreeMap<String, Definition>> {
    let source = include_str!("../../../assets/shape-definitions/presetShapeDefinitions.xml");
    let bytes = source.strip_prefix('\u{feff}').unwrap_or(source).as_bytes();
    let (root, _) = tree(bytes).ok()?;
    let mut definitions = BTreeMap::new();
    for shape in &root.children {
        let Ok(definition) = parse_definition(shape, None) else {
            continue;
        };
        let name = shape
            .name
            .strip_prefix("{}")
            .unwrap_or(shape.name.as_str())
            .to_string();
        definitions.insert(name, definition);
    }
    Some(definitions)
}

/// Look up a preset shape definition by name.
pub(crate) fn get(name: &str) -> Option<&'static Definition> {
    DEFINITIONS.get(name)
}

/// Every unique preset shape name, sorted.
#[cfg(test)]
pub(crate) fn names() -> Vec<&'static str> {
    DEFINITIONS.keys().map(String::as_str).collect()
}

/// Parse an `a:custGeom` element into the same definition shape, bounded by the vocabulary.
pub(crate) fn custom_definition(node: &Node) -> Result<Definition, Fault> {
    parse_definition(node, Some(vocabulary().render.shape_path_commands_max))
}

/// Parse the children common to a preset shape and a custom geometry.
fn parse_definition(node: &Node, command_limit: Option<usize>) -> Result<Definition, Fault> {
    let path_list = node.child("a:pathLst").ok_or(Fault::Malformed)?;
    Ok(Definition {
        adjust: adjustments(node.child("a:avLst"))?,
        guides: parse_guides(node.child("a:gdLst"))?,
        paths: parse_path_list(path_list, command_limit)?,
        text_rect: parse_rect(node.child("a:rect"))?,
    })
}

/// Parse an `a:avLst` element's adjustment overrides or defaults.
pub(crate) fn adjustments(node: Option<&Node>) -> Result<Vec<(String, f64)>, Fault> {
    let Some(node) = node else {
        return Ok(Vec::new());
    };
    let mut adjustments = Vec::new();
    for gd in node.children_named("a:gd") {
        let name = gd.attribute("name").ok_or(Fault::Malformed)?.to_string();
        let formula = Formula::parse(gd.attribute("fmla").ok_or(Fault::Malformed)?)?;
        let value = formula.eval(&BTreeMap::new())?;
        adjustments.push((name, value));
    }
    Ok(adjustments)
}

/// Parse an `a:gdLst` element's guide formulas.
fn parse_guides(node: Option<&Node>) -> Result<Vec<(String, Formula)>, Fault> {
    let Some(node) = node else {
        return Ok(Vec::new());
    };
    let mut guides = Vec::new();
    for gd in node.children_named("a:gd") {
        let name = gd.attribute("name").ok_or(Fault::Malformed)?.to_string();
        let formula = Formula::parse(gd.attribute("fmla").ok_or(Fault::Malformed)?)?;
        guides.push((name, formula));
    }
    Ok(guides)
}

/// Parse an optional `a:rect` element.
fn parse_rect(node: Option<&Node>) -> Result<Option<RectDef>, Fault> {
    let Some(node) = node else {
        return Ok(None);
    };
    Ok(Some(RectDef {
        l: Value::parse(node.attribute("l").ok_or(Fault::Malformed)?)?,
        t: Value::parse(node.attribute("t").ok_or(Fault::Malformed)?)?,
        r: Value::parse(node.attribute("r").ok_or(Fault::Malformed)?)?,
        b: Value::parse(node.attribute("b").ok_or(Fault::Malformed)?)?,
    }))
}

/// Parse an `a:pathLst` element's paths, refusing more commands than the stated bound.
fn parse_path_list(node: &Node, command_limit: Option<usize>) -> Result<Vec<PathDef>, Fault> {
    let mut paths = Vec::new();
    let mut commands = 0_usize;
    for path in node.children_named("a:path") {
        commands += 1;
        if command_limit.is_some_and(|limit| commands > limit) {
            return Err(Fault::TooLarge);
        }
        paths.push(parse_path(path, &mut commands, command_limit)?);
    }
    Ok(paths)
}

/// Parse one `a:path` element.
fn parse_path(
    node: &Node,
    command_count: &mut usize,
    command_limit: Option<usize>,
) -> Result<PathDef, Fault> {
    let width = parse_optional_number(node.attribute("w"))?;
    let height = parse_optional_number(node.attribute("h"))?;
    let (fill, shade) = match node.attribute("fill") {
        None | Some("norm") => (true, FillShade::Normal),
        Some("none") => (false, FillShade::Normal),
        Some("lighten") => (true, FillShade::Lighten),
        Some("lightenLess") => (true, FillShade::LightenLess),
        Some("darken") => (true, FillShade::Darken),
        Some("darkenLess") => (true, FillShade::DarkenLess),
        Some(_) => return Err(Fault::Malformed),
    };
    let stroke = match node.attribute("stroke").map(str::trim) {
        None | Some("true" | "1") => true,
        Some("false" | "0") => false,
        Some(_) => return Err(Fault::Malformed),
    };
    let mut commands = Vec::new();
    for child in &node.children {
        let command = match child.name.as_str() {
            "a:moveTo" => {
                let (x, y) = one_point(child)?;
                Command::Move(x, y)
            }
            "a:lnTo" => {
                let (x, y) = one_point(child)?;
                Command::Line(x, y)
            }
            "a:cubicBezTo" => {
                let found = points(child)?;
                let [first, second, end] = found.as_slice() else {
                    return Err(Fault::Malformed);
                };
                Command::Cubic {
                    first: first.clone(),
                    second: second.clone(),
                    end: end.clone(),
                }
            }
            "a:quadBezTo" => {
                let found = points(child)?;
                let [control, end] = found.as_slice() else {
                    return Err(Fault::Malformed);
                };
                Command::Quad {
                    control: control.clone(),
                    end: end.clone(),
                }
            }
            "a:arcTo" => Command::Arc {
                w_r: Value::parse(child.attribute("wR").ok_or(Fault::Malformed)?)?,
                h_r: Value::parse(child.attribute("hR").ok_or(Fault::Malformed)?)?,
                start: Value::parse(child.attribute("stAng").ok_or(Fault::Malformed)?)?,
                sweep: Value::parse(child.attribute("swAng").ok_or(Fault::Malformed)?)?,
            },
            "a:close" => Command::Close,
            _ => return Err(Fault::Malformed),
        };
        *command_count += 1;
        if let Some(limit) = command_limit
            && *command_count > limit
        {
            return Err(Fault::TooLarge);
        }
        commands.push(command);
    }
    Ok(PathDef {
        width,
        height,
        fill,
        stroke,
        shade,
        commands,
    })
}

/// Parse an optional numeric attribute.
fn parse_optional_number(text: Option<&str>) -> Result<Option<f64>, Fault> {
    match text {
        None => Ok(None),
        Some(text) => Ok(Some(crate::render::parsed(text).ok_or(Fault::Malformed)?)),
    }
}

/// Every `a:pt` child of a command, in order.
fn points(node: &Node) -> Result<Vec<(Value, Value)>, Fault> {
    node.children_named("a:pt").map(point).collect()
}

/// The single `a:pt` child of a command.
fn one_point(node: &Node) -> Result<(Value, Value), Fault> {
    let found = points(node)?;
    let [point] = found.as_slice() else {
        return Err(Fault::Malformed);
    };
    Ok(point.clone())
}

/// Parse one `a:pt` element.
fn point(node: &Node) -> Result<(Value, Value), Fault> {
    Ok((
        Value::parse(node.attribute("x").ok_or(Fault::Malformed)?)?,
        Value::parse(node.attribute("y").ok_or(Fault::Malformed)?)?,
    ))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn eval(text: &str, env: &BTreeMap<String, f64>) -> f64 {
        Formula::parse(text)
            .expect("a formula")
            .eval(env)
            .expect("a value")
    }

    #[test]
    fn the_embedded_shape_definitions_match_their_recorded_digest() {
        use sha2::Digest as _;
        let source = include_str!("../../../assets/shape-definitions/presetShapeDefinitions.xml");
        let sources: serde_json::Value = serde_json::from_str(include_str!(
            "../../../assets/shape-definitions/sources.json"
        ))
        .expect("the sources record parses");
        let recorded = sources["sha256"].as_str().expect("the recorded digest");
        assert_eq!(
            format!("{:x}", sha2::Sha256::digest(source.as_bytes())),
            recorded
        );
    }

    #[test]
    fn every_embedded_shape_definition_parses() {
        let source = include_str!("../../../assets/shape-definitions/presetShapeDefinitions.xml");
        let bytes = source.strip_prefix('\u{feff}').unwrap_or(source).as_bytes();
        let (root, _) = tree(bytes).expect("the embedded definitions parse");
        for shape in &root.children {
            let name = shape.name.strip_prefix("{}").unwrap_or(shape.name.as_str());
            assert!(
                get(name).is_some(),
                "{name} is parsed from the published table"
            );
        }
    }

    #[test]
    fn operators_follow_drawingml_arithmetic() {
        let mut env = BTreeMap::new();
        env.insert("a".to_string(), 10.0);
        env.insert("b".to_string(), 4.0);
        env.insert("c".to_string(), 2.0);
        env.insert("d".to_string(), 5.0);
        assert!(
            (eval("+- a b c d", &env) - 17.0).abs() < 1e-9,
            "a + b - c + d"
        );
        assert!((eval("*/ a b c", &env) - 20.0).abs() < 1e-9, "a * b / c");
        assert!(
            (eval("*/ a b c d", &env) - 100.0).abs() < 1e-9,
            "a * b / c * d"
        );
        assert!((eval("+/ a b c", &env) - 7.0).abs() < 1e-9, "(a + b) / c");
        assert!(
            (eval("+/ a b 0", &env)).abs() < 1e-9,
            "divide by zero yields zero"
        );
        assert!(
            (eval("*/ a b 0", &env)).abs() < 1e-9,
            "divide by zero yields zero"
        );
        assert!(
            (eval("?: 1 7 9", &env) - 7.0).abs() < 1e-9,
            "a positive condition"
        );
        assert!(
            (eval("?: 0 7 9", &env) - 9.0).abs() < 1e-9,
            "a zero condition"
        );
        assert!(
            (eval("?: -2 7 9", &env) - 9.0).abs() < 1e-9,
            "a negative condition"
        );
        assert!(
            (eval("pin 2 a 8", &env) - 8.0).abs() < 1e-9,
            "clamped to the high edge"
        );
        assert!(
            (eval("pin 2 6 8", &env) - 6.0).abs() < 1e-9,
            "left inside the range"
        );
        assert!((eval("max a b", &env) - 10.0).abs() < 1e-9, "max");
        assert!((eval("min a b", &env) - 4.0).abs() < 1e-9, "min");
        assert!((eval("abs -3", &env) - 3.0).abs() < 1e-9, "abs");
        assert!((eval("sqrt 9", &env) - 3.0).abs() < 1e-9, "sqrt");
        assert!((eval("sqrt -9", &env)).abs() < 1e-9, "sqrt clamps at zero");
        assert!(
            (eval("mod 3 4 0", &env) - 5.0).abs() < 1e-9,
            "the Euclidean norm"
        );
        assert!(
            (eval("mod 2 3 6", &env) - 7.0).abs() < 1e-9,
            "the three-dimensional norm"
        );
    }

    #[test]
    fn trigonometric_operators_use_drawingml_angle_units() {
        let env = BTreeMap::new();
        assert!(
            (eval("sin 100 5400000", &env) - 100.0).abs() < 1e-9,
            "sin 90 degrees"
        );
        assert!(
            (eval("cos 100 10800000", &env) + 100.0).abs() < 1e-9,
            "cos 180 degrees"
        );
        assert!(
            (eval("tan 2 2700000", &env) - 2.0).abs() < 1e-9,
            "tan 45 degrees"
        );
        assert!(
            (eval("at2 1 0", &env)).abs() < 1e-9,
            "atan2 of the positive x axis"
        );
        assert!(
            (eval("at2 0 1", &env) - 5_400_000.0).abs() < 1e-9,
            "atan2 of the positive y axis"
        );
        assert!(
            (eval("cat2 100 1 0", &env) - 100.0).abs() < 1e-9,
            "cat2 of the x axis"
        );
        assert!(
            (eval("sat2 100 0 1", &env) - 100.0).abs() < 1e-9,
            "sat2 of the y axis"
        );
    }

    #[test]
    fn an_unknown_operator_or_name_is_malformed() {
        assert_eq!(
            Formula::parse("wat 1 2").expect_err("trailing tokens"),
            Fault::Malformed,
            "an unknown operator leaves operands unread"
        );
        assert_eq!(
            Formula::parse("not_a_guide")
                .expect("a bare name is a guide reference")
                .eval(&BTreeMap::new())
                .expect_err("the name is unknown"),
            Fault::Malformed,
            "an unknown name is malformed"
        );
    }

    #[test]
    fn a_formula_deeper_than_the_bound_is_malformed() {
        let depth = vocabulary().render.shape_formula_depth_max;
        let mut text = String::from("1");
        for _ in 0..=depth {
            text = format!("sin {text} 0");
        }
        assert_eq!(
            Formula::parse(&text).expect_err("past the bound"),
            Fault::Malformed,
            "nesting past the bound is refused"
        );
    }
}
