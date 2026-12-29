//! The string surgery the writing half does on a package's XML parts.
//!
//! Each helper here keeps a part this crate writes and a part it edits from disagreeing about a
//! tag's shape. An attribute is read the way an XML parser reads it: both quote styles and
//! whitespace around the `=` are accepted, and attribute-like text inside another attribute's
//! quoted value is not. A part is XML text, never a parsed tree: an edit changes the bytes of the
//! one element it names and carries every other byte through, which is what keeps a chart, a
//! comment or a macro intact.
//!
//! The helpers return `Option`/`Result` rather than panicking on a part a malformed producer wrote.
//! A name is a format word the caller states (an element's own name), so the regular expressions
//! built from it are the caller's own and not a document's bytes.

use crate::operation::Failure;
pub(super) use crate::support::pattern;
use crate::support::{any_prefix, attribute_any_quote};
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
    tag_shapes,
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
    pattern(tag_pattern_text(name))
}

/// [`tag_pattern`]'s expression, without compiling it.
#[must_use]
pub(super) fn tag_pattern_text(name: &str) -> String {
    format!(
        "{}|{}|{}",
        self_closing_tag(name),
        open_tag_with(name, PAIRED_MIDDLE),
        close_tag(name)
    )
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

/// The pattern of a caller-stated local element's text under any namespace prefix, capturing its
/// body.
///
/// # Panics
///
/// The local name is a format word the caller states; one that does not build a regular expression
/// is a defect here.
#[must_use]
pub(super) fn local_text_pattern(local: &str) -> Arc<Regex> {
    let name = any_prefix(local);
    pattern(format!(
        "{}([\\s\\S]*?){}",
        open_tag(&name),
        close_tag(&name)
    ))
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
/// The anchored close-tag pattern of a caller-stated local name under any namespace prefix.
#[must_use]
pub(super) fn local_close_pattern_end(local: &str) -> Arc<Regex> {
    pattern(format!("{}$", close_tag(&any_prefix(local))))
}
/// [`tag_shapes`] for a caller-stated local name under any namespace prefix.
#[must_use]
pub(super) fn local_tag_shapes(local: &str) -> String {
    let name = any_prefix(local);
    format!("^(?:{}|{})", self_closing_tag(&name), open_tag(&name))
}
/// [`open_tag`] for a caller-stated local name under any namespace prefix.
#[must_use]
pub(super) fn local_open_tag(local: &str) -> String {
    open_tag(&any_prefix(local))
}

/// The prefix the element tag spells, with its colon (`x:`), or the empty string when it has none.
#[must_use]
pub(super) fn tag_prefix(tag: &str) -> String {
    let rest = tag
        .strip_prefix("</")
        .or_else(|| tag.strip_prefix('<'))
        .unwrap_or(tag);
    let name = rest
        .split(|character: char| character.is_whitespace() || character == '/' || character == '>')
        .next()
        .unwrap_or_default();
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

/// The root element of `xml_text`: its qualified name and its edges, every offset measured in
/// `xml_text`.
pub(super) struct RootElement<'a> {
    pub(super) name: &'a str,
    pub(super) edges: ElementEdges<'a>,
}

/// The root element of `xml_text`, skipping any prolog before it.
#[must_use]
pub(super) fn root_element(xml_text: &str) -> Option<RootElement<'_>> {
    let token = tag_token_iter(xml_text).find(|token| !matches!(token.kind, TagKind::Close))?;
    let local = local_of(token.name);
    let mut edges = element_edges_local(&xml_text[token.start..], local)?;
    edges.body_start = token.start.saturating_add(edges.body_start);
    edges.close = edges.close.map(|close| token.start.saturating_add(close));
    Some(RootElement {
        name: token.name,
        edges,
    })
}

/// `xml_text` with a self-closing root element opened to its paired form, or `None` when the root
/// is not self-closing.
#[must_use]
pub(super) fn paired_root(xml_text: &str) -> Option<String> {
    let token = tag_token_iter(xml_text).find(|token| !matches!(token.kind, TagKind::Close))?;
    if !matches!(token.kind, TagKind::Empty) {
        return None;
    }
    let open = open_to_paired(&xml_text[token.start..token.end]);
    let close = format!("</{}>", token.name);
    let mut out = String::with_capacity(xml_text.len() + open.len() + close.len());
    out.push_str(&xml_text[..token.start]);
    out.push_str(&open);
    out.push_str(&close);
    out.push_str(&xml_text[token.end..]);
    Some(out)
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

/// [`element_span`] for a caller-stated local name under any namespace prefix.
#[must_use]
pub(super) fn local_element_span(xml_text: &str, at: usize, local: &str) -> Option<(usize, usize)> {
    element_span(xml_text, at, &any_prefix(local))
}

/// The shape of an element a part states: its own open tag byte for byte, where its body starts,
/// whether it closes itself, and where its close tag starts (absent for an element a part opens and
/// never closes).
#[derive(Clone, Copy, Debug)]
pub(super) struct ElementEdges<'a> {
    /// The open tag as the part spells it, attributes and all.
    pub(super) open: &'a str,
    /// The byte offset just past the open tag, measured in the slice passed to
    /// [`element_edges`]/[`element_edges_local`].
    pub(super) body_start: usize,
    /// Whether the open tag closes itself, so the element has no body.
    pub(super) self_closing: bool,
    /// The byte offset where the close tag starts, measured in that same slice; for a self-closing
    /// tag it is the end of the open tag.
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

/// How a tag opens, closes or stands empty.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum TagKind {
    Open,
    Close,
    Empty,
}

/// One tag of an XML text, with the bytes it spans and its qualified name.
pub(super) struct TagToken<'a> {
    pub(super) start: usize,
    pub(super) end: usize,
    pub(super) name: &'a str,
    pub(super) kind: TagKind,
}

