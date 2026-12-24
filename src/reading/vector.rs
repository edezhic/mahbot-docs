//! The visible text an SVG, EMF or WMF drawing carries.
//!
//! Metadata (`<title>`, `<desc>`, the EMF header description and WMF header fields) is not read: a
//! caller wants the words a reader sees on the page.

use quick_xml::Reader;
use quick_xml::events::Event;

use crate::names::Scopes;
use crate::picture::Format;

/// What a vector drawing's bytes say about its visible text.
#[derive(Debug, PartialEq, Eq)]
pub(crate) enum Text {
    /// At least one visible line, in reading order.
    Lines(Vec<String>),
    /// A valid drawing whose text is an outline or absent.
    None,
    /// A recognised drawing whose bytes could not be decoded.
    Failed,
}

/// The visible text lines `bytes` carry as a drawing of `format`.
#[must_use]
pub(crate) fn text(format: Format, bytes: &[u8]) -> Text {
    let mut lines = Collected::new();
    let result = match format {
        Format::Svg => svg_lines(bytes, &mut lines),
        Format::Emf => emf_lines(bytes, &mut lines),
        Format::Wmf => wmf_lines(bytes, &mut lines),
        _ => return Text::None,
    };
    match result {
        Ok(()) if lines.lines.is_empty() => Text::None,
        Ok(()) => Text::Lines(lines.lines),
        Err(()) => Text::Failed,
    }
}

/// The visible lines a drawing prints, bounded as they are collected: a crafted drawing cannot
/// make the reader allocate past [`vector_text_lines_max`](crate::vocabulary::EngineBounds::vector_text_lines_max)
/// lines or [`vector_text_chars_max`](crate::vocabulary::EngineBounds::vector_text_chars_max)
/// characters.
struct Collected {
    lines: Vec<String>,
    lines_max: usize,
    chars_left: usize,
}

impl Collected {
    fn new() -> Self {
        let engine = &crate::vocabulary::vocabulary().engine;
        Self {
            lines: Vec::new(),
            lines_max: engine.vector_text_lines_max,
            chars_left: engine.vector_text_chars_max,
        }
    }

    fn chars_left(&self) -> usize {
        self.chars_left
    }

    fn full(&self) -> bool {
        self.lines.len() >= self.lines_max || self.chars_left == 0
    }

    fn push(&mut self, raw: &str) {
        if self.full() {
            return;
        }
        let line = crate::support::flatten(raw);
        if line.is_empty() {
            return;
        }
        let mut line = line;
        let count = line.chars().count();
        if count > self.chars_left {
            line = line.chars().take(self.chars_left).collect();
        }
        self.chars_left -= line.chars().count();
        if !line.is_empty() {
            self.lines.push(line);
        }
    }
}

// ── SVG ─────────────────────────────────────────────────────────────────────

const SVG_NS: &str = "http://www.w3.org/2000/svg";

#[expect(
    clippy::struct_excessive_bools,
    reason = "each flag states one independent SVG inheritance rule"
)]
struct SvgState {
    skipped: bool,
    svg: bool,
    displayed: bool,
    visibility: bool,
    fill: bool,
    fill_opacity: bool,
    font_size: bool,
}

impl SvgState {
    fn child(parent: Option<&Self>, style: SvgStyle, skipped: bool, svg: bool) -> Self {
        let (displayed, visibility, fill, fill_opacity, font_size) =
            parent.map_or((true, true, true, true, true), |state| {
                (
                    state.displayed,
                    state.visibility,
                    state.fill,
                    state.fill_opacity,
                    state.font_size,
                )
            });
        Self {
            skipped,
            svg,
            displayed: displayed && !style.display_none && !style.opacity_zero,
            visibility: style.visibility.unwrap_or(visibility),
            fill: style.fill.unwrap_or(fill),
            fill_opacity: style.fill_opacity.unwrap_or(fill_opacity),
            font_size: style.font_size.unwrap_or(font_size),
        }
    }

    fn shown(&self) -> bool {
        self.svg
            && self.displayed
            && self.visibility
            && self.font_size
            && self.fill
            && self.fill_opacity
    }
}

#[derive(Clone, Copy, Default)]
struct SvgStyle {
    display_none: bool,
    opacity_zero: bool,
    visibility: Option<bool>,
    fill: Option<bool>,
    fill_opacity: Option<bool>,
    font_size: Option<bool>,
}

