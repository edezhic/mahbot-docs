//! Shared helpers for comment edits: field validation, deterministic identifiers and relationship
//! removal.

use std::collections::HashSet;
use std::fmt::Write as _;

use serde_json::Value;
use sha2::{Digest as _, Sha256};

use super::description::valid_date;
use super::opc;
use super::text_value;
use super::xml;
use crate::names::Scopes;
use crate::operation::Failure;
use crate::support::{Step, reader_position, step, tag_start};
use crate::vocabulary::{office_date_format, vocabulary};

/// Whether the name resolves to the part's own root namespace or its canonical namespace.
pub(super) fn in_namespace(
    scopes: &Scopes,
    name: &str,
    root_ns: Option<&str>,
    canonical: &str,
) -> bool {
    let ns = scopes.namespace_uri(name);
    ns == root_ns || ns == Some(canonical)
}

/// One attribute an entry carries that the model does not own, with the namespace it belongs to.
#[derive(Clone)]
pub(super) struct ExtraAttribute {
    name: String,
    value: String,
    namespace: Option<String>,
}

/// The namespace URI of an attribute written as `name`, or `None` for an unprefixed attribute
/// (which is in no namespace) or a namespace declaration.
pub(super) fn attribute_namespace<'a>(scopes: &'a Scopes, name: &str) -> Option<&'a str> {
    let (prefix, _) = name.split_once(':')?;
    if prefix == "xmlns" {
        return None;
    }
    scopes.namespace_uri(name)
}

fn is_xmlns(name: &str) -> bool {
    name == "xmlns" || name.starts_with("xmlns:")
}

/// The attributes of `start` whose local name and namespace `known` does not own, with their
/// unescaped values. `namespace` is the namespace every name in `known` belongs to; `None` means no
/// namespace, which is what an unprefixed attribute has.
pub(super) fn extra_attributes(
    scopes: &Scopes,
    start: &quick_xml::events::BytesStart<'_>,
    known: &[&str],
    namespace: Option<&str>,
) -> Vec<ExtraAttribute> {
    let mut out = Vec::new();
    for attribute in start.attributes().with_checks(false).flatten() {
        let Some(value) = crate::support::value(&attribute) else {
            continue;
        };
        let name = attribute.key.as_ref();
        if is_xmlns(name) {
            out.push(ExtraAttribute {
                name: name.to_string(),
                value,
                namespace: None,
            });
            continue;
        }
        let local = attribute.key.local_name();
        let attr_ns = attribute_namespace(scopes, name);
        if known.contains(&local.as_ref()) && attr_ns == namespace {
            continue;
        }
        out.push(ExtraAttribute {
            name: name.to_string(),
            value,
            namespace: attr_ns.map(str::to_string),
        });
    }
    out
}

/// The attributes of `extra`, escaped for an element's open tag. A preserved attribute whose prefix
/// is not declared beside it gets its declaration on the element, so moving an owned entry to the
/// root cannot leave the prefix undeclared.
pub(super) fn extra_attributes_xml(extra: &[ExtraAttribute]) -> String {
    let mut out = String::new();
    let mut declared: Vec<String> = extra
        .iter()
        .filter(|attribute| is_xmlns(&attribute.name))
        .map(|attribute| {
            attribute
                .name
                .strip_prefix("xmlns:")
                .unwrap_or_default()
                .to_string()
        })
        .collect();
    for attribute in extra.iter().filter(|attribute| is_xmlns(&attribute.name)) {
        push_attribute(&mut out, &attribute.name, &attribute.value);
    }
    for attribute in extra.iter().filter(|attribute| !is_xmlns(&attribute.name)) {
        if let Some(namespace) = &attribute.namespace
            && let Some((prefix, _)) = attribute.name.split_once(':')
            && prefix != "xml"
            && !declared.iter().any(|held| held == prefix)
        {
            push_attribute(&mut out, &format!("xmlns:{prefix}"), namespace);
            declared.push(prefix.to_string());
        }
        push_attribute(&mut out, &attribute.name, &attribute.value);
    }
    out
}

