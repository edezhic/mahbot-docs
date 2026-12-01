//! The `/BaseFont` names a PDF's body states, and the rewriting that makes the renderer's questions
//! reach a resolver.
//!
//! This is byte surgery on an untrusted file, kept apart from the answering in [`super`] so that one
//! module decides *what* a name should become and this one only *how* to write it: a rewrite keeps
//! the name's byte length, so no offset in the file moves and no cross-reference index goes stale.
//! Nothing here parses PDF syntax — it reads the two markers it needs — but it does skip the places
//! where those bytes are drawn text rather than a statement about a font: a stream's data, a string
//! literal, a hex string and a comment. A content stream that displays `/BaseFont /…` is therefore
//! never rewritten, and a file whose objects cannot be read at all is still reachable.
//!
//! A stream's data ends where its dictionary's `/Length` says it does, and at its first `endstream`
//! only when the length is an indirect reference or wrong. That is what keeps binary data spelling
//! `endstream` from being read as syntax: the alternative — refusing to rewrite — would leave a
//! Chinese file drawn in the renderer's boxes, which is the case this module exists for.

use std::collections::BTreeMap;
use std::ops::Range;

/// A marker this module reads, and where its value stands.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Marker {
    /// `/Subtype`, whose value says which kind of font dictionary follows.
    Subtype,
    /// `/BaseFont`, whose value is the name the file states for a font.
    BaseFont,
}

/// Every `/Subtype` and `/BaseFont` value in `bytes`, in the order the file states them, with the
/// dictionary each stands in: one walk, so a file naming a great many fonts costs one pass rather
/// than one per font.
///
/// The dictionary is a number of its own because a dictionary's keys come in any order: a `/BaseFont`
/// stated before its `/Subtype` is the same font, and a walk that took the last `/Subtype` it met
/// would call it by the previous dictionary's kind.
pub(super) fn body_names(bytes: &[u8]) -> Vec<(Marker, Range<usize>, usize)> {
    let mut found = Vec::new();
    let mut at = 0;
    // The dictionaries the walk is inside, innermost last, and the next one's own number.
    let mut open: Vec<usize> = Vec::new();
    let mut next = 0;
    // The `/Length` the dictionary before a `stream` states, when it states one directly: what the
    // stream's data ends at.
    let mut length: Option<usize> = None;
    while at < bytes.len() {
        let rest = &bytes[at..];
        // A stream's data is content, not a statement about a font: a content stream that displays
        // `/BaseFont /…` is skipped whole rather than rewritten.
        if rest.starts_with(b"stream")
            && at > 0
            && !is_name_byte(bytes[at - 1])
            && bytes
                .get(at + b"stream".len())
                .is_some_and(u8::is_ascii_whitespace)
        {
            let mut start = at + b"stream".len();
            if start < bytes.len() && bytes[start] == b'\r' {
                start += 1;
            }
            if start < bytes.len() && bytes[start] == b'\n' {
                start += 1;
            }
            at = stream_end(bytes, start, length);
            length = None;
            continue;
        }
        // The bytes of a string, a hex string or a comment are content, not a dictionary's
        // statement: rewriting them would change what a page draws.
        if rest.starts_with(b"(") {
            at = past_string(bytes, at);
            continue;
        }
        if rest.starts_with(b"<<") {
            open.push(next);
            next += 1;
            at += 2;
            continue;
        }
        if rest.starts_with(b">>") {
            open.pop();
            at += 2;
            continue;
        }
        if rest.starts_with(b"<") {
            at = past_hex_string(bytes, at);
            continue;
        }
        if rest.starts_with(b"%") {
            at = past_comment(bytes, at);
            continue;
        }
        // `/Length` and not the `/Length1` a Type1 descriptor states: the key is the whole token.
        if rest.starts_with(b"/Length")
            && bytes
                .get(at + b"/Length".len())
                .is_some_and(u8::is_ascii_whitespace)
        {
            let (value, next) = integer(bytes, at + b"/Length".len());
            // `/Length 12 0 R` states the length somewhere else: the data's end is then the first
            // `endstream` after it.
            length = value.filter(|_| !starts_with_reference(bytes, next));
            at = next;
            continue;
        }
        let key = if rest.starts_with(b"/Subtype") {
            Some((Marker::Subtype, b"/Subtype".len()))
        } else if rest.starts_with(b"/BaseFont") {
            Some((Marker::BaseFont, b"/BaseFont".len()))
        } else {
            None
        };
        let Some((marker, key)) = key else {
            at += 1;
            continue;
        };
        let mut cursor = at + key;
        while cursor < bytes.len() && bytes[cursor].is_ascii_whitespace() {
            cursor += 1;
        }
        if cursor < bytes.len() && bytes[cursor] == b'/' {
            let start = cursor + 1;
            let end = bytes[start..]
                .iter()
                .position(|byte| !is_name_byte(*byte))
                .map_or(bytes.len(), |length| start + length);
            found.push((
                marker,
                start..end,
                open.last().copied().unwrap_or(usize::MAX),
            ));
        }
        at += key;
    }
    found
}

