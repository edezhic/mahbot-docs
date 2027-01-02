//! The string surgery the crate's writing half does on a package's XML parts.
//!
//! Each helper here keeps a part this crate writes, edits or reads from disagreeing about a tag's
//! shape. An attribute is read the way an XML parser reads it: both quote styles and whitespace
//! around the `=` are accepted, and attribute-like text inside another attribute's quoted value is
//! not. A part is XML text, never a parsed tree: an edit changes the bytes of the one element it
//! names and carries every other byte through, which is what keeps a chart, a comment or a macro
//! intact.
//!
//! The helpers return `Option`/`Result` rather than panicking on a part a malformed producer wrote.
//! A name is a format word the caller states (an element's own name), so the regular expressions
//! built from it are the caller's own and not a document's bytes.

use crate::names::{synthetic_namespace, uri_in_namespace};
use crate::operation::Failure;
pub(super) use crate::support::pattern;
use crate::support::{
    any_prefix, attribute_any_quote, attribute_any_quote_local, unescaped_x_string, xml_entity,
};
use crate::vocabulary::vocabulary;
use regex::Regex;
use std::borrow::{Borrow, Cow};
use std::collections::HashMap;
use std::rc::Rc;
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

/// The namespace declarations an open tag states, as `(prefix, uri)` pairs; a default declaration
/// has the empty prefix.
#[must_use]
pub(super) fn namespace_layer(open: &str) -> Vec<(String, String)> {
    attributes(open)
        .into_iter()
        .filter_map(|(name, raw)| {
            let prefix = if name == "xmlns" {
                String::new()
            } else {
                name.strip_prefix("xmlns:")?.to_string()
            };
            Some((prefix, xml_unescape(&raw)))
        })
        .collect()
}

/// The open tag of an element slice, or the slice itself when no tag closes.
fn open_text(element: &str) -> &str {
    let end = open_tag_end(element).unwrap_or(element.len());
    &element[..end]
}

/// A walk reached the vocabulary's element-depth bound: the part nests past the levels a part may
/// hold, so the walk stops rather than growing its scope stack without bound.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct TooDeep;

/// Whether `text` nests an element past the vocabulary's depth bound, so a caller handing a part to
/// several bounded walks can refuse once with the part it names.
#[must_use]
pub(super) fn nests_too_deep(text: &str) -> bool {
    let max = vocabulary().limits.xml_element_depth_max;
    let mut depth = 0usize;
    for token in tag_token_iter(text) {
        match token.kind {
            TagKind::Open => {
                depth = depth.saturating_add(1);
                if depth > max {
                    return true;
                }
            }
            TagKind::Close => depth = depth.saturating_sub(1),
            TagKind::Empty => {
                if depth >= max {
                    return true;
                }
            }
        }
    }
    false
}

/// One pass over the tags of `text`: `visit` sees each tag with the scope before it and answers
/// whether the walk continues; an open tag then enters its declarations, a close leaves the
/// enclosing element's, and an empty tag is checked against the depth bound like an open one.
fn scan_scopes(
    text: &str,
    walk: &mut ScopeWalk,
    mut visit: impl FnMut(&TagToken<'_>, &ScopeWalk) -> bool,
) -> Result<(), TooDeep> {
    for token in tag_token_iter(text) {
        if !visit(&token, walk) {
            return Ok(());
        }
        match token.kind {
            TagKind::Open => walk.enter(namespace_layer(&text[token.start..token.end]))?,
            TagKind::Close => walk.leave(),
            TagKind::Empty => walk.check_depth()?,
        }
    }
    Ok(())
}

/// The namespace declarations in scope at byte `at` of `text`, one layer per open ancestor element,
/// outermost first.
///
/// # Errors
///
/// The part nests past the vocabulary's depth bound before `at`.
pub(super) fn namespace_layers_at(
    text: &str,
    at: usize,
) -> Result<Vec<Vec<(String, String)>>, TooDeep> {
    let mut walk = ScopeWalk::of_layers(&[])?;
    scan_scopes(text, &mut walk, |token, _| token.start < at)?;
    Ok(walk.layers().to_vec())
}

/// [`namespace_layers_at`] for every position in `starts`, which stand in ascending order, as
/// shared scopes: one scan of the text answers them all and each start holds the enclosing chain
/// rather than a copy of its ancestors.
///
/// # Errors
///
/// The part nests past the vocabulary's depth bound before a start.
pub(super) fn namespace_scopes_at_starts(
    text: &str,
    starts: &[usize],
) -> Result<Vec<ScopeChain>, TooDeep> {
    if starts.is_empty() {
        return Ok(Vec::new());
    }
    let mut walk = ScopeWalk::of_layers(&[])?;
    let mut out = Vec::with_capacity(starts.len());
    let mut next = 0usize;
    scan_scopes(text, &mut walk, |token, walk| {
        while next < starts.len() && starts[next] <= token.start {
            out.push(walk.snapshot());
            next += 1;
        }
        next < starts.len()
    })?;
    while out.len() < starts.len() {
        out.push(walk.snapshot());
    }
    Ok(out)
}

/// The declarations in scope through the open ancestors of a walk: a shared chain every row can
/// hold without copying the part's declarations, with the depth it reached.
#[derive(Clone, Debug, Default)]
pub(super) struct ScopeChain {
    node: Option<Rc<ScopeNode>>,
    depth: usize,
}

#[derive(Debug)]
struct ScopeNode {
    layer: Vec<(String, String)>,
    parent: ScopeChain,
}

impl ScopeChain {
    /// The chain below an element that declares `layer`.
    #[must_use]
    pub(super) fn push(&self, layer: Vec<(String, String)>) -> Self {
        let depth = self.depth.saturating_add(1);
        if layer.is_empty() {
            return Self {
                node: self.node.clone(),
                depth,
            };
        }
        Self {
            node: Some(Rc::new(ScopeNode {
                layer,
                parent: self.clone(),
            })),
            depth,
        }
    }
    /// The declarations of this chain, outermost first.
    #[must_use]
    pub(super) fn layers(&self) -> Vec<Vec<(String, String)>> {
        let mut layers = Vec::new();
        let mut node = self.node.as_deref();
        while let Some(scope) = node {
            layers.push(scope.layer.clone());
            node = scope.parent.node.as_deref();
        }
        layers.reverse();
        layers
    }
    /// The element depth at which this snapshot stood.
    fn depth(&self) -> usize {
        self.depth
    }
}

/// The namespace bindings in scope during one walk, one hash-map read per prefix however deeply
/// the prefix was declared.
#[derive(Default)]
pub(super) struct Bindings {
    current: HashMap<String, String>,
    saved: Vec<Vec<(String, Option<String>)>>,
}

impl Bindings {
    fn of_layers(layers: &[Vec<(String, String)>]) -> Self {
        let mut bindings = Self::default();
        for layer in layers {
            for (prefix, uri) in layer {
                bindings.current.insert(prefix.clone(), uri.clone());
            }
        }
        bindings
    }

    pub(super) fn push(&mut self, layer: &[(String, String)]) {
        let mut previous = Vec::with_capacity(layer.len());
        for (prefix, uri) in layer {
            let old = self.current.insert(prefix.clone(), uri.clone());
            previous.push((prefix.clone(), old));
        }
        self.saved.push(previous);
    }

    pub(super) fn pop(&mut self) {
        if let Some(previous) = self.saved.pop() {
            for (prefix, old) in previous.into_iter().rev() {
                match old {
                    Some(uri) => {
                        self.current.insert(prefix, uri);
                    }
                    None => {
                        self.current.remove(&prefix);
                    }
                }
            }
        }
    }

    /// The number of layers pushed since construction.
    pub(super) fn depth(&self) -> usize {
        self.saved.len()
    }

    pub(super) fn uri(&self, prefix: &str) -> Option<&str> {
        self.current.get(prefix).map(String::as_str)
    }

    fn matches(
        &self,
        own: &[(String, String)],
        name: &str,
        namespace: &str,
        root_prefix: &str,
    ) -> bool {
        let prefix = name.split_once(':').map_or("", |(prefix, _)| prefix);
        let declared = layer_uri(own, prefix).or_else(|| self.uri(prefix));
        resolves_declared(prefix, declared, namespace, root_prefix)
    }
}

/// One namespace-scoped walk of a part's tags: the element-depth bound refuses the first element
/// that would grow the stack past the vocabulary's limit, and a prefix resolves in one map read at
/// any depth.
pub(super) struct ScopeWalk {
    bindings: Bindings,
    layers: Vec<Vec<(String, String)>>,
    chain: ScopeChain,
    /// The chain before each entered layer, restored on leave.
    previous: Vec<ScopeChain>,
    /// The depth the walk started at, so a stray close cannot pop an enclosing layer.
    base: usize,
    depth: usize,
    max: usize,
}

impl ScopeWalk {
    fn new(
        layers: Vec<Vec<(String, String)>>,
        chain: ScopeChain,
        depth: usize,
    ) -> Result<Self, TooDeep> {
        let max = vocabulary().limits.xml_element_depth_max;
        if depth > max {
            return Err(TooDeep);
        }
        Ok(Self {
            bindings: Bindings::of_layers(&layers),
            layers,
            chain,
            previous: Vec::new(),
            base: depth,
            depth,
            max,
        })
    }

    pub(super) fn of_layers(outer: &[Vec<(String, String)>]) -> Result<Self, TooDeep> {
        let mut chain = ScopeChain::default();
        for layer in outer {
            chain = chain.push(layer.clone());
        }
        Self::new(outer.to_vec(), chain, outer.len())
    }

    pub(super) fn of_chain(outer: &ScopeChain) -> Result<Self, TooDeep> {
        Self::new(outer.layers(), outer.clone(), outer.depth())
    }

    /// Refuse an element opened past the vocabulary's depth bound.
    pub(super) fn check_depth(&self) -> Result<(), TooDeep> {
        if self.depth >= self.max {
            Err(TooDeep)
        } else {
            Ok(())
        }
    }

    /// Open an element, refusing one past the vocabulary's depth bound.
    pub(super) fn enter(&mut self, layer: Vec<(String, String)>) -> Result<(), TooDeep> {
        self.check_depth()?;
        self.bindings.push(&layer);
        let next = self.chain.push(layer.clone());
        self.previous.push(std::mem::replace(&mut self.chain, next));
        self.layers.push(layer);
        self.depth = self.depth.saturating_add(1);
        Ok(())
    }

    pub(super) fn leave(&mut self) {
        if self.depth > self.base {
            self.bindings.pop();
            self.layers.pop();
            if let Some(previous) = self.previous.pop() {
                self.chain = previous;
            }
            self.depth = self.depth.saturating_sub(1);
        }
    }

    pub(super) fn matches(&self, name: &str, namespace: &str, root_prefix: &str) -> bool {
        self.bindings.matches(&[], name, namespace, root_prefix)
    }

    /// The URI the prefix `prefix` is bound to in the declarations this walk stands inside.
    pub(super) fn uri(&self, prefix: &str) -> Option<&str> {
        self.bindings.uri(prefix)
    }

    pub(super) fn layers(&self) -> &[Vec<(String, String)>] {
        &self.layers
    }

    /// The layers enclosing the element just entered.
    pub(super) fn outer_layers(&self) -> &[Vec<(String, String)>] {
        &self.layers[..self.layers.len().saturating_sub(1)]
    }

    pub(super) fn snapshot(&self) -> ScopeChain {
        self.chain.clone()
    }
}

/// The URI `prefix` is bound to in one declaration layer, innermost last.
fn layer_uri<'a>(layer: &'a [(String, String)], prefix: &str) -> Option<&'a str> {
    layer
        .iter()
        .rev()
        .find(|(known, _)| known == prefix)
        .map(|(_, uri)| uri.as_str())
}