fn push_attribute(out: &mut String, name: &str, value: &str) {
    out.push(' ');
    out.push_str(name);
    out.push_str("=\"");
    out.push_str(&super::xml::xml_escape(value));
    out.push('"');
}

/// The fields a comment add or edit states, validated.
#[derive(Default)]
pub(super) struct CommentFields {
    pub text: Option<String>,
    pub author: Option<String>,
    pub initials: Option<String>,
    pub date: Option<String>,
    /// Whether the request stated a date at all, so an edit can clear it with an empty value.
    pub date_stated: bool,
}

/// The XML declaration every produced package part opens with.
pub(super) const HEADER: &str = "<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?>\n";

/// A side part's root as the document wrote it, with placeholders for the direct children the
/// model owns. Rewriting a part replaces those children and keeps the root's declarations,
/// attributes, unknown children and close tag intact.
#[derive(Clone, Default)]
pub(super) struct PartRoot {
    prefix: String,
    open: String,
    self_closing: bool,
    qname: String,
    close: String,
    suffix: String,
    pieces: Vec<RootPiece>,
}

#[derive(Clone)]
enum RootPiece {
    Owned,
    Raw(String),
}

impl PartRoot {
    /// This root, or a fresh canonical root when the part was not captured.
    pub(super) fn or_fresh(self, open: &str, qname: &str) -> Self {
        if self.open.is_empty() {
            Self::fresh(open, qname)
        } else {
            self
        }
    }

    /// A fresh canonical root for a part the package did not hold.
    pub(super) fn fresh(open: &str, local: &str) -> Self {
        Self {
            prefix: HEADER.to_string(),
            open: open.to_string(),
            self_closing: false,
            qname: local.to_string(),
            close: format!("</{local}>"),
            suffix: String::new(),
            pieces: Vec::new(),
        }
    }

    /// Capture the root of `xml_text`, or `None` when it has no complete `root_local` root. A child
    /// is owned when it is in the root's namespace or `canonical_ns`, the same rule the parsers
    /// use.
    pub(super) fn capture(
        xml_text: &str,
        root_local: &str,
        canonical_ns: &str,
        owned: &[&str],
    ) -> Option<Self> {
        Self::capture_where(xml_text, root_local, canonical_ns, owned, |_, _| false)
    }

