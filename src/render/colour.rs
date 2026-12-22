//! DrawingML colour choices and modifiers, resolved to an [`Ink`].
//!
//! A colour choice starts from a preset, system, scheme or literal colour and then applies its
//! modifier children in document order. The decisions this reader states:
//!
//! - an eight-digit `a:srgbClr` is `RRGGBBAA`; a six-digit one is opaque;
//! - `a:scrgbClr` channels are linear-light and converted to sRGB;
//! - `a:gamma` and `a:invGamma` are the `1/2.2` and `2.2` powers of a clamped channel;
//! - `a:gray` uses Rec. 709 weights on the sRGB channels;
//! - preset names match case-insensitively against the standard HTML/SVG names and the
//!   ECMA-376 abbreviations (`dk…`, `lt…`, `med…`);
//! - `a:sysClr` without `lastClr` knows only `window` and `windowText`.
//!
//! Colours and alpha are clamped to `0.0..=1.0` after each step.

use std::collections::BTreeMap;

use crate::render::page::{self, Colour, Ink};
use crate::render::xml::Node;

/// The angle units of one DrawingML degree: 60 000ths of a degree.
pub(crate) const ANGLE_UNITS: f64 = crate::render::page::ROTATION_UNITS;
/// The percentage units of one whole DrawingML percentage.
pub(crate) const PERCENT_UNITS: f64 = 100_000.0;

/// A theme's colour scheme, by each slot's local name (`dk1`, `lt1`, `accent1`, …).
#[derive(Clone, Debug, Default, PartialEq)]
pub(crate) struct Scheme {
    slots: BTreeMap<String, Colour>,
}

impl Scheme {
    /// The slots `theme` states under `a:themeElements/a:clrScheme`.
    ///
    /// Each slot is resolved with an empty scheme and map, so its own `srgbClr`, `sysClr`,
    /// `prstClr`, `scrgbClr` or `hslClr` child is enough to state a colour.
    pub(crate) fn read(theme: &Node) -> Self {
        let mut scheme = Self::default();
        let Some(colours) = theme
            .child("a:themeElements")
            .and_then(|elements| elements.child("a:clrScheme"))
        else {
            return scheme;
        };
        let empty_scheme = Self::default();
        let empty_map = BTreeMap::new();
        for slot in &colours.children {
            let Some(ink) = slot
                .children
                .iter()
                .find_map(|child| read(child, &empty_scheme, &empty_map, None))
            else {
                continue;
            };
            let name = slot.name.strip_prefix("a:").unwrap_or(&slot.name);
            scheme.slots.insert(name.to_string(), ink.colour);
        }
        scheme
    }

    /// The colour the scheme states for `name`.
    pub(crate) fn slot(&self, name: &str) -> Option<Colour> {
        self.slots.get(name).copied()
    }
}

/// A DrawingML percentage as a fraction where `100%` is `1.0`, in either spelling: a number in
/// thousandths of a percent (`50000`) or a number ending in `%` (`50%`).
pub(crate) fn parse_percentage(value: &str) -> Option<f64> {
    let text = value.trim();
    if let Some(percent) = text.strip_suffix('%') {
        crate::render::parsed(percent).map(|value| value / 100.0)
    } else {
        crate::render::parsed(text).map(|value| value / PERCENT_UNITS)
    }
}

/// The colour `element` states, with its modifiers applied in document order.
///
/// `map` translates a logical slot (`tx1`, `bg1`, …) to a scheme slot before `scheme` is asked for
/// it; `phClr` resolves to `placeholder`. `None` for an unknown choice or an unresolvable slot.
pub(crate) fn read(
    element: &Node,
    scheme: &Scheme,
    map: &BTreeMap<String, String>,
    placeholder: Option<Ink>,
) -> Option<Ink> {
    let mut ink = bounded(base(element, scheme, map, placeholder)?);
    for child in &element.children {
        apply_modifier(&mut ink, child)?;
        ink = bounded(ink);
    }
    Some(ink)
}