/// Whether a name under `prefix` with `declared` URI belongs to vocabulary namespace `namespace`,
/// with the synthetic spellings standing in when the part declares no URI for the prefix.
fn resolves_declared(
    prefix: &str,
    declared: Option<&str>,
    namespace: &str,
    root_prefix: &str,
) -> bool {
    match declared {
        Some(uri) => uri_in_namespace(uri, namespace),
        None => synthetic_namespace(prefix, namespace, root_prefix),
    }
}

/// The spans of every element of local name `local` in vocabulary namespace `namespace`, resolved
/// with its actual in-scope declarations; a matched element's descendants are not matched again.
/// The walk stops silently at the vocabulary's element-depth bound.
#[must_use]
pub(super) fn scoped_element_spans(
    text: &str,
    local: &str,
    namespace: &str,
    root_prefix: &str,
) -> Vec<(usize, usize)> {
    scoped_element_spans_in(text, local, namespace, root_prefix, &[])
}

/// [`scoped_element_spans`] resolved below `outer_layers`, stopping silently at the vocabulary's
/// element-depth bound.
#[must_use]
pub(super) fn scoped_element_spans_in(
    text: &str,
    local: &str,
    namespace: &str,
    root_prefix: &str,
    outer_layers: &[Vec<(String, String)>],
) -> Vec<(usize, usize)> {
    let mut spans = Vec::new();
    let _ = scan_scoped_in(
        text,
        namespace,
        root_prefix,
        outer_layers,
        |name, _| local_of(name) == local,
        |start, end, _| spans.push((start, end)),
    );
    spans
}

/// `text` with every element accepted by `wanted` (its local name and open tag) in vocabulary
/// namespace `namespace`, resolved with its actual in-scope declarations, handed to `change`
/// together with its outer layers: `Some` replaces it, `None` removes it. A matched element's
/// descendants are not matched again. The walk stops silently at the vocabulary's element-depth
/// bound.
#[must_use]
pub(super) fn scoped_replace_elements(
    text: &str,
    namespace: &str,
    root_prefix: &str,
    wanted: impl FnMut(&str, &str) -> bool,
    change: impl FnMut(&str, &[Vec<(String, String)>]) -> Option<String>,
) -> String {
    scoped_replace_elements_in(text, namespace, root_prefix, &[], wanted, change)
}

/// [`scoped_replace_elements`] resolved below `outer_layers`, stopping silently at the
/// vocabulary's element-depth bound.
#[must_use]
pub(super) fn scoped_replace_elements_in(
    text: &str,
    namespace: &str,
    root_prefix: &str,
    outer_layers: &[Vec<(String, String)>],
    wanted: impl FnMut(&str, &str) -> bool,
    mut change: impl FnMut(&str, &[Vec<(String, String)>]) -> Option<String>,
) -> String {
    let mut out = String::with_capacity(text.len());
    let mut copied = 0usize;
    let _ = scan_scoped_in(
        text,
        namespace,
        root_prefix,
        outer_layers,
        wanted,
        |start, end, layers| {
            out.push_str(&text[copied..start]);
            if let Some(next) = change(&text[start..end], layers) {
                out.push_str(&next);
            }
            copied = end;
        },
    );
    out.push_str(&text[copied..]);
    out
}