    /// [`PartRoot::capture`], also dropping nested owned elements the caller names from preserved
    /// unknown children while their direct entries stay owned.
    #[expect(
        clippy::too_many_lines,
        reason = "one pass captures the root, its declarations and the children it owns"
    )]
    pub(super) fn capture_where(
        xml_text: &str,
        root_local: &str,
        canonical_ns: &str,
        owned: &[&str],
        mut nested_owned: impl FnMut(&Scopes, &quick_xml::events::BytesStart<'_>) -> bool,
    ) -> Option<Self> {
        let mut reader = quick_xml::Reader::from_reader(xml_text.as_bytes());
        let mut buffer = Vec::new();
        let mut scopes = Scopes::new();
        let mut previous = 0usize;
        let mut depth = 0usize;
        let mut root_start = 0usize;
        let mut root_ns: Option<String> = None;
        let mut open = String::new();
        let mut qname = String::new();
        let mut cursor = 0usize;
        let mut pieces = Vec::new();
        let mut child: Option<(usize, usize, String, bool)> = None;
        let mut nested_open: Option<(usize, usize)> = None;
        let mut nested_spans: Vec<(usize, usize)> = Vec::new();
        loop {
            let event = match step(&mut reader, &mut buffer) {
                Step::Event(event) => event,
                Step::LostChunk | Step::Malformed(_) | Step::Cut => return None,
            };
            let end_pos = reader_position(&reader);
            let start_pos = tag_start(xml_text, previous, end_pos);
            if scopes.advance(&event).is_err() {
                return None;
            }
            let in_root_ns = |start: &quick_xml::events::BytesStart<'_>| {
                let ns = scopes.namespace_uri(start.name().as_ref());
                ns == root_ns.as_deref() || ns == Some(canonical_ns)
            };
            let direct_owned = child
                .as_ref()
                .is_some_and(|(_, _, local, in_ns)| *in_ns && owned.contains(&local.as_str()));
            match &event {
                quick_xml::events::Event::Eof => return None,
                quick_xml::events::Event::Start(start) if depth == 0 => {
                    if start.local_name().as_ref() != root_local {
                        return None;
                    }
                    root_ns = scopes
                        .namespace_uri(start.name().as_ref())
                        .map(str::to_string);
                    root_start = start_pos;
                    open = xml_text.get(start_pos..end_pos)?.to_string();
                    qname = start.name().as_ref().to_string();
                    cursor = end_pos;
                    depth = 1;
                }
                quick_xml::events::Event::Empty(start) if depth == 0 => {
                    if start.local_name().as_ref() != root_local {
                        return None;
                    }
                    return Some(Self {
                        prefix: xml_text.get(..start_pos)?.to_string(),
                        open: xml_text.get(start_pos..end_pos)?.to_string(),
                        self_closing: true,
                        qname: start.name().as_ref().to_string(),
                        close: String::new(),
                        suffix: xml_text.get(end_pos..)?.to_string(),
                        pieces: Vec::new(),
                    });
                }
                quick_xml::events::Event::Start(start) => {
                    let local = start.local_name();
                    if depth == 1 {
                        child = Some((
                            start_pos,
                            end_pos,
                            local.as_ref().to_string(),
                            in_root_ns(start),
                        ));
                        nested_open = None;
                        nested_spans.clear();
                    } else if !direct_owned
                        && nested_open.is_none()
                        && in_root_ns(start)
                        && owned.contains(&local.as_ref())
                        && nested_owned(&scopes, start)
                    {
                        nested_open = Some((depth.saturating_add(1), start_pos));
                    }
                    depth = depth.saturating_add(1);
                }
                quick_xml::events::Event::Empty(start) if depth == 1 => {
                    let local = start.local_name();
                    pieces.push(RootPiece::Raw(xml_text.get(cursor..start_pos)?.to_string()));
                    if in_root_ns(start) && owned.contains(&local.as_ref()) {
                        pieces.push(RootPiece::Owned);
                    } else {
                        pieces.push(RootPiece::Raw(
                            xml_text.get(start_pos..end_pos)?.to_string(),
                        ));
                    }
                    cursor = end_pos;
                }
                quick_xml::events::Event::Empty(start) => {
                    let local = start.local_name();
                    if !direct_owned
                        && nested_open.is_none()
                        && in_root_ns(start)
                        && owned.contains(&local.as_ref())
                        && nested_owned(&scopes, start)
                    {
                        nested_spans.push((start_pos, end_pos));
                    }
                }
                quick_xml::events::Event::End(_) if depth == 2 => {
                    let (child_start, child_open_end, local, in_ns) = child.take()?;
                    pieces.push(RootPiece::Raw(
                        xml_text.get(cursor..child_start)?.to_string(),
                    ));
                    if in_ns && owned.contains(&local.as_str()) {
                        pieces.push(RootPiece::Owned);
                    } else if nested_spans.is_empty() {
                        pieces.push(RootPiece::Raw(
                            xml_text.get(child_start..end_pos)?.to_string(),
                        ));
                    } else {
                        let spans = std::mem::take(&mut nested_spans);
                        let mut body = String::new();
                        let mut body_cursor = child_open_end;
                        for &(start, end) in &spans {
                            if start >= body_cursor && end <= start_pos {
                                body.push_str(xml_text.get(body_cursor..start)?);
                                body_cursor = end;
                            }
                        }
                        body.push_str(xml_text.get(body_cursor..start_pos)?);
                        if !body.trim().is_empty() {
                            let mut cursor = child_start;
                            for (start, end) in spans {
                                if start >= cursor && end <= end_pos {
                                    if start > cursor {
                                        pieces.push(RootPiece::Raw(
                                            xml_text.get(cursor..start)?.to_string(),
                                        ));
                                    }
                                    cursor = end;
                                }
                            }
                            if cursor < end_pos {
                                pieces.push(RootPiece::Raw(
                                    xml_text.get(cursor..end_pos)?.to_string(),
                                ));
                            }
                        }
                    }
                    nested_open = None;
                    nested_spans.clear();
                    cursor = end_pos;
                    depth = 1;
                }
                quick_xml::events::Event::End(_) if depth == 1 => {
                    pieces.push(RootPiece::Raw(xml_text.get(cursor..start_pos)?.to_string()));
                    return Some(Self {
                        prefix: xml_text.get(..root_start)?.to_string(),
                        open,
                        self_closing: false,
                        qname,
                        close: xml_text.get(start_pos..end_pos)?.to_string(),
                        suffix: xml_text.get(end_pos..)?.to_string(),
                        pieces,
                    });
                }
                quick_xml::events::Event::End(_) => {
                    if let Some((target_depth, start)) = nested_open
                        && depth == target_depth
                    {
                        nested_spans.push((start, end_pos));
                        nested_open = None;
                    }
                    depth = depth.saturating_sub(1);
                }
                _ => {}
            }
            buffer.clear();
            previous = end_pos;
        }
    }

    /// The prefix (with its colon) entries of `uri` should use in this root, declaring `fallback`
    /// on the root when it binds the namespace nowhere. A non-empty fallback names attributes in
    /// the namespace too, which XML cannot spell unprefixed, so it never answers an empty prefix.
    pub(super) fn prefix(&mut self, uri: &str, fallback: &str) -> String {
        let declarations = self.declarations();
        if !fallback.is_empty()
            && declarations
                .iter()
                .any(|(prefix, declared)| prefix == fallback && declared == uri)
        {
            return format!("{fallback}:");
        }
        if let Some((prefix, _)) = declarations
            .iter()
            .find(|(prefix, declared)| declared == uri && !prefix.is_empty())
        {
            return format!("{prefix}:");
        }
        if fallback.is_empty()
            && declarations
                .iter()
                .any(|(prefix, declared)| prefix.is_empty() && declared == uri)
        {
            return String::new();
        }
        let base = if fallback.is_empty() { "ns" } else { fallback };
        let mut prefix = if fallback.is_empty() {
            if declarations.iter().any(|(held, _)| held.is_empty()) {
                "ns".to_string()
            } else {
                String::new()
            }
        } else {
            fallback.to_string()
        };
        let mut suffix = 0u32;
        while !prefix.is_empty() && declarations.iter().any(|(held, _)| held == &prefix) {
            suffix = suffix.saturating_add(1);
            prefix = format!("{base}x{suffix}");
        }
        let name = if prefix.is_empty() {
            "xmlns".to_string()
        } else {
            format!("xmlns:{prefix}")
        };
        self.open = xml::set_xml_attribute(&self.open, &name, Some(uri));
        if prefix.is_empty() {
            String::new()
        } else {
            format!("{prefix}:")
        }
    }

    /// Declare `preferred` on the root for `uri` when it does not already bind that prefix to it,
    /// answering the prefix with its colon. Unlike [`Self::prefix`] it never reuses another prefix.
    pub(super) fn ensure(&mut self, preferred: &str, uri: &str) -> String {
        let declarations = self.declarations();
        if declarations
            .iter()
            .any(|(prefix, declared)| prefix == preferred && declared == uri)
        {
            return format!("{preferred}:");
        }
        let mut prefix = preferred.to_string();
        let mut suffix = 0u32;
        while declarations.iter().any(|(held, _)| held == &prefix) {
            suffix = suffix.saturating_add(1);
            prefix = format!("{preferred}x{suffix}");
        }
        self.open = xml::set_xml_attribute(&self.open, &format!("xmlns:{prefix}"), Some(uri));
        format!("{prefix}:")
    }

    fn declarations(&self) -> Vec<(String, String)> {
        let mut reader = quick_xml::Reader::from_str(&self.open);
        let Ok(quick_xml::events::Event::Start(start) | quick_xml::events::Event::Empty(start)) =
            reader.read_event()
        else {
            return Vec::new();
        };
        start
            .attributes()
            .with_checks(false)
            .flatten()
            .filter_map(|attribute| {
                let key = attribute.key.as_ref();
                let prefix = if key == "xmlns" {
                    ""
                } else {
                    key.strip_prefix("xmlns:")?
                };
                Some((
                    prefix.to_string(),
                    crate::support::value(&attribute).unwrap_or_default(),
                ))
            })
            .collect()
    }

    /// The part with its owned children replaced by `entries`.
    pub(super) fn render(&self, entries: &str) -> String {
        if self.self_closing && entries.is_empty() && self.pieces.is_empty() {
            return format!("{}{}{}", self.prefix, self.open, self.suffix);
        }
        let open = if self.self_closing {
            xml::open_to_paired(&self.open)
        } else {
            self.open.clone()
        };
        let close = if self.self_closing {
            format!("</{}>", self.qname)
        } else {
            self.close.clone()
        };
        let mut out = String::with_capacity(
            self.prefix.len() + open.len() + entries.len() + close.len() + self.suffix.len(),
        );
        out.push_str(&self.prefix);
        out.push_str(&open);
        if self
            .pieces
            .iter()
            .any(|piece| matches!(piece, RootPiece::Owned))
        {
            let mut written = false;
            for piece in &self.pieces {
                match piece {
                    RootPiece::Owned => {
                        if !written {
                            out.push_str(entries);
                            written = true;
                        }
                    }
                    RootPiece::Raw(raw) => out.push_str(raw),
                }
            }
        } else {
            let at = if entries.is_empty() {
                self.pieces.len()
            } else {
                self.pieces
                    .iter()
                    .position(
                        |piece| matches!(piece, RootPiece::Raw(raw) if !raw.trim().is_empty()),
                    )
                    .unwrap_or(self.pieces.len())
            };
            for (index, piece) in self.pieces.iter().enumerate() {
                if index == at {
                    out.push_str(entries);
                }
                if let RootPiece::Raw(raw) = piece {
                    out.push_str(raw);
                }
            }
            if at == self.pieces.len() {
                out.push_str(entries);
            }
        }
        out.push_str(&close);
        out.push_str(&self.suffix);
        out
    }
}