/// The starting colour `element` states, before its modifiers.
fn base(
    element: &Node,
    scheme: &Scheme,
    map: &BTreeMap<String, String>,
    placeholder: Option<Ink>,
) -> Option<Ink> {
    match element.name.as_str() {
        "a:srgbClr" => {
            let (colour, alpha) = page::rgba(element.attribute("val"))?;
            Some(Ink { colour, alpha })
        }
        "a:scrgbClr" => {
            let channel = |name: &str| {
                element
                    .attribute(name)
                    .and_then(parse_percentage)
                    .map(linear_to_srgb)
            };
            Some(Ink::opaque([channel("r")?, channel("g")?, channel("b")?]))
        }
        "a:hslClr" => {
            let hue = match element.attribute("hue") {
                Some(value) => parse_angle(value)?,
                None => 0.0,
            };
            let saturation = element.attribute("sat").and_then(parse_percentage)?;
            let luminance = element.attribute("lum").and_then(parse_percentage)?;
            Some(Ink::opaque(rgb(hue, saturation, luminance)))
        }
        "a:sysClr" => element
            .attribute("lastClr")
            .and_then(|last| page::rgba(Some(last)).map(|(colour, _)| Ink::opaque(colour)))
            .or_else(|| match element.attribute("val")? {
                "window" => Some(Ink::opaque([1.0, 1.0, 1.0])),
                "windowText" => Some(Ink::opaque([0.0, 0.0, 0.0])),
                _ => None,
            }),
        "a:prstClr" => element.attribute("val").and_then(preset).map(Ink::opaque),
        "a:schemeClr" => {
            let slot = element.attribute("val")?;
            if slot == "phClr" {
                return placeholder;
            }
            let mapped = map.get(slot).map_or(slot, String::as_str);
            scheme.slot(mapped).map(Ink::opaque)
        }
        _ => None,
    }
}

/// A linear-light sRGB channel converted to sRGB, clamped to `0.0..=1.0`.
fn linear_to_srgb(channel: f64) -> f64 {
    let channel = channel.clamp(0.0, 1.0);
    let converted = if channel <= 0.003_130_8 {
        12.92 * channel
    } else {
        1.055 * channel.powf(1.0 / 2.4) - 0.055
    };
    converted.clamp(0.0, 1.0)
}

/// An ST_Angle in degrees.
fn parse_angle(value: &str) -> Option<f64> {
    crate::render::parsed(value).map(|angle| angle / ANGLE_UNITS)
}

/// Apply one modifier child to `ink`; an unknown child is ignored and a malformed known one fails.
fn apply_modifier(ink: &mut Ink, node: &Node) -> Option<()> {
    let value = || node.attribute("val");
    match node.name.as_str() {
        "a:alpha" => ink.alpha = parse_percentage(value()?)?,
        "a:alphaMod" => ink.alpha *= parse_percentage(value()?)?,
        "a:alphaOff" => ink.alpha += parse_percentage(value()?)?,
        "a:red" => ink.colour[0] = parse_percentage(value()?)?,
        "a:redMod" => ink.colour[0] *= parse_percentage(value()?)?,
        "a:redOff" => ink.colour[0] += parse_percentage(value()?)?,
        "a:green" => ink.colour[1] = parse_percentage(value()?)?,
        "a:greenMod" => ink.colour[1] *= parse_percentage(value()?)?,
        "a:greenOff" => ink.colour[1] += parse_percentage(value()?)?,
        "a:blue" => ink.colour[2] = parse_percentage(value()?)?,
        "a:blueMod" => ink.colour[2] *= parse_percentage(value()?)?,
        "a:blueOff" => ink.colour[2] += parse_percentage(value()?)?,
        "a:hue" => {
            let hue = parse_angle(value()?)?;
            with_hsl(ink, |_, saturation, luminance| (hue, saturation, luminance));
        }

        "a:hueMod" => {
            let share = parse_percentage(value()?)?;
            with_hsl(ink, |hue, saturation, luminance| {
                (hue * share, saturation, luminance)
            });
        }
        "a:hueOff" => {
            let offset = parse_angle(value()?)?;
            with_hsl(ink, |hue, saturation, luminance| {
                (hue + offset, saturation, luminance)
            });
        }
        "a:sat" => {
            let saturation = parse_percentage(value()?)?;
            with_hsl(ink, |hue, _, luminance| (hue, saturation, luminance));
        }
        "a:satMod" => {
            let share = parse_percentage(value()?)?;
            with_hsl(ink, |hue, saturation, luminance| {
                (hue, saturation * share, luminance)
            });
        }
        "a:satOff" => {
            let offset = parse_percentage(value()?)?;
            with_hsl(ink, |hue, saturation, luminance| {
                (hue, saturation + offset, luminance)
            });
        }
        "a:lum" => {
            let luminance = parse_percentage(value()?)?;
            with_hsl(ink, |hue, saturation, _| (hue, saturation, luminance));
        }
        "a:lumMod" => {
            let share = parse_percentage(value()?)?;
            with_hsl(ink, |hue, saturation, luminance| {
                (hue, saturation, luminance * share)
            });
        }
        "a:lumOff" => {
            let offset = parse_percentage(value()?)?;
            with_hsl(ink, |hue, saturation, luminance| {
                (hue, saturation, luminance + offset)
            });
        }
        "a:tint" => {
            let share = parse_percentage(value()?)?;
            ink.colour = blend(ink.colour, share, 1.0);
        }
        "a:shade" => {
            let share = parse_percentage(value()?)?;
            ink.colour = blend(ink.colour, share, 0.0);
        }
        "a:comp" => {
            with_hsl(ink, |hue, saturation, luminance| {
                (hue + 180.0, saturation, luminance)
            });
        }
        "a:inv" => ink.colour = ink.colour.map(|channel| 1.0 - channel),
        "a:gray" => {
            let [red, green, blue] = ink.colour;
            let gray = 0.212_6 * red + 0.715_2 * green + 0.072_2 * blue;
            ink.colour = [gray, gray, gray];
        }
        "a:gamma" => {
            ink.colour = ink
                .colour
                .map(|channel| channel.clamp(0.0, 1.0).powf(1.0 / 2.2));
        }
        "a:invGamma" => {
            ink.colour = ink.colour.map(|channel| channel.clamp(0.0, 1.0).powf(2.2));
        }
        _ => {}
    }
    Some(())
}

