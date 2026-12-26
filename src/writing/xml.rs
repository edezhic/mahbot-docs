//! The string surgery the writing half does on a package's XML parts.
//!
//! Each helper here keeps a part this crate writes and a part it edits from disagreeing about a
//! tag's shape. [`attribute_value`] spells an attribute the way a part is read back here, and the
//! widening, [`attribute_value_any_quote`], the way an XML parser does — for the two package parts
//! docxtemplater parses as XML rather than with a regex, and for the values the writer reads
//! out of a deck's layout and its master: one it copies into a part it writes (a placeholder's
//! `p:ph`, a shape's name) and one it reads only to decide what to write (the typography a style
//! states). A part is XML text, never a parsed tree: an edit changes the bytes of the one element
//! it names and carries every other byte through, which is what keeps a chart, a comment or a macro
//! intact.
//!
//! The helpers return `Option`/`Result` rather than panicking on a part a malformed producer wrote.
//! A name is a format word the caller states (an element's own name), so the regular expressions
//! built from it are the caller's own and not a document's bytes.

use crate::operation::Failure;
use crate::support::attribute_any_quote;
pub(super) use crate::support::pattern;
use crate::vocabulary::vocabulary;
use regex::Regex;
use std::borrow::{Borrow, Cow};
use std::sync::{Arc, LazyLock};

/// The close of an open tag, used when an attribute is appended to one that states none.
static CLOSE_TAG: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"(\s*\/?>)$").expect("the close of an open tag must build a regular expression")
});

/// One entity reference, for [`xml_unescape`].
static ENTITY: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"&(#[0-9]+|#x[0-9a-fA-F]+|[a-zA-Z][a-zA-Z0-9]*);")
        .expect("an entity reference must build a regular expression")
});

pub(super) use crate::support::{
    PAIRED_MIDDLE, close_tag, element_pattern, open_tag, open_tag_with, self_closing_tag,
    self_closing_tag_with, tag_shapes,
};

/// The pattern of a tag of `name` in all three spellings a part may write it, for a balanced walk:
/// the self-closing shape, the open one and the close one. A walker tells them apart by the text the
/// match carries, so the spellings stay disjoint ([`PAIRED_MIDDLE`]).
///
/// # Panics
///
/// The name is a format word the caller states; one that does not build a regular expression is a
/// defect here.
#[must_use]
pub(super) fn tag_pattern(name: &str) -> Arc<Regex> {
    pattern(format!(
        "{}|{}|{}",
        self_closing_tag(name),
        open_tag_with(name, PAIRED_MIDDLE),
        close_tag(name)
    ))
}

/// A local name with any namespace prefix (or none) in front of it.
fn any_prefix(local: &str) -> String {
    format!(r"(?:[A-Za-z_][\w.-]*:)?{}", regex::escape(local))
}

/// [`tag_pattern`] for a caller-stated local name, matching the element under any namespace prefix.
///
/// # Panics
///
/// The local name is a format word the caller states; one that does not build a regular expression
/// is a defect here.
#[must_use]
pub(super) fn local_tag_pattern(local: &str) -> Arc<Regex> {
    tag_pattern(&any_prefix(local))
}

/// [`element_pattern`] for a caller-stated local name under any namespace prefix.
///
/// # Panics
///
/// The local name is a format word the caller states; one that does not build a regular expression
/// is a defect here.
#[must_use]
pub(super) fn local_element_pattern(local: &str) -> Arc<Regex> {
    element_pattern(&any_prefix(local))
}

/// The close tag of a caller-stated local name under any namespace prefix.
///
/// # Panics
///
/// The local name is a format word the caller states; one that does not build a regular expression
/// is a defect here.
#[must_use]
pub(super) fn local_close_pattern(local: &str) -> Arc<Regex> {
    pattern(close_tag(&any_prefix(local)))
}

/// The prefix the element tag spells, with its colon (`x:`), or the empty string when it has none.
#[must_use]
pub(super) fn tag_prefix(tag: &str) -> String {
    let rest = tag.strip_prefix("</").or_else(|| tag.strip_prefix('<'));
    let Some(name) = rest.and_then(|rest| {
        rest.split(|character: char| {
            character.is_whitespace() || character == '/' || character == '>'
        })
        .next()
    }) else {
        return String::new();
    };
    name.rsplit_once(':')
        .map_or_else(String::new, |(prefix, _)| format!("{prefix}:"))
}