/// A side part's captured root and the entries the model owns.
#[derive(Clone)]
pub(super) struct Rooted<T> {
    pub(super) root: PartRoot,
    pub(super) entries: Vec<T>,
}

impl<T> Default for Rooted<T> {
    fn default() -> Self {
        Self {
            root: PartRoot::default(),
            entries: Vec::new(),
        }
    }
}

impl<T> std::ops::Deref for Rooted<T> {
    type Target = Vec<T>;

    fn deref(&self) -> &Self::Target {
        &self.entries
    }
}

impl<T> std::ops::DerefMut for Rooted<T> {
    fn deref_mut(&mut self) -> &mut Self::Target {
        &mut self.entries
    }
}

/// One optional string field: absent or `null` is `None`, anything but text is refused.
///
/// # Errors
///
/// The value is present and not text.
fn optional_text(value: Option<&Value>, what: &str) -> Result<Option<String>, Failure> {
    match value {
        None | Some(Value::Null) => Ok(None),
        Some(value) => Ok(Some(text_value(Some(value), what)?.to_string())),
    }
}

/// A comment's text: required when `required`, and never empty, bounded by the vocabulary's comment
/// text bound.
///
/// # Errors
///
/// The value is not text, is empty, or is longer than the bound.
fn comment_text(value: Option<&Value>, required: bool) -> Result<Option<String>, Failure> {
    let marks = &vocabulary().marks;
    if !required && matches!(value, None | Some(Value::Null)) {
        return Ok(None);
    }
    let text = text_value(value, "text")?;
    if text.is_empty() {
        return Err(Failure::usage(
            marks.get("edit_comment_text_empty").to_string(),
        ));
    }
    let max = vocabulary().engine.comment_text_chars_max;
    if u64::try_from(text.chars().count()).unwrap_or(u64::MAX)
        > u64::try_from(max).unwrap_or(u64::MAX)
    {
        return Err(Failure::usage(
            marks.format("edit_comment_text_long", &[("max", &max.to_string())]),
        ));
    }
    Ok(Some(text.to_string()))
}

