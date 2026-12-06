//! The small helpers both halves share: path and name handling, text flattening, entity decoding,
//! the extension tables a package's media parts are classified by, the one reader of a cell address,
//! a plain reader of a vocabulary mark, and the streaming XML walk (`attr`, `rel_id`, `scan_names`)
//! that the deck traversal, the reading's chart/docx/xlsx/table walks and the writer's own readers
//! all read a part's elements through.
//!
//! A name taken from a document is untrusted, so [`neutralized_name`] is what every artifact name
//! is built from. A line break in a document's text is flattened by [`one_line`] before it reaches
//! a one-line field, so a value cannot forge a report line.

use quick_xml::Reader;
use quick_xml::events::{BytesStart, Event};

/// Recognised image extensions: what the engine treats as a picture wherever it sees a name.
pub(crate) const IMAGE_EXTENSIONS: &[&str] = &["jpg", "jpeg", "png", "webp", "heic", "heif"];

/// The containers a video rides in, in the engine's own order.
pub(crate) const VIDEO_EXTENSIONS: &[&str] = &[
    "mp4", "m4v", "mov", "mkv", "avi", "webm", "flv", "wmv", "mpg", "mpeg", "ogv", "3gp", "3g2",
    "vob", "rm", "rmvb", "asf", "f4v", "divx", "m2ts",
];

/// The zero-based column index of a cell reference (`"B12"` -> `1`), or `None` when it does
/// not start with a column letter — the inverse of [`column_letters`]. Both halves address
/// cells, so the one reader of an address is stated here rather than in either of them.
pub(crate) fn column_index(reference: &str) -> Option<u32> {
    let mut index = 0u32;
    let mut seen = false;
    for byte in reference.bytes() {
        if !byte.is_ascii_alphabetic() {
            break;
        }
        // An address past `u32` is clamped rather than worth a panic.
        index = index
            .saturating_mul(26)
            .saturating_add(u32::from(byte.to_ascii_uppercase() - b'A') + 1);
        seen = true;
    }
    // `then_some` would evaluate the subtraction even when no letter was seen,
    // which is a panic on a reference that starts with anything else (`1`, `$A1`).
    seen.then(|| index - 1)
}

/// One vocabulary mark's text, for a caller that prints a fixed sentence with no values to fill.
/// A mark with placeholders is read through [`crate::vocabulary::Marks::format`] instead.
pub(crate) fn mark(key: &str) -> &'static str {
    crate::vocabulary::vocabulary().marks.get(key)
}

/// Whether `path`'s extension, case-insensitively, is one of `table`.
pub(crate) fn has_extension(path: &std::path::Path, table: &[&str]) -> bool {
    path.extension()
        .and_then(|ext| ext.to_str())
        .is_some_and(|ext| table.contains(&ext.to_ascii_lowercase().as_str()))
}

/// Whether a part's name states XML: the one extension a package's parts are read as markup rather
/// than as bytes, and the test every pass that walks a package's parts asks.
pub(crate) fn is_xml(name: &str) -> bool {
    has_extension(std::path::Path::new(name), &["xml"])
}

/// Whether a media part's name is a video's.
pub(crate) fn is_video_extension(path: &std::path::Path) -> bool {
    has_extension(path, VIDEO_EXTENSIONS)
}

/// The spreadsheet column letters for a zero-based column index (`0` is `A`). Every cell address,
/// read or written, spells its column through this.
pub(crate) fn column_letters(mut index: usize) -> String {
    let mut letters: Vec<char> = Vec::new();
    loop {
        let digit = b'A' + u8::try_from(index % 26).unwrap_or(0);
        letters.push(char::from(digit));
        if index < 26 {
            break;
        }
        index = index / 26 - 1;
    }
    letters.reverse();
    letters.into_iter().collect()
}

/// Whether a media part's name is a picture's.
pub(crate) fn is_image_extension(path: &std::path::Path) -> bool {
    has_extension(path, IMAGE_EXTENSIONS)
}

/// The file name of a package entry, which names a part by a path.
pub(crate) fn file_name_or_path(path: &str) -> &str {
    std::path::Path::new(path)
        .file_name()
        .and_then(|name| name.to_str())
        .unwrap_or(path)
}

/// The `s` a mark's sentence needs after a count: one is singular, everything else plural. A mark
/// that states a count states this beside it, so no sentence prints a placeholder of its own.
pub(crate) fn plural(count: usize) -> &'static str {
    if count == 1 { "" } else { "s" }
}

/// `count` and its noun, singular for one and plural otherwise: `1 row` / `3 rows`.
pub(crate) fn counted(count: usize, noun: &str) -> String {
    format!("{count} {noun}{}", plural(count))
}

/// A relationship target resolved against the part that owns it, the way the reader's own resolver
/// does: an absolute target drops its leading slash, a relative one appends to `base`, and `..`
/// segments are folded away.
pub(crate) fn resolve_part(base: &str, target: &str) -> String {
    let path = target
        .strip_prefix('/')
        .map_or_else(|| format!("{base}{target}"), str::to_string);
    let mut parts: Vec<&str> = Vec::new();
    for segment in path.split('/') {
        match segment {
            "" | "." => {}
            ".." => {
                parts.pop();
            }
            other => parts.push(other),
        }
    }
    parts.join("/")
}