/// The top-level elements of `text` matching `wanted` in vocabulary namespace `namespace`, resolved
/// below `outer_layers`, handed to `matched` with their spans and outer layers. A matched element's
/// descendants are not matched again.
///
/// # Errors
///
/// The part nests past the vocabulary's element-depth bound.
fn scan_scoped_in(
    text: &str,
    namespace: &str,
    root_prefix: &str,
    outer_layers: &[Vec<(String, String)>],
    wanted: impl FnMut(&str, &str) -> bool,
    matched: impl FnMut(usize, usize, &[Vec<(String, String)>]),
) -> Result<(), TooDeep> {
    let walk = ScopeWalk::of_layers(outer_layers)?;
    scan_scoped_walk(walk, text, namespace, root_prefix, wanted, matched)
}

fn scan_scoped_walk(
    mut walk: ScopeWalk,
    text: &str,
    namespace: &str,
    root_prefix: &str,
    mut wanted: impl FnMut(&str, &str) -> bool,
    mut matched: impl FnMut(usize, usize, &[Vec<(String, String)>]),
) -> Result<(), TooDeep> {
    let mut skip_until = 0usize;
    for token in tag_token_iter(text) {
        if matches!(token.kind, TagKind::Close) {
            walk.leave();
            continue;
        }
        let tag = &text[token.start..token.end];
        walk.enter(namespace_layer(tag))?;
        if token.start >= skip_until
            && wanted(local_of(token.name), tag)
            && walk.matches(token.name, namespace, root_prefix)
            && let Some(end) = element_end_from_open(text, &token)
        {
            matched(token.start, end, walk.outer_layers());
            skip_until = end;
        }
        if matches!(token.kind, TagKind::Empty) {
            walk.leave();
        }
    }
    Ok(())
}

/// One tag with only the element's own name mapped, every attribute name left as written.
#[must_use]
pub(super) fn map_element_names(tag: &str, map: &mut impl FnMut(&str) -> String) -> String {
    map_tag_parts(tag, &mut |name, element| {
        if element { map(name) } else { name.to_string() }
    })
}

/// One tag with its element and attribute qualified names mapped apart.
#[must_use]
pub(super) fn map_tag_names_split(
    tag: &str,
    map_element: &mut impl FnMut(&str) -> String,
    map_attribute: &mut impl FnMut(&str) -> String,
) -> String {
    map_tag_parts(tag, &mut |name, element| {
        if element {
            map_element(name)
        } else {
            map_attribute(name)
        }
    })
}

pub(super) fn map_tag_parts(tag: &str, map: &mut impl FnMut(&str, bool) -> String) -> String {
    let bytes = tag.as_bytes();
    let mut out = String::with_capacity(tag.len());
    let mut index = 1;
    out.push('<');
    if bytes.get(index) == Some(&b'/') {
        out.push('/');
        index = index.saturating_add(1);
    }
    let mut element = true;
    while index < bytes.len() {
        let whitespace = index;
        while index < bytes.len() && bytes[index].is_ascii_whitespace() {
            index = index.saturating_add(1);
        }
        out.push_str(&tag[whitespace..index]);
        if index >= bytes.len() {
            break;
        }
        if bytes[index] == b'>' {
            out.push('>');
            break;
        }
        if bytes[index] == b'/' {
            out.push_str(&tag[index..]);
            break;
        }
        let name_start = index;
        while index < bytes.len()
            && !bytes[index].is_ascii_whitespace()
            && !matches!(bytes[index], b'=' | b'>' | b'/')
        {
            index = index.saturating_add(1);
        }
        let name = &tag[name_start..index];
        let mapped = map(name, element);
        out.push_str(&mapped);
        element = false;
        let after_name = index;
        while index < bytes.len() && bytes[index].is_ascii_whitespace() {
            index = index.saturating_add(1);
        }
        out.push_str(&tag[after_name..index]);
        if index < bytes.len() && bytes[index] == b'=' {
            out.push('=');
            index = index.saturating_add(1);
            let after_equal = index;
            while index < bytes.len() && bytes[index].is_ascii_whitespace() {
                index = index.saturating_add(1);
            }
            out.push_str(&tag[after_equal..index]);
            if index < bytes.len() && matches!(bytes[index], b'"' | b'\'') {
                let quote = bytes[index];
                let value_start = index;
                index = index.saturating_add(1);
                while index < bytes.len() && bytes[index] != quote {
                    index = index.saturating_add(1);
                }
                if index < bytes.len() {
                    index = index.saturating_add(1);
                }
                out.push_str(&tag[value_start..index]);
            }
        }
    }
    out
}

/// `text` with each tag passed through `change`, keeping every other byte as written.
#[must_use]
pub(super) fn map_tags(text: &str, change: &mut impl FnMut(&str) -> String) -> String {
    let mut out = String::with_capacity(text.len());
    let mut copied = 0usize;
    for token in tag_token_iter(text) {
        out.push_str(&text[copied..token.start]);
        out.push_str(&change(&text[token.start..token.end]));
        copied = token.end;
    }
    out.push_str(&text[copied..]);
    out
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

/// Every attribute of an element's open tag as its stated name and raw value.
pub(super) fn for_each_attribute<'a>(open: &'a str, mut each: impl FnMut(&'a str, &'a str)) {
    let bytes = open.as_bytes();
    let mut index = open
        .find('<')
        .map_or(bytes.len(), |open| open.saturating_add(1));
    while index < bytes.len() && !matches!(bytes[index], b' ' | b'\t' | b'\n' | b'\r' | b'/' | b'>')
    {
        index = index.saturating_add(1);
    }
    loop {
        while index < bytes.len() && bytes[index].is_ascii_whitespace() {
            index = index.saturating_add(1);
        }
        if index >= bytes.len() || matches!(bytes[index], b'/' | b'>') {
            break;
        }
        let name_start = index;
        while index < bytes.len()
            && !matches!(
                bytes[index],
                b' ' | b'\t' | b'\n' | b'\r' | b'=' | b'/' | b'>'
            )
        {
            index = index.saturating_add(1);
        }
        let name = &open[name_start..index];
        while index < bytes.len() && bytes[index].is_ascii_whitespace() {
            index = index.saturating_add(1);
        }
        if index >= bytes.len() || bytes[index] != b'=' {
            if name.is_empty() {
                index = index.saturating_add(1);
            }
            continue;
        }
        index = index.saturating_add(1);
        while index < bytes.len() && bytes[index].is_ascii_whitespace() {
            index = index.saturating_add(1);
        }
        if index >= bytes.len() {
            break;
        }
        let quote = bytes[index];
        if quote != b'"' && quote != b'\'' {
            while index < bytes.len()
                && !bytes[index].is_ascii_whitespace()
                && !matches!(bytes[index], b'/' | b'>')
            {
                index = index.saturating_add(1);
            }
            continue;
        }
        let value_start = index.saturating_add(1);
        let Some(offset) = open[value_start..].find(quote as char) else {
            break;
        };
        let value_end = value_start.saturating_add(offset);
        each(name, &open[value_start..value_end]);
        index = value_end.saturating_add(1);
    }
}

