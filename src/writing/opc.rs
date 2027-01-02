//! The Open Packaging Conventions plumbing every family's edit shares.
//!
//! A Word, spreadsheet or presentation edit all read and write the same package machinery: a
//! part's relationship list, the part a relationship target resolves to, the content-type
//! overrides `[Content_Types].xml` declares, the numbered names a new part takes and the
//! namespaces a rewritten root must carry. None of that is a workbook's, a document's or a
//! presentation's, so it lives here rather than inside one family's port.
//!
//! The helpers are format-agnostic by construction: they take part names and relationship types
//! from the caller, and the constants below name OPC conventions (the relationship and DrawingML
//! namespaces) rather than any one family's parts. A family's part names, content types and media
//! prefixes live in [`crate::package::family`].

use std::collections::{HashMap, HashSet};
use std::path::Path;
use std::sync::LazyLock;

use regex::Regex;

use super::package::CONTENT_TYPES;
use super::{Dialect, Editor};
use crate::names::declaration;
use crate::operation::Failure;
use crate::package::family::{
    IMAGE_JPEG_CONTENT_TYPE, IMAGE_PNG_CONTENT_TYPE, IMAGE_WEBP_CONTENT_TYPE,
};
use crate::support::{
    attribute_any_quote_matching, file_name_or_path, is_rels_part, next_free_number,
    numbered_parts, part_directory, rels_owner, rels_part_for, resolve_part, value,
};
use crate::vocabulary::vocabulary;
use crate::writing::xml;

/// The relationship namespace a part writes relationship ids and types in: the vocabulary's own
/// spelling of it, so the table is the one home of the URI.
pub(super) fn rel_ns() -> &'static str {
    vocabulary().namespaces.uri("r", 0)
}

/// The DrawingML namespace a drawing part's shape is written in, from the vocabulary.
pub(super) fn drawing_ns() -> &'static str {
    vocabulary().namespaces.uri("a", 0)
}

/// The package-relationships namespace every `.rels` part is written in, from the vocabulary.
pub(super) fn package_rel_ns() -> &'static str {
    vocabulary().namespaces.uri("package-relationships", 0)
}

/// The close of a `.rels` part, in the shared spelling rule so a part spelled `</Relationships >`
/// is not read as one that never closes.
static RELATIONSHIPS_CLOSE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"</Relationships\s*>").expect("the relationship list's close must be a pattern")
});

/// The close of `[Content_Types].xml`.
static TYPES_CLOSE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"</Types\s*>").expect("the content-type list's close must be a pattern")
});

/// One `<Relationship>` of a `.rels` part: the open tag this writer states, and the one a package
/// read back from elsewhere may carry. Shared by [`without_relationship`] and
/// [`with_relationship_target`], so both read the same element by the same rule.
static RELATIONSHIP_ELEMENT: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"<Relationship\b[^>]*>").expect("a relationship element must be a pattern")
});

/// One `<Relationship>` of a `.rels` part, read by the shared relationship reader.
use crate::package::rels::Relationship;

/// One `<Default>` declaration of `[Content_Types].xml`.
static DEFAULT_ELEMENT: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"<Default\b[^>]*>").expect("a content-type default must be a pattern")
});

/// Whether `value` is digits and only digits.
pub(super) fn is_digits(value: &str) -> bool {
    !value.is_empty() && value.bytes().all(|byte| byte.is_ascii_digit())
}

/// One `.rels` part's relationships; an element without an id or a target names no part and is
/// dropped, the way the shared relationship reader drops one.
pub(super) fn relationships(xml_text: &str) -> Vec<Relationship> {
    let Ok(declared) = crate::package::rels::parse_any(xml_text.as_bytes(), None) else {
        return Vec::new();
    };
    declared.entries.unwrap_or_default()
}

/// Each relationship of a `.rels` part by its id.
pub(super) fn relationship_map(rels: &str) -> HashMap<String, String> {
    crate::package::rels::targets(&relationships(rels))
}

/// Every part name a relationship anywhere in the package resolves to, held or not: a new part
/// must not take a name a dangling relationship already targets.
///
/// # Errors
///
/// The walk takes the call past its work budget.
pub(super) fn relationship_targets(editor: &mut Editor) -> Result<HashSet<String>, Failure> {
    let mut targets = HashSet::new();
    for part in editor.part_names() {
        if !is_rels_part(&part) {
            continue;
        }
        let Some(text) = editor.scan(&part)? else {
            continue;
        };
        let Some(owner) = rels_owner(&part) else {
            continue;
        };
        let base = part_directory(&owner);
        for relation in relationships(&text) {
            if !relation.external {
                targets.insert(resolve_part(base, &relation.target));
            }
        }
    }
    Ok(targets)
}

/// `rels` without every relationship whose id is `id`, or `rels` unchanged when it states none.
///
/// Built by slicing rather than by rewriting, so every byte that is not a removed element is
/// carried through exactly as the package wrote it.
pub(super) fn without_relationship(rels: &str, id: &str) -> String {
    without_relationships(rels, |relationship| relationship.id == id)
}

/// `rels` without every relationship `matches` selects, in one pass over the part.
pub(super) fn without_relationships(rels: &str, matches: impl Fn(&Relationship) -> bool) -> String {
    let ids: HashSet<String> = relationships(rels)
        .into_iter()
        .filter(|relationship| matches(relationship))
        .map(|relationship| relationship.id)
        .collect();
    if ids.is_empty() {
        return rels.to_string();
    }
    let mut out = String::with_capacity(rels.len());
    let mut cursor = 0usize;
    for found in RELATIONSHIP_ELEMENT.find_iter(rels) {
        if xml::attribute_value(found.as_str(), "Id").is_some_and(|id| ids.contains(id)) {
            out.push_str(&rels[cursor..found.start()]);
            cursor = found.end();
        }
    }
    out.push_str(&rels[cursor..]);
    out
}