/// Every tag of `xml_text` in order, skipping comments, processing instructions, declarations and
/// CDATA.
pub(super) fn tag_token_iter(xml_text: &str) -> TagTokens<'_> {
    TagTokens { xml_text, at: 0 }
}

/// The iterator [`tag_token_iter`] answers.
pub(super) struct TagTokens<'a> {
    xml_text: &'a str,
    at: usize,
}

impl<'a> Iterator for TagTokens<'a> {
    type Item = TagToken<'a>;

    fn next(&mut self) -> Option<Self::Item> {
        loop {
            let rel = self.xml_text[self.at..].find('<')?;
            let start = self.at.saturating_add(rel);
            let rest = &self.xml_text[start..];
            let skipped = if rest.starts_with("<!--") {
                Some(rest.find("-->").map(|end| end.saturating_add(3)))
            } else if rest.starts_with("<?") {
                Some(rest.find("?>").map(|end| end.saturating_add(2)))
            } else if rest.starts_with("<![CDATA[") {
                Some(rest.find("]]>").map(|end| end.saturating_add(3)))
            } else if rest.starts_with("<!") {
                Some(rest.find('>').map(|end| end.saturating_add(1)))
            } else {
                None
            };
            if let Some(skip) = skipped {
                let skip = skip?;
                self.at = start.saturating_add(skip);
                continue;
            }
            let close = open_tag_end(rest)?;
            let end = start.saturating_add(close);
            self.at = end;
            let tag = &self.xml_text[start..end];
            let body = tag.strip_prefix('<').unwrap_or(tag);
            let (kind, body) = if let Some(body) = body.strip_prefix('/') {
                (TagKind::Close, body.strip_suffix('>').unwrap_or(body))
            } else if let Some(body) = body.strip_suffix("/>") {
                (TagKind::Empty, body)
            } else {
                (TagKind::Open, body.strip_suffix('>').unwrap_or(body))
            };
            let name = body
                .trim_start()
                .split(|character: char| character.is_whitespace() || character == '/')
                .next()
                .unwrap_or("");
            if !name.is_empty() {
                return Some(TagToken {
                    start,
                    end,
                    name,
                    kind,
                });
            }
        }
    }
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
    let rewritten = if attribute_value(open, "count").is_some() {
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
    let close = matching_close_offset(&element[body_start..], name)
        .map(|offset| body_start.saturating_add(offset));
    Some(ElementEdges {
        open,
        body_start,
        self_closing: false,
        close,
    })
}

/// The offset of the close tag matching an open `name` tag, counting nested same-name elements.
fn matching_close_offset(body: &str, name: &str) -> Option<usize> {
    let mut depth = 1usize;
    for found in tag_pattern(name).find_iter(body) {
        let tag = found.as_str();
        if tag.ends_with("/>") {
            continue;
        }
        if tag.starts_with("</") {
            depth = depth.saturating_sub(1);
            if depth == 0 {
                return Some(found.start());
            }
        } else {
            depth = depth.saturating_add(1);
        }
    }
    None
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
    element_edges(element, name).map(|edges| parts_of(edges, element))
}

/// [`element_parts`] for a caller-stated local name under any namespace prefix.
#[must_use]
pub(super) fn element_parts_local(element: &str, local: &str) -> Option<ElementParts> {
    element_edges_local(element, local).map(|edges| parts_of(edges, element))
}

fn parts_of(edges: ElementEdges<'_>, element: &str) -> ElementParts {
    if edges.self_closing {
        let end = edges.open.len().saturating_sub(2);
        return ElementParts {
            open: format!("{}>", &edges.open[..end]),
            body: String::new(),
        };
    }
    let close = edges.close.unwrap_or(element.len());
    ElementParts {
        open: edges.open.to_string(),
        body: element[edges.body_start..close].to_string(),
    }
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
pub(super) fn any_element_spans(body: &str) -> Vec<(usize, usize, String)> {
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

/// The first element whose local name is `local`, under any namespace prefix.
#[must_use]
pub(super) fn first_local_element(xml: &str, local: &str) -> Option<ElementSpan> {
    let found = local_tag_pattern(local)
        .find_iter(xml)
        .find(|found| !found.as_str().starts_with("</"))?;
    let (start, end) = local_element_span(xml, found.start(), local)?;
    Some(ElementSpan {
        start,
        end,
        text: xml[start..end].to_string(),
    })
}

/// The local name of a tag or element name, with any namespace prefix stripped.
#[must_use]
pub(super) fn local_of(name: &str) -> &str {
    name.rsplit_once(':').map_or(name, |(_, local)| local)
}

/// The first direct `<name>` child of `body`, leaving same-name elements nested inside another
/// child alone.
#[must_use]
pub(super) fn direct_child(body: &str, name: &str) -> Option<ElementSpan> {
    let local = local_of(name);
    any_element_spans(body)
        .into_iter()
        .find(|(_, _, child)| local_of(child) == local)
        .map(|(start, end, _)| ElementSpan {
            start,
            end,
            text: body[start..end].to_string(),
        })
}

/// `body` with its own direct `<name>` child replaced by `element`, placed by `order`; a same-name
/// element nested inside another child is left alone.
#[must_use]
pub(super) fn replace_child_element(
    body: &str,
    name: &str,
    element: &str,
    order: &[&str],
) -> String {
    let local = local_of(name);
    if let Some((start, end, _)) = any_element_spans(body)
        .into_iter()
        .find(|(_, _, child)| local_of(child) == local)
    {
        let mut out = body.to_string();
        out.replace_range(start..end, element);
        return out;
    }
    insert_ordered_child(body, local, element, order)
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
    attribute_value(text, name).map(|value| decoded_x_string(value).into_owned())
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

/// The value of the attribute `name` on a tag, read the way an XML parser reads it: both quote
/// styles and whitespace around the `=` are read, and attribute-like text inside another
/// attribute's quoted value is not.
#[must_use]
pub(super) fn attribute_value<'a>(tag: &'a str, name: &str) -> Option<&'a str> {
    crate::support::attribute_any_quote(tag, name).map(|attribute| attribute.value)
}

/// The value of the attribute whose local name is `local` on a tag, under any namespace prefix.
#[must_use]
pub(super) fn local_attribute_value<'a>(tag: &'a str, local: &str) -> Option<&'a str> {
    crate::support::attribute_any_quote_local(tag, local).map(|attribute| attribute.value)
}