/// Every attribute of an element's open tag as its stated name and raw value, owned.
#[must_use]
pub(super) fn attributes(open: &str) -> Vec<(String, String)> {
    let mut out = Vec::new();
    for_each_attribute(open, |name, value| {
        out.push((name.to_string(), value.to_string()));
    });
    out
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

/// Whether a local name opens a drawing's anchor or shape frame, where a pending anchor name ends.
pub(super) fn is_anchor_local(local: &str) -> bool {
    matches!(
        local,
        "twoCellAnchor" | "oneCellAnchor" | "absoluteAnchor" | "inline" | "anchor" | "graphicFrame"
    )
}

/// The starts of the `chart` elements in `text` whose declared namespace is the chart or chartEx
/// namespace, in one pass over the part.
#[must_use]
pub(super) fn chart_element_starts(text: &str) -> Vec<usize> {
    let Ok(mut walk) = ScopeWalk::of_layers(&[]) else {
        return Vec::new();
    };
    let mut out = Vec::new();
    for token in tag_token_iter(text) {
        if matches!(token.kind, TagKind::Close) {
            walk.leave();
            continue;
        }
        let tag = &text[token.start..token.end];
        if walk.enter(namespace_layer(tag)).is_err() {
            break;
        }
        let prefix = token.name.split_once(':').map_or("", |(prefix, _)| prefix);
        if local_of(token.name) == "chart"
            && let Some(uri) = walk.uri(prefix)
            && (crate::names::uri_in_namespace(uri, "c")
                || crate::names::uri_in_namespace(uri, "cx"))
        {
            out.push(token.start);
        }
        if matches!(token.kind, TagKind::Empty) {
            walk.leave();
        }
    }
    out
}

/// The id a shape this call adds takes: one past the highest `cNvPr` id the part states in
/// `namespace`, at least 2.
pub(super) fn next_shape_id(xml_text: &str, namespace: &str) -> u64 {
    let mut highest = 0u64;
    let Ok(mut walk) = ScopeWalk::of_layers(&[]) else {
        return 2;
    };
    for token in tag_token_iter(xml_text) {
        if matches!(token.kind, TagKind::Close) {
            walk.leave();
            continue;
        }
        let open = &xml_text[token.start..token.end];
        if walk.enter(namespace_layer(open)).is_err() {
            break;
        }
        if local_of(token.name) == "cNvPr" {
            let prefix = token.name.split_once(':').map_or("", |(prefix, _)| prefix);
            if walk
                .uri(prefix)
                .is_some_and(|uri| uri_in_namespace(uri, namespace))
                && let Some(id) = attribute_value(open, "id").and_then(|id| id.parse::<u64>().ok())
            {
                highest = highest.max(id);
            }
        }
        if matches!(token.kind, TagKind::Empty) {
            walk.leave();
        }
    }
    highest.saturating_add(1).max(2)
}

/// The namespace declarations the root element of `xml_text` states.
pub(super) fn root_open_layer(xml_text: &str) -> Vec<(String, String)> {
    root_element(xml_text).map_or_else(Vec::new, |root| namespace_layer(root.edges.open))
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

/// Every top-level element in `body`, as `(start, end, name)`. A token walk rather than a regular
/// expression: the close tag has to name the open tag's own element and text inside comments or
/// CDATA is not markup.
pub(super) fn any_element_spans(body: &str) -> Vec<(usize, usize, String)> {
    let mut spans = Vec::new();
    let mut tokens = tag_token_iter(body);
    while let Some(token) = tokens.next() {
        if matches!(token.kind, TagKind::Close) {
            continue;
        }
        let Some(end) = close_after(body, &mut tokens, &token) else {
            spans.push((token.start, body.len(), token.name.to_string()));
            break;
        };
        spans.push((token.start, end, token.name.to_string()));
    }
    spans
}

/// The end offset of the element opened by `token`, scanning `tokens` past its own offset.
fn close_after(body: &str, tokens: &mut TagTokens<'_>, token: &TagToken<'_>) -> Option<usize> {
    if matches!(token.kind, TagKind::Empty) {
        return Some(token.end);
    }
    let mut depth = 1usize;
    for later in tokens {
        if later.name != token.name {
            continue;
        }
        match later.kind {
            TagKind::Empty => {}
            TagKind::Open => depth = depth.saturating_add(1),
            TagKind::Close => {
                depth = depth.saturating_sub(1);
                if depth == 0 {
                    return Some(later.end.min(body.len()));
                }
            }
        }
    }
    None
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

/// The first element whose local name is `local` in vocabulary namespace `spreadsheetml`, resolved
/// below `outer`.
///
/// # Errors
///
/// The part nests past the vocabulary's element-depth bound; `Ok(None)` means no such element is
/// present within the bound.
pub(super) fn first_main_element_in(
    xml_text: &str,
    local: &str,
    outer: &ScopeChain,
    root_prefix: &str,
) -> Result<Option<ElementSpan>, TooDeep> {
    let mut walk = ScopeWalk::of_chain(outer)?;
    for token in tag_token_iter(xml_text) {
        if matches!(token.kind, TagKind::Close) {
            walk.leave();
            continue;
        }
        let tag = &xml_text[token.start..token.end];
        walk.enter(namespace_layer(tag))?;
        if local_of(token.name) == local
            && walk.matches(token.name, "spreadsheetml", root_prefix)
            && let Some(end) = element_end_from_open(xml_text, &token)
        {
            return Ok(Some(ElementSpan {
                start: token.start,
                end,
                text: xml_text[token.start..end].to_string(),
            }));
        }
        if matches!(token.kind, TagKind::Empty) {
            walk.leave();
        }
    }
    Ok(None)
}

/// One element found by [`scoped_named_elements`], with the namespace scope enclosing it.
pub(super) struct ScopedElement {
    pub(super) start: usize,
    pub(super) end: usize,
    pub(super) scope: ScopeChain,
}

/// Every element of local name `local` in vocabulary namespace `namespace` in `text`, resolved
/// below `outer`, each with the scope enclosing it: a matched element's descendants are skipped as
/// candidates, while still contributing their declarations to the walk.
///
/// # Errors
///
/// The part nests past the vocabulary's element-depth bound.
pub(super) fn scoped_named_elements(
    text: &str,
    local: &str,
    namespace: &str,
    root_prefix: &str,
    outer: &ScopeChain,
) -> Result<Vec<ScopedElement>, TooDeep> {
    let walk = ScopeWalk::of_chain(outer)?;
    let outer_layers = walk.layers().len();
    let mut out = Vec::new();
    scan_scoped_walk(
        walk,
        text,
        namespace,
        root_prefix,
        |name, _| local_of(name) == local,
        |start, end, layers| {
            let mut scope = outer.clone();
            for layer in &layers[outer_layers..] {
                scope = scope.push(layer.clone());
            }
            out.push(ScopedElement { start, end, scope });
        },
    )?;
    Ok(out)
}

/// The first element whose local name is `local`, under any namespace prefix.
#[must_use]
pub(super) fn first_local_element(xml: &str, local: &str) -> Option<ElementSpan> {
    let mut tokens = tag_token_iter(xml);
    while let Some(token) = tokens.next() {
        if matches!(token.kind, TagKind::Close) || local_of(token.name) != local {
            continue;
        }
        let end = close_after(xml, &mut tokens, &token).unwrap_or(xml.len());
        return Some(ElementSpan {
            start: token.start,
            end,
            text: xml[token.start..end].to_string(),
        });
    }
    None
}

/// The end offset of the element whose open token is `token` in `xml_text`.
#[must_use]
pub(super) fn element_end_from_open(xml_text: &str, token: &TagToken<'_>) -> Option<usize> {
    if matches!(token.kind, TagKind::Empty) {
        return Some(token.end);
    }
    let mut depth = 1usize;
    for later in tag_token_iter(&xml_text[token.end..]) {
        if later.name != token.name {
            continue;
        }
        match later.kind {
            TagKind::Empty => {}
            TagKind::Open => depth = depth.saturating_add(1),
            TagKind::Close => {
                depth = depth.saturating_sub(1);
                if depth == 0 {
                    return Some(token.end.saturating_add(later.end));
                }
            }
        }
    }
    None
}

/// The qualified name the first tag of `element` spells.
#[must_use]
pub(super) fn first_tag_name(element: &str) -> Option<&str> {
    let trimmed = element.trim_start();
    tag_token_iter(trimmed)
        .find(|token| !matches!(token.kind, TagKind::Close))
        .map(|token| token.name)
}

/// Whether `xml` opens an element whose local name is `local` and never closes it.
#[must_use]
pub(super) fn local_opened_not_closed(xml: &str, local: &str) -> bool {
    unclosed_local(xml, &[local]).is_some()
}

/// The first local name in `locals` that `xml` opens and never closes.
fn unclosed_local<'a>(xml: &str, locals: &[&'a str]) -> Option<&'a str> {
    let mut counts: Vec<(&str, usize, usize)> = locals.iter().map(|local| (*local, 0, 0)).collect();
    for token in tag_token_iter(xml) {
        let local = local_of(token.name);
        let Some((_, opens, closes)) = counts.iter_mut().find(|(name, _, _)| *name == local) else {
            continue;
        };
        match token.kind {
            TagKind::Open => *opens = opens.saturating_add(1),
            TagKind::Close => *closes = closes.saturating_add(1),
            TagKind::Empty => {}
        }
    }
    counts
        .into_iter()
        .find(|(_, opens, closes)| opens > closes)
        .map(|(name, _, _)| name)
}