/// Store `updated` in place of `before` as a relationship list: a list left holding no
/// relationship is removed rather than left empty.
pub(super) fn store_relationships(
    editor: &mut Editor,
    rels_part: &str,
    before: &str,
    updated: &str,
) {
    if updated == before {
        return;
    }
    if relationships(updated).is_empty() {
        editor.remove(rels_part);
    } else {
        editor.rewrite(rels_part, before, updated);
    }
}

/// Remove the `<Default>` declaration for `extension` when no remaining part carries that extension.
///
/// # Errors
///
/// The walk over the content-type list takes the call past its work budget.
pub(super) fn prune_default(editor: &mut Editor, extension: &str) -> Result<(), Failure> {
    let suffix = format!(".{}", extension.to_ascii_lowercase());
    if editor
        .part_names()
        .iter()
        .any(|name| name.to_ascii_lowercase().ends_with(&suffix))
    {
        return Ok(());
    }
    let Some(text) = editor.read(CONTENT_TYPES)? else {
        return Ok(());
    };
    let updated = DEFAULT_ELEMENT.replace_all(&text, |found: &regex::Captures<'_>| {
        let element = found.get(0).map_or("", |found| found.as_str());
        if xml::attribute_value(element, "Extension")
            .is_some_and(|found| found.eq_ignore_ascii_case(extension))
        {
            String::new()
        } else {
            element.to_string()
        }
    });
    if updated != text {
        editor.rewrite(CONTENT_TYPES, &text, &updated);
    }
    Ok(())
}

/// The target of a relationship, relative to the part that owns it.
pub(super) fn relative_target(from: &str, to: &str) -> String {
    let from_parts: Vec<&str> = from.split('/').filter(|part| !part.is_empty()).collect();
    let to_parts: Vec<&str> = to.split('/').filter(|part| !part.is_empty()).collect();
    let mut common = 0usize;
    while common < from_parts.len()
        && common < to_parts.len().saturating_sub(1)
        && from_parts[common] == to_parts[common]
    {
        common = common.saturating_add(1);
    }
    let mut out: Vec<&str> = vec![".."; from_parts.len().saturating_sub(common)];
    out.extend_from_slice(&to_parts[common.min(to_parts.len())..]);
    out.join("/")
}

/// Whether a `.rels` part is one a relationship can be written into: a part with no close of its
/// own and no self-closing root has nowhere to insert one.
pub(super) fn rels_writable(rels: Option<&str>) -> bool {
    rels.is_some_and(|rels| RELATIONSHIPS_CLOSE.is_match(rels) || xml::paired_root(rels).is_some())
}

/// The relationship id of an element that refers to a part (`r:id="rId1"`): the prefixed `id`,
/// never the element's own unprefixed one, read with either quote style and whitespace around `=`.
#[must_use]
pub(super) fn relationship_id(tag: &str) -> Option<&str> {
    attribute_any_quote_matching(tag, |attribute| {
        attribute != "xmlns"
            && !attribute.starts_with("xmlns:")
            && attribute
                .rsplit_once(':')
                .is_some_and(|(prefix, local)| !prefix.is_empty() && local == "id")
    })
    .map(|attribute| attribute.value)
}

/// The name of the numerically first `<base>N.xml` part a package holds, or `None` when it holds
/// none. A package that numbers with a leading zero (`slideLayout01.xml`) holds no
/// `slideLayout1.xml`, so the name answered is the one the package really has.
#[must_use]
pub(super) fn first_part_name(names: &[String], base: &str) -> Option<String> {
    numbered_parts(names, base)
        .into_iter()
        .min_by_key(|(number, name)| (*number, name.clone()))
        .map(|(_, name)| name)
}

/// `rels` with the `Target` of every relationship whose type `matches` replaced by `target`; every
/// other relationship keeps its own bytes. A match compares the LAST segment of a type, because a
/// strict package spells the same relationship under another namespace.
#[must_use]
pub(super) fn with_relationship_target(
    rels: &str,
    matches: &dyn Fn(&str) -> bool,
    target: &str,
) -> String {
    rewrite_relationship_targets(
        rels,
        |element| {
            let rel_type = xml::attribute_value(element, "Type").unwrap_or_default();
            matches(rel_type)
        },
        target,
    )
}

/// `rels` with the `Target` of the relationship whose id is `id` replaced by `target`; every other
/// relationship keeps its own bytes.
#[must_use]
pub(super) fn with_relationship_target_id(rels: &str, id: &str, target: &str) -> String {
    rewrite_relationship_targets(
        rels,
        |element| xml::attribute_value(element, "Id") == Some(id),
        target,
    )
}

/// `rels` with the `Target` of every relationship element `selects` picks replaced by `target`.
fn rewrite_relationship_targets(
    rels: &str,
    selects: impl Fn(&str) -> bool,
    target: &str,
) -> String {
    let mut out = String::with_capacity(rels.len());
    let mut cursor = 0usize;
    for found in RELATIONSHIP_ELEMENT.find_iter(rels) {
        out.push_str(&rels[cursor..found.start()]);
        let element = found.as_str();
        if selects(element) {
            out.push_str(&replace_attribute(element, "Target", target));
        } else {
            out.push_str(element);
        }
        cursor = found.end();
    }
    out.push_str(&rels[cursor..]);
    out
}