/// A comment's date: absent or empty is `None`, and a non-empty value must satisfy the format's
/// own date form.
///
/// # Errors
///
/// The value is not text, or is not a date in the form.
fn comment_date(value: Option<&Value>) -> Result<(Option<String>, bool), Failure> {
    let Some(text) = optional_text(value, "date")? else {
        return Ok((None, false));
    };
    if text.is_empty() {
        return Ok((None, true));
    }
    if !valid_date(&text) {
        let form = office_date_format();
        return Err(Failure::usage(vocabulary().marks.format(
            "office_metadata_date",
            &[("key", "date"), ("form", form), ("value", &text)],
        )));
    }
    Ok((Some(text), true))
}

/// The fields an `add_comment` states.
///
/// # Errors
///
/// A field is the wrong kind, the text is empty or too long, or the date is not in the form.
pub(super) fn add_fields(edit: &Value) -> Result<CommentFields, Failure> {
    let text = comment_text(edit.get("text"), true)?;
    let author = optional_text(edit.get("author"), "author")?.filter(|name| !name.is_empty());
    let initials = optional_text(edit.get("initials"), "initials")?.filter(|name| !name.is_empty());
    let (date, date_stated) = comment_date(edit.get("date"))?;
    Ok(CommentFields {
        text,
        author,
        initials,
        date,
        date_stated,
    })
}