struct Active {
    owner: usize,
    text: String,
    chars: usize,
}

impl Active {
    fn push(&mut self, text: &str, max: usize) {
        let room = max.saturating_sub(self.chars);
        if room == 0 {
            return;
        }
        let before = self.text.len();
        self.text.extend(text.chars().take(room));
        self.chars += self.text[before..].chars().count();
    }
}

fn svg_lines(bytes: &[u8], lines: &mut Collected) -> Result<(), ()> {
    let mut reader = Reader::from_reader(bytes);
    let mut buffer = Vec::new();
    let mut scopes = Scopes::new();
    let mut stack: Vec<SvgState> = Vec::new();
    let mut skip_depth = 0usize;
    let mut active: Option<Active> = None;
    let mut saw_element = false;
    loop {
        let event = reader.read_event_into(&mut buffer).map_err(|_| ())?;
        if matches!(event, Event::Eof) {
            break;
        }
        scopes.advance(&event).map_err(|_| ())?;
        match event {
            Event::Start(start) => {
                saw_element = true;
                let name = start.local_name();
                let name = name.as_ref();
                let namespace = scopes.namespace_uri(start.name().as_ref());
                let svg = namespace.is_none() || namespace == Some(SVG_NS);
                let skipped = svg && is_skipped_svg(name);
                let inside_skip = skip_depth > 0;
                if skipped {
                    skip_depth += 1;
                }
                let style = svg_attributes(&start);
                let state = SvgState::child(stack.last(), style, skipped, svg);
                let shown = state.shown();
                stack.push(state);
                if !inside_skip
                    && !skipped
                    && shown
                    && is_svg_text(name)
                    && active.is_none()
                    && !lines.full()
                {
                    active = Some(Active {
                        owner: stack.len(),
                        text: String::new(),
                        chars: 0,
                    });
                }
            }
            Event::Empty(_) => saw_element = true,
            Event::End(_) => {
                let depth = stack.len();
                if active.as_ref().is_some_and(|active| active.owner == depth)
                    && let Some(active) = active.take()
                {
                    lines.push(&active.text);
                }
                let Some(state) = stack.pop() else {
                    return Err(());
                };
                if state.skipped {
                    skip_depth -= 1;
                }
            }
            Event::Text(event) if skip_depth == 0 && stack.last().is_some_and(SvgState::shown) => {
                if let Some(active) = active.as_mut() {
                    active.push(&event.xml10_content(), lines.chars_left());
                }
            }
            Event::CData(event) if skip_depth == 0 && stack.last().is_some_and(SvgState::shown) => {
                if let Some(active) = active.as_mut() {
                    active.push(&event.xml10_content(), lines.chars_left());
                }
            }
            Event::GeneralRef(reference)
                if skip_depth == 0 && stack.last().is_some_and(SvgState::shown) =>
            {
                if let Some(active) = active.as_mut() {
                    let mut text = String::new();
                    crate::support::append_entity(&mut text, &reference);
                    active.push(&text, lines.chars_left());
                }
            }
            _ => {}
        }
    }
    if !saw_element || !stack.is_empty() || active.is_some() {
        return Err(());
    }
    Ok(())
}

fn svg_attributes(start: &quick_xml::events::BytesStart<'_>) -> SvgStyle {
    let mut style = SvgStyle::default();
    let mut css: Option<String> = None;
    for attribute in start.attributes().with_checks(false).flatten() {
        let key = attribute.key.local_name();
        let key = key.as_ref();
        let Some(value) = crate::support::value(&attribute) else {
            continue;
        };
        if key.eq_ignore_ascii_case("style") {
            css = Some(value);
        } else {
            svg_declaration(key, &value, &mut style);
        }
    }
    if let Some(css) = css {
        for declaration in css.split(';') {
            if let Some((name, value)) = declaration.split_once(':') {
                svg_declaration(name.trim(), value, &mut style);
            }
        }
    }
    style
}