/// `element` with the FIRST `name="…"` attribute replaced by `name="value"`, or `element` unchanged
/// when it states none; a single-quoted attribute is replaced in its own quote style. The
/// `replace` rule: an ASCII word boundary wherever the attribute starts — with no space before it,
/// and past a `>` in the element's own text — one occurrence, and the character before it left
/// alone. `xml::set_xml_attribute` is the writer for a tag this engine states, not a
/// transliteration of that rule.
fn replace_attribute(element: &str, name: &str, value: &str) -> String {
    let pattern = xml::pattern(format!(
        r#"(?-u:\b){}=(?:"[^"]*"|'[^']*')"#,
        regex::escape(name)
    ));
    let Some(found) = pattern.find(element) else {
        return element.to_string();
    };
    let quote = found
        .as_str()
        .split_once('=')
        .and_then(|(_, rest)| rest.chars().next())
        .unwrap_or('"');
    format!(
        "{}{name}={quote}{value}{quote}{}",
        &element[..found.start()],
        &element[found.end()..]
    )
}

/// The numbers of the `rIdN` ids the relationship entries `rels` states.
pub(super) fn relationship_id_numbers(rels: &str) -> HashSet<u64> {
    relationships(rels)
        .iter()
        .filter_map(|rel| rel.id.strip_prefix("rId"))
        .filter_map(|number| number.parse::<u64>().ok())
        .collect()
}

/// The next free `rIdN` identifier for the relationship entries `rels` states.
pub(super) fn next_relationship_id(rels: &str) -> String {
    format!(
        "rId{}",
        next_free_number(&relationship_id_numbers(rels), u64::MAX, 1)
    )
}

/// The numbers of the `rIdN` ids a part's own prefixed relationship references state, read with
/// either quote style and whitespace around `=`.
pub(super) fn prefixed_relationship_id_numbers(xml_text: &str) -> HashSet<u64> {
    let mut used = HashSet::new();
    let mut reader = quick_xml::Reader::from_str(xml_text);
    loop {
        match reader.read_event() {
            Ok(quick_xml::events::Event::Start(event) | quick_xml::events::Event::Empty(event)) => {
                for attribute in event.attributes().with_checks(false).flatten() {
                    let key = attribute.key.as_ref();
                    let Some(at) = key.rfind(':') else {
                        continue;
                    };
                    if at == 0 || &key[..at] == "xmlns" || &key[at + 1..] != "id" {
                        continue;
                    }
                    if let Some(value) = value(&attribute)
                        && let Some(number) = value
                            .strip_prefix("rId")
                            .and_then(|number| number.parse::<u64>().ok())
                    {
                        used.insert(number);
                    }
                }
            }
            Ok(quick_xml::events::Event::Eof) | Err(_) => break,
            _ => {}
        }
    }
    used
}

/// One `<Relationship>` element as this writer spells it.
pub(super) fn relationship_element(id: &str, rel_type: &str, target: &str) -> String {
    format!("<Relationship Id=\"{id}\" Type=\"{rel_type}\" Target=\"{target}\"/>")
}

/// `rels` with `element` written before its closing `</Relationships>`, opening a self-closing
/// list first, or `None` when the list has no close of its own.
pub(super) fn with_relationship_element(rels: &str, element: &str) -> Option<String> {
    let expanded = xml::paired_root(rels);
    let rels = expanded.as_deref().unwrap_or(rels);
    let close = RELATIONSHIPS_CLOSE.find(rels)?;
    Some(format!(
        "{}{element}{}",
        &rels[..close.start()],
        &rels[close.start()..]
    ))
}

/// A fresh `.rels` part holding `relationships` in the package-relationships namespace.
pub(super) fn fresh_rels(relationships: &str) -> String {
    format!(
        "<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?><Relationships xmlns=\"{}\">{relationships}</Relationships>",
        package_rel_ns()
    )
}

/// The fresh `<Relationship>` element and its parsed entry for an id not in `used`.
pub(super) fn fresh_relationship(
    part: &str,
    rel_type: &str,
    target: &str,
    used: &HashSet<u64>,
) -> (String, Relationship) {
    let id = format!("rId{}", next_free_number(used, u64::MAX, 1));
    let target = relative_target(part_directory(part), target);
    let element = relationship_element(&id, rel_type, &target);
    (
        element,
        Relationship {
            id,
            kind: rel_type.to_string(),
            target,
            external: false,
        },
    )
}

/// `rels` with a fresh relationship of `rel_type` to `target` added, and the relationship added.
///
/// # Errors
///
/// The relationship list has no close to hold the entry.
pub(super) fn with_added_relationship(
    part: &str,
    rels: &str,
    rel_type: &str,
    target: &str,
) -> Result<(String, Relationship), Failure> {
    let used = relationship_id_numbers(rels);
    let (element, relationship) = fresh_relationship(part, rel_type, target, &used);
    let refused = || {
        Failure::usage(
            vocabulary()
                .marks
                .format("edit_relationships_unreadable", &[("part", part)]),
        )
    };
    let updated = with_relationship_element(rels, &element).ok_or_else(refused)?;
    Ok((updated, relationship))
}