/// The fields an `edit_comment` states, and whether it stated any at all.
///
/// # Errors
///
/// A field is the wrong kind, the text is empty or too long, or the date is not in the form.
pub(super) fn edit_fields(edit: &Value) -> Result<CommentFields, Failure> {
    let stated = |name: &str| edit.get(name).is_some_and(|value| !value.is_null());
    let text = comment_text(edit.get("text"), false)?;
    let author = optional_text(edit.get("author"), "author")?;
    let initials = optional_text(edit.get("initials"), "initials")?;
    let (date, date_stated) = comment_date(edit.get("date"))?;
    let any = stated("text") || stated("author") || stated("initials") || stated("date");
    if !any {
        return Err(Failure::usage(
            vocabulary()
                .marks
                .get("edit_comment_fields_empty")
                .to_string(),
        ));
    }
    Ok(CommentFields {
        text,
        author,
        initials,
        date,
        date_stated,
    })
}

/// A JSON value as a positive whole number, as a comment address reads one.
#[expect(
    clippy::cast_precision_loss,
    reason = "the value is compared against u64::MAX as f64"
)]
pub(super) fn positive_integer(value: Option<&Value>) -> Option<u64> {
    let number = value?.as_f64()?;
    if !number.is_finite() || number.fract() != 0.0 || number < 1.0 || number >= u64::MAX as f64 {
        return None;
    }
    #[expect(
        clippy::cast_possible_truncation,
        clippy::cast_sign_loss,
        reason = "the value is a whole number the bound above keeps in range"
    )]
    Some(number as u64)
}