/// The local name of a tag or element name, with any namespace prefix stripped.
#[must_use]
pub(super) fn local_of(name: &str) -> &str {
    name.rsplit_once(':').map_or(name, |(_, local)| local)
}

/// The namespace prefix the root element spells, without its colon, or the empty string.
#[must_use]
pub(super) fn root_prefix(xml_text: &str) -> String {
    root_element(xml_text)
        .and_then(|root| {
            root.name
                .rsplit_once(':')
                .map(|(prefix, _)| prefix.to_string())
        })
        .unwrap_or_default()
}

/// `local` qualified by `prefix`, or as it stands when the prefix is empty.
#[must_use]
pub(super) fn qualified_local(prefix: &str, local: &str) -> String {
    if prefix.is_empty() {
        local.to_string()
    } else {
        format!("{prefix}:{local}")
    }
}

/// The prefix the root element spells when it is bound to `namespace`, or `None` when it binds
/// another namespace. A root that declares no namespace of its own is read under its spelled
/// prefix, as a synthetic part states it.
#[must_use]
pub(super) fn root_namespace_prefix(xml_text: &str, namespace: &str) -> Option<String> {
    root_namespace_prefix_of(&root_element(xml_text)?, namespace)
}

/// [`root_namespace_prefix`] with the root already read from `xml_text`.
#[must_use]
pub(super) fn root_namespace_prefix_of(root: &RootElement<'_>, namespace: &str) -> Option<String> {
    let prefix = root
        .name
        .rsplit_once(':')
        .map_or_else(String::new, |(prefix, _)| prefix.to_string());
    match root_namespace_uri(root) {
        Some(uri) => vocabulary()
            .namespaces
            .uris(namespace)
            .iter()
            .any(|known| known == &uri)
            .then_some(prefix),
        None => Some(prefix),
    }
}

/// The namespace URI the root element's own prefix is bound to, unescaped, or `None` when the
/// root declares none.
#[must_use]
pub(super) fn root_namespace_uri(root: &RootElement<'_>) -> Option<String> {
    let attribute = root.name.rsplit_once(':').map_or_else(
        || "xmlns".to_string(),
        |(prefix, _)| format!("xmlns:{prefix}"),
    );
    attribute_value(root.edges.open, &attribute).map(xml_unescape)
}

/// `raw`, whose unqualified element names belong to the caller's namespace, spelled under
/// `prefix`; elements already spelled with a prefix are left alone.
#[must_use]
pub(super) fn qualify_elements(prefix: &str, raw: &str) -> String {
    if prefix.is_empty() {
        return raw.to_string();
    }
    map_tags(raw, &mut |tag| {
        map_element_names(tag, &mut |name| {
            if name.contains(':') {
                name.to_string()
            } else {
                qualified_local(prefix, name)
            }
        })
    })
}

/// The direct children of the root element, as `(start, end, name)` measured in `xml_text`.
fn root_children(xml_text: &str) -> Vec<(usize, usize, String)> {
    let Some(root) = root_element(xml_text) else {
        return Vec::new();
    };
    if root.edges.self_closing {
        return Vec::new();
    }
    let Some(close) = root.edges.close else {
        return Vec::new();
    };
    let body = &xml_text[root.edges.body_start..close];
    any_element_spans(body)
        .into_iter()
        .map(|(start, end, name)| {
            (
                root.edges.body_start.saturating_add(start),
                root.edges.body_start.saturating_add(end),
                name,
            )
        })
        .collect()
}