/// A fresh `.rels` part holding one relationship of `rel_type` to `target`, and the relationship
/// it took. Every id `holder` already holds is stepped over: a package with no `.rels` part still
/// spells `r:id="rIdN"` references of its own, and an id one of those took must not be handed to
/// the new relationship.
pub(super) fn fresh_relationship_part(
    holder: &str,
    part: &str,
    rel_type: &str,
    target: &str,
) -> (String, Relationship) {
    let used = prefixed_relationship_id_numbers(holder);
    let (element, relationship) = fresh_relationship(part, rel_type, target, &used);
    (fresh_rels(&element), relationship)
}

/// Add a relationship of `rel_type` to `part`'s own relationship list `rels`, already read for
/// `rels_part`, and answer with the relationship it took.
///
/// # Errors
///
/// The relationship list has no close to hold the entry.
pub(super) fn add_relationship_to(
    editor: &mut Editor,
    part: &str,
    rels_part: &str,
    rels: &str,
    rel_type: &str,
    target: &str,
) -> Result<Relationship, Failure> {
    let rel_type = relationship_type(editor, part, rel_type)?;
    let (updated, relationship) = with_added_relationship(part, rels, &rel_type, target)?;
    editor.rewrite(rels_part, rels, &updated);
    Ok(relationship)
}

/// Add a relationship of `rel_type` to `part`'s own relationships, naming the package path
/// `target`, and answer with the relationship it took. The relationship part is created when the
/// package has none.
///
/// # Errors
///
/// The relationship list cannot be read, or its close is missing.
pub(super) fn add_relationship(
    editor: &mut Editor,
    part: &str,
    rel_type: &str,
    target: &str,
) -> Result<Relationship, Failure> {
    let rels = rels_part_for(part);
    if !editor.holds(&rels) {
        let holder = editor.read(part)?.unwrap_or_default();
        let rel_type = Dialect::of(&holder).relationship_type(rel_type);
        let (content, relationship) = fresh_relationship_part(&holder, part, &rel_type, target);
        editor.add(&rels, content)?;
        return Ok(relationship);
    }
    let holder = editor.read(&rels)?.unwrap_or_default();
    add_relationship_to(editor, part, &rels, &holder, rel_type, target)
}

/// The `<Override>` a package already declares for `part`, as the span it sits at: OPC gives a
/// part one content type, so this is the declaration no caller may add a second of.
pub(super) use crate::package::content_types::override_span as override_for;
use crate::package::content_types::override_spans;

/// `[Content_Types].xml` declaring `part`'s `content_type`, through the `<Override>` written
/// before the closing `</Types>`, opening a self-closing list first. A package that already
/// declares the part has that declaration given the type instead of a second one added beside it.
///
/// # Errors
///
/// The list has no close to hold the declaration.
pub(super) fn with_override(
    xml_text: &str,
    part: &str,
    content_type: &str,
) -> Result<String, Failure> {
    let expanded = xml::paired_root(xml_text);
    let xml_text = expanded.as_deref().unwrap_or(xml_text);
    let Some(close) = TYPES_CLOSE.find(xml_text) else {
        return Err(Failure::usage(
            vocabulary()
                .marks
                .get("edit_content_types_no_close")
                .to_string(),
        ));
    };
    let declaration = format!("<Override PartName=\"/{part}\" ContentType=\"{content_type}\"/>");
    Ok(match override_for(xml_text, part) {
        None => format!(
            "{}{declaration}{}",
            &xml_text[..close.start()],
            &xml_text[close.start()..]
        ),
        Some((start, end)) => format!("{}{declaration}{}", &xml_text[..start], &xml_text[end..]),
    })
}

/// `[Content_Types].xml` with the `<Override>` of `part` removed — the same declaration
/// [`override_for`] finds, by the same rule — or the list unchanged when it declares the part
/// nowhere.
pub(super) fn without_override(xml_text: &str, part: &str) -> String {
    match override_for(xml_text, part) {
        None => xml_text.to_string(),
        Some((start, end)) => format!("{}{}", &xml_text[..start], &xml_text[end..]),
    }
}

/// `[Content_Types].xml` with the `<Override>` of `part` removed, through the editor's own walk.
///
/// # Errors
///
/// The walk over the list takes the call past its work budget.
pub(super) fn remove_override(editor: &mut Editor, part: &str) -> Result<(), Failure> {
    remove_overrides(editor, &[part])
}

/// `[Content_Types].xml` with the `<Override>` of every part in `parts` removed, read once.
///
/// # Errors
///
/// The walk over the list takes the call past its work budget.
pub(super) fn remove_overrides(
    editor: &mut Editor,
    parts: &[impl AsRef<str>],
) -> Result<(), Failure> {
    if parts.is_empty() {
        return Ok(());
    }
    let Some(xml_text) = editor.read(CONTENT_TYPES)? else {
        return Ok(());
    };
    let spans = override_spans(&xml_text, parts);
    if spans.is_empty() {
        return Ok(());
    }
    let mut updated = String::with_capacity(xml_text.len());
    let mut last = 0;
    for (start, end) in spans {
        updated.push_str(&xml_text[last..start]);
        last = end;
    }
    updated.push_str(&xml_text[last..]);
    editor.rewrite(CONTENT_TYPES, &xml_text, &updated);
    Ok(())
}

/// A free `<directory>imageN.ext` name: one past the largest number the package uses in that
/// directory, whatever extension it carries, so the name is free by construction.
pub(super) fn next_media_part(names: &[String], directory: &str, extension: &str) -> String {
    let used = names
        .iter()
        .filter_map(|name| {
            let rest = name.strip_prefix(directory)?.strip_prefix("image")?;
            let (digits, suffix) = rest.split_once('.')?;
            if !is_digits(digits)
                || suffix.is_empty()
                || !suffix.bytes().all(|byte| byte.is_ascii_alphanumeric())
            {
                return None;
            }
            digits.parse::<u64>().ok()
        })
        .max()
        .unwrap_or(0);
    format!("{directory}image{}.{extension}", used.saturating_add(1))
}