/// `element` with the attribute whose local name is `local` set to `value`, or removed when
/// `None`. An attribute the element already states keeps the prefix it spells; a new one takes
/// `preferred`. Only the element's own open tag is touched.
#[must_use]
pub(super) fn set_local_attribute(
    element: &str,
    local: &str,
    preferred: &str,
    value: Option<&str>,
) -> String {
    let Some(open_end) = open_tag_end(element) else {
        return element.to_string();
    };
    let (open, rest) = element.split_at(open_end);
    if let Some(attribute) = crate::support::attribute_any_quote_local(open, local) {
        let raw = open[attribute.start..attribute.end].trim_start();
        let name_end = raw
            .find(|character: char| character == '=' || character.is_whitespace())
            .unwrap_or(raw.len());
        return set_xml_attribute(open, &raw[..name_end], value) + rest;
    }
    let Some(value) = value else {
        return element.to_string();
    };
    set_xml_attribute(open, &format!("{preferred}{local}"), Some(value)) + rest
}

/// `xml_text` with the span `span` replaced by `replacement`.
#[must_use]
pub(super) fn replace_span(xml_text: &str, span: (usize, usize), replacement: &str) -> String {
    format!(
        "{}{}{}",
        &xml_text[..span.0],
        replacement,
        &xml_text[span.1..]
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn attribute_value_reads_either_quote_style_and_whitespace() {
        let tag = r#"<Override PartName="/word/document.xml" ContentType="x"/>"#;
        assert_eq!(attribute_value(tag, "PartName"), Some("/word/document.xml"));
        assert_eq!(attribute_value(tag, "ContentType"), Some("x"));
        let tag = "<Override PartName='/word/a.xml' ContentType='y'/>";
        assert_eq!(attribute_value(tag, "PartName"), Some("/word/a.xml"));
        assert_eq!(attribute_value(tag, "ContentType"), Some("y"));
        let tag = r#"<Override PartName = "/word/b.xml"/>"#;
        assert_eq!(attribute_value(tag, "PartName"), Some("/word/b.xml"));
        let tag = r#"<Override PartName="/word/it's.xml"/>"#;
        assert_eq!(attribute_value(tag, "PartName"), Some("/word/it's.xml"));
        let tag = r#"<Override PartName='/word/it"s.xml'/>"#;
        assert_eq!(attribute_value(tag, "PartName"), Some("/word/it\"s.xml"));
        assert_eq!(attribute_value(tag, "ContentType"), None);
        let tag = r#"<definedName note=' name="Other"' name="Rate"/>"#;
        assert_eq!(attribute_value(tag, "name"), Some("Rate"));
        let tag = r#"<table note='x ref="Z9"' ref='A1:B2'/>"#;
        assert_eq!(attribute_value(tag, "ref"), Some("A1:B2"));
    }

    #[test]
    fn a_local_attribute_lookup_does_not_read_a_namespace_declaration() {
        let tag = r#"<w:gridCol xmlns:w="urn:w" w:w="2000"/>"#;
        assert_eq!(local_attribute_value(tag, "w"), Some("2000"));
        let tag = r#"<w:document xmlns:w="urn:w" w:val="x"/>"#;
        assert_eq!(local_attribute_value(tag, "w"), None);
        assert_eq!(local_attribute_value(tag, "val"), Some("x"));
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