/// The first direct child of the root whose local name is `local` and whose real in-scope
/// declarations put it in vocabulary namespace `namespace`.
#[must_use]
pub(super) fn root_child_in_scope(
    xml_text: &str,
    local: &str,
    namespace: &str,
    root_prefix: &str,
) -> Option<ElementSpan> {
    let root = root_element(xml_text)?;
    let root_layer = namespace_layer(root.edges.open);
    let bindings = Bindings::of_layers(std::slice::from_ref(&root_layer));
    root_children(xml_text)
        .into_iter()
        .find(|(start, end, name)| {
            if local_of(name) != local {
                return false;
            }
            let tag = open_text(&xml_text[*start..*end]);
            let own = namespace_layer(tag);
            bindings.matches(&own, name, namespace, root_prefix)
        })
        .map(|(start, end, _)| ElementSpan {
            start,
            end,
            text: xml_text[start..end].to_string(),
        })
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

/// Refuse a part that opens an element with local name `local` and never closes it.
///
/// # Errors
///
/// The part holds the element opened and never closed, so it cannot be edited safely.
pub(super) fn ensure_local_closed(xml: &str, local: &str, what: &str) -> Result<(), Failure> {
    ensure_locals_closed(xml, &[local], what)
}

/// [`ensure_local_closed`] for several local names in one walk over the part.
///
/// # Errors
///
/// The part holds one of the elements opened and never closed, so it cannot be edited safely.
pub(super) fn ensure_locals_closed(xml: &str, locals: &[&str], what: &str) -> Result<(), Failure> {
    match unclosed_local(xml, locals) {
        Some(name) => Err(Failure::usage(
            vocabulary()
                .marks
                .format("edit_element_unclosed", &[("what", what), ("name", name)]),
        )),
        None => Ok(()),
    }
}

/// [`writable_element`] for a local name under any namespace prefix.
///
/// # Errors
///
/// The part holds the element opened and never closed, so it cannot be edited safely.
pub(super) fn writable_local_element(
    xml: &str,
    local: &str,
    what: &str,
) -> Result<Option<ElementSpan>, Failure> {
    ensure_local_closed(xml, local, what)?;
    Ok(first_local_element(xml, local))
}

/// The root's direct `local` child in vocabulary namespace `namespace`, refused rather than read as
/// absent when the part opens the element and never closes it.
///
/// # Errors
///
/// The part holds the element opened and never closed, so it cannot be edited safely.
pub(super) fn writable_root_child_in_scope(
    xml: &str,
    local: &str,
    namespace: &str,
    root_prefix: &str,
    what: &str,
) -> Result<Option<ElementSpan>, Failure> {
    ensure_local_closed(xml, local, what)?;
    Ok(root_child_in_scope(xml, local, namespace, root_prefix))
}

/// `value` with XML's five predefined characters escaped.
#[must_use]
pub(super) fn xml_escape(value: &str) -> String {
    let mut out = String::with_capacity(value.len());
    for character in value.chars() {
        match xml_entity(character) {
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
    Cow::Owned(unescaped_x_string(&xml_unescape(text)).into_owned())
}

/// An element's body with its XML markup resolved and its entities undone, before the `_xHHHH_`
/// layer: a comment dropped, a CDATA section's content taken as itself, every other run's entities
/// undone.
#[must_use]
pub(super) fn element_xml_text(body: &str) -> Cow<'_, str> {
    if !body.contains('<') {
        return if holds_entity(body) {
            Cow::Owned(xml_unescape(body))
        } else {
            Cow::Borrowed(body)
        };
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
    Cow::Owned(out)
}

/// An element's body as a reader sees it: [`element_xml_text`], and then the `_xHHHH_` escape — so
/// a formula or a defined name a part wrote with markup is the text it states, not the markup
/// around it. A body that states no markup is [`decoded_x_string`]'s, and one that states neither is
/// answered borrowed.
#[must_use]
pub(super) fn element_text(body: &str) -> Cow<'_, str> {
    match element_xml_text(body) {
        Cow::Owned(text) => Cow::Owned(unescaped_x_string(&text).into_owned()),
        Cow::Borrowed(text) if text.contains("_x") => {
            Cow::Owned(unescaped_x_string(text).into_owned())
        }
        Cow::Borrowed(text) => Cow::Borrowed(text),
    }
}

/// The text a body holds, with child tags skipped, a comment dropped and a CDATA section's
/// content taken as itself.
#[must_use]
pub(super) fn descendant_text(body: &str) -> String {
    let mut out = String::new();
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
        } else if let Some(inner) = rest.strip_prefix("<?") {
            rest = inner.split_once("?>").map_or("", |(_, after)| after);
        } else {
            rest = open_tag_end(rest).map_or("", |end| &rest[end..]);
        }
    }
    out.push_str(&xml_unescape(rest));
    out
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
    attribute_any_quote(tag, name).map(|attribute| attribute.value)
}

/// The value of the attribute whose local name is `local` on a tag, under any namespace prefix.
#[must_use]
pub(super) fn local_attribute_value<'a>(tag: &'a str, local: &str) -> Option<&'a str> {
    attribute_any_quote_local(tag, local).map(|attribute| attribute.value)
}

/// The value of the attribute with local name `local` whose prefix is bound to vocabulary namespace
/// `namespace` in `scope`, with its entity references undone.
#[must_use]
pub(super) fn attribute_in_namespace(
    open: &str,
    scope: &ScopeWalk,
    local: &str,
    namespace: &str,
) -> Option<String> {
    let mut value = None;
    for_each_attribute(open, |name, raw| {
        if value.is_some() {
            return;
        }
        let Some((prefix, attr_local)) = name.split_once(':') else {
            return;
        };
        if attr_local == local
            && scope
                .uri(prefix)
                .is_some_and(|uri| uri_in_namespace(uri, namespace))
        {
            value = Some(xml_unescape(raw));
        }
    });
    value
}

/// The relationship id (`r:id`) of `open`, resolved below `outer` and the element's own
/// declarations.
pub(super) fn relationship_id_in_layers(
    open: &str,
    outer: &[Vec<(String, String)>],
) -> Option<String> {
    let mut walk = ScopeWalk::of_layers(outer).ok()?;
    walk.enter(namespace_layer(open)).ok()?;
    attribute_in_namespace(open, &walk, "id", "r")
}

/// `element` with the attribute with local name `local` in vocabulary namespace `namespace` set to
/// `value`, or removed when `None`. `scope` must stand inside the element's own declarations; an
/// existing attribute keeps its prefix, and a new one takes `preferred`.
#[must_use]
pub(super) fn set_attribute_in_namespace(
    element: &str,
    scope: &ScopeWalk,
    local: &str,
    namespace: &str,
    preferred: &str,
    value: Option<&str>,
) -> String {
    let mut name: Option<String> = None;
    for_each_attribute(element, |attribute, _| {
        if name.is_some() {
            return;
        }
        if let Some((prefix, attribute_local)) = attribute.split_once(':')
            && !prefix.is_empty()
            && attribute_local == local
            && scope
                .uri(prefix)
                .is_some_and(|uri| uri_in_namespace(uri, namespace))
        {
            name = Some(attribute.to_string());
        }
    });
    let name = name.unwrap_or_else(|| format!("{preferred}{local}"));
    set_xml_attribute(element, &name, value)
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
    if let Some(attribute) = attribute_any_quote_local(open, local) {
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

/// The direct child elements of `element` whose local name is `child_local`.
#[must_use]
pub(super) fn child_elements<'a>(element: &'a str, local: &str, child_local: &str) -> Vec<&'a str> {
    let Some(edges) = element_edges_local(element, local) else {
        return Vec::new();
    };
    if edges.self_closing {
        return Vec::new();
    }
    let Some(close) = edges.close else {
        return Vec::new();
    };
    let body = &element[edges.body_start..close];
    any_element_spans(body)
        .into_iter()
        .filter(|(_, _, name)| local_of(name) == child_local)
        .map(|(start, end, _)| &body[start..end])
        .collect()
}

/// The text inside the first element of `local` in `element`, trimmed, or `None` when absent.
#[must_use]
pub(super) fn element_body_text(element: &str, local: &str) -> Option<String> {
    let edges = element_edges_local(element, local)?;
    if edges.self_closing {
        return Some(String::new());
    }
    let close = edges.close?;
    Some(
        element_text(&element[edges.body_start..close])
            .trim()
            .to_string(),
    )
}

/// The locally named child element `child` with its text replaced by already-escaped `escaped`.
#[must_use]
pub(super) fn rewrite_local_text(child: &str, local: &str, escaped: &str) -> String {
    let Some(edges) = element_edges_local(child, local) else {
        return child.to_string();
    };
    let name = first_tag_name(child).unwrap_or(local);
    if edges.self_closing {
        return format!("{}{escaped}</{name}>", open_to_paired(edges.open));
    }
    let close = edges.close.unwrap_or(child.len());
    format!("{}{escaped}{}", &child[..edges.body_start], &child[close..])
}