/// A prefix a caller writes a requested namespace under, and the declaration to put on the element
/// written with it when a root declaration cannot serve: the part already binds the conventional
/// prefix elsewhere, so only an element-local declaration shadows it without relabelling the part.
#[derive(Debug)]
pub(super) struct NamespaceUse {
    prefix: String,
    local_uri: Option<String>,
}

impl NamespaceUse {
    pub(super) fn prefix(&self) -> &str {
        &self.prefix
    }

    /// The `xmlns` attribute to write on the element this prefix is used on, or empty when the
    /// root declaration already serves.
    pub(super) fn declaration(&self) -> String {
        self.local_uri.as_deref().map_or_else(String::new, |uri| {
            format!(" xmlns:{}=\"{}\"", self.prefix, xml::xml_escape(uri))
        })
    }
}

impl std::fmt::Display for NamespaceUse {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter.write_str(&self.prefix)
    }
}

/// The part's root naming `root` (its local name) declaring each `(preferred, uri)` namespace,
/// answering the rewritten text and each request's prefix in the same order. A prefix the root
/// binds to exactly a requested URI is reused when no declaration in the part rebinds it, its
/// conventional spelling does not conflict with one, and another request in the same call does not
/// prefer it for a local declaration; otherwise `preferred` is declared on the root when no
/// declaration anywhere in the part carries it, and when one does the request answers `preferred`
/// with an element-local declaration, since a root declaration under another prefix would be
/// respelled to the conventional one and conflict. `root`'s own first element naming another local
/// leaves the part unchanged with each request answered locally.
pub(super) fn with_namespaces(
    xml_text: &str,
    root: &str,
    requests: &[(&str, &str)],
) -> (String, Vec<NamespaceUse>) {
    let local = root.rsplit(':').next().unwrap_or(root);
    let Some(element) = xml::root_element(xml_text) else {
        return unchanged_namespaces(xml_text, requests);
    };
    if xml::local_of(element.name) != local {
        return unchanged_namespaces(xml_text, requests);
    }
    with_namespaces_on_root(xml_text, &element, requests)
}

/// [`with_namespaces`] answering each request locally when the part is left as is.
fn unchanged_namespaces(xml_text: &str, requests: &[(&str, &str)]) -> (String, Vec<NamespaceUse>) {
    (
        xml_text.to_string(),
        requests
            .iter()
            .map(|(preferred, uri)| NamespaceUse {
                prefix: (*preferred).to_string(),
                local_uri: Some((*uri).to_string()),
            })
            .collect(),
    )
}

/// The non-empty prefix an `xmlns:` attribute name declares, or `None`.
fn declared_prefix(name: &str) -> Option<&str> {
    let prefix = name.strip_prefix("xmlns:")?;
    (!prefix.is_empty()).then_some(prefix)
}

/// The declarations a part states for [`with_namespaces_on_root`]: every prefix declared anywhere,
/// and for each request whether its preferred prefix is declared elsewhere and which root-bound
/// prefixes are rebound.
struct PartDeclarations {
    declared: HashSet<String>,
    preferred_any: Vec<bool>,
    preferred_other: Vec<bool>,
    bound_other: Vec<HashSet<String>>,
}

fn declarations_in_part(
    xml_text: &str,
    requests: &[(&str, &str)],
    root_bound: &[Vec<String>],
) -> PartDeclarations {
    let mut result = PartDeclarations {
        declared: HashSet::new(),
        preferred_any: vec![false; requests.len()],
        preferred_other: vec![false; requests.len()],
        bound_other: vec![HashSet::new(); requests.len()],
    };
    for token in xml::tag_token_iter(xml_text) {
        if matches!(token.kind, xml::TagKind::Close) {
            continue;
        }
        let tag = &xml_text[token.start..token.end];
        xml::for_each_attribute(tag, |name, raw| {
            let Some(prefix) = declared_prefix(name) else {
                return;
            };
            result.declared.insert(prefix.to_string());
            for (index, (preferred, uri)) in requests.iter().enumerate() {
                let same = declaration_is(raw, uri);
                if prefix == *preferred {
                    result.preferred_any[index] = true;
                    if !same {
                        result.preferred_other[index] = true;
                    }
                }
                if !same && root_bound[index].iter().any(|bound| bound == prefix) {
                    result.bound_other[index].insert(prefix.to_string());
                }
            }
        });
    }
    result
}