/// The local name of the root element of `xml_text`.
#[must_use]
pub(super) fn root_local(xml_text: &str) -> Option<String> {
    let mut reader = quick_xml::Reader::from_str(xml_text);
    loop {
        match reader.read_event() {
            Ok(quick_xml::events::Event::Start(start) | quick_xml::events::Event::Empty(start)) => {
                return Some(start.local_name().as_ref().to_string());
            }
            Ok(quick_xml::events::Event::Eof) | Err(_) => return None,
            Ok(_) => {}
        }
    }
}

/// [`open_to_paired`] of a self-closing tag: the tag with its `/>` turned into `>`.
#[must_use]
pub(super) fn open_to_paired(tag: &str) -> String {
    tag.strip_suffix("/>").map_or_else(
        || tag.to_string(),
        |stripped| format!("{}>", stripped.trim_end()),
    )
}

/// The pattern of an element of `name` in both shapes, whose open tag also states
/// `attr="value"` — a `<w:br w:type="page"/>` told apart from a bare line break.
///
/// # Panics
///
/// The names are format words the caller states; one that does not build a regular expression is a
/// defect here.
#[must_use]
pub(super) fn element_with_attribute(name: &str, attr: &str, value: &str) -> Arc<Regex> {
    let middle = format!(
        r#"\b[^<>]*\b{}="{}"[^<>]*"#,
        regex::escape(attr),
        regex::escape(value)
    );
    pattern(format!(
        "{}|{}[\\s\\S]*?{}",
        self_closing_tag_with(name, &middle),
        open_tag_with(name, &middle),
        close_tag(name)
    ))
}

/// The balanced span of the `<name>` element that starts exactly at `at`, in either shape.
///
/// Found by balancing rather than by a lazy close match, because the first `</name>` may close a
/// nested element of the same name (a `<w:rPrChange>` holds its own `<w:rPr>`). Deliberately not a
/// [`tag_pattern`] walk: the scan starts at `at` and runs once per element, so walking the whole
/// part each time would be quadratic.
#[must_use]
pub(super) fn element_span(xml_text: &str, at: usize, name: &str) -> Option<(usize, usize)> {
    let rest = xml_text.get(at..)?;
    let open = pattern(format!(
        "(?:{})|(?:{})",
        self_closing_tag(name),
        open_tag_with(name, PAIRED_MIDDLE)
    ));
    let found = open.find(rest)?;
    if found.start() != 0 {
        return None;
    }
    let tag = found.as_str();
    if tag.ends_with("/>") {
        return Some((at, at.saturating_add(tag.len())));
    }
    let mut depth = 1usize;
    let body_start = at.saturating_add(tag.len());
    for token in tag_pattern(name).find_iter(&xml_text[body_start..]) {
        let text = token.as_str();
        if text.starts_with("</") {
            depth = depth.saturating_sub(1);
            if depth == 0 {
                return Some((at, body_start.saturating_add(token.end())));
            }
        } else if !text.ends_with("/>") {
            depth = depth.saturating_add(1);
        }
    }
    None
}

/// The shape of an element a part states: its own open tag byte for byte, where its body starts,
/// whether it closes itself, and where its close tag starts (absent for an element a part opens and
/// never closes).
#[derive(Clone, Copy, Debug)]
pub(super) struct ElementEdges<'a> {
    /// The open tag as the part spells it, attributes and all.
    pub(super) open: &'a str,
    /// The byte offset just past the open tag.
    pub(super) body_start: usize,
    /// Whether the open tag closes itself, so the element has no body.
    pub(super) self_closing: bool,
    /// The byte offset where the close tag starts, when the part states one.
    pub(super) close: Option<usize>,
}

/// The open tag of the element `element` named `name`, or the whole text when it is not one.
#[must_use]
pub(super) fn open_tag_of<'a>(element: &'a str, name: &str) -> &'a str {
    element_edges(element, name).map_or(element, |edges| edges.open)
}

/// The byte just past the first open tag in `text`, ignoring `>` inside a quoted attribute value,
/// or `None` when it has no closing `>` or runs into another tag.
pub(super) fn open_tag_end(text: &str) -> Option<usize> {
    let mut quote = None;
    for (index, byte) in text.bytes().enumerate() {
        match quote {
            Some(open) if byte == open => quote = None,
            None if byte == b'"' || byte == b'\'' => quote = Some(byte),
            None if byte == b'>' => return Some(index.saturating_add(1)),
            None if byte == b'<' && index > 0 => return None,
            _ => {}
        }
    }
    None
}