/// Apply `change` to the hue, saturation and luminance of `ink`'s colour.
fn with_hsl(ink: &mut Ink, change: impl FnOnce(f64, f64, f64) -> (f64, f64, f64)) {
    let (hue, saturation, luminance) = hsl(ink.colour);
    let (hue, saturation, luminance) = change(hue, saturation, luminance);
    ink.colour = rgb(hue, saturation, luminance);
}

/// Keep `share` of `colour` and fill the rest with `rest`.
fn blend(colour: Colour, share: f64, rest: f64) -> Colour {
    let keep = share.clamp(0.0, 1.0);
    colour.map(|channel| channel * keep + rest * (1.0 - keep))
}

/// Clamp every channel and the alpha to `0.0..=1.0`.
fn bounded(mut ink: Ink) -> Ink {
    for channel in &mut ink.colour {
        *channel = channel.clamp(0.0, 1.0);
    }
    ink.alpha = ink.alpha.clamp(0.0, 1.0);
    ink
}

/// The hue in degrees, saturation and luminance of `colour`.
fn hsl([red, green, blue]: Colour) -> (f64, f64, f64) {
    let most = red.max(green).max(blue);
    let least = red.min(green).min(blue);
    let luminance = f64::midpoint(most, least);
    let span = most - least;
    if span <= f64::EPSILON {
        return (0.0, 0.0, luminance);
    }
    let saturation = span / (1.0 - (2.0 * luminance - 1.0).abs());
    let sector = if red >= green && red >= blue {
        ((green - blue) / span).rem_euclid(6.0)
    } else if green >= blue {
        (blue - red) / span + 2.0
    } else {
        (red - green) / span + 4.0
    };
    ((sector * 60.0).rem_euclid(360.0), saturation, luminance)
}

/// The colour a hue in degrees, a saturation and a luminance state.
fn rgb(hue: f64, saturation: f64, luminance: f64) -> Colour {
    let saturation = saturation.clamp(0.0, 1.0);
    let luminance = luminance.clamp(0.0, 1.0);
    let sector = hue.rem_euclid(360.0) / 60.0;
    let chroma = saturation * (1.0 - (2.0 * luminance - 1.0).abs());
    let second = chroma * (1.0 - ((sector % 2.0) - 1.0).abs());
    let base = luminance - chroma / 2.0;
    let (red, green, blue) = if sector < 1.0 {
        (chroma, second, 0.0)
    } else if sector < 2.0 {
        (second, chroma, 0.0)
    } else if sector < 3.0 {
        (0.0, chroma, second)
    } else if sector < 4.0 {
        (0.0, second, chroma)
    } else if sector < 5.0 {
        (second, 0.0, chroma)
    } else {
        (chroma, 0.0, second)
    };
    [red + base, green + base, blue + base]
}

