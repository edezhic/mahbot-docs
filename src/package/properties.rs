//! A package's core properties (`docProps/core.xml`): the document's own description, read and
//! written by both halves.
//!
//! The part is a small fixed schema; its names are resolved by namespace URI rather than by the
//! prefix a package happens to bind, so a part spelled with another prefix reads and writes alike.

use std::io;

use quick_xml::events::{BytesDecl, BytesEnd, BytesStart, BytesText, Event};
use quick_xml::name::PrefixDeclaration;
use quick_xml::reader::Reader;
use quick_xml::writer::Writer;

use crate::names::Scopes;
use crate::support::{Step, append_entity, one_line, step};
use crate::vocabulary::{OfficeMetadataField, office_metadata_fields};

const DC_URI: &str = "http://purl.org/dc/elements/1.1/";
const CP_URI: &str = "http://schemas.openxmlformats.org/package/2006/metadata/core-properties";
const DCTERMS_URI: &str = "http://purl.org/dc/terms/";
const DCMITYPE_URI: &str = "http://purl.org/dc/dcmitype/";
const XSI_URI: &str = "http://www.w3.org/2001/XMLSchema-instance";
const REVISION_LOCAL: &str = "revision";
const REVISION_URI: &str = CP_URI;

/// The namespace URI the conventional prefix of `element` means.
fn prefix_uri(prefix: &str) -> &'static str {
    match prefix {
        "dc" => DC_URI,
        "cp" => CP_URI,
        "dcterms" => DCTERMS_URI,
        "dcmitype" => DCMITYPE_URI,
        "xsi" => XSI_URI,
        _ => "",
    }
}

/// The URI and local name an element spelling (`prefix:local`) names.
fn split_element(element: &str) -> (&'static str, &str) {
    element.split_once(':').map_or_else(
        || ("", element),
        |(prefix, local)| (prefix_uri(prefix), local),
    )
}

/// The top-level elements `xml` states: each one's namespace URI, local name and text content, in
/// document order.
fn top_level(xml: &[u8]) -> Vec<(String, String, String)> {
    let mut reader = quick_xml::Reader::from_reader(xml);
    let mut buffer = Vec::new();
    let mut scopes = Scopes::new();
    let mut depth = 0usize;
    let mut current: Option<(String, String, String)> = None;
    let mut entries = Vec::new();
    loop {
        let event = match step(&mut reader, &mut buffer) {
            Step::Event(event) => event,
            Step::LostChunk => continue,
            Step::Cut | Step::Malformed(_) => break,
        };
        if scopes.advance(&event).is_err() {
            break;
        }
        match event {
            quick_xml::events::Event::Eof => break,
            quick_xml::events::Event::Start(start) => {
                depth = depth.saturating_add(1);
                if depth == 2 {
                    let name = start.name().as_ref().to_string();
                    let local = name.rsplit(':').next().unwrap_or(&name).to_owned();
                    let uri = scopes.namespace_uri(&name).unwrap_or("").to_owned();
                    current = Some((uri, local, String::new()));
                }
            }
            quick_xml::events::Event::Text(text) => {
                if depth == 2
                    && let Some((_, _, value)) = current.as_mut()
                {
                    value.push_str(&text.xml10_content());
                }
            }
            quick_xml::events::Event::GeneralRef(reference) => {
                if depth == 2
                    && let Some((_, _, value)) = current.as_mut()
                {
                    append_entity(value, &reference);
                }
            }
            quick_xml::events::Event::End(_) => {
                if depth == 2
                    && let Some((uri, local, value)) = current.take()
                {
                    entries.push((uri, local, one_line(value.trim().to_owned())));
                }
                depth = depth.saturating_sub(1);
            }
            _ => {}
        }
        buffer.clear();
    }
    entries
}

/// The description entries `xml` states, by field key, in the vocabulary's field order.
pub(crate) fn read(xml: &[u8]) -> Vec<(String, String)> {
    let entries = top_level(xml);
    let mut ordered: Vec<(String, String)> = Vec::new();
    for field in office_metadata_fields() {
        let (field_uri, field_local) = split_element(&field.element);
        if let Some((_, _, value)) = entries.iter().find(|(uri, local, value)| {
            uri == field_uri && local == field_local && !value.is_empty()
        }) {
            ordered.push((field.key.clone(), value.clone()));
        }
    }
    ordered
}