/// The `.rels` part that belongs to `part`, by the OPC convention all three families follow.
pub(crate) fn rels_part_for(part: &str) -> String {
    part.rfind('/').map_or_else(
        || format!("_rels/{part}.rels"),
        |cut| {
            format!(
                "{}/_rels/{}.rels",
                &part[..cut],
                &part[cut.saturating_add(1)..]
            )
        },
    )
}

/// The directory a part's own relationships resolve their targets against.
pub(crate) fn part_directory(part: &str) -> &str {
    part.rfind('/')
        .map_or("", |cut| &part[..cut.saturating_add(1)])
}

/// Every `<base>N.xml` part among `names`, as its number and its own name, in the archive's order.
/// A package numbers its parts by file name, so both halves order a deck's layouts and a workbook's
/// sheets the same way.
pub(crate) fn numbered_parts(names: &[impl AsRef<str>], base: &str) -> Vec<(u64, String)> {
    names
        .iter()
        .filter_map(|name| {
            let name = name.as_ref();
            let rest = name.strip_prefix(base)?;
            let digits = rest.strip_suffix(".xml")?;
            if digits.is_empty() || !digits.bytes().all(|byte| byte.is_ascii_digit()) {
                return None;
            }
            Some((digits.parse().ok()?, name.to_string()))
        })
        .collect()
}

/// The value of an attribute, unescaped, by the name the part's own vocabulary gives it: a name
/// written as the part writes it matches as written, and a name that states no prefix matches the
/// attribute's own name with its namespace prefix ignored. One rule for every reader of a part — the
/// streaming one here and the tree [`crate::render::xml`] builds — so the same attribute is asked for
/// the same way whichever reads it.
pub(crate) fn attr(event: &BytesStart<'_>, name: &[u8]) -> Option<String> {
    let attributes: Vec<_> = event.attributes().with_checks(false).flatten().collect();
    let exact = attributes
        .iter()
        .find(|attribute| attribute.key.as_ref() == name);
    let found = if name.contains(&b':') {
        exact
    } else {
        exact.or_else(|| {
            attributes
                .iter()
                .find(|attribute| attribute.key.local_name().as_ref() == name)
        })
    };
    found
        .and_then(|attribute| attribute.unescape_value().ok())
        .map(std::borrow::Cow::into_owned)
}

/// The relationship-id attribute of an element that refers to a part (`r:id="rId1"`).
///
/// Matched by local name plus a namespace prefix: a slide carries both its own unprefixed `id` and
/// the relationship one, and only the prefix tells them apart.
pub(crate) fn rel_id(event: &BytesStart<'_>) -> Option<String> {
    event
        .attributes()
        .with_checks(false)
        .flatten()
        .find(|attribute| {
            attribute.key.local_name().as_ref() == b"id" && attribute.key.prefix().is_some()
        })
        .and_then(|attribute| {
            attribute
                .unescape_value()
                .ok()
                .map(std::borrow::Cow::into_owned)
        })
}