/// [`with_namespaces`] with the part's root element already read from `xml_text`. A request naming
/// a vocabulary namespace's transitional URI is written in the strict spelling when the root is
/// strict, so a strict part never gains a transitional declaration beside its own.
fn with_namespaces_on_root(
    xml_text: &str,
    root: &xml::RootElement<'_>,
    requests: &[(&str, &str)],
) -> (String, Vec<NamespaceUse>) {
    let dialect = Dialect::of_root(root);
    let resolved: Vec<(&str, &str)> = requests
        .iter()
        .map(|(preferred, uri)| (*preferred, dialect.spelling(uri)))
        .collect();
    let requests = resolved.as_slice();
    let mut root_bound: Vec<Vec<String>> = vec![Vec::new(); requests.len()];
    xml::for_each_attribute(root.edges.open, |name, raw| {
        let Some(prefix) = declared_prefix(name) else {
            return;
        };
        for (index, (_, uri)) in requests.iter().enumerate() {
            if declaration_is(raw, uri) && !root_bound[index].iter().any(|held| held == prefix) {
                root_bound[index].push(prefix.to_string());
            }
        }
    });
    let PartDeclarations {
        declared,
        preferred_any,
        preferred_other,
        bound_other,
    } = declarations_in_part(xml_text, requests, &root_bound);
    let mut chosen: Vec<NamespaceUse> = Vec::with_capacity(requests.len());
    let mut additions: Vec<(String, String)> = Vec::new();
    let mut added: HashSet<String> = HashSet::new();
    for (index, (preferred, uri)) in requests.iter().enumerate() {
        let reusable = root_bound[index]
            .iter()
            .find(|bound| {
                let shadowed = requests
                    .iter()
                    .enumerate()
                    .any(|(other, (preferred, _))| other != index && *preferred == bound.as_str());
                if shadowed {
                    return false;
                }
                if bound.as_str() == *preferred {
                    !preferred_other[index]
                } else {
                    !preferred_any[index] && !bound_other[index].contains(bound.as_str())
                }
            })
            .cloned();
        if let Some(prefix) = reusable {
            chosen.push(NamespaceUse {
                prefix,
                local_uri: None,
            });
            continue;
        }
        if preferred_any[index] {
            chosen.push(NamespaceUse {
                prefix: (*preferred).to_string(),
                local_uri: Some((*uri).to_string()),
            });
            continue;
        }
        let taken = |prefix: &str| declared.contains(prefix) || added.contains(prefix);
        let mut pick = (*preferred).to_string();
        if taken(preferred) {
            let mut number = 1u64;
            loop {
                let candidate = format!("{preferred}{number}");
                if !taken(&candidate) {
                    pick = candidate;
                    break;
                }
                number = number.saturating_add(1);
            }
        }
        added.insert(pick.clone());
        additions.push((pick.clone(), (*uri).to_string()));
        chosen.push(NamespaceUse {
            prefix: pick,
            local_uri: None,
        });
    }
    let mut open = root.edges.open.to_string();
    for (prefix, uri) in &additions {
        open = xml::set_xml_attribute(&open, &format!("xmlns:{prefix}"), Some(uri));
    }
    if open == root.edges.open {
        return (xml_text.to_string(), chosen);
    }
    let start = root.edges.body_start.saturating_sub(root.edges.open.len());
    let end = start.saturating_add(root.edges.open.len());
    (
        format!("{}{open}{}", &xml_text[..start], &xml_text[end..]),
        chosen,
    )
}

/// [`with_namespaces`] for one namespace, answering its prefix.
pub(super) fn with_namespace(
    xml_text: &str,
    root: &str,
    preferred: &str,
    uri: &str,
) -> (String, NamespaceUse) {
    let (text, prefixes) = with_namespaces(xml_text, root, &[(preferred, uri)]);
    (
        text,
        prefixes
            .into_iter()
            .next()
            .expect("one namespace request yields one answer"),
    )
}

/// Whether a raw attribute value unescapes to `uri`; an undecodable value matches only verbatim.
fn declaration_is(raw: &str, uri: &str) -> bool {
    match declaration(raw) {
        Ok(value) => value == uri,
        Err(_) => raw == uri,
    }
}

/// The relationship `Type` URI `rel_type` takes when written into `part`: a transitional
/// relationship type is spelled in the part's own dialect.
///
/// # Errors
///
/// The walk reading the part's root takes the call past its work budget.
pub(super) fn relationship_type(
    editor: &mut Editor,
    part: &str,
    rel_type: &str,
) -> Result<String, Failure> {
    Ok(editor.part_dialect(part)?.relationship_type(rel_type))
}

/// The part's root declaring the relationships namespace, with the prefix it names it by.
#[cfg(test)]
pub(super) fn with_relationship_namespace(xml_text: &str, root: &str) -> (String, NamespaceUse) {
    with_namespace(xml_text, root, "r", rel_ns())
}

/// [`with_namespace`] charging the walk over the part to `editor`'s work budget.
pub(super) fn with_namespace_charged(
    editor: &mut Editor,
    xml_text: &str,
    root: &str,
    preferred: &str,
    uri: &str,
) -> Result<(String, NamespaceUse), Failure> {
    editor.charge(super::code_units(xml_text))?;
    Ok(with_namespace(xml_text, root, preferred, uri))
}

/// [`with_namespace_charged`] with the part's root element already read from `xml_text`.
///
/// # Errors
///
/// The walk over the part takes the call past its work budget.
pub(super) fn with_namespace_on_root_charged(
    editor: &mut Editor,
    xml_text: &str,
    root: &xml::RootElement<'_>,
    preferred: &str,
    uri: &str,
) -> Result<(String, NamespaceUse), Failure> {
    editor.charge(super::code_units(xml_text))?;
    let (text, prefixes) = with_namespaces_on_root(xml_text, root, &[(preferred, uri)]);
    Ok((
        text,
        prefixes
            .into_iter()
            .next()
            .expect("one namespace request yields one answer"),
    ))
}

/// [`with_namespaces`] charging the walk over the part to `editor`'s work budget.
pub(super) fn with_namespaces_charged(
    editor: &mut Editor,
    xml_text: &str,
    root: &str,
    requests: &[(&str, &str)],
) -> Result<(String, Vec<NamespaceUse>), Failure> {
    editor.charge(super::code_units(xml_text))?;
    Ok(with_namespaces(xml_text, root, requests))
}