/// Where a stream's data ends: at the `/Length` its dictionary states, when that lands on an
/// `endstream`, and at the first `endstream` after its start otherwise.
fn stream_end(bytes: &[u8], start: usize, length: Option<usize>) -> usize {
    if let Some(end) = length.and_then(|length| start.checked_add(length))
        && end <= bytes.len()
    {
        let mut after = end;
        while after < bytes.len() && bytes[after].is_ascii_whitespace() {
            after += 1;
        }
        if bytes[after..].starts_with(b"endstream") {
            return end;
        }
    }
    bytes[start..]
        .windows(b"endstream".len())
        .position(|window| window == b"endstream")
        .map_or(bytes.len(), |offset| start + offset)
}

/// The integer that starts at `at`, after any whitespace, and the offset past it.
fn integer(bytes: &[u8], at: usize) -> (Option<usize>, usize) {
    let mut cursor = at;
    while cursor < bytes.len() && bytes[cursor].is_ascii_whitespace() {
        cursor += 1;
    }
    let start = cursor;
    while cursor < bytes.len() && bytes[cursor].is_ascii_digit() {
        cursor += 1;
    }
    let value = std::str::from_utf8(&bytes[start..cursor])
        .ok()
        .and_then(|digits| digits.parse().ok());
    (value, cursor)
}

/// Whether a reference follows at `at`: the `0 R` that makes an integer an indirect one. The integer
/// at `at` is the value the caller has already read, so one more number and an `R` are what a
/// reference states.
fn starts_with_reference(bytes: &[u8], at: usize) -> bool {
    let mut cursor = at;
    while cursor < bytes.len() && bytes[cursor].is_ascii_whitespace() {
        cursor += 1;
    }
    let start = cursor;
    while cursor < bytes.len() && bytes[cursor].is_ascii_digit() {
        cursor += 1;
    }
    if cursor == start {
        return false;
    }
    while cursor < bytes.len() && bytes[cursor].is_ascii_whitespace() {
        cursor += 1;
    }
    bytes[cursor..].starts_with(b"R")
        && bytes
            .get(cursor + 1)
            .is_none_or(|byte| !is_name_byte(*byte))
}

/// The offset past the string literal that starts at `at`: parentheses nest, and a backslash
/// escapes the byte after it.
fn past_string(bytes: &[u8], at: usize) -> usize {
    let mut depth = 0_u32;
    let mut cursor = at;
    while cursor < bytes.len() {
        match bytes[cursor] {
            b'\\' => cursor += 1,
            b'(' => depth += 1,
            b')' => {
                depth = depth.saturating_sub(1);
                if depth == 0 {
                    return cursor + 1;
                }
            }
            _ => {}
        }
        cursor += 1;
    }
    bytes.len()
}

/// The offset past the hex string that starts at `at`.
fn past_hex_string(bytes: &[u8], at: usize) -> usize {
    bytes[at..]
        .iter()
        .position(|byte| *byte == b'>')
        .map_or(bytes.len(), |length| at + length + 1)
}

/// The offset past the comment that starts at `at`, which runs to the end of its line.
fn past_comment(bytes: &[u8], at: usize) -> usize {
    bytes[at..]
        .iter()
        .position(|byte| matches!(byte, b'\n' | b'\r'))
        .map_or(bytes.len(), |length| at + length + 1)
}