/// The preset colour `name` states, matched case-insensitively.
pub(crate) fn preset(name: &str) -> Option<Colour> {
    let lower = name.to_ascii_lowercase();
    let expanded = if let Some(rest) = lower.strip_prefix("dk") {
        format!("dark{rest}")
    } else if let Some(rest) = lower.strip_prefix("lt") {
        format!("light{rest}")
    } else if let Some(rest) = lower.strip_prefix("med") {
        format!("medium{rest}")
    } else {
        lower.clone()
    };
    PRESETS
        .iter()
        .find(|(preset, _)| *preset == lower || *preset == expanded)
        .and_then(|&(_, digits)| page::rgba(Some(digits)).map(|(colour, _)| colour))
}

/// The standard 147 HTML/SVG preset colour names, lowercased, and their RGB digits. ECMA-376's
/// abbreviated names (`dk…`, `lt…`, `med…`) resolve to them.
const PRESETS: &[(&str, &str)] = &[
    ("aliceblue", "F0F8FF"),
    ("antiquewhite", "FAEBD7"),
    ("aqua", "00FFFF"),
    ("aquamarine", "7FFFD4"),
    ("azure", "F0FFFF"),
    ("beige", "F5F5DC"),
    ("bisque", "FFE4C4"),
    ("black", "000000"),
    ("blanchedalmond", "FFEBCD"),
    ("blue", "0000FF"),
    ("blueviolet", "8A2BE2"),
    ("brown", "A52A2A"),
    ("burlywood", "DEB887"),
    ("cadetblue", "5F9EA0"),
    ("chartreuse", "7FFF00"),
    ("chocolate", "D2691E"),
    ("coral", "FF7F50"),
    ("cornflowerblue", "6495ED"),
    ("cornsilk", "FFF8DC"),
    ("crimson", "DC143C"),
    ("cyan", "00FFFF"),
    ("darkblue", "00008B"),
    ("darkcyan", "008B8B"),
    ("darkgoldenrod", "B8860B"),
    ("darkgray", "A9A9A9"),
    ("darkgreen", "006400"),
    ("darkgrey", "A9A9A9"),
    ("darkkhaki", "BDB76B"),
    ("darkmagenta", "8B008B"),
    ("darkolivegreen", "556B2F"),
    ("darkorange", "FF8C00"),
    ("darkorchid", "9932CC"),
    ("darkred", "8B0000"),
    ("darksalmon", "E9967A"),
    ("darkseagreen", "8FBC8F"),
    ("darkslateblue", "483D8B"),
    ("darkslategray", "2F4F4F"),
    ("darkslategrey", "2F4F4F"),
    ("darkturquoise", "00CED1"),
    ("darkviolet", "9400D3"),
    ("deeppink", "FF1493"),
    ("deepskyblue", "00BFFF"),
    ("dimgray", "696969"),
    ("dimgrey", "696969"),
    ("dodgerblue", "1E90FF"),
    ("firebrick", "B22222"),
    ("floralwhite", "FFFAF0"),
    ("forestgreen", "228B22"),
    ("fuchsia", "FF00FF"),
    ("gainsboro", "DCDCDC"),
    ("ghostwhite", "F8F8FF"),
    ("gold", "FFD700"),
    ("goldenrod", "DAA520"),
    ("gray", "808080"),
    ("green", "008000"),
    ("greenyellow", "ADFF2F"),
    ("grey", "808080"),
    ("honeydew", "F0FFF0"),
    ("hotpink", "FF69B4"),
    ("indianred", "CD5C5C"),
    ("indigo", "4B0082"),
    ("ivory", "FFFFF0"),
    ("khaki", "F0E68C"),
    ("lavender", "E6E6FA"),
    ("lavenderblush", "FFF0F5"),
    ("lawngreen", "7CFC00"),
    ("lemonchiffon", "FFFACD"),
    ("lightblue", "ADD8E6"),
    ("lightcoral", "F08080"),
    ("lightcyan", "E0FFFF"),
    ("lightgoldenrodyellow", "FAFAD2"),
    ("lightgray", "D3D3D3"),
    ("lightgreen", "90EE90"),
    ("lightgrey", "D3D3D3"),
    ("lightpink", "FFB6C1"),
    ("lightsalmon", "FFA07A"),
    ("lightseagreen", "20B2AA"),
    ("lightskyblue", "87CEFA"),
    ("lightslategray", "778899"),
    ("lightslategrey", "778899"),
    ("lightsteelblue", "B0C4DE"),
    ("lightyellow", "FFFFE0"),
    ("lime", "00FF00"),
    ("limegreen", "32CD32"),
    ("linen", "FAF0E6"),
    ("magenta", "FF00FF"),
    ("maroon", "800000"),
    ("mediumaquamarine", "66CDAA"),
    ("mediumblue", "0000CD"),
    ("mediumorchid", "BA55D3"),
    ("mediumpurple", "9370DB"),
    ("mediumseagreen", "3CB371"),
    ("mediumslateblue", "7B68EE"),
    ("mediumspringgreen", "00FA9A"),
    ("mediumturquoise", "48D1CC"),
    ("mediumvioletred", "C71585"),
    ("midnightblue", "191970"),
    ("mintcream", "F5FFFA"),
    ("mistyrose", "FFE4E1"),
    ("moccasin", "FFE4B5"),
    ("navajowhite", "FFDEAD"),
    ("navy", "000080"),
    ("oldlace", "FDF5E6"),
    ("olive", "808000"),
    ("olivedrab", "6B8E23"),
    ("orange", "FFA500"),
    ("orangered", "FF4500"),
    ("orchid", "DA70D6"),
    ("palegoldenrod", "EEE8AA"),
    ("palegreen", "98FB98"),
    ("paleturquoise", "AFEEEE"),
    ("palevioletred", "DB7093"),
    ("papayawhip", "FFEFD5"),
    ("peachpuff", "FFDAB9"),
    ("peru", "CD853F"),
    ("pink", "FFC0CB"),
    ("plum", "DDA0DD"),
    ("powderblue", "B0E0E6"),
    ("purple", "800080"),
    ("red", "FF0000"),
    ("rosybrown", "BC8F8F"),
    ("royalblue", "4169E1"),
    ("saddlebrown", "8B4513"),
    ("salmon", "FA8072"),
    ("sandybrown", "F4A460"),
    ("seagreen", "2E8B57"),
    ("seashell", "FFF5EE"),
    ("sienna", "A0522D"),
    ("silver", "C0C0C0"),
    ("skyblue", "87CEEB"),
    ("slateblue", "6A5ACD"),
    ("slategray", "708090"),
    ("slategrey", "708090"),
    ("snow", "FFFAFA"),
    ("springgreen", "00FF7F"),
    ("steelblue", "4682B4"),
    ("tan", "D2B48C"),
    ("teal", "008080"),
    ("thistle", "D8BFD8"),
    ("tomato", "FF6347"),
    ("turquoise", "40E0D0"),
    ("violet", "EE82EE"),
    ("wheat", "F5DEB3"),
    ("white", "FFFFFF"),
    ("whitesmoke", "F5F5F5"),
    ("yellow", "FFFF00"),
    ("yellowgreen", "9ACD32"),
];