/// Every open or empty element whose local name is one of `names`, in one pass, with what `collect`
/// makes of it. `None` when the part stops parsing before its end.
pub(crate) fn scan_names<T>(
    xml: &[u8],
    names: &[&[u8]],
    mut collect: impl FnMut(&BytesStart<'_>) -> Option<T>,
) -> Option<Vec<T>> {
    let mut reader = Reader::from_reader(xml);
    let mut buffer = Vec::new();
    let mut found = Vec::new();
    loop {
        match reader.read_event_into(&mut buffer) {
            Ok(Event::Start(event) | Event::Empty(event))
                if names.contains(&event.local_name().as_ref()) =>
            {
                if let Some(value) = collect(&event) {
                    found.push(value);
                }
            }
            Ok(Event::Eof) => break,
            Ok(_) => {}
            Err(_) => return None,
        }
        buffer.clear();
    }
    Some(found)
}

/// The first `max` of `items`, and the rest: what a report prints whole, and what it counts instead.
///
/// A crafted document cannot grow a report without bound: the caller prints the first list and counts
/// the second, so the count says what the report left out.
pub(crate) fn capped<T>(mut items: Vec<T>, max: usize) -> (Vec<T>, Vec<T>) {
    if items.len() > max {
        let rest = items.split_off(max);
        (items, rest)
    } else {
        (items, Vec::new())
    }
}

/// `text` as one line: every break a text stack may take becomes `\n`.
pub(crate) fn one_line(text: String) -> String {
    if !text.chars().any(is_line_break) {
        return text;
    }
    let mut out = String::with_capacity(text.len() + 4);
    let mut characters = text.chars().peekable();
    while let Some(character) = characters.next() {
        match character {
            '\r' => {
                characters.next_if_eq(&'\n');
                out.push_str("\\n");
            }
            _ if is_line_break(character) => out.push_str("\\n"),
            _ => out.push(character),
        }
    }
    out
}

fn is_line_break(character: char) -> bool {
    matches!(
        character,
        '\n' | '\r' | '\u{0B}' | '\u{0C}' | '\u{85}' | '\u{2028}' | '\u{2029}'
    )
}

/// Neutralize a name taken from an untrusted source: control characters, line breaks, both path
/// separators and the `[`/`]` a media marker is built from become `_`.
pub(crate) fn neutralized_name(name: &str) -> String {
    name.chars()
        .map(|c| {
            if c.is_control() || is_line_break(c) || matches!(c, '/' | '\\' | '[' | ']') {
                '_'
            } else {
                c
            }
        })
        .collect()
}

/// Truncate to at most `max_chars` Unicode characters, appending "…" if truncated.
pub(crate) fn truncate(input: &str, max_chars: usize) -> String {
    let Some(last_kept) = max_chars.checked_sub(1) else {
        return String::new();
    };
    let mut chars = input.char_indices();
    let Some((cut, _)) = chars.nth(last_kept) else {
        return input.to_string();
    };
    if chars.next().is_none() {
        return input.to_string();
    }
    format!("{}…", input[..cut].trim_end())
}

/// `bytes` as lowercase hexadecimal, for a test fixture's PDF literal string.
#[cfg(test)]
pub(crate) fn hex_string(bytes: &[u8]) -> String {
    bytes
        .iter()
        .fold(String::with_capacity(bytes.len() * 2), |mut acc, b| {
            use std::fmt::Write as _;
            let _ = write!(acc, "{b:02x}");
            acc
        })
}

/// `name` without the six-character tag a subset states in front of it: a PDF that embeds a face's
/// subset names it `ABCDEF+Baskerville`, and the face a machine installs is `Baskerville`. Every
/// comparison of a file's `/BaseFont` against a face's own name reads the name through this, and the
/// test is the one the renderer applies — any six characters before a `+`, not six upper-case ones —
/// so a file it reads as `Baskerville` is not one this reader calls `ABCxyz+Baskerville`.
pub(crate) fn without_subset_prefix(name: &str) -> &str {
    // The tag is the six characters a subset states before its `+`: `ABCDEF+Baskerville` is a subset
    // of `Baskerville`.
    match name.split_once('+') {
        Some((tag, rest)) if tag.len() == "ABCDEF".len() => rest,
        _ => name,
    }
}

/// `name` without its extension.
fn name_stem(name: &str) -> &str {
    match name.rsplit_once('.') {
        Some((stem, _)) if !stem.is_empty() => stem,
        _ => name,
    }
}

/// `name` with `_n` before its extension, or `name` itself for `n <= 1`.
pub(crate) fn suffixed_name(name: &str, n: u32) -> String {
    let stem = name_stem(name);
    let ext = name.strip_prefix(stem).unwrap_or_default();
    let numbered = if n <= 1 {
        stem.to_string()
    } else {
        format!("{stem}_{n}")
    };
    format!("{numbered}{ext}")
}

/// The five HTML entities the readers decode back to characters, in the order that makes
/// double-encoded input (`&amp;#39;`) come out right.
const HTML_ENTITIES: &[(char, &str)] = &[
    ('&', "&amp;"),
    ('\'', "&#39;"),
    ('<', "&lt;"),
    ('>', "&gt;"),
    ('"', "&quot;"),
];

/// `s` with the five HTML entities decoded.
pub(crate) fn decode_html_entities(s: &str) -> String {
    if !s.contains('&') {
        return s.to_string();
    }
    let mut result = s.to_string();
    for &(ch, entity) in HTML_ENTITIES {
        let mut buf = [0u8; 4];
        let replacement = ch.encode_utf8(&mut buf);
        result = result.replace(entity, replacement);
    }
    result
}

#[cfg(test)]
pub(crate) mod test {
    /// A `width` × `height` RGB PNG whose samples vary with their position, so a test that needs
    /// a picture no reader can mistake for a flat colour has one.
    #[must_use]
    #[expect(
        clippy::cast_possible_truncation,
        reason = "the samples are taken modulo 256, so they fit a byte"
    )]
    pub(crate) fn noisy_png(width: u32, height: u32) -> Vec<u8> {
        let mut image = image::RgbImage::new(width, height);
        for (x, y, pixel) in image.enumerate_pixels_mut() {
            *pixel = image::Rgb([
                (x.wrapping_mul(37) % 256) as u8,
                (y.wrapping_mul(59) % 256) as u8,
                ((x + y).wrapping_mul(23) % 256) as u8,
            ]);
        }
        let mut bytes = Vec::new();
        {
            use image::ImageEncoder as _;
            image::codecs::png::PngEncoder::new(&mut bytes)
                .write_image(
                    image.as_raw(),
                    width,
                    height,
                    image::ExtendedColorType::Rgb8,
                )
                .expect("a PNG encoder writes into memory");
        }
        bytes
    }
}