/// The revision counter `xml` states as a decimal number, or `None` when it states none or a value
/// that is not a decimal number.
pub(crate) fn revision(xml: &[u8]) -> Option<String> {
    top_level(xml)
        .into_iter()
        .find(|(uri, local, _)| uri == REVISION_URI && local == REVISION_LOCAL)
        .map(|(_, _, value)| value)
        .filter(|value| !value.is_empty() && value.bytes().all(|byte| byte.is_ascii_digit()))
}

/// `digits` (a non-empty decimal number) incremented by one at whatever length it has.
fn increment_decimal(digits: &str) -> String {
    let mut bytes = digits.as_bytes().to_vec();
    let mut carry = true;
    for byte in bytes.iter_mut().rev() {
        if !carry {
            break;
        }
        if *byte == b'9' {
            *byte = b'0';
        } else {
            *byte += 1;
            carry = false;
        }
    }
    if carry {
        bytes.insert(0, b'1');
    }
    String::from_utf8_lossy(&bytes).into_owned()
}

/// `xml` with its revision counter advanced by one: a decimal counter is incremented at whatever
/// length it has, and an absent or non-numeric one becomes 1.
pub(crate) fn advance_revision(xml: &str) -> Option<String> {
    let next = revision(xml.as_bytes())
        .map_or_else(|| "1".to_string(), |digits| increment_decimal(&digits));
    set_revision(xml, &next)
}

/// One top-level child of the root: the namespace URI and local name its name resolves to, the
/// byte span it covers in the part, and the markup a rewrite gives it when it changes or removes
/// it.
struct Child {
    uri: String,
    local: String,
    start: usize,
    end: usize,
    markup: Option<String>,
    removed: bool,
}

/// The root element's spans, the prefixes its own tag binds and its top-level children, as the
/// writer found them.
struct Part {
    open_start: usize,
    open_end: usize,
    close_start: usize,
    root: String,
    self_closing: bool,
    prefixes: Vec<(String, String)>,
    children: Vec<Child>,
}

/// One element a rewrite applies: `value` sets or replaces the element `uri`/`local` (declaring
/// `fallback` when the root binds no prefix for its namespace), `None` removes it.
struct Edit<'a> {
    uri: &'a str,
    local: &'a str,
    fallback: &'a str,
    date: bool,
    value: Option<&'a str>,
}

/// The prefixes a root tag binds: the prefix (empty for the default namespace) and its URI.
fn root_prefixes(start: &BytesStart<'_>) -> Vec<(String, String)> {
    let mut prefixes = Vec::new();
    for attribute in start.attributes().with_checks(false).flatten() {
        let Some(declaration) = attribute.key.as_namespace_binding() else {
            continue;
        };
        let prefix = match declaration {
            PrefixDeclaration::Default => String::new(),
            PrefixDeclaration::Named(prefix) => prefix.to_string(),
        };
        let uri = attribute
            .normalized_value(quick_xml::XmlVersion::Implicit1_0)
            .map(std::borrow::Cow::into_owned)
            .unwrap_or_default();
        prefixes.push((prefix, uri));
    }
    prefixes
}

/// The namespace URI and local name an element name `name` resolves to in `scopes`.
fn resolved_name(name: &str, scopes: &Scopes) -> (String, String) {
    let local = name.rsplit(':').next().unwrap_or(name).to_owned();
    let uri = scopes.namespace_uri(name).unwrap_or("").to_owned();
    (uri, local)
}