/// A container of counted children (`<mergeCells>`, `<hyperlinks>`, `<cols>`, `<dataValidations>`,
/// `<protectedRanges>`, `<ignoredErrors>`, `<definedNames>`): each child's own text is passed
/// through `change`, which answers the child's new text or `None` to drop it. An emptied container
/// is dropped whole, and a `count` the file stated follows the survivors — a count is never
/// invented, since several of these elements declare no attributes at all.
pub(super) fn counted_container(
    block: &str,
    child: &Regex,
    mut change: impl FnMut(&str) -> Option<String>,
) -> String {
    let mut held = 0usize;
    let mut kept = 0usize;
    let body = child.replace_all(block, |captures: &regex::Captures<'_>| {
        held = held.saturating_add(1);
        let entry = captures.get(0).map_or("", |found| found.as_str());
        match change(entry) {
            None => String::new(),
            Some(next) => {
                kept = kept.saturating_add(1);
                next
            }
        }
    });
    if held == 0 {
        return block.to_string();
    }
    if kept == 0 {
        return String::new();
    }
    let open_end = open_tag_end(block).unwrap_or(block.len());
    let open = &block[..open_end];
    let rewritten = if attribute_value_any_quote(open, "count").is_some() {
        set_xml_attribute(open, "count", Some(&kept.to_string()))
    } else {
        open.to_string()
    };
    format!("{rewritten}{}", &body[open_end.min(body.len())..])
}

/// The edges of the element `element` (which starts at the element) named `name`, or `None` when it
/// does not start with such a tag.
#[must_use]
pub(super) fn element_edges<'a>(element: &'a str, name: &str) -> Option<ElementEdges<'a>> {
    let open = pattern(format!(
        "^(?:{}|{})",
        self_closing_tag(name),
        open_tag_with(name, PAIRED_MIDDLE)
    ))
    .find(element)?;
    let open = open.as_str();
    let body_start = open.len();
    if open.ends_with("/>") {
        return Some(ElementEdges {
            open,
            body_start,
            self_closing: true,
            close: Some(body_start),
        });
    }
    let close = pattern(close_tag(name))
        .find(&element[body_start..])
        .map(|found| body_start + found.start());
    Some(ElementEdges {
        open,
        body_start,
        self_closing: false,
        close,
    })
}

/// [`element_edges`] for a caller-stated local name under any namespace prefix.
#[must_use]
pub(super) fn element_edges_local<'a>(element: &'a str, local: &str) -> Option<ElementEdges<'a>> {
    element_edges(element, &any_prefix(local))
}

/// An element's open tag with the self-closing form opened, so a caller can write children into
/// it, and the text of its body (`""` for a self-closing element).
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct ElementParts {
    /// The open tag, with `/>` rewritten to `>` when the element closed itself.
    pub(super) open: String,
    /// The text between the open and close tags, `""` for a self-closing element.
    pub(super) body: String,
}

/// The open tag and body of `element`, named `name`.
#[must_use]
pub(super) fn element_parts(element: &str, name: &str) -> Option<ElementParts> {
    let edges = element_edges(element, name)?;
    if edges.self_closing {
        let end = edges.open.len().saturating_sub(2);
        return Some(ElementParts {
            open: format!("{}>", &edges.open[..end]),
            body: String::new(),
        });
    }
    let close = edges.close.unwrap_or(element.len());
    Some(ElementParts {
        open: edges.open.to_string(),
        body: element[edges.body_start..close].to_string(),
    })
}

/// `element` with `name="value"` set on its own open tag, or `None` to remove the attribute. Only
/// the open tag is touched, so an attribute of the same name on a child is the child's own.
///
/// Every replacement is a closure, never a replacement string: a `$` in `value` is literal text,
/// not a substitution pattern.
#[must_use]
pub(super) fn set_xml_attribute(element: &str, name: &str, value: Option<&str>) -> String {
    let Some(open_end) = open_tag_end(element) else {
        return element.to_string();
    };
    let (open, rest) = element.split_at(open_end);
    let written = match (attribute_any_quote(open, name), value) {
        (Some(attribute), Some(value)) => format!(
            "{} {name}=\"{value}\"{}",
            &open[..attribute.start],
            &open[attribute.end..]
        ),
        (Some(attribute), None) => {
            format!("{}{}", &open[..attribute.start], &open[attribute.end..])
        }
        (None, Some(value)) => CLOSE_TAG
            .replace(open, |captures: &regex::Captures<'_>| {
                format!(
                    " {name}=\"{value}\"{}",
                    captures.get(1).map_or("", |found| found.as_str())
                )
            })
            .into_owned(),
        (None, None) => open.to_string(),
    };
    written + rest
}