/// The opening tag of `element` when it is `local`, else `element` itself.
#[must_use]
pub(super) fn open_of_local<'a>(element: &'a str, local: &str) -> &'a str {
    element_edges_local(element, local).map_or(element, |edges| edges.open)
}

/// The direct children of `element` matching its local name `local`, whose local name is
/// `child_local` and whose real in-scope declarations put them in vocabulary namespace
/// `namespace`, resolved below `outer_layers`: the element's edges and each matching child's span
/// within the element.
struct ChildScope<'a> {
    edges: ElementEdges<'a>,
    spans: Vec<(usize, usize)>,
}

/// [`ChildScope`] for direct children accepted by `matches_child`; the walk stops silently at the
/// vocabulary's element-depth bound.
fn matching_child_scope<'a>(
    element: &'a str,
    local: &str,
    matches_child: impl Fn(&str) -> bool,
    outer_layers: &[Vec<(String, String)>],
    namespace: &str,
    root_prefix: &str,
) -> Option<ChildScope<'a>> {
    let edges = element_edges_local(element, local)?;
    if edges.self_closing {
        return None;
    }
    let close = edges.close?;
    if outer_layers.len().saturating_add(2) > vocabulary().limits.xml_element_depth_max {
        return None;
    }
    let own_layer = namespace_layer(edges.open);
    let mut bindings = Bindings::of_layers(outer_layers);
    bindings.push(&own_layer);
    let body = &element[edges.body_start..close];
    let spans = any_element_spans(body)
        .into_iter()
        .filter(|(start, end, name)| {
            if !matches_child(local_of(name)) {
                return false;
            }
            let open = open_text(&body[*start..*end]);
            let child_own = namespace_layer(open);
            bindings.matches(&child_own, name, namespace, root_prefix)
        })
        .map(|(start, end, _)| (edges.body_start + start, edges.body_start + end))
        .collect();
    Some(ChildScope { edges, spans })
}

fn child_scope<'a>(
    element: &'a str,
    local: &str,
    child_local: &str,
    outer_layers: &[Vec<(String, String)>],
    namespace: &str,
    root_prefix: &str,
) -> Option<ChildScope<'a>> {
    matching_child_scope(
        element,
        local,
        |local| local == child_local,
        outer_layers,
        namespace,
        root_prefix,
    )
}

/// One element with each direct child of local name `child_local` in vocabulary namespace
/// `namespace`, resolved below `outer_layers`, handed to `change`: `Some` replaces it, `None`
/// removes it, and whitespace between children is kept. The walk stops silently at the vocabulary's
/// element-depth bound.
#[must_use]
pub(super) fn map_children_in_scope(
    element: &str,
    local: &str,
    child_local: &str,
    outer_layers: &[Vec<(String, String)>],
    namespace: &str,
    root_prefix: &str,
    change: &mut dyn FnMut(&str) -> Option<String>,
) -> String {
    let Some(scope) = child_scope(
        element,
        local,
        child_local,
        outer_layers,
        namespace,
        root_prefix,
    ) else {
        return element.to_string();
    };
    replace_child_spans(element, scope.edges, &scope.spans, change)
}

/// `element` with each direct child span in `spans` handed to `change`: `Some` replaces it, `None`
/// removes it, and whitespace between children is kept.
#[must_use]
pub(super) fn replace_children(
    element: &str,
    local: &str,
    spans: &[(usize, usize)],
    change: &mut dyn FnMut(&str) -> Option<String>,
) -> String {
    let Some(edges) = element_edges_local(element, local) else {
        return element.to_string();
    };
    if edges.self_closing {
        return element.to_string();
    }
    replace_child_spans(element, edges, spans, change)
}

fn replace_child_spans(
    element: &str,
    edges: ElementEdges<'_>,
    spans: &[(usize, usize)],
    change: &mut dyn FnMut(&str) -> Option<String>,
) -> String {
    let mut out = String::with_capacity(element.len());
    let mut copied = edges.body_start;
    let mut changed = false;
    for &(start, end) in spans {
        out.push_str(&element[copied..start]);
        match change(&element[start..end]) {
            Some(next) => {
                if next != element[start..end] {
                    changed = true;
                }
                out.push_str(&next);
            }
            None => changed = true,
        }
        copied = end;
    }
    if !changed {
        return element.to_string();
    }
    let close = edges.close.unwrap_or(element.len());
    out.push_str(&element[copied..close]);
    format!("{}{out}{}", &element[..edges.body_start], &element[close..])
}

/// One container element with each direct child of local name `child_local` in vocabulary
/// namespace `namespace` handed to `change`, the container's `count` attribute following its
/// survivors and the container removed when none remain. The walk stops silently at the vocabulary's
/// element-depth bound.
#[must_use]
pub(super) fn counted_container_in_scope(
    block: &str,
    container_local: &str,
    child_local: &str,
    outer_layers: &[Vec<(String, String)>],
    namespace: &str,
    root_prefix: &str,
    mut change: impl FnMut(&str) -> Option<String>,
) -> String {
    let Some(scope) = child_scope(
        block,
        container_local,
        child_local,
        outer_layers,
        namespace,
        root_prefix,
    ) else {
        return block.to_string();
    };
    if scope.spans.is_empty() {
        return block.to_string();
    }
    let mut out = String::with_capacity(block.len());
    let mut copied = scope.edges.body_start;
    let mut changed = false;
    let mut kept = 0usize;
    for (start, end) in scope.spans {
        out.push_str(&block[copied..start]);
        let child = &block[start..end];
        match change(child) {
            Some(next) => {
                kept = kept.saturating_add(1);
                if next != child {
                    changed = true;
                }
                out.push_str(&next);
            }
            None => changed = true,
        }
        copied = end;
    }
    if kept == 0 {
        return String::new();
    }
    if !changed {
        return block.to_string();
    }
    let close = scope.edges.close.unwrap_or(block.len());
    out.push_str(&block[copied..close]);
    let rebuilt = format!(
        "{}{out}{}",
        &block[..scope.edges.body_start],
        &block[close..]
    );
    set_count_if_present(&rebuilt, container_local, kept)
}

/// The direct child elements of `element` whose local name is `child_local` and whose real
/// in-scope declarations put them in vocabulary namespace `namespace`, resolved below
/// `outer_layers`. The walk stops silently at the vocabulary's element-depth bound.
#[must_use]
pub(super) fn child_elements_in_scope<'a>(
    element: &'a str,
    local: &str,
    child_local: &str,
    outer_layers: &[Vec<(String, String)>],
    namespace: &str,
    root_prefix: &str,
) -> Vec<&'a str> {
    let Some(scope) = child_scope(
        element,
        local,
        child_local,
        outer_layers,
        namespace,
        root_prefix,
    ) else {
        return Vec::new();
    };
    scope
        .spans
        .into_iter()
        .map(|(start, end)| &element[start..end])
        .collect()
}

/// The spans, relative to `element`, of its direct children in `namespace`, resolved below
/// `outer_layers`; with `with_containers`, same-name nested containers are included too, in
/// document order. The walk stops silently at the vocabulary's element-depth bound.
#[must_use]
pub(super) fn child_element_spans_sharing_containers(
    element: &str,
    local: &str,
    child_local: &str,
    with_containers: bool,
    outer_layers: &[Vec<(String, String)>],
    namespace: &str,
    root_prefix: &str,
) -> Vec<(usize, usize)> {
    let mut spans = child_element_spans_in_scope(
        element,
        local,
        child_local,
        outer_layers,
        namespace,
        root_prefix,
    );
    if with_containers && child_local != local {
        spans.extend(child_element_spans_in_scope(
            element,
            local,
            local,
            outer_layers,
            namespace,
            root_prefix,
        ));
        spans.sort_by_key(|(start, _)| *start);
    }
    spans
}