/// The root element and its top-level children, read by the shared XML reader, or `None` when
/// the part is not a single root element this writer can follow.
fn parse(xml: &str) -> Option<Part> {
    let mut reader = Reader::from_str(xml);
    let mut scopes = Scopes::new();
    let mut open = None;
    let mut root = String::new();
    let mut self_closing = false;
    let mut prefixes = Vec::new();
    let mut close_start = None;
    let mut children = Vec::new();
    let mut depth = 0usize;
    let mut child: Option<(usize, String, String)> = None;
    let base = if xml.starts_with('\u{feff}') {
        '\u{feff}'.len_utf8()
    } else {
        0
    };
    loop {
        let start = base + usize::try_from(reader.buffer_position()).ok()?;
        let event = reader.read_event().ok()?;
        let end = base + usize::try_from(reader.buffer_position()).ok()?;
        if scopes.advance(&event).is_err() {
            return None;
        }
        match event {
            Event::Eof => break,
            Event::Start(element) => {
                depth = depth.saturating_add(1);
                if depth == 1 {
                    open = Some((start, end));
                    root = element.name().as_ref().to_string();
                    prefixes = root_prefixes(&element);
                } else if depth == 2 {
                    let name = element.name();
                    let (uri, local) = resolved_name(name.as_ref(), &scopes);
                    child = Some((start, uri, local));
                }
            }
            Event::Empty(element) if depth == 0 => {
                open = Some((start, end));
                root = element.name().as_ref().to_string();
                prefixes = root_prefixes(&element);
                self_closing = true;
                close_start = Some(end);
                break;
            }
            Event::Empty(element) if depth == 1 => {
                let name = element.name();
                let (uri, local) = resolved_name(name.as_ref(), &scopes);
                children.push(Child {
                    uri,
                    local,
                    start,
                    end,
                    markup: None,
                    removed: false,
                });
            }
            Event::End(_) => {
                if depth == 1 {
                    close_start = Some(start);
                    break;
                }
                if depth == 2
                    && let Some((start, uri, local)) = child.take()
                {
                    children.push(Child {
                        uri,
                        local,
                        start,
                        end,
                        markup: None,
                        removed: false,
                    });
                }
                depth = depth.saturating_sub(1);
            }
            _ => {}
        }
    }
    let (open_start, open_end) = open?;
    let close_start = close_start?;
    Some(Part {
        open_start,
        open_end,
        close_start,
        root,
        self_closing,
        prefixes,
        children,
    })
}

/// The namespace URI, local name and conventional prefix for `field`.
fn field_element(field: &OfficeMetadataField) -> (&'static str, &str, &str) {
    let (uri, local) = split_element(&field.element);
    let prefix = field
        .element
        .split_once(':')
        .map_or("", |(prefix, _)| prefix);
    (uri, local, prefix)
}

/// The prefix `prefixes` binds to `uri`, or the conventional `fallback` with a declaration added
/// to the root tag when none does.
fn prefix_for(
    prefixes: &mut Vec<(String, String)>,
    uri: &str,
    fallback: &str,
    declared: &mut Vec<(String, String)>,
) -> String {
    if let Some((prefix, _)) = prefixes.iter().find(|(_, bound)| bound == uri) {
        return prefix.clone();
    }
    // A prefix the root binds to another URI cannot be reused.
    let prefix = if prefixes.iter().any(|(bound, _)| bound == fallback) {
        let mut index = prefixes.len();
        loop {
            let candidate = format!("ns{index}");
            if !prefixes.iter().any(|(bound, _)| bound == &candidate) {
                break candidate;
            }
            index += 1;
        }
    } else {
        fallback.to_string()
    };
    prefixes.push((prefix.clone(), uri.to_string()));
    declared.push((prefix.clone(), uri.to_string()));
    prefix
}

/// Write one element for `edit` and `value` through `writer`, recording on `declared` any
/// namespace declaration the root still needs.
fn write_element<W: io::Write>(
    writer: &mut Writer<W>,
    edit: &Edit<'_>,
    value: &str,
    prefixes: &mut Vec<(String, String)>,
    declared: &mut Vec<(String, String)>,
) -> io::Result<()> {
    let prefix = prefix_for(prefixes, edit.uri, edit.fallback, declared);
    let (dcterms, xsi) = if edit.date {
        (
            prefix_for(prefixes, DCTERMS_URI, "dcterms", declared),
            prefix_for(prefixes, XSI_URI, "xsi", declared),
        )
    } else {
        (String::new(), String::new())
    };
    write_named_element(
        writer, &prefix, edit.local, edit.date, value, &dcterms, &xsi,
    )
}

fn write_named_element<W: io::Write>(
    writer: &mut Writer<W>,
    prefix: &str,
    local: &str,
    date: bool,
    value: &str,
    dcterms: &str,
    xsi: &str,
) -> io::Result<()> {
    let name = if prefix.is_empty() {
        local.to_string()
    } else {
        format!("{prefix}:{local}")
    };
    let mut start = BytesStart::new(name.as_str());
    if date {
        // A date states its type the way the family writes it.
        let type_name = if dcterms.is_empty() {
            "W3CDTF".to_string()
        } else {
            format!("{dcterms}:W3CDTF")
        };
        let attribute = if xsi.is_empty() {
            "type".to_string()
        } else {
            format!("{xsi}:type")
        };
        start.push_attribute((attribute.as_str(), type_name.as_str()));
    }
    writer.write_event(Event::Start(start))?;
    if !value.is_empty() {
        writer.write_event(Event::Text(BytesText::new(value)))?;
    }
    writer.write_event(Event::End(BytesEnd::new(name.as_str())))?;
    Ok(())
}