/// `body` with `element` written where `order` puts it: after every child the sequence puts before
/// it and before the first it puts after it. A child is ranked by its own local name, since a body
/// may spell its children with a namespace prefix (`<w:sz>`).
#[must_use]
pub(super) fn insert_ordered_child(
    body: &str,
    name: &str,
    element: &str,
    order: &[&str],
) -> String {
    let placed = rank(name, order);
    for (start, _, child) in any_element_spans(body) {
        if rank(&child, order) > placed {
            let mut out = body.to_string();
            out.insert_str(start, element);
            return out;
        }
    }
    format!("{body}{element}")
}

/// A child's place in `order`, or past the end when the sequence does not name it.
fn rank(name: &str, order: &[&str]) -> usize {
    let local = name.split_once(':').map_or(name, |(_, local)| local);
    order
        .iter()
        .position(|candidate| *candidate == local)
        .unwrap_or(order.len())
}

/// Every top-level element in `body`, as `(start, end, name)`. A scanner rather than a regular
/// expression: the close tag has to name the open tag's own element, which Rust's `regex` cannot
/// express without a backreference.
fn any_element_spans(body: &str) -> Vec<(usize, usize, String)> {
    let bytes = body.as_bytes();
    let mut spans = Vec::new();
    let mut at = 0;
    while at < bytes.len() {
        if bytes[at] != b'<' {
            at += 1;
            continue;
        }
        let name_start = at + 1;
        let mut name_end = name_start;
        while name_end < bytes.len()
            && (bytes[name_end].is_ascii_alphanumeric()
                || matches!(bytes[name_end], b':' | b'_' | b'-' | b'.'))
        {
            name_end += 1;
        }
        if name_end == name_start {
            at += 1;
            continue;
        }
        let name = &body[name_start..name_end];
        let Some(open_end) = open_tag_end(&body[at..]) else {
            break;
        };
        let tag_end = at.saturating_add(open_end).saturating_sub(1);
        if body[name_end..tag_end].ends_with('/') {
            spans.push((at, tag_end + 1, name.to_string()));
            at = tag_end + 1;
            continue;
        }
        let close = format!("</{name}");
        let mut search = tag_end + 1;
        let mut end = None;
        while let Some(offset) = body[search..].find(&close) {
            let close_start = search + offset;
            let after = close_start + close.len();
            let follows = body[after..].chars().next();
            if follows.is_some_and(|next| next == '>' || next.is_whitespace())
                && let Some(gt) = body[after..].find('>')
            {
                end = Some(after + gt + 1);
                break;
            }
            search = after;
        }
        let end = end.unwrap_or(bytes.len());
        spans.push((at, end, name.to_string()));
        at = end;
    }
    spans
}

/// An element in a part: its span and its own text.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct ElementSpan {
    /// The byte offset where the element starts.
    pub(super) start: usize,
    /// The byte offset just past the element.
    pub(super) end: usize,
    /// The element's own text, byte for byte.
    pub(super) text: String,
}

/// The first `<name>` element of `xml`.
#[must_use]
pub(super) fn first_element(xml: &str, name: &str) -> Option<ElementSpan> {
    let found = element_pattern(name).find(xml)?;
    Some(ElementSpan {
        start: found.start(),
        end: found.end(),
        text: found.as_str().to_string(),
    })
}

/// Whether a part opens a `<name>` element and never closes it. The element patterns read the
/// closed shapes alone, so such an element is invisible to them; a writer that placed a second one
/// beside it would produce a part a reader offers to repair.
#[must_use]
pub(super) fn opened_not_closed(xml: &str, name: &str) -> bool {
    let tags = pattern(format!(
        "{}|{}|{}",
        self_closing_tag(name),
        open_tag_with(name, PAIRED_MIDDLE),
        close_tag(name)
    ));
    let mut opens = 0usize;
    let mut closes = 0usize;
    for found in tags.find_iter(xml) {
        let tag = found.as_str();
        if tag.starts_with("</") {
            closes += 1;
        } else if !tag.ends_with("/>") {
            opens += 1;
        }
    }
    opens > closes
}