fn svg_declaration(name: &str, value: &str, style: &mut SvgStyle) {
    let value = value.split_whitespace().next().unwrap_or_default();
    if name.eq_ignore_ascii_case("display") {
        style.display_none = value.eq_ignore_ascii_case("none");
    } else if name.eq_ignore_ascii_case("visibility") {
        if value.eq_ignore_ascii_case("visible") {
            style.visibility = Some(true);
        } else if value.eq_ignore_ascii_case("hidden") || value.eq_ignore_ascii_case("collapse") {
            style.visibility = Some(false);
        }
    } else if name.eq_ignore_ascii_case("opacity") {
        style.opacity_zero = number_is_zero(value);
    } else if name.eq_ignore_ascii_case("fill") {
        style.fill = Some(!value.eq_ignore_ascii_case("none"));
    } else if name.eq_ignore_ascii_case("fill-opacity") {
        style.fill_opacity = Some(!length_is_zero(value));
    } else if name.eq_ignore_ascii_case("font-size") {
        style.font_size = Some(!length_is_zero(value));
    }
}

fn number_is_zero(value: &str) -> bool {
    value
        .strip_suffix('%')
        .unwrap_or(value)
        .parse::<f32>()
        .is_ok_and(|number| number == 0.0)
}

fn length_is_zero(value: &str) -> bool {
    let number: String = value
        .chars()
        .take_while(|character| character.is_ascii_digit() || matches!(character, '.' | '-' | '+'))
        .collect();
    !number.is_empty() && number.parse::<f32>().is_ok_and(|number| number == 0.0)
}

fn is_svg_text(name: &str) -> bool {
    name.eq_ignore_ascii_case("text") || name.eq_ignore_ascii_case("tspan")
}

fn is_skipped_svg(name: &str) -> bool {
    [
        "title", "desc", "metadata", "defs", "style", "script", "clipPath", "mask", "pattern",
        "symbol",
    ]
    .iter()
    .any(|skipped| name.eq_ignore_ascii_case(skipped))
}

// ── EMF ─────────────────────────────────────────────────────────────────────

fn emf_lines(bytes: &[u8], lines: &mut Collected) -> Result<(), ()> {
    if bytes.len() < 44
        || le_u32(bytes, 0) != Some(1)
        || bytes.get(40..44) != Some(b" EMF".as_slice())
    {
        return Err(());
    }
    let header_size = usize::try_from(le_u32(bytes, 4).ok_or(())?).map_err(|_| ())?;
    if header_size < 44 || header_size > bytes.len() {
        return Err(());
    }
    let mut offset = header_size;
    while offset < bytes.len() {
        if bytes.len() - offset < 8 {
            return Err(());
        }
        let kind = le_u32(bytes, offset).ok_or(())?;
        let size = usize::try_from(le_u32(bytes, offset + 4).ok_or(())?).map_err(|_| ())?;
        if size < 8 {
            return Err(());
        }
        let end = offset.checked_add(size).ok_or(())?;
        if end > bytes.len() {
            return Err(());
        }
        let record = &bytes[offset..end];
        match kind {
            14 => break,
            83 | 84 => {
                let raw = emf_text(record, kind == 84, lines.chars_left())?;
                lines.push(&raw);
            }
            96 | 97 => emf_polytext(record, kind == 97, lines)?,
            108 => {
                let raw = emf_smalltext(record, lines.chars_left())?;
                lines.push(&raw);
            }
            _ => {}
        }
        offset = end;
    }
    Ok(())
}

fn emf_text(record: &[u8], wide: bool, max: usize) -> Result<String, ()> {
    if record.len() < 76 {
        return Err(());
    }
    emf_text_entry(record, 36, wide, max)
}

fn emf_polytext(record: &[u8], wide: bool, lines: &mut Collected) -> Result<(), ()> {
    if record.len() < 40 {
        return Err(());
    }
    let count = usize::try_from(le_u32(record, 36).ok_or(())?).map_err(|_| ())?;
    let table_end = 40usize
        .checked_add(count.checked_mul(40).ok_or(())?)
        .ok_or(())?;
    if table_end > record.len() {
        return Err(());
    }
    for index in 0..count {
        if lines.full() {
            break;
        }
        let raw = emf_text_entry(record, 40 + index * 40, wide, lines.chars_left())?;
        lines.push(&raw);
    }
    Ok(())
}