/// [`with_relationship_namespace`] charging the walk over the part to `editor`'s work budget.
pub(super) fn with_relationship_namespace_charged(
    editor: &mut Editor,
    xml_text: &str,
    root: &str,
) -> Result<(String, NamespaceUse), Failure> {
    with_namespace_charged(editor, xml_text, root, "r", rel_ns())
}

/// Whether `path` names a file this tool can embed, and the kind and content type it becomes.
///
/// # Errors
///
/// The name's extension is not one the shared rules list.
pub(super) fn image_type(path: &Path) -> Result<(&'static str, &'static str), Failure> {
    let lower = path.to_string_lossy().to_lowercase();
    let extension = crate::vocabulary::image_extensions()
        .iter()
        .map(String::as_str)
        .find(|candidate| lower.ends_with(&format!(".{candidate}")));
    let Some(extension) = extension else {
        return Err(Failure::usage(vocabulary().marks.format(
            "edit_image_extension",
            &[("name", file_name_or_path(&path.to_string_lossy()))],
        )));
    };
    Ok(match extension {
        "png" => ("png", IMAGE_PNG_CONTENT_TYPE),
        "webp" => ("webp", IMAGE_WEBP_CONTENT_TYPE),
        _ => ("jpg", IMAGE_JPEG_CONTENT_TYPE),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_single_quoted_relationship_is_found_and_removed() {
        let rels = "<Relationships xmlns=\"urn:x\"><Relationship Id='rId1' Target='a.xml'/><Relationship Id=\"rId2\" Target=\"b.xml\"/></Relationships>";
        assert_eq!(
            relationship_map(rels).get("rId1").map(String::as_str),
            Some("a.xml")
        );
        assert_eq!(
            without_relationship(rels, "rId1"),
            "<Relationships xmlns=\"urn:x\"><Relationship Id=\"rId2\" Target=\"b.xml\"/></Relationships>"
        );
    }
    #[test]
    fn a_prefixed_relationship_reference_with_single_quotes_is_stepped_over() {
        assert_eq!(
            relationship_id(r"<x:headerReference r:id = 'rId1'/>"),
            Some("rId1")
        );
        let numbers = prefixed_relationship_id_numbers(
            r#"<x:document><x:p r:id='rId4'/><x:q x:id="rId7"/></x:document>"#,
        );
        assert_eq!(numbers, HashSet::from([4, 7]));
        let rels =
            "<Relationships xmlns='urn:x'><Relationship Id='rId3' Target='a.xml'/></Relationships>";
        assert_eq!(next_relationship_id(rels), "rId4");
    }

    #[test]
    fn a_self_closing_relationship_list_takes_an_element() {
        let rels = r#"<?xml version="1.0"?><Relationships xmlns="urn:x"/>"#;
        let element = relationship_element("rId1", "urn:type", "a.xml");
        assert!(rels_writable(Some(rels)));
        let out = with_relationship_element(rels, &element).expect("a writable list");
        assert_eq!(
            relationship_map(&out).get("rId1").map(String::as_str),
            Some("a.xml")
        );
    }

    fn names(uses: &[NamespaceUse]) -> Vec<&str> {
        uses.iter().map(NamespaceUse::prefix).collect()
    }

    #[test]
    fn with_namespaces_does_not_reuse_a_prefix_another_request_shadows() {
        let xml = r#"<worksheet xmlns:a="urn:xdr"/>"#;
        let (out, prefixes) =
            with_namespaces(xml, "worksheet", &[("xdr", "urn:xdr"), ("a", "urn:a")]);
        assert_eq!(names(&prefixes), ["xdr", "a"]);
        assert_eq!(prefixes[0].declaration(), "");
        assert!(out.contains(r#"xmlns:xdr="urn:xdr""#), "{out}");
        assert!(prefixes[1].declaration().contains(r#"xmlns:a="urn:a""#));
        assert_eq!(out, r#"<worksheet xmlns:a="urn:xdr" xmlns:xdr="urn:xdr"/>"#);
    }

    #[test]
    fn with_namespaces_declares_each_requested_namespace_once() {
        let xml = r#"<worksheet xmlns="urn:m"><sheetData/></worksheet>"#;
        let (out, prefixes) = with_namespaces(
            xml,
            "worksheet",
            &[("a", "urn:a"), ("r", "urn:r"), ("xdr", "urn:xdr")],
        );
        assert_eq!(names(&prefixes), ["a", "r", "xdr"]);
        for (prefix, uri) in [("a", "urn:a"), ("r", "urn:r"), ("xdr", "urn:xdr")] {
            assert!(out.contains(&format!(r#"xmlns:{prefix}="{uri}""#)), "{out}");
        }
        for use_ in &prefixes {
            assert_eq!(use_.declaration(), "");
        }
    }

    #[test]
    fn with_namespace_finds_a_root_spelled_with_another_prefix() {
        let xml = r#"<x:comments xmlns:x="urn:x"><x:comment/></x:comments>"#;
        let (out, prefix) = with_namespace(xml, "w:comments", "w14", "urn:w14");
        assert_eq!(prefix.prefix(), "w14");
        assert_eq!(prefix.declaration(), "");
        assert!(out.contains(r#"xmlns:w14="urn:w14""#), "{out}");
    }

    #[test]
    fn with_namespace_declares_locally_where_the_conventional_prefix_is_taken() {
        let root_bound = format!(
            r#"<worksheet xmlns:r="{}"><row xmlns:r="urn:other"/></worksheet>"#,
            rel_ns()
        );
        let (out, prefix) = with_relationship_namespace(&root_bound, "worksheet");
        assert_eq!(prefix.prefix(), "r");
        assert!(
            prefix
                .declaration()
                .contains(&format!(r#"xmlns:r="{}""#, rel_ns()))
        );
        assert_eq!(out, root_bound);
        let shadowing = r#"<worksheet><row xmlns:r="urn:other"/></worksheet>"#;
        let (out, prefix) = with_relationship_namespace(shadowing, "worksheet");
        assert_eq!(prefix.prefix(), "r");
        assert!(
            prefix
                .declaration()
                .contains(&format!(r#"xmlns:r="{}""#, rel_ns()))
        );
        assert_eq!(out, shadowing);
        let same = format!(
            r#"<worksheet xmlns:r="{0}"><row xmlns:r="{0}"/></worksheet>"#,
            rel_ns()
        );
        let (out, prefix) = with_relationship_namespace(&same, "worksheet");
        assert_eq!(prefix.prefix(), "r");
        assert_eq!(prefix.declaration(), "");
        assert_eq!(out, same);
    }

    #[test]
    fn with_namespace_declares_locally_when_the_conventional_prefix_is_bound_elsewhere() {
        let xml = r#"<worksheet xmlns:r="urn:other"/>"#;
        let (out, prefix) = with_relationship_namespace(xml, "worksheet");
        assert_eq!(prefix.prefix(), "r");
        assert!(
            prefix
                .declaration()
                .contains(&format!(r#"xmlns:r="{}""#, rel_ns()))
        );
        assert_eq!(out, xml);
        let (same, prefix) = with_relationship_namespace(&out, "worksheet");
        assert_eq!(same, out);
        assert_eq!(prefix.prefix(), "r");
        assert!(
            prefix
                .declaration()
                .contains(&format!(r#"xmlns:r="{}""#, rel_ns()))
        );
        let strict = "http://purl.oclc.org/ooxml/officeDocument/relationships";
        let other_spelling = format!(r#"<worksheet xmlns:r="{strict}"/>"#);
        let (out, prefix) = with_relationship_namespace(&other_spelling, "worksheet");
        assert_eq!(prefix.prefix(), "r");
        assert!(
            prefix
                .declaration()
                .contains(&format!(r#"xmlns:r="{}""#, rel_ns()))
        );
        assert_eq!(out, other_spelling);
    }

    #[test]
    fn a_strict_root_takes_strict_spellings_for_transitional_requests() {
        let strict_main = vocabulary().namespaces.uri("spreadsheetml", 1);
        let strict_rel = vocabulary().namespaces.uri("r", 1);
        let strict_drawing = vocabulary().namespaces.uri("a", 1);
        let xml = format!(r#"<worksheet xmlns="{strict_main}"><sheetData/></worksheet>"#);
        let (out, prefixes) =
            with_namespaces(&xml, "worksheet", &[("r", rel_ns()), ("a", drawing_ns())]);
        assert_eq!(names(&prefixes), ["r", "a"]);
        assert!(prefixes.iter().all(|use_| use_.declaration().is_empty()));
        assert!(out.contains(&format!(r#"xmlns:r="{strict_rel}""#)), "{out}");
        assert!(
            out.contains(&format!(r#"xmlns:a="{strict_drawing}""#)),
            "{out}"
        );
        assert!(
            !out.contains(&format!(r#"xmlns:r="{}""#, rel_ns())),
            "{out}"
        );
    }

    #[test]
    fn a_self_closing_content_types_list_takes_an_override() {
        let types = r#"<?xml version="1.0"?><Types xmlns="urn:x"/>"#;
        let out = with_override(types, "word/header1.xml", "urn:header").expect("a list");
        assert!(
            out.contains("<Override PartName=\"/word/header1.xml\""),
            "{out}"
        );
        assert!(out.contains("</Types>"), "{out}");
    }

    #[test]
    fn a_relationship_target_is_replaced_once() {
        // The first occurrence only, and the character before it kept as it was written.
        assert_eq!(
            replace_attribute(
                "<Relationship Id=\"rId1\" Target=\"a.xml\" Target=\"b.xml\"/>",
                "Target",
                "c.xml"
            ),
            "<Relationship Id=\"rId1\" Target=\"c.xml\" Target=\"b.xml\"/>"
        );
        // A non-ASCII word character is not a word character to an ASCII boundary, and the
        // name needs no whitespace before it.
        assert_eq!(
            replace_attribute("<Relationship éTarget=\"a.xml\"/>", "Target", "c.xml"),
            "<Relationship éTarget=\"c.xml\"/>"
        );
        assert_eq!(
            replace_attribute("<Relationship\tTarget=\"a.xml\"/>", "Target", "c.xml"),
            "<Relationship\tTarget=\"c.xml\"/>"
        );
        // A target holding a `>` is still the attribute the rule replaces.
        assert_eq!(
            replace_attribute("<Relationship Target=\"a>b.xml\"/>", "Target", "c.xml"),
            "<Relationship Target=\"c.xml\"/>"
        );
        // An element stating none is left alone rather than given one.
        assert_eq!(
            replace_attribute("<Relationship Id=\"rId1\"/>", "Target", "c.xml"),
            "<Relationship Id=\"rId1\"/>"
        );
        assert_eq!(
            replace_attribute("<Relationship Target='a.xml'/>", "Target", "c.xml"),
            "<Relationship Target='c.xml'/>"
        );
    }
}