/// The `<name>` element a caller is about to write beside, with a part that opens it and never
/// closes it refused rather than read as absent.
///
/// # Errors
///
/// The part holds the element opened and never closed, so it cannot be edited safely.
pub(super) fn writable_element(
    xml: &str,
    name: &str,
    what: &str,
) -> Result<Option<ElementSpan>, Failure> {
    if let Some(span) = first_element(xml, name) {
        return Ok(Some(span));
    }
    if opened_not_closed(xml, name) {
        return Err(Failure::usage(vocabulary().marks.format(
            "edit_element_unclosed",
            &[("what", what), ("name", name)],
        )));
    }
    Ok(None)
}

/// `value` with XML's five predefined characters escaped.
#[must_use]
pub(super) fn xml_escape(value: &str) -> String {
    let mut out = String::with_capacity(value.len());
    for character in value.chars() {
        match crate::support::xml_entity(character) {
            Some(entity) => out.push_str(entity),
            None => out.push(character),
        }
    }
    out
}

/// Whether `text` holds an entity reference, which a raw slot is escaped again for.
#[must_use]
pub(super) fn holds_entity(text: &str) -> bool {
    ENTITY.is_match(text)
}

/// `value` as a produced part spells it: the text a document states, with the markup characters
/// escaped. A value read from a part is the text as written, its entities not yet decoded, so it is
/// decoded first and then escaped — which round-trips a well-formed value and repairs a raw `<` or
/// `&` a reader accepted.
#[must_use]
pub(super) fn escaped_text(value: &str) -> String {
    xml_escape(&xml_unescape(value))
}

/// `text` with both layers the format encodes it in undone — its XML entities, then the `_xHHHH_`
/// escape — so a value a part states where the text is plain is the spelling a reader sees. An
/// element's body, which may hold a CDATA section or a comment, is [`element_text`]'s.
/// A text that states neither layer is answered borrowed.
#[must_use]
pub(super) fn decoded_x_string(text: &str) -> Cow<'_, str> {
    if !holds_entity(text) && !text.contains("_x") {
        return Cow::Borrowed(text);
    }
    Cow::Owned(crate::support::unescaped_x_string(&xml_unescape(text)).into_owned())
}

/// An element's body as a reader sees it: a comment dropped, a CDATA section's content taken as
/// itself, every other run's entities undone, and then the `_xHHHH_` escape — so a formula or a
/// defined name a part wrote with markup is the text it states, not the markup around it. A body
/// that states no markup is [`decoded_x_string`]'s, and one that states neither is answered
/// borrowed.
#[must_use]
pub(super) fn element_text(body: &str) -> Cow<'_, str> {
    if !body.contains('<') {
        return decoded_x_string(body);
    }
    let mut out = String::with_capacity(body.len());
    let mut rest = body;
    while let Some(at) = rest.find('<') {
        out.push_str(&xml_unescape(&rest[..at]));
        rest = &rest[at..];
        if let Some(inner) = rest.strip_prefix("<![CDATA[") {
            let (text, after) = inner.split_once("]]>").unwrap_or((inner, ""));
            out.push_str(text);
            rest = after;
        } else if let Some(inner) = rest.strip_prefix("<!--") {
            rest = inner.split_once("-->").map_or("", |(_, after)| after);
        } else {
            out.push('<');
            rest = &rest[1..];
        }
    }
    out.push_str(&xml_unescape(rest));
    Cow::Owned(crate::support::unescaped_x_string(&out).into_owned())
}

/// An attribute of a spreadsheet part as the text it states ([`decoded_x_string`]).
#[must_use]
pub(super) fn x_string_attribute(text: &str, name: &str) -> Option<String> {
    attribute_value_any_quote(text, name).map(|value| decoded_x_string(value).into_owned())
}

/// `text` with its entity references resolved, so a value is matched against the text a reader
/// sees rather than the escaping a writer chose.
///
/// The digits are matched as digits and only as digits: a looser pattern would read `&#123abc;` as
/// the number 123 followed by junk and inject a brace. A code point Rust cannot represent (a lone
/// surrogate, which JavaScript would carry) is left as the character reference it arrived as.
#[must_use]
pub(super) fn xml_unescape(text: &str) -> String {
    ENTITY
        .replace_all(text, |captures: &regex::Captures<'_>| {
            let whole = captures.get(0).map_or("", |found| found.as_str());
            let body = captures.get(1).map_or("", |found| found.as_str());
            if !body.starts_with('#') {
                return match body {
                    "amp" => "&".to_string(),
                    "lt" => "<".to_string(),
                    "gt" => ">".to_string(),
                    "quot" => "\"".to_string(),
                    "apos" => "'".to_string(),
                    _ => whole.to_string(),
                };
            }
            let code = if let Some(hex) = body.strip_prefix("#x") {
                u32::from_str_radix(hex, 16).ok()
            } else {
                body.strip_prefix('#')
                    .and_then(|digits| digits.parse().ok())
            };
            code.filter(|code| *code > 0 && *code <= 0x10_FFFF)
                .and_then(char::from_u32)
                .map_or_else(|| whole.to_string(), String::from)
        })
        .into_owned()
}