fn emf_text_entry(record: &[u8], base: usize, wide: bool, max: usize) -> Result<String, ()> {
    let count = usize::try_from(le_u32(record, base + 8).ok_or(())?).map_err(|_| ())?;
    let offset = usize::try_from(le_u32(record, base + 12).ok_or(())?).map_err(|_| ())?;
    let unit = if wide { 2 } else { 1 };
    let length = count.checked_mul(unit).ok_or(())?;
    let end = offset.checked_add(length).ok_or(())?;
    let raw = record.get(offset..end).ok_or(())?;
    if wide {
        Ok(utf16_le(raw, max))
    } else {
        Ok(windows_1252_capped(raw, max))
    }
}

fn emf_smalltext(record: &[u8], max: usize) -> Result<String, ()> {
    if record.len() < 36 {
        return Err(());
    }
    let count = usize::try_from(le_u32(record, 16).ok_or(())?).map_err(|_| ())?;
    let options = le_u32(record, 20).ok_or(())?;
    let start: usize = if options & 0x0100 != 0 { 36 } else { 52 };
    let small_chars = options & 0x0200 != 0;
    let length = count
        .checked_mul(if small_chars { 1 } else { 2 })
        .ok_or(())?;
    let end = start.checked_add(length).ok_or(())?;
    let raw = record.get(start..end).ok_or(())?;
    if small_chars {
        Ok(windows_1252_capped(raw, max))
    } else {
        Ok(utf16_le(raw, max))
    }
}

fn utf16_le(raw: &[u8], max: usize) -> String {
    char::decode_utf16(
        raw.as_chunks::<2>()
            .0
            .iter()
            .map(|pair| u16::from_le_bytes(*pair)),
    )
    .map(|character| character.unwrap_or(char::REPLACEMENT_CHARACTER))
    .take(max)
    .collect()
}

// ── WMF ─────────────────────────────────────────────────────────────────────

fn wmf_lines(bytes: &[u8], lines: &mut Collected) -> Result<(), ()> {
    let header_start = if bytes.starts_with(&[0xd7, 0xcd, 0xc6, 0x9a]) {
        if bytes.len() < 22 {
            return Err(());
        }
        22
    } else {
        0
    };
    let header = bytes.get(header_start..).ok_or(())?;
    if header.len() < 18 {
        return Err(());
    }
    let kind = le_u16(header, 0).ok_or(())?;
    if kind != 1 && kind != 2 {
        return Err(());
    }
    let header_words = le_u16(header, 2).ok_or(())?;
    if header_words < 9 {
        return Err(());
    }
    let header_bytes = usize::from(header_words).checked_mul(2).ok_or(())?;
    let mut offset = header_start.checked_add(header_bytes).ok_or(())?;
    if offset > bytes.len() {
        return Err(());
    }
    while offset < bytes.len() {
        if bytes.len() - offset < 6 {
            return Err(());
        }
        let words = le_u32(bytes, offset).ok_or(())?;
        let function = le_u16(bytes, offset + 4).ok_or(())?;
        let size = usize::try_from(words)
            .map_err(|_| ())?
            .checked_mul(2)
            .ok_or(())?;
        if size < 6 {
            return Err(());
        }
        let end = offset.checked_add(size).ok_or(())?;
        if end > bytes.len() {
            return Err(());
        }
        let payload = &bytes[offset + 6..end];
        match function {
            0x0000 => break,
            0x0521 => {
                let count = usize::from(le_u16(payload, 0).ok_or(())?);
                if payload.len() < 2 + count + 4 {
                    return Err(());
                }
                let raw = windows_1252_capped(&payload[2..2 + count], lines.chars_left());
                lines.push(&raw);
            }
            0x0A32 => {
                let count = usize::from(le_u16(payload, 4).ok_or(())?);
                let options = le_u16(payload, 6).ok_or(())?;
                let rect = if options & 0x0006 != 0 { 8 } else { 0 };
                let start = 8 + rect;
                if payload.len() < start + count {
                    return Err(());
                }
                let raw = windows_1252_capped(&payload[start..start + count], lines.chars_left());
                lines.push(&raw);
            }
            _ => {}
        }
        offset = end;
    }
    Ok(())
}

// ── Shared ──────────────────────────────────────────────────────────────────