fn salted_digest(seed: &str, salt: u64) -> [u8; 32] {
    let input = if salt == 0 {
        seed.to_string()
    } else {
        format!("{seed}#{salt}")
    };
    Sha256::digest(input.as_bytes()).into()
}

/// The identifiers already in use, compared without regard to ASCII case.
#[derive(Default)]
pub(super) struct UsedIds(HashSet<String>);

impl UsedIds {
    pub(super) fn new(ids: impl IntoIterator<Item = String>) -> Self {
        Self(ids.into_iter().map(|id| id.to_ascii_lowercase()).collect())
    }

    pub(super) fn insert(&mut self, id: &str) {
        self.0.insert(id.to_ascii_lowercase());
    }

    fn contains(&self, id: &str) -> bool {
        self.0.contains(&id.to_ascii_lowercase())
    }
}

/// One deterministic eight-digit uppercase hex identifier derived from `seed`, avoiding `used`.
pub(super) fn hex_id(seed: &str, used: &UsedIds) -> String {
    let mut salt = 0u64;
    loop {
        let digest = salted_digest(seed, salt);
        let value = u32::from_be_bytes([digest[0], digest[1], digest[2], digest[3]]);
        let value = if value == 0 { 1 } else { value };
        let id = format!("{value:08X}");
        if !used.contains(&id) {
            return id;
        }
        salt = salt.wrapping_add(1);
    }
}

/// One deterministic uppercase brace GUID derived from `seed`, avoiding `used`.
pub(super) fn guid(seed: &str, used: &UsedIds) -> String {
    let mut salt = 0u64;
    loop {
        let digest = salted_digest(seed, salt);
        let mut bytes = [0u8; 16];
        bytes.copy_from_slice(&digest[..16]);
        if bytes.iter().all(|byte| *byte == 0) {
            bytes[15] = 1;
        }
        let mut hex = String::with_capacity(32);
        for byte in &bytes {
            let _ = write!(hex, "{byte:02X}");
        }
        let id = format!(
            "{{{}-{}-{}-{}-{}}}",
            &hex[0..8],
            &hex[8..12],
            &hex[12..16],
            &hex[16..20],
            &hex[20..32]
        );
        if !used.contains(&id) {
            return id;
        }
        salt = salt.wrapping_add(1);
    }
}

/// The refusal for a comment address a document does not hold, with the number read from `field`.
pub(super) fn missing_comment(
    mark: &str,
    edit: &Value,
    field: &str,
    place: Option<(&str, &str)>,
    count: usize,
) -> Failure {
    missing(mark, &super::interpolated(edit.get(field)), place, count)
}

/// The refusal for the comment number `n` a document does not hold.
pub(super) fn missing(mark: &str, n: &str, place: Option<(&str, &str)>, count: usize) -> Failure {
    let plural = crate::support::plural(count);
    let count = count.to_string();
    let mut values = vec![("n", n)];
    if let Some((name, value)) = place {
        values.push((name, value));
    }
    values.push(("count", count.as_str()));
    values.push(("s", plural));
    Failure::usage(vocabulary().marks.format(mark, &values))
}

/// Add the relationship when the owner holds none whose type `matches`.
///
/// # Errors
///
/// The relationship list cannot be read, or the add refuses.
pub(super) fn ensure_relationship(
    editor: &mut super::Editor,
    owner: &str,
    rel_type: &str,
    part: &str,
    matches: impl Fn(&str) -> bool,
) -> Result<(), Failure> {
    let rels_part = crate::support::rels_part_for(owner);
    let text = editor.read(&rels_part)?.unwrap_or_default();
    if !opc::relationships(&text)
        .iter()
        .any(|rel| !rel.external && matches(&rel.kind))
    {
        opc::add_relationship(editor, owner, rel_type, part)?;
    }
    Ok(())
}