/// The spans, relative to `element`, of its direct children whose local name is not `skip_local`
/// or whose resolved namespace is not `namespace`, in document order.
#[must_use]
pub(super) fn direct_children_except_in_scope(
    element: &str,
    local: &str,
    skip_local: &str,
    outer_layers: &[Vec<(String, String)>],
    namespace: &str,
    root_prefix: &str,
) -> Vec<(usize, usize)> {
    let Some(edges) = element_edges_local(element, local) else {
        return Vec::new();
    };
    if edges.self_closing {
        return Vec::new();
    }
    let Some(close) = edges.close else {
        return Vec::new();
    };
    if outer_layers.len().saturating_add(2) > vocabulary().limits.xml_element_depth_max {
        return Vec::new();
    }
    let own_layer = namespace_layer(edges.open);
    let mut bindings = Bindings::of_layers(outer_layers);
    bindings.push(&own_layer);
    let body = &element[edges.body_start..close];
    any_element_spans(body)
        .into_iter()
        .filter(|(start, end, name)| {
            if local_of(name) != skip_local {
                return true;
            }
            let open = open_text(&body[*start..*end]);
            let child_own = namespace_layer(open);
            !bindings.matches(&child_own, name, namespace, root_prefix)
        })
        .map(|(start, end, _)| (edges.body_start + start, edges.body_start + end))
        .collect()
}

/// The spans, relative to `element`, of its direct children in `namespace`, resolved below
/// `outer_layers`. The walk stops silently at the vocabulary's element-depth bound.
#[must_use]
pub(super) fn child_element_spans_in_scope(
    element: &str,
    local: &str,
    child_local: &str,
    outer_layers: &[Vec<(String, String)>],
    namespace: &str,
    root_prefix: &str,
) -> Vec<(usize, usize)> {
    child_scope(
        element,
        local,
        child_local,
        outer_layers,
        namespace,
        root_prefix,
    )
    .map_or_else(Vec::new, |scope| scope.spans)
}

/// Whether the body of `element`'s `local` element is empty or it is self-closing.
#[must_use]
pub(super) fn body_is_empty(element: &str, local: &str) -> bool {
    let Some(edges) = element_edges_local(element, local) else {
        return false;
    };
    if edges.self_closing {
        return true;
    }
    let Some(close) = edges.close else {
        return false;
    };
    element[edges.body_start..close].trim().is_empty()
}

/// `element` with its `count` attribute set to `count`, when it states one.
#[must_use]
pub(super) fn set_count_if_present(element: &str, local: &str, count: usize) -> String {
    let Some(edges) = element_edges_local(element, local) else {
        return element.to_string();
    };
    if attribute_value(edges.open, "count").is_none() {
        return element.to_string();
    }
    let open = set_xml_attribute(edges.open, "count", Some(&count.to_string()));
    format!("{open}{}", &element[edges.open.len()..])
}

/// The qualified name of `element`'s opening tag.
#[must_use]
pub(super) fn qualified_name(element: &str) -> &str {
    tag_token_iter(element)
        .find(|token| !matches!(token.kind, TagKind::Close))
        .map_or("", |token| token.name)
}

/// `element` with `added` appended as its last child.
#[must_use]
pub(super) fn append_child_element(element: &str, local: &str, added: &str) -> Option<String> {
    let edges = element_edges_local(element, local)?;
    if edges.self_closing {
        let qualified = qualified_name(element);
        let open = open_to_paired(edges.open);
        return Some(format!("{open}{added}</{qualified}>"));
    }
    let close = edges.close?;
    Some(format!("{}{added}{}", &element[..close], &element[close..]))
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
        assert!(
            writable_local_element("<y:x/>", "x", "the part")
                .unwrap()
                .is_some()
        );
        let failure = writable_local_element("<y:x>", "x", "the part").unwrap_err();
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

    #[test]
    fn a_fragment_resolves_unprefixed_children_through_its_enclosing_default_namespace() {
        let layer = vec![(
            String::new(),
            "http://schemas.openxmlformats.org/spreadsheetml/2006/main".to_string(),
        )];
        let outer = ScopeChain::default().push(layer.clone());
        let found = first_main_element_in("<c><f>1</f></c>", "f", &outer, "x")
            .expect("a walk")
            .expect("a formula");
        assert_eq!(found.text, "<f>1</f>");
        let scoped = ScopeChain::default();
        let spans = scoped_named_elements(
            "<row><c r=\"A1\"/></row>",
            "c",
            "spreadsheetml",
            "x",
            &scoped.push(layer),
        )
        .expect("spans");
        assert_eq!(spans.len(), 1);
    }
    #[test]
    fn a_stray_close_keeps_the_enclosing_layer_and_never_panics() {
        let layers = [vec![(
            String::new(),
            "http://schemas.openxmlformats.org/spreadsheetml/2006/main".to_string(),
        )]];
        let outer = ScopeChain::default().push(layers[0].clone());
        let spans =
            scoped_named_elements("</stray><c r=\"A1\"/>", "c", "spreadsheetml", "x", &outer)
                .expect("spans");
        assert_eq!(spans.len(), 1);
        assert_eq!(spans[0].scope.layers().len(), 1);
    }

    #[test]
    fn a_main_element_absent_and_one_past_the_depth_bound_are_told_apart() {
        let outer = ScopeChain::default();
        assert_eq!(
            first_main_element_in("<c/>", "f", &outer, "x").expect("a walk"),
            None
        );
        let max = vocabulary().limits.xml_element_depth_max;
        let at_bound = format!(
            "{}<x:f>1</x:f>{}",
            "<d>".repeat(max - 1),
            "</d>".repeat(max - 1)
        );
        assert_eq!(
            first_main_element_in(&at_bound, "f", &outer, "x")
                .expect("a walk")
                .map(|found| found.text),
            Some("<x:f>1</x:f>".to_string())
        );
        let deep = format!("{}<x:f>1</x:f>{}", "<d>".repeat(max), "</d>".repeat(max));
        assert_eq!(first_main_element_in(&deep, "f", &outer, "x"), Err(TooDeep));
        assert_eq!(
            scoped_named_elements(&deep, "f", "spreadsheetml", "x", &outer).err(),
            Some(TooDeep)
        );
    }

    #[test]
    fn child_scope_stops_before_a_child_past_the_depth_bound() {
        let max = vocabulary().limits.xml_element_depth_max;
        let xm = "http://schemas.microsoft.com/office/excel/2006/main";
        let layers = |count: usize| vec![vec![("p".to_string(), xm.to_string())]; count];
        let element = r#"<p:box xmlns:p="http://schemas.microsoft.com/office/excel/2006/main"><p:x/></p:box>"#;
        assert_eq!(
            map_children_in_scope(
                element,
                "box",
                "x",
                &layers(max - 1),
                "xm",
                "p",
                &mut |_| Some("<y/>".to_string())
            ),
            element
        );
        assert!(
            map_children_in_scope(
                element,
                "box",
                "x",
                &layers(max - 2),
                "xm",
                "p",
                &mut |_| Some("<y/>".to_string())
            )
            .contains("<y/>")
        );
    }
}