fn windows_1252_capped(bytes: &[u8], max: usize) -> String {
    bytes
        .iter()
        .take(max)
        .map(|&byte| {
            if (0x80..=0x9F).contains(&byte) {
                HIGH[usize::from(byte - 0x80)]
            } else {
                char::from(byte)
            }
        })
        .collect()
}

const HIGH: [char; 32] = [
    '\u{20AC}', '\u{0081}', '\u{201A}', '\u{0192}', '\u{201E}', '\u{2026}', '\u{2020}', '\u{2021}',
    '\u{02C6}', '\u{2030}', '\u{0160}', '\u{2039}', '\u{0152}', '\u{008D}', '\u{017D}', '\u{008F}',
    '\u{0090}', '\u{2018}', '\u{2019}', '\u{201C}', '\u{201D}', '\u{2022}', '\u{2013}', '\u{2014}',
    '\u{02DC}', '\u{2122}', '\u{0161}', '\u{203A}', '\u{0153}', '\u{009D}', '\u{017E}', '\u{0178}',
];

fn le_u16(bytes: &[u8], at: usize) -> Option<u16> {
    let slice = bytes.get(at..at.checked_add(2)?)?;
    Some(u16::from_le_bytes([slice[0], slice[1]]))
}

fn le_u32(bytes: &[u8], at: usize) -> Option<u32> {
    let slice = bytes.get(at..at.checked_add(4)?)?;
    Some(u32::from_le_bytes([slice[0], slice[1], slice[2], slice[3]]))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_svg_text_element_and_its_tspans_make_one_line() {
        let svg = br#"<svg xmlns="http://www.w3.org/2000/svg"><title>Meta</title><desc>Desc</desc><defs><text>Hidden</text></defs><text x="1">Hello <tspan>world</tspan> &amp; more</text></svg>"#;
        assert_eq!(
            text(Format::Svg, svg),
            Text::Lines(vec!["Hello world & more".to_owned()])
        );
    }

    #[test]
    fn an_svg_without_text_has_none() {
        let svg = br#"<svg xmlns="http://www.w3.org/2000/svg"><path d="M0 0"/></svg>"#;
        assert_eq!(text(Format::Svg, svg), Text::None);
    }

    #[test]
    fn a_malformed_svg_fails() {
        assert_eq!(text(Format::Svg, b"<svg><text>cut"), Text::Failed);
    }

    #[test]
    fn an_emf_exttextoutw_record_gives_its_text() {
        let mut bytes = emf_header();
        bytes.extend_from_slice(&emf_exttextoutw_record("Hello"));
        assert_eq!(
            text(Format::Emf, &bytes),
            Text::Lines(vec!["Hello".to_owned()])
        );
    }

    #[test]
    fn a_truncated_emf_fails() {
        let mut bytes = emf_header();
        let record = emf_exttextoutw_record("Hello");
        bytes.extend_from_slice(&record[..record.len() - 1]);
        assert_eq!(text(Format::Emf, &bytes), Text::Failed);
    }

    #[test]
    fn an_emf_with_only_a_bitmap_record_has_none() {
        let mut bytes = emf_header();
        bytes.extend_from_slice(&76u32.to_le_bytes());
        bytes.extend_from_slice(&8u32.to_le_bytes());
        assert_eq!(text(Format::Emf, &bytes), Text::None);
    }

    #[test]
    fn an_emf_ansi_and_polytextout_record_gives_their_text() {
        let mut bytes = emf_header();
        bytes.extend_from_slice(&emf_ansi_record("One"));
        bytes.extend_from_slice(&emf_polytextoutw_record(&["Two", "Three"]));
        assert_eq!(
            text(Format::Emf, &bytes),
            Text::Lines(vec!["One".to_owned(), "Two".to_owned(), "Three".to_owned()])
        );
    }

    #[test]
    fn an_svg_display_none_hides_the_element_and_its_subtree() {
        let svg = br#"<svg xmlns="http://www.w3.org/2000/svg"><g display="none"><text display="inline">Hidden</text><text visibility="visible">Still hidden</text></g><text DISPLAY="NONE">Hidden too</text><text>Shown</text></svg>"#;
        assert_eq!(
            text(Format::Svg, svg),
            Text::Lines(vec!["Shown".to_owned()])
        );
    }

    #[test]
    fn svg_style_display_and_visibility_hide_text() {
        let svg = br#"<svg xmlns="http://www.w3.org/2000/svg"><g style="display: none"><text>Hidden</text></g><text style="visibility: hidden">Hidden too</text><text display="none" style="display: inline">Shown</text></svg>"#;
        assert_eq!(
            text(Format::Svg, svg),
            Text::Lines(vec!["Shown".to_owned()])
        );
    }

    #[test]
    fn svg_visibility_is_inherited_and_can_be_overridden_below() {
        let svg = br#"<svg xmlns="http://www.w3.org/2000/svg"><text visibility="hidden">Hidden<tspan visibility="visible">Shown</tspan> tail</text><g visibility="collapse"><text>Gone</text></g><text>Kept<tspan visibility="hidden">Gone</tspan> tail</text></svg>"#;
        assert_eq!(
            text(Format::Svg, svg),
            Text::Lines(vec!["Shown".to_owned(), "Kept tail".to_owned()])
        );
    }

    #[test]
    fn svg_foreign_namespace_text_and_metadata_are_not_read() {
        let svg = br#"<svg xmlns="http://www.w3.org/2000/svg" xmlns:x="urn:other"><text>Shown</text><x:text>Foreign</x:text><x:title>Foreign title</x:title></svg>"#;
        assert_eq!(
            text(Format::Svg, svg),
            Text::Lines(vec!["Shown".to_owned()])
        );
    }

    #[test]
    fn svg_opacity_zero_and_fill_none_hide_text() {
        let svg = br#"<svg xmlns="http://www.w3.org/2000/svg"><text opacity="0">Hidden</text><text fill="none">Hidden too</text><text fill-opacity="0">Transparent</text><text font-size="0">Tiny</text><text style="opacity: 0">Style hidden</text><text style="fill: none">Style fill hidden</text><text style="fill-opacity: 0">Style transparent</text><text style="font-size: 0px">Style tiny</text><text>Shown</text></svg>"#;
        assert_eq!(
            text(Format::Svg, svg),
            Text::Lines(vec!["Shown".to_owned()])
        );
    }

    #[test]
    fn svg_nesting_past_the_element_bound_fails() {
        let depth = crate::vocabulary::vocabulary()
            .limits
            .xml_element_depth_max
            .saturating_add(2);
        let svg = format!(
            "<svg xmlns=\"http://www.w3.org/2000/svg\">{}<text>Deep</text>{}</svg>",
            "<g>".repeat(depth),
            "</g>".repeat(depth)
        );
        assert_eq!(text(Format::Svg, svg.as_bytes()), Text::Failed);
    }

    #[test]
    fn an_emf_smalltextout_record_gives_wide_text_with_or_without_bounds() {
        for bounds in [true, false] {
            let mut bytes = emf_header();
            bytes.extend_from_slice(&emf_smalltext_record(&utf16_bytes("Wide"), true, bounds));
            assert_eq!(
                text(Format::Emf, &bytes),
                Text::Lines(vec!["Wide".to_owned()])
            );
        }
    }

    #[test]
    fn an_emf_smalltextout_small_chars_record_decodes_ansi_text() {
        for bounds in [true, false] {
            let mut bytes = emf_header();
            bytes.extend_from_slice(&emf_smalltext_record(b"Caf\xe9 \x80", false, bounds));
            assert_eq!(
                text(Format::Emf, &bytes),
                Text::Lines(vec!["Caf\u{e9} \u{20ac}".to_owned()])
            );
        }
    }

    #[test]
    fn a_truncated_emf_smalltextout_record_fails() {
        let mut bytes = emf_header();
        let record = emf_smalltext_record(&utf16_bytes("Hello"), true, true);
        bytes.extend_from_slice(&record[..record.len() - 1]);
        assert_eq!(text(Format::Emf, &bytes), Text::Failed);
    }

    #[test]
    fn a_wmf_meta_textout_record_gives_its_text() {
        let records = [wmf_textout_record("Hello"), wmf_exttextout_record("World")].concat();
        let bytes = wmf_file(&records);
        let expected = Text::Lines(vec!["Hello".to_owned(), "World".to_owned()]);
        assert_eq!(text(Format::Wmf, &bytes), expected);
        assert_eq!(text(Format::Wmf, &bytes[22..]), expected);
    }

    #[test]
    fn a_wmf_ansi_record_decodes_windows_1252_not_utf8() {
        let bytes = wmf_file(&wmf_textout_bytes_record(&[0xC3, 0xA9]));
        assert_eq!(
            text(Format::Wmf, &bytes),
            Text::Lines(vec!["Ã©".to_owned()])
        );
    }

    #[test]
    fn a_wmf_exttextout_rect_is_not_read_as_text() {
        let records = wmf_exttextout_record_with("Clipped", 0x0006, Some([1, 2, 3, 4]));
        let bytes = wmf_file(&records);
        assert_eq!(
            text(Format::Wmf, &bytes),
            Text::Lines(vec!["Clipped".to_owned()])
        );
    }

    #[test]
    fn a_malformed_wmf_fails() {
        let bytes = wmf_file(&[0xff, 0xff, 0xff, 0xff, 0x21, 0x05]);
        assert_eq!(text(Format::Wmf, &bytes), Text::Failed);
    }

    fn emf_header() -> Vec<u8> {
        let mut header = vec![0_u8; 88];
        header[..4].copy_from_slice(&1_u32.to_le_bytes());
        header[4..8].copy_from_slice(&88_u32.to_le_bytes());
        header[40..44].copy_from_slice(b" EMF");
        header
    }

    fn emf_exttextoutw_record(text: &str) -> Vec<u8> {
        let mut encoded = Vec::new();
        for unit in text.encode_utf16() {
            encoded.extend_from_slice(&unit.to_le_bytes());
        }
        let size = 76 + encoded.len();
        let mut record = vec![0_u8; size];
        record[..4].copy_from_slice(&84_u32.to_le_bytes());
        record[4..8].copy_from_slice(&u32::try_from(size).expect("record fits").to_le_bytes());
        record[44..48].copy_from_slice(
            &u32::try_from(text.encode_utf16().count())
                .expect("count fits")
                .to_le_bytes(),
        );
        record[48..52].copy_from_slice(&76_u32.to_le_bytes());
        record[76..].copy_from_slice(&encoded);
        record
    }

    fn utf16_bytes(text: &str) -> Vec<u8> {
        let mut encoded = Vec::new();
        for unit in text.encode_utf16() {
            encoded.extend_from_slice(&unit.to_le_bytes());
        }
        encoded
    }

    fn emf_smalltext_record(encoded: &[u8], wide: bool, bounds: bool) -> Vec<u8> {
        let mut options = 0_u32;
        if !bounds {
            options |= 0x0100;
        }
        if !wide {
            options |= 0x0200;
        }
        let start = if bounds { 52 } else { 36 };
        let size = start + encoded.len();
        let mut record = vec![0_u8; size];
        record[..4].copy_from_slice(&108_u32.to_le_bytes());
        record[4..8].copy_from_slice(&u32::try_from(size).expect("record fits").to_le_bytes());
        let count = if wide {
            encoded.len() / 2
        } else {
            encoded.len()
        };
        record[16..20].copy_from_slice(&u32::try_from(count).expect("count fits").to_le_bytes());
        record[20..24].copy_from_slice(&options.to_le_bytes());
        record[start..].copy_from_slice(encoded);
        record
    }

    fn emf_ansi_record(text: &str) -> Vec<u8> {
        let size = 76 + text.len();
        let mut record = vec![0_u8; size];
        record[..4].copy_from_slice(&83_u32.to_le_bytes());
        record[4..8].copy_from_slice(&u32::try_from(size).expect("record fits").to_le_bytes());
        record[44..48].copy_from_slice(
            &u32::try_from(text.len())
                .expect("length fits")
                .to_le_bytes(),
        );
        record[48..52].copy_from_slice(&76_u32.to_le_bytes());
        record[76..].copy_from_slice(text.as_bytes());
        record
    }

    fn emf_polytextoutw_record(texts: &[&str]) -> Vec<u8> {
        let table_end = 40 + texts.len() * 40;
        let mut encoded = Vec::new();
        let mut offsets = Vec::new();
        for text in texts {
            offsets.push((text.encode_utf16().count(), table_end + encoded.len()));
            for unit in text.encode_utf16() {
                encoded.extend_from_slice(&unit.to_le_bytes());
            }
        }
        let size = table_end + encoded.len();
        let mut record = vec![0_u8; size];
        record[..4].copy_from_slice(&97_u32.to_le_bytes());
        record[4..8].copy_from_slice(&u32::try_from(size).expect("record fits").to_le_bytes());
        record[36..40].copy_from_slice(
            &u32::try_from(texts.len())
                .expect("count fits")
                .to_le_bytes(),
        );
        for (index, (units, offset)) in offsets.into_iter().enumerate() {
            let base = 40 + index * 40;
            record[base + 8..base + 12]
                .copy_from_slice(&u32::try_from(units).expect("count fits").to_le_bytes());
            record[base + 12..base + 16]
                .copy_from_slice(&u32::try_from(offset).expect("offset fits").to_le_bytes());
        }
        record[table_end..].copy_from_slice(&encoded);
        record
    }

    fn wmf_textout_record(text: &str) -> Vec<u8> {
        wmf_textout_bytes_record(text.as_bytes())
    }

    fn wmf_textout_bytes_record(bytes: &[u8]) -> Vec<u8> {
        let mut payload = Vec::new();
        payload.extend_from_slice(
            &u16::try_from(bytes.len())
                .expect("length fits")
                .to_le_bytes(),
        );
        payload.extend_from_slice(bytes);
        payload.extend_from_slice(&0_i16.to_le_bytes());
        payload.extend_from_slice(&0_i16.to_le_bytes());
        if payload.len() % 2 != 0 {
            payload.push(0);
        }
        let size = 6 + payload.len();
        let mut record = Vec::new();
        record.extend_from_slice(
            &u32::try_from(size / 2)
                .expect("word count fits")
                .to_le_bytes(),
        );
        record.extend_from_slice(&0x0521_u16.to_le_bytes());
        record.extend_from_slice(&payload);
        record
    }

    fn wmf_exttextout_record(text: &str) -> Vec<u8> {
        wmf_exttextout_record_with(text, 0, None)
    }

    fn wmf_exttextout_record_with(text: &str, options: u16, rect: Option<[i16; 4]>) -> Vec<u8> {
        let mut payload = Vec::new();
        payload.extend_from_slice(&0_i16.to_le_bytes());
        payload.extend_from_slice(&0_i16.to_le_bytes());
        payload.extend_from_slice(
            &u16::try_from(text.len())
                .expect("length fits")
                .to_le_bytes(),
        );
        payload.extend_from_slice(&options.to_le_bytes());
        if let Some(rect) = rect {
            for value in rect {
                payload.extend_from_slice(&value.to_le_bytes());
            }
        }
        payload.extend_from_slice(text.as_bytes());
        if payload.len() % 2 != 0 {
            payload.push(0);
        }
        let size = 6 + payload.len();
        let mut record = Vec::new();
        record.extend_from_slice(
            &u32::try_from(size / 2)
                .expect("word count fits")
                .to_le_bytes(),
        );
        record.extend_from_slice(&0x0A32_u16.to_le_bytes());
        record.extend_from_slice(&payload);
        record
    }

    fn wmf_file(records: &[u8]) -> Vec<u8> {
        let mut wmf = Vec::new();
        wmf.extend_from_slice(&[0xd7, 0xcd, 0xc6, 0x9a]);
        wmf.extend_from_slice(&0_u16.to_le_bytes());
        for value in [0_i16, 0, 4, 2] {
            wmf.extend_from_slice(&value.to_le_bytes());
        }
        wmf.extend_from_slice(&1440_u16.to_le_bytes());
        wmf.extend_from_slice(&0_u32.to_le_bytes());
        wmf.extend_from_slice(&0_u16.to_le_bytes());
        wmf.extend_from_slice(&1_u16.to_le_bytes());
        wmf.extend_from_slice(&9_u16.to_le_bytes());
        wmf.extend_from_slice(&0x0300_u16.to_le_bytes());
        wmf.extend_from_slice(
            &u32::try_from(usize::midpoint(18, records.len()))
                .expect("size fits")
                .to_le_bytes(),
        );
        wmf.extend_from_slice(&0_u16.to_le_bytes());
        wmf.extend_from_slice(
            &u32::try_from(records.len() / 2)
                .expect("record size fits")
                .to_le_bytes(),
        );
        wmf.extend_from_slice(&0_u16.to_le_bytes());
        wmf.extend_from_slice(records);
        wmf
    }
}