/// `1, 2 or 3` (or `1, 2 and 3`) — how these messages name the values a rule allows.
#[must_use]
pub(super) fn listed<S: Borrow<str>>(values: &[S], conjunction: &str) -> String {
    match values.split_last() {
        None => String::new(),
        Some((last, [])) => last.borrow().to_string(),
        Some((last, rest)) => format!("{} {conjunction} {}", rest.join(", "), last.borrow()),
    }
}

/// The value of the attribute `name` on a tag, or `None` when the tag states none.
///
/// Spelled `\bname="([^"]*)"`, with `name` escaped
/// because an attribute name is a literal: a single-quoted value and whitespace around the `=` are
/// not read.
#[must_use]
pub(super) fn attribute_value<'a>(tag: &'a str, name: &str) -> Option<&'a str> {
    value_of(tag, format!(r#"\b{}="([^"]*)""#, regex::escape(name)))
}

pub(super) use crate::support::attribute_value_any_quote;

/// The first capture group of `text`'s match of `expression`: whichever quote style the attribute
/// was written with is the group that took part.
fn value_of(text: &str, expression: String) -> Option<&str> {
    crate::support::first_capture(text, &pattern(expression))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn attribute_value_reads_double_quotes_and_any_quote_reads_either() {
        let tag = r#"<Override PartName="/word/document.xml" ContentType="x"/>"#;
        assert_eq!(attribute_value(tag, "PartName"), Some("/word/document.xml"));
        assert_eq!(attribute_value(tag, "ContentType"), Some("x"));
        // A single-quoted value is one this regex does not read.
        let tag = "<Override PartName='/word/a.xml' ContentType='y'/>";
        assert_eq!(attribute_value(tag, "PartName"), None);
        assert_eq!(
            attribute_value_any_quote(tag, "PartName"),
            Some("/word/a.xml")
        );
        assert_eq!(attribute_value_any_quote(tag, "ContentType"), Some("y"));
        // So is a value written with whitespace around the `=`, which a parser accepts.
        let tag = r#"<Override PartName = "/word/b.xml"/>"#;
        assert_eq!(attribute_value(tag, "PartName"), None);
        assert_eq!(
            attribute_value_any_quote(tag, "PartName"),
            Some("/word/b.xml")
        );
        // A value holding the other quote character is read to its own closing quote.
        let tag = r#"<Override PartName="/word/it's.xml"/>"#;
        assert_eq!(attribute_value(tag, "PartName"), Some("/word/it's.xml"));
        assert_eq!(
            attribute_value_any_quote(tag, "PartName"),
            Some("/word/it's.xml")
        );
        let tag = r#"<Override PartName='/word/it"s.xml'/>"#;
        assert_eq!(
            attribute_value_any_quote(tag, "PartName"),
            Some("/word/it\"s.xml")
        );
        // An attribute the tag does not state is `None`, whatever quotes it uses.
        assert_eq!(attribute_value_any_quote(tag, "ContentType"), None);
        // Attribute-like text inside another value is not an attribute of the tag.
        let tag = r#"<definedName note=' name="Other"' name="Rate"/>"#;
        assert_eq!(attribute_value_any_quote(tag, "name"), Some("Rate"));
        let tag = r#"<table note='x ref="Z9"' ref='A1:B2'/>"#;
        assert_eq!(attribute_value_any_quote(tag, "ref"), Some("A1:B2"));
    }

    #[test]
    fn a_tag_name_may_be_a_pattern_the_caller_states() {
        // The drawing anchor reads both ends of an anchor with one name; escaping it would match
        // the literal text `xdr:(?:from|to)` and find no anchor at all.
        let anchor = Regex::new(&format!(
            "{}[\\s\\S]*?{}",
            open_tag_with("xdr:(?:from|to)", r"\b[\s\S]*?"),
            close_tag("xdr:(?:from|to)")
        ))
        .expect("an anchor pattern");
        let drawing = "<xdr:from><xdr:col>2</xdr:col><xdr:row>9</xdr:row></xdr:from>\
                       <xdr:to><xdr:col>4</xdr:col><xdr:row>11</xdr:row></xdr:to>";
        assert_eq!(anchor.find_iter(drawing).count(), 2);
    }

    #[test]
    fn an_element_pattern_matches_both_shapes_and_no_prefix() {
        let pattern = element_pattern("sheetData");
        assert!(pattern.is_match("<sheetData/>"));
        assert!(pattern.is_match("<sheetData count=\"1\">body</sheetData>"));
        assert!(!pattern.is_match("<sheetData>"));
        assert!(!pattern.is_match("<sheetDataExtra/>"));
    }

    #[test]
    fn a_self_closing_element_never_swallows_the_paired_one_beside_it() {
        // A backtracking engine tries the self-closing shape first and backs out of it; Rust's
        // `regex` would let the greedy `[^>]*` of the paired shape eat the `/` and take both
        // elements as one match, which deleted the next cell in a row.
        let xml = r#"<row r="1"><c r="A1"/><c r="B1"><v>2</v></c></row>"#;
        let found: Vec<&str> = element_pattern("c")
            .find_iter(xml)
            .map(|found| found.as_str())
            .collect();
        assert_eq!(found, [r#"<c r="A1"/>"#, r#"<c r="B1"><v>2</v></c>"#]);
        // The same for a tag carrying no attributes at all, and for one with a space before `/>`.
        let found: Vec<&str> = element_pattern("row")
            .find_iter(r#"<row/><row r="2" /><row r="3"><c r="A3"/></row>"#)
            .map(|found| found.as_str())
            .collect();
        assert_eq!(
            found,
            [
                "<row/>",
                r#"<row r="2" />"#,
                r#"<row r="3"><c r="A3"/></row>"#
            ]
        );
        // An element is matched by its own shape; the attribute a caller wants is then read off it,
        // never matched as part of the pattern.
        let found: Vec<&str> = element_pattern("c")
            .find_iter(xml)
            .filter(|found| attribute_value(found.as_str(), "r") == Some("A1"))
            .map(|found| found.as_str())
            .collect();
        assert_eq!(found, [r#"<c r="A1"/>"#]);
        // A paired element whose open tag ends in a space is still read as the paired shape.
        assert!(element_pattern("row").is_match(r#"<row r="2" ><c/></row>"#));
        assert!(!opened_not_closed("<row/><row></row>", "row"));
    }

    #[test]
    fn element_edges_and_parts_read_an_open_body_and_close() {
        let element = "<x a=\"1\">body</x>";
        let edges = element_edges(element, "x").expect("an element");
        assert_eq!(edges.open, "<x a=\"1\">");
        assert!(!edges.self_closing);
        assert_eq!(&element[edges.close.expect("a close")..], "</x>");
        let parts = element_parts(element, "x").expect("an element");
        assert_eq!(parts.open, "<x a=\"1\">");
        assert_eq!(parts.body, "body");

        let parts = element_parts("<x a=\"1\"/>", "x").expect("an element");
        assert_eq!(parts.open, "<x a=\"1\">");
        assert_eq!(parts.body, "");
    }

    #[test]
    fn a_greater_than_inside_a_value_does_not_end_the_open_tag() {
        let element = r#"<x note="a > b" ref="A1"><y/></x>"#;
        let edges = element_edges(element, "x").expect("an element");
        assert_eq!(edges.open, r#"<x note="a > b" ref="A1">"#);
        assert_eq!(open_tag_of(element, "x"), edges.open);
        let parts = element_parts(element, "x").expect("an element");
        assert_eq!(parts.body, "<y/>");
        let self_closing = r#"<x note="a > b"/>"#;
        let edges = element_edges(self_closing, "x").expect("an element");
        assert!(edges.self_closing);
        assert_eq!(edges.open, self_closing);
    }

    #[test]
    fn set_xml_attribute_replaces_adds_and_removes_without_expanding_dollars() {
        assert_eq!(
            set_xml_attribute("<c r=\"A1\" s=\"2\">", "r", Some("B2")),
            "<c r=\"B2\" s=\"2\">"
        );
        assert_eq!(
            set_xml_attribute("<c r=\"A1\">", "t", Some("inlineStr")),
            "<c r=\"A1\" t=\"inlineStr\">"
        );
        assert_eq!(
            set_xml_attribute("<c r=\"A1\" s=\"2\">", "s", None),
            "<c r=\"A1\">"
        );
        assert_eq!(
            set_xml_attribute("<c r='A1'>", "r", Some("B2")),
            "<c r=\"B2\">"
        );
        assert_eq!(set_xml_attribute("<x/>", "a", Some("$&")), "<x a=\"$&\"/>");
        assert_eq!(set_xml_attribute("no tag", "a", Some("1")), "no tag");
        assert_eq!(
            set_xml_attribute(
                r#"<table note=" ref='Z9'" ref="A1:B2">"#,
                "ref",
                Some("#REF!")
            ),
            r##"<table note=" ref='Z9'" ref="#REF!">"##
        );
        assert_eq!(
            set_xml_attribute(r#"<table note=' ref="Z9"' ref="A1:B2">"#, "ref", None),
            r#"<table note=' ref="Z9"'>"#
        );
        assert_eq!(
            set_xml_attribute(r#"<table note="a > b" ref="A1">"#, "ref", Some("B2")),
            r#"<table note="a > b" ref="B2">"#
        );
    }

    #[test]
    fn insert_ordered_child_places_a_child_by_its_local_name() {
        let order = ["a", "b", "c"];
        assert_eq!(
            insert_ordered_child("<b/><c/>", "a", "<a/>", &order),
            "<a/><b/><c/>"
        );
        assert_eq!(
            insert_ordered_child("<b/><c/>", "d", "<d/>", &order),
            "<b/><c/><d/>"
        );
        assert_eq!(
            insert_ordered_child("<w:i/>", "w:b", "<w:b/>", &["b", "i"]),
            "<w:b/><w:i/>"
        );
    }

    #[test]
    fn an_element_body_is_read_as_a_reader_sees_it_whatever_markup_it_uses() {
        // A CDATA section is another way a part states the same text, and a comment is markup a
        // reader never sees: neither is part of the value.
        assert_eq!(element_text("<![CDATA[SUM(A1)]]>"), "SUM(A1)");
        assert_eq!(element_text("A1<!-- a note -->+B1"), "A1+B1");
        assert_eq!(
            element_text("IF(A1=&quot;B2&quot;,1,0)"),
            r#"IF(A1="B2",1,0)"#
        );
        assert_eq!(element_text("a_x005F_x0001_b"), "a_x0001_b");
        // A body that states neither markup nor an escape is borrowed rather than copied.
        assert!(matches!(element_text("SUM(A1)"), Cow::Borrowed(_)));
    }

    #[test]
    fn xml_escape_and_unescape_are_inverse_for_the_predefined_characters() {
        let text = "a & b < c > d \" e ' f";
        assert_eq!(xml_unescape(&xml_escape(text)), text);
        assert_eq!(xml_unescape("&#65;&#x42;"), "AB");
        assert_eq!(xml_unescape("&#1054;"), "О");
        assert_eq!(xml_unescape("&unknown;"), "&unknown;");
        assert_eq!(xml_unescape("&#123abc;"), "&#123abc;");
        assert_eq!(xml_unescape("&#0;"), "&#0;");
        assert_eq!(xml_unescape("&#x110000;"), "&#x110000;");
    }

    #[test]
    fn listed_names_the_values_a_rule_allows() {
        assert_eq!(listed(&["a", "b", "c"], "or"), "a, b or c");
        assert_eq!(listed(&["a"], "or"), "a");
        assert_eq!(listed::<&str>(&[], "or"), "");
        assert_eq!(listed(&["a", "b"], "and"), "a and b");
        assert_eq!(listed(&["a", "b", "c"], "and"), "a, b and c");
    }

    #[test]
    fn an_unclosed_element_is_refused_before_a_second_one_is_written() {
        assert!(writable_element("<x/>", "x", "the part").unwrap().is_some());
        let failure = writable_element("<x>", "x", "the part").unwrap_err();
        assert!(failure.is_usage());
        assert!(failure.reason.contains("never closed"), "{failure:?}");
    }

    #[test]
    fn no_helper_panics_on_a_malformed_part() {
        for input in [
            "",
            "<",
            "</",
            "<x",
            "<x>",
            "<x/",
            "&",
            "&#",
            "&#x;",
            "&#999999999999;",
            "<x a=\"",
            "<x a='1'>",
        ] {
            let _ = element_edges(input, "x");
            let _ = element_parts(input, "x");
            let _ = set_xml_attribute(input, "a", Some("v"));
            let _ = insert_ordered_child(input, "a", "<a/>", &["a"]);
            let _ = xml_unescape(input);
            let _ = attribute_value(input, "a");
        }
    }
}