/// Declare `part`'s content type through its override.
///
/// # Errors
///
/// The content-types list cannot be read or has no close.
pub(super) fn ensure_override(
    editor: &mut super::Editor,
    part: &str,
    content_type: &str,
) -> Result<(), Failure> {
    editor.part_edit(crate::package::family::CONTENT_TYPES, |xml_text| {
        opc::with_override(xml_text, part, content_type)
    })
}

/// Write `part`, declare its relationship to `owner` when `matches` finds none, and declare its
/// content type.
///
/// # Errors
///
/// The part, its relationship or its content type cannot be written.
pub(super) fn write_part(
    editor: &mut super::Editor,
    owner: &str,
    rel_type: &str,
    part: &str,
    content: String,
    content_type: &str,
    matches: impl Fn(&str) -> bool,
) -> Result<(), Failure> {
    editor.write_text(part, content)?;
    ensure_relationship(editor, owner, rel_type, part, matches)?;
    ensure_override(editor, part, content_type)
}

/// The next free part name `prefix<N><extension>`.
pub(super) fn next_numbered_part(editor: &super::Editor, prefix: &str, extension: &str) -> String {
    let used: HashSet<u64> = editor
        .part_names()
        .iter()
        .filter_map(|name| {
            let rest = name.strip_prefix(prefix)?;
            let digits = rest.strip_suffix(extension)?;
            if digits.is_empty() || !digits.bytes().all(|byte| byte.is_ascii_digit()) {
                return None;
            }
            digits.parse::<u64>().ok()
        })
        .collect();
    let next = crate::support::next_free_number(&used, u64::MAX, 1);
    format!("{prefix}{next}{extension}")
}

/// Remove every relationship of `rels_part` that `matches` selects.
///
/// # Errors
///
/// The walk over the relationship list takes the call past its work budget.
pub(super) fn remove_relationships(
    editor: &mut super::Editor,
    rels_part: &str,
    matches: impl Fn(&crate::package::rels::Relationship) -> bool,
) -> Result<(), Failure> {
    editor.part_edit(rels_part, |text| {
        Ok(opc::without_relationships(text, matches))
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn identifiers_are_deterministic_and_avoid_used_values() {
        let first = hex_id("comment:1", &UsedIds::default());
        assert_eq!(first, hex_id("comment:1", &UsedIds::default()));
        assert!(first.chars().all(|character| character.is_ascii_hexdigit()));
        let used = UsedIds::new([first.clone()]);
        let second = hex_id("comment:1", &used);
        assert_ne!(first, second);
        assert!(
            second
                .chars()
                .all(|character| character.is_ascii_hexdigit())
        );
        let id = guid("Anna Petrova", &UsedIds::default());
        assert_eq!(id, guid("Anna Petrova", &UsedIds::default()));
        assert!(id.starts_with('{') && id.ends_with('}'));
        let used = UsedIds::new([id.clone()]);
        assert_ne!(id, guid("Anna Petrova", &used));
    }

    #[test]
    fn next_free_number_terminates_at_the_top_of_the_range() {
        let used = HashSet::from([u64::MAX]);
        assert_eq!(
            crate::support::next_free_number(&used, u64::MAX, u64::MAX),
            1
        );
        let used = HashSet::from([1, u64::MAX]);
        assert_eq!(
            crate::support::next_free_number(&used, u64::MAX, u64::MAX),
            2
        );
    }

    #[test]
    fn part_root_owns_children_in_the_canonical_namespace_of_a_foreign_root() {
        let canonical = "urn:main";
        let xml = format!(r#"<root xmlns:x="{canonical}"><entry/><x:entry/></root>"#);
        let root = PartRoot::capture(&xml, "root", canonical, &["entry"]).expect("a readable root");
        let out = root.render("<new/>");
        assert!(out.contains("<new/>"), "{out}");
        assert!(!out.contains("<entry"), "{out}");
        assert!(!out.contains("<x:entry"), "{out}");
    }
}