#[cfg(test)]
mod tests {
    use super::*;
    use crate::render::xml::tree;

    const NS: &str = "http://schemas.openxmlformats.org/drawingml/2006/main";

    /// The single colour child of a wrapper element.
    fn node(markup: &str) -> Node {
        let xml = format!(r#"<a:solidFill xmlns:a="{NS}">{markup}</a:solidFill>"#);
        let (root, _) = tree(xml.as_bytes()).expect("colour tree");
        root.children.into_iter().next().expect("a colour child")
    }

    /// Read one colour choice with no scheme, map or placeholder.
    fn read_one(markup: &str) -> Option<Ink> {
        read(&node(markup), &Scheme::default(), &BTreeMap::new(), None)
    }

    /// Read a theme's colour scheme from its `clrScheme` children.
    fn scheme_from(inner: &str) -> Scheme {
        let xml = format!(
            r#"<a:theme xmlns:a="{NS}"><a:themeElements><a:clrScheme>\
               {inner}</a:clrScheme></a:themeElements></a:theme>"#
        );
        let (root, _) = tree(xml.as_bytes()).expect("theme tree");
        Scheme::read(&root)
    }

    /// Whether two floats agree to a small tolerance.
    fn near(left: f64, right: f64) -> bool {
        (left - right).abs() < 1e-6
    }

    /// Whether a colour's channels agree with the expected ones.
    fn colour_near(colour: Colour, expected: Colour) -> bool {
        colour
            .iter()
            .zip(expected)
            .all(|(left, right)| near(*left, right))
    }

    #[test]
    fn an_srgb_colour_states_its_channels_and_alpha() {
        let ink = read_one(r#"<a:srgbClr val="FF8000"/>"#).expect("srgb");
        assert!(
            colour_near(ink.colour, [1.0, 128.0 / 255.0, 0.0]),
            "six hex digits"
        );
        assert!(near(ink.alpha, 1.0), "a six-digit colour is opaque");

        let ink = read_one(r#"<a:srgbClr val="FF000080"/>"#).expect("eight-digit srgb");
        assert!(colour_near(ink.colour, [1.0, 0.0, 0.0]), "first six digits");
        assert!(near(ink.alpha, 128.0 / 255.0), "last two digits are alpha");
    }

    #[test]
    fn a_scheme_resolves_its_slots_and_the_map_and_the_placeholder() {
        let scheme = scheme_from(
            r#"<a:dk1><a:srgbClr val="112233"/></a:dk1>\
               <a:lt1><a:sysClr val="window" lastClr="FFFFFF"/></a:lt1>\
               <a:accent1><a:prstClr val="red"/></a:accent1>\
               <a:accent2><a:scrgbClr r="50000" g="50000" b="50000"/></a:accent2>\
               <a:accent3><a:hslClr hue="7200000" sat="100000" lum="50000"/></a:accent3>"#,
        );
        assert!(
            colour_near(
                scheme.slot("dk1").expect("dk1"),
                [
                    f64::from(0x11) / 255.0,
                    f64::from(0x22) / 255.0,
                    f64::from(0x33) / 255.0,
                ]
            ),
            "srgb slot"
        );
        assert!(
            colour_near(scheme.slot("accent1").expect("accent1"), [1.0, 0.0, 0.0]),
            "preset slot"
        );
        assert!(
            colour_near(scheme.slot("accent3").expect("accent3"), [0.0, 1.0, 0.0]),
            "hsl slot"
        );

        let map = BTreeMap::from([("tx1".to_string(), "dk1".to_string())]);
        let resolve = |markup: &str, placeholder: Option<Ink>| {
            read(&node(markup), &scheme, &map, placeholder)
        };
        let mapped = resolve(r#"<a:schemeClr val="tx1"/>"#, None).expect("mapped slot");
        assert_eq!(
            mapped.colour,
            scheme.slot("dk1").expect("dk1"),
            "tx1 maps to dk1"
        );
        let direct = resolve(r#"<a:schemeClr val="accent1"/>"#, None).expect("direct slot");
        assert!(colour_near(direct.colour, [1.0, 0.0, 0.0]), "direct slot");
        let missing = resolve(r#"<a:schemeClr val="missing"/>"#, None);
        assert!(missing.is_none(), "an unknown slot stays unresolved");

        let placeholder = Ink {
            colour: [0.25, 0.5, 0.75],
            alpha: 0.5,
        };
        let filled =
            resolve(r#"<a:schemeClr val="phClr"/>"#, Some(placeholder)).expect("placeholder");
        assert_eq!(filled, placeholder, "phClr takes the placeholder");
        assert!(
            resolve(r#"<a:schemeClr val="phClr"/>"#, None).is_none(),
            "no placeholder leaves phClr unresolved"
        );
    }

    #[test]
    fn a_system_colour_uses_last_clr_or_the_two_known_names() {
        let last = read_one(r#"<a:sysClr val="window" lastClr="123456"/>"#).expect("lastClr");
        assert!(
            colour_near(
                last.colour,
                [
                    f64::from(0x12) / 255.0,
                    f64::from(0x34) / 255.0,
                    f64::from(0x56) / 255.0,
                ]
            ),
            "lastClr decides the colour"
        );
        let window = read_one(r#"<a:sysClr val="window"/>"#).expect("window");
        assert!(
            colour_near(window.colour, [1.0, 1.0, 1.0]),
            "window is white"
        );
        let text = read_one(r#"<a:sysClr val="windowText"/>"#).expect("windowText");
        assert!(
            colour_near(text.colour, [0.0, 0.0, 0.0]),
            "windowText is black"
        );
        assert!(
            read_one(r#"<a:sysClr val="menu"/>"#).is_none(),
            "another system name without lastClr is unresolved"
        );
    }

    #[test]
    fn a_preset_colour_matches_its_html_name_case_insensitively() {
        let red = read_one(r#"<a:prstClr val="red"/>"#).expect("red");
        assert!(colour_near(red.colour, [1.0, 0.0, 0.0]), "red");
        let cornflower = read_one(r#"<a:prstClr val="CornflowerBlue"/>"#).expect("cornflowerBlue");
        assert!(
            colour_near(
                cornflower.colour,
                [100.0 / 255.0, 149.0 / 255.0, 237.0 / 255.0]
            ),
            "cornflowerBlue is 6495ED"
        );
        let dark = read_one(r#"<a:prstClr val="dkBlue"/>"#).expect("dkBlue");
        let long = read_one(r#"<a:prstClr val="darkBlue"/>"#).expect("darkBlue");
        assert_eq!(dark, long, "ECMA's abbreviated names alias the HTML ones");
        assert!(
            read_one(r#"<a:prstClr val="medBlue"/>"#).is_some(),
            "medBlue"
        );
        assert!(read_one(r#"<a:prstClr val="ltGray"/>"#).is_some(), "ltGray");
        assert!(
            read_one(r#"<a:prstClr val="notacolour"/>"#).is_none(),
            "an unknown name is not a preset"
        );
    }

    #[test]
    fn a_linear_scrgb_colour_converts_to_srgb() {
        let white = read_one(r#"<a:scrgbClr r="100000" g="100000" b="100000"/>"#).expect("white");
        assert!(colour_near(white.colour, [1.0, 1.0, 1.0]), "100% is white");

        let grey = read_one(r#"<a:scrgbClr r="50000" g="50000" b="50000"/>"#).expect("grey");
        let expected = 1.055 * 0.5_f64.powf(1.0 / 2.4) - 0.055;
        assert!(
            grey.colour.iter().all(|channel| near(*channel, expected)),
            "50% linear is about 0.7354 sRGB"
        );

        let percent = read_one(r#"<a:scrgbClr r="50%" g="50%" b="50%"/>"#).expect("percent");
        assert_eq!(percent, grey, "percent spelling agrees");
    }

    #[test]
    fn an_hsl_colour_maps_hue_saturation_and_luminance() {
        let green =
            read_one(r#"<a:hslClr hue="7200000" sat="100000" lum="50000"/>"#).expect("green");
        assert!(
            colour_near(green.colour, [0.0, 1.0, 0.0]),
            "120 degrees is green"
        );

        let percent =
            read_one(r#"<a:hslClr hue="7200000" sat="100%" lum="50%"/>"#).expect("percent hsl");
        assert_eq!(percent, green, "percent spelling agrees");

        let wrapped =
            read_one(r#"<a:hslClr hue="24000000" sat="100000" lum="50000"/>"#).expect("wrapped");
        let direct =
            read_one(r#"<a:hslClr hue="2400000" sat="100000" lum="50000"/>"#).expect("direct");
        assert!(colour_near(wrapped.colour, direct.colour), "hue is mod 360");
    }

    #[test]
    fn alpha_modifiers_apply_in_document_order() {
        let half = read_one(r#"<a:srgbClr val="000000"><a:alpha val="50000"/></a:srgbClr>"#)
            .expect("alpha");
        assert!(near(half.alpha, 0.5), "alpha 50000 is 0.5");

        let modified =
            read_one(r#"<a:srgbClr val="000000"><a:alpha val="50000"/><a:alphaMod val="50000"/></a:srgbClr>"#)
                .expect("alphaMod");
        assert!(near(modified.alpha, 0.25), "alphaMod multiplies");

        let offset =
            read_one(r#"<a:srgbClr val="000000"><a:alpha val="50000"/><a:alphaOff val="25000"/></a:srgbClr>"#)
                .expect("alphaOff");
        assert!(near(offset.alpha, 0.75), "alphaOff adds");

        let reversed =
            read_one(r#"<a:srgbClr val="000000"><a:alphaMod val="50000"/><a:alpha val="50000"/></a:srgbClr>"#)
                .expect("reversed");
        assert!(
            near(reversed.alpha, 0.5),
            "a later alpha sets the alpha outright"
        );
    }

    #[test]
    fn luminance_tint_and_shade_modify_the_colour() {
        let darkened = read_one(r#"<a:srgbClr val="808080"><a:lumMod val="50000"/></a:srgbClr>"#)
            .expect("lumMod");
        assert!(
            darkened
                .colour
                .iter()
                .all(|channel| near(*channel, (128.0 / 255.0) * 0.5)),
            "lumMod halves luminance"
        );

        let lightened = read_one(r#"<a:srgbClr val="000000"><a:lumOff val="50000"/></a:srgbClr>"#)
            .expect("lumOff");
        assert!(
            lightened.colour.iter().all(|channel| near(*channel, 0.5)),
            "lumOff adds luminance"
        );

        let tint =
            read_one(r#"<a:srgbClr val="000000"><a:tint val="50000"/></a:srgbClr>"#).expect("tint");
        assert!(
            tint.colour.iter().all(|channel| near(*channel, 0.5)),
            "a tint blends toward white"
        );
        let shade = read_one(r#"<a:srgbClr val="FFFFFF"><a:shade val="50000"/></a:srgbClr>"#)
            .expect("shade");
        assert!(
            shade.colour.iter().all(|channel| near(*channel, 0.5)),
            "a shade blends toward black"
        );
    }

    #[test]
    fn the_other_modifiers_change_the_channels_and_hsl() {
        let inverted = read_one(r#"<a:srgbClr val="FF0000"><a:inv/></a:srgbClr>"#).expect("inv");
        assert!(
            colour_near(inverted.colour, [0.0, 1.0, 1.0]),
            "inv inverts RGB"
        );

        let complemented =
            read_one(r#"<a:srgbClr val="FF0000"><a:comp/></a:srgbClr>"#).expect("comp");
        assert!(
            colour_near(complemented.colour, [0.0, 1.0, 1.0]),
            "comp rotates hue by 180 degrees"
        );

        let gray = read_one(r#"<a:srgbClr val="FF0000"><a:gray/></a:srgbClr>"#).expect("gray");
        let expected = 0.2126;
        assert!(
            gray.colour.iter().all(|channel| near(*channel, expected)),
            "gray is the Rec. 709 weighted luminance"
        );

        let gamma = read_one(r#"<a:srgbClr val="4080BF"><a:gamma/></a:srgbClr>"#).expect("gamma");
        assert!(
            near(gamma.colour[0], (64.0 / 255.0_f64).powf(1.0 / 2.2)),
            "gamma raises to 1/2.2"
        );
        let inv_gamma =
            read_one(r#"<a:srgbClr val="4080BF"><a:invGamma/></a:srgbClr>"#).expect("invGamma");
        assert!(
            near(inv_gamma.colour[0], (64.0 / 255.0_f64).powf(2.2)),
            "invGamma raises to 2.2"
        );

        let hue =
            read_one(r#"<a:srgbClr val="FF0000"><a:hue val="7200000"/></a:srgbClr>"#).expect("hue");
        assert!(colour_near(hue.colour, [0.0, 1.0, 0.0]), "hue sets degrees");
    }

    #[test]
    fn percentages_parse_in_both_spellings_and_unknown_choices_fail() {
        assert!(
            near(parse_percentage("50000").expect("units"), 0.5),
            "units"
        );
        assert!(
            near(parse_percentage("50%").expect("percent"), 0.5),
            "percent"
        );
        assert!(parse_percentage("not a number").is_none(), "malformed");
        assert!(
            read_one(r#"<a:bogus val="FF0000"/>"#).is_none(),
            "unknown choice"
        );
    }
}