/// Every `/BaseFont` name in `bytes`, grouped by the name it states, with whether the dictionary
/// stating it is a composite (`/Subtype /Type0`) font, from the markers [`body_names`] already found.
///
/// The name is grouped *decoded*, because a name holding a space or a delimiter is written with
/// `#`-escapes: the token replaces the encoded bytes, so the length the file states is the length
/// that stands. The composite flag is what decides whether a rewrite may touch the range: a simple
/// font that happens to state the same name is another font, and its name is not this module's to
/// change — the standard face it is asked about is chosen from that name. A name is therefore
/// answered once per dictionary that states it, and a real `Type0` font answers it twice: once
/// composite, on its own dictionary, and once not, on the descendant that states no `/Type0`.
pub(super) fn base_fonts(
    body: &[(Marker, Range<usize>, usize)],
    bytes: &[u8],
) -> BTreeMap<String, Vec<(Range<usize>, bool)>> {
    // Each dictionary's own `/Subtype` and the `/BaseFont`s it states, by the dictionary the walk
    // numbered: a dictionary's keys come in any order, so a `/BaseFont` stated before its `/Subtype`
    // belongs to it and not to the dictionary before it.
    let mut dictionaries: BTreeMap<usize, (Option<String>, Vec<Range<usize>>)> = BTreeMap::new();
    for (marker, range, dictionary) in body {
        let entry = dictionaries.entry(*dictionary).or_default();
        match marker {
            Marker::Subtype => entry.0 = decode_name(&bytes[range.clone()]).ok(),
            Marker::BaseFont => entry.1.push(range.clone()),
        }
    }
    let mut names: BTreeMap<String, Vec<(Range<usize>, bool)>> = BTreeMap::new();
    for (subtype, ranges) in dictionaries.into_values() {
        let composite = subtype.as_deref() == Some("Type0");
        for range in ranges {
            let Ok(name) = decode_name(&bytes[range.clone()]) else {
                continue;
            };
            names.entry(name).or_default().push((range, composite));
        }
    }
    names
}

/// Whether `byte` may stand in a PDF name without an escape.
fn is_name_byte(byte: u8) -> bool {
    byte.is_ascii_alphanumeric()
        || matches!(byte, b'-' | b'_' | b'.' | b'+' | b'!' | b'~' | b'*' | b'#')
}

/// The token a rewritten name becomes when the file's own bytes are replaced: a marker, and padding
/// to the length the original name occupied. `!` is a regular character in a PDF name and belongs to
/// no standard family's word.
pub(super) fn token(index: usize, length: usize) -> String {
    let mut token = marker(index);
    while token.len() < length {
        token.push('!');
    }
    token
}

/// The token a rewritten name becomes when the document is written again, where nothing keeps a
/// length because every offset moves anyway.
///
/// Every second byte is a `!`, so no two letters stand together and no standard family's word — the
/// shortest is `mono` — can appear in a token at any index. A contiguous base-36 number spells one
/// eventually (`sans` at 1 320 184), and a token stating a family's word would be drawn as that
/// standard face, which is the rewrite defeated by its own name.
pub(super) fn marker(index: usize) -> String {
    let mut token = String::from("!");
    let mut value = index;
    let mut digits = Vec::new();
    loop {
        #[expect(
            clippy::cast_possible_truncation,
            reason = "a remainder below thirty-six is a digit"
        )]
        let digit = char::from_digit((value % 36) as u32, 36).unwrap_or('0');
        digits.push(digit);
        value /= 36;
        if value == 0 {
            break;
        }
    }
    for digit in digits.into_iter().rev() {
        if token.len() > 1 {
            token.push('!');
        }
        token.push(digit);
    }
    token
}

/// Replace each of `ranges` with a token of its own, numbering them from `first`, and answer the token
/// each range now states.
///
/// Each range is a font of its own, so each gets a name of its own: a query carries a font's name
/// alone, and two fonts stating one name are one font to the renderer.
///
/// A token that does not fit the name it replaces would move every offset after it, so a name shorter
/// than its own token's digits is left as the file states it — and then *nothing* is answered, so the
/// caller knows the name was not redirected and can try its second path.
pub(super) fn replace_each(bytes: &mut [u8], ranges: &[Range<usize>], first: usize) -> Vec<String> {
    let mut installed = Vec::with_capacity(ranges.len());
    for (offset, range) in ranges.iter().enumerate() {
        let token = token(first + offset, range.len());
        if token.len() != range.len() {
            return Vec::new();
        }
        installed.push(token);
    }
    for (range, token) in ranges.iter().zip(&installed) {
        bytes[range.clone()].copy_from_slice(token.as_bytes());
    }
    installed
}

/// A PDF name's bytes, with its `#`-escapes decoded.
pub(super) fn decode_name(encoded: &[u8]) -> Result<String, ()> {
    let mut decoded = Vec::with_capacity(encoded.len());
    let mut at = 0;
    while at < encoded.len() {
        if encoded[at] == b'#' && at + 2 < encoded.len() {
            let hex = std::str::from_utf8(&encoded[at + 1..at + 3]).map_err(|_| ())?;
            decoded.push(u8::from_str_radix(hex, 16).map_err(|_| ())?);
            at += 3;
        } else {
            decoded.push(encoded[at]);
            at += 1;
        }
    }
    String::from_utf8(decoded).map_err(|_| ())
}

/// Whether `haystack` holds `needle` anywhere.
pub(super) fn contains(haystack: &[u8], needle: &[u8]) -> bool {
    haystack
        .windows(needle.len())
        .any(|window| window == needle)
}