/// One element's markup for `edit` and `value`.
fn element_xml(
    edit: &Edit<'_>,
    value: &str,
    prefixes: &mut Vec<(String, String)>,
    declared: &mut Vec<(String, String)>,
) -> String {
    let mut writer = Writer::new(Vec::new());
    write_element(&mut writer, edit, value, prefixes, declared)
        .expect("writing XML to memory cannot fail");
    String::from_utf8(writer.into_inner()).unwrap_or_default()
}

/// `xml` with each edit applied through the shared XML reader and writer: an element the part
/// already holds is replaced or removed where it stands, an element it does not hold is appended
/// when an edit states one, and every other child, comment and byte is carried through as the
/// part wrote it.
fn rewrite(xml: &str, edits: &[Edit<'_>]) -> Option<String> {
    let Part {
        open_start,
        open_end,
        close_start,
        root,
        self_closing,
        mut prefixes,
        mut children,
    } = parse(xml)?;
    let mut declared = Vec::new();
    for edit in edits {
        let found = children
            .iter()
            .position(|child| !child.removed && child.uri == edit.uri && child.local == edit.local);
        match (found, edit.value) {
            (Some(index), Some(value)) => {
                children[index].markup =
                    Some(element_xml(edit, value, &mut prefixes, &mut declared));
            }
            (Some(index), None) => {
                children[index].removed = true;
            }
            (None, Some(value)) => {
                let markup = element_xml(edit, value, &mut prefixes, &mut declared);
                children.push(Child {
                    uri: edit.uri.to_string(),
                    local: edit.local.to_string(),
                    start: close_start,
                    end: close_start,
                    markup: Some(markup),
                    removed: false,
                });
            }
            (None, None) => {}
        }
    }
    let mut out = String::with_capacity(xml.len());
    out.push_str(&xml[..open_start]);
    if declared.is_empty() && !self_closing {
        out.push_str(&xml[open_start..open_end]);
    } else {
        let mut reader = Reader::from_str(&xml[open_start..open_end]);
        let event = reader.read_event().ok()?;
        let (Event::Start(mut start) | Event::Empty(mut start)) = event else {
            return None;
        };
        for (prefix, uri) in &declared {
            let key = format!("xmlns:{prefix}");
            start.push_attribute((key.as_str(), uri.as_str()));
        }
        let mut writer = Writer::new(Vec::new());
        writer.write_event(Event::Start(start)).ok()?;
        out.push_str(&String::from_utf8(writer.into_inner()).ok()?);
    }
    let mut cursor = open_end;
    for child in &children {
        out.push_str(&xml[cursor..child.start]);
        if !child.removed {
            match &child.markup {
                Some(markup) => out.push_str(markup),
                None => out.push_str(&xml[child.start..child.end]),
            }
        }
        cursor = child.end;
    }
    out.push_str(&xml[cursor..close_start]);
    if self_closing {
        out.push_str("</");
        out.push_str(&root);
        out.push('>');
    }
    out.push_str(&xml[close_start..]);
    Some(out)
}

/// `xml` with each `(field key, value)` applied: `Some` sets or replaces the element, `None`
/// removes it. An element the part does not hold is added when a value states one.
pub(crate) fn update(xml: &str, entries: &[(String, Option<String>)]) -> Option<String> {
    let mut edits = Vec::new();
    for (key, value) in entries {
        let Some(field) = office_metadata_fields()
            .iter()
            .find(|field| field.key == *key)
        else {
            continue;
        };
        let (uri, local, fallback) = field_element(field);
        edits.push(Edit {
            uri,
            local,
            fallback,
            date: field.date,
            value: value.as_deref(),
        });
    }
    rewrite(xml, &edits)
}

/// Set the revision counter to `value`, adding the element when the part states none.
pub(crate) fn set_revision(xml: &str, value: &str) -> Option<String> {
    rewrite(
        xml,
        &[Edit {
            uri: REVISION_URI,
            local: REVISION_LOCAL,
            fallback: "cp",
            date: false,
            value: Some(value),
        }],
    )
}

/// A fresh core-properties part holding `entries` in the vocabulary's field order.
pub(crate) fn build(entries: &[(String, Option<String>)]) -> String {
    let conventional = [
        ("cp", CP_URI),
        ("dc", DC_URI),
        ("dcterms", DCTERMS_URI),
        ("dcmitype", DCMITYPE_URI),
        ("xsi", XSI_URI),
    ];
    let mut fields = Vec::new();
    for field in office_metadata_fields() {
        let Some((_, Some(value))) = entries.iter().find(|(key, _)| *key == field.key) else {
            continue;
        };
        let (uri, _local, fallback) = field_element(field);
        let prefix = conventional
            .iter()
            .find(|(_, bound)| *bound == uri)
            .map_or(fallback, |(prefix, _)| *prefix)
            .to_string();
        let (dcterms, xsi) = if field.date {
            ("dcterms".to_string(), "xsi".to_string())
        } else {
            (String::new(), String::new())
        };
        fields.push((field, value, prefix, dcterms, xsi));
    }
    let mut writer = Writer::new(Vec::new());
    writer
        .write_event(Event::Decl(BytesDecl::new(
            "1.0",
            Some("UTF-8"),
            Some("yes"),
        )))
        .expect("writing XML to memory cannot fail");
    let mut root = BytesStart::new("cp:coreProperties");
    for (prefix, uri) in conventional {
        let key = format!("xmlns:{prefix}");
        root.push_attribute((key.as_str(), uri));
    }
    writer
        .write_event(Event::Start(root))
        .expect("writing XML to memory cannot fail");
    for (field, value, prefix, dcterms, xsi) in fields {
        let (_, local, _) = field_element(field);
        write_named_element(
            &mut writer,
            &prefix,
            local,
            field.date,
            value,
            &dcterms,
            &xsi,
        )
        .expect("writing XML to memory cannot fail");
    }
    writer
        .write_event(Event::End(BytesEnd::new("cp:coreProperties")))
        .expect("writing XML to memory cannot fail");
    String::from_utf8(writer.into_inner()).unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn update_replaces_and_removes_a_field() {
        let xml = build(&[
            ("title".to_string(), Some("Old".to_string())),
            (
                "modified".to_string(),
                Some("2024-01-01T00:00:00Z".to_string()),
            ),
        ]);
        let after = update(
            &xml,
            &[
                ("title".to_string(), Some("New".to_string())),
                ("modified".to_string(), None),
            ],
        )
        .expect("a readable part");
        let entries = read(after.as_bytes());
        assert_eq!(entries, vec![("title".to_string(), "New".to_string())]);
    }

    #[test]
    fn a_namespace_prefixed_part_is_updated_with_its_own_prefixes() {
        let xml = concat!(
            "<ns0:coreProperties ",
            "xmlns:ns0=\"http://schemas.openxmlformats.org/package/2006/metadata/core-properties\" ",
            "xmlns:ns1=\"http://purl.org/dc/elements/1.1/\" ",
            "xmlns:dt=\"http://purl.org/dc/terms/\" ",
            "xmlns:xi=\"http://www.w3.org/2001/XMLSchema-instance\">",
            "<ns1:title>Old</ns1:title>",
            "</ns0:coreProperties>",
        );
        let after = update(
            xml,
            &[
                ("title".to_string(), Some("New".to_string())),
                (
                    "created".to_string(),
                    Some("2024-01-02T03:04:05Z".to_string()),
                ),
            ],
        )
        .expect("a readable part");
        assert_eq!(
            read(after.as_bytes()),
            vec![
                ("title".to_string(), "New".to_string()),
                ("created".to_string(), "2024-01-02T03:04:05Z".to_string()),
            ]
        );
        assert!(after.contains("<ns1:title>New</ns1:title>"), "{after}");
        assert!(
            after.contains("<dt:created xi:type=\"dt:W3CDTF\">2024-01-02T03:04:05Z</dt:created>"),
            "{after}"
        );
        assert!(!after.contains("xmlns:dc="), "{after}");
        let revised = set_revision(&after, "4").expect("a readable part");
        assert_eq!(revision(revised.as_bytes()).as_deref(), Some("4"));
        assert!(
            revised.contains("<ns0:revision>4</ns0:revision>"),
            "{revised}"
        );
        assert!(!revised.contains("xmlns:cp="), "{revised}");
    }

    #[test]
    fn update_keeps_unknown_children_and_comments() {
        let xml = concat!(
            "<cp:coreProperties ",
            "xmlns:cp=\"http://schemas.openxmlformats.org/package/2006/metadata/core-properties\" ",
            "xmlns:dc=\"http://purl.org/dc/elements/1.1/\" ",
            "xmlns:custom=\"urn:custom\">",
            "<!-- keep --><dc:title>Old</dc:title>",
            "<custom:extra>kept</custom:extra>",
            "</cp:coreProperties>",
        );
        let after = update(xml, &[("title".to_string(), Some("New".to_string()))])
            .expect("a readable part");
        assert!(after.contains("<!-- keep -->"), "{after}");
        assert!(
            after.contains("<custom:extra>kept</custom:extra>"),
            "{after}"
        );
        assert_eq!(
            read(after.as_bytes()),
            vec![("title".to_string(), "New".to_string())]
        );
    }

    #[test]
    fn a_self_closing_root_accepts_an_added_child() {
        let xml = concat!(
            "<cp:coreProperties ",
            "xmlns:cp=\"http://schemas.openxmlformats.org/package/2006/metadata/core-properties\" ",
            "xmlns:dc=\"http://purl.org/dc/elements/1.1/\"/>",
        );
        let after = update(xml, &[("title".to_string(), Some("New".to_string()))])
            .expect("a self-closing root is readable");
        assert_eq!(
            read(after.as_bytes()),
            vec![("title".to_string(), "New".to_string())]
        );
        assert!(
            after.contains("<dc:title>New</dc:title></cp:coreProperties>"),
            "{after}"
        );
        assert!(crate::support::xml_well_formed(after.as_bytes()).is_ok());
    }

    #[test]
    fn a_generated_prefix_avoids_one_the_root_already_binds() {
        let xml = concat!(
            "<cp:coreProperties ",
            "xmlns:cp=\"http://schemas.openxmlformats.org/package/2006/metadata/core-properties\" ",
            "xmlns:dc=\"urn:another\" ",
            "xmlns:ns3=\"urn:third\"/>",
        );
        let after = update(xml, &[("title".to_string(), Some("New".to_string()))])
            .expect("a readable part");
        assert_eq!(
            read(after.as_bytes()),
            vec![("title".to_string(), "New".to_string())]
        );
        assert!(after.contains("<ns4:title>New</ns4:title>"), "{after}");
        assert!(
            after.contains("xmlns:ns4=\"http://purl.org/dc/elements/1.1/\""),
            "{after}"
        );
        assert_eq!(after.matches("xmlns:ns3=").count(), 1, "{after}");
        assert!(crate::support::xml_well_formed(after.as_bytes()).is_ok());
    }

    #[test]
    fn a_revision_above_the_machine_integer_advances_without_resetting() {
        let xml = build(&[]);
        let xml = set_revision(&xml, "18446744073709551616").expect("a readable part");
        let after = advance_revision(&xml).expect("a readable part");
        assert_eq!(
            revision(after.as_bytes()).as_deref(),
            Some("18446744073709551617")
        );
    }

    #[test]
    fn an_unreadable_root_is_reported() {
        let xml = "<cp:coreProperties xmlns:cp=\"http://schemas.openxmlformats.org/package/2006/metadata/core-properties\">";
        assert!(update(xml, &[("title".to_string(), Some("New".to_string()))]).is_none());
        assert!(set_revision(xml, "1").is_none());
        assert!(advance_revision(xml).is_none());
    }

    #[test]
    fn a_cut_part_still_delivers_the_entries_it_reached() {
        let xml = concat!(
            "<cp:coreProperties ",
            "xmlns:cp=\"http://schemas.openxmlformats.org/package/2006/metadata/core-properties\" ",
            "xmlns:dc=\"http://purl.org/dc/elements/1.1/\">",
            "<dc:title>Reached</dc:title>",
            "<dc:subject",
        );
        assert_eq!(
            read(xml.as_bytes()),
            vec![("title".to_string(), "Reached".to_string())]
        );
    }
}
