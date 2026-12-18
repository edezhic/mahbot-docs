//! The one reader of an OOXML `.rels` part: the package-relationships namespace's `Relationship`
//! entries, in document order, with both quote styles and entity references resolved.

use std::collections::HashMap;

use quick_xml::Reader;
use quick_xml::events::{BytesStart, Event};

use crate::names::Scopes;
use crate::support::{attr, fault_text, next_event, resolve_part, xml_cut_short};

/// One OOXML relationship: the `Id`, its `Type` (empty when absent), and the `Target`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Relationship {
    /// The relationship id.
    pub(crate) id: String,
    /// The relationship type URI.
    pub(crate) kind: String,
    /// The target as the part states it, unresolved.
    pub(crate) target: String,
}

/// What a relationships part states.
#[derive(Debug)]
pub(crate) struct Declared {
    /// The entries in document order — a part cut short declares the ones it reached — or `None`
    /// when the part is no relationship list at all.
    pub(crate) entries: Option<Vec<Relationship>>,
    /// Whether the part stops before its end.
    pub(crate) cut: bool,
    /// Whether a chunk is not valid UTF-8 and was skipped.
    pub(crate) lost_chunk: bool,
}

/// Why a relationships part was not read: a fault of the walk, or the caller's element bound.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum ParseFault {
    /// The walk stopped: the part nests past the depth bound or is not readable XML.
    Scope(crate::names::Fault),
    /// The part holds more elements than the caller's bound.
    TooMany,
}

/// Which namespace a relationships part's elements must be in.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum Namespace {
    /// Only the package-relationships namespace.
    Package,
    /// Any namespace, as the writing and rendering readers tolerate.
    Any,
}

/// Parse `xml` as a relationships part in the package-relationships namespace.
///
/// # Errors
///
/// The fault that stopped the walk: a declaration that cannot be unescaped, a part nested past the
/// depth bound, or bytes that are not readable XML.
pub(crate) fn parse(xml: &[u8]) -> Result<Declared, crate::names::Fault> {
    parse_namespace(xml, Namespace::Package)
}

/// Parse `xml` as a relationships part, accepting its elements in any namespace.
///
/// # Errors
///
/// The fault that stopped the walk: a declaration that cannot be unescaped, a part nested past the
/// depth bound, or bytes that are not readable XML.
pub(crate) fn parse_any(xml: &[u8]) -> Result<Declared, crate::names::Fault> {
    parse_namespace(xml, Namespace::Any)
}

/// Parse `xml` without an element bound, keeping only the fault the walk itself can answer.
fn parse_namespace(xml: &[u8], namespace: Namespace) -> Result<Declared, crate::names::Fault> {
    match parse_within(xml, None, namespace) {
        Ok(declared) => Ok(declared),
        Err(ParseFault::Scope(fault)) => Err(fault),
        Err(ParseFault::TooMany) => unreachable!("no element bound was stated"),
    }
}

/// Parse `xml` as a relationships part in the package-relationships namespace, refusing it when it
/// holds more elements than `elements_max` states.
///
/// # Errors
///
/// A fault that stopped the walk, or [`ParseFault::TooMany`] when the element bound is reached.
fn parse_within(
    xml: &[u8],
    elements_max: Option<usize>,
    namespace: Namespace,
) -> Result<Declared, ParseFault> {
    let mut reader = Reader::from_reader(xml);
    let mut buffer = Vec::new();
    let mut entries = Vec::new();
    let mut document = false;
    let mut stopped = false;
    let mut lost_chunk = false;
    let mut elements = 0_usize;
    let mut scopes = Scopes::new();
    loop {
        let event = match next_event(&mut reader, &mut buffer) {
            Ok(Some(event)) => event,
            Ok(None) => {
                lost_chunk = true;
                continue;
            }
            Err(error) if xml_cut_short(&error) => {
                stopped = true;
                break;
            }
            Err(error) => {
                return Err(ParseFault::Scope(crate::names::Fault::Malformed(
                    fault_text(&error),
                )));
            }
        };
        let closes = scopes.note(&event).map_err(ParseFault::Scope)?;
        if matches!(event, Event::Start(_) | Event::Empty(_)) {
            elements += 1;
            if elements_max.is_some_and(|max| elements > max) {
                return Err(ParseFault::TooMany);
            }
        }
        if let Event::Start(event) | Event::Empty(event) = &event {
            let in_namespace = namespace == Namespace::Any
                || scopes.namespace(event.name().as_ref()) == Some("package-relationships");
            if in_namespace {
                match event.local_name().as_ref() {
                    "Relationships" => document = true,
                    "Relationship" => {
                        if namespace == Namespace::Any {
                            document = true;
                        }
                        entries.extend(relationship_entry(&scopes, event));
                    }
                    _ => {}
                }
            }
        }
        if closes {
            scopes.close();
        }
        if matches!(event, Event::Eof) {
            break;
        }
        buffer.clear();
    }
    Ok(Declared {
        entries: document.then_some(entries),
        cut: crate::support::cut_short(stopped, &scopes, lost_chunk),
        lost_chunk,
    })
}

/// Parse `xml` as a relationships part accepting its elements in any namespace, refusing it when it
/// holds more elements than `elements_max` states.
///
/// # Errors
///
/// A fault that stopped the walk, or [`ParseFault::TooMany`] when the element bound is reached.
pub(crate) fn parse_any_within(
    xml: &[u8],
    elements_max: Option<usize>,
) -> Result<Declared, ParseFault> {
    parse_within(xml, elements_max, Namespace::Any)
}

/// One `<Relationship Id Type Target/>` entry, or `None` when it names no id or target.
fn relationship_entry(scopes: &Scopes, event: &BytesStart<'_>) -> Option<Relationship> {
    let (Some(id), Some(target)) = (attr(scopes, event, "Id"), attr(scopes, event, "Target"))
    else {
        return None;
    };
    Some(Relationship {
        id,
        kind: attr(scopes, event, "Type").unwrap_or_default(),
        target,
    })
}

/// Relationship id -> target, last statement winning.
pub(crate) fn targets(rels: &[Relationship]) -> HashMap<String, String> {
    rels.iter()
        .map(|rel| (rel.id.clone(), rel.target.clone()))
        .collect()
}

/// The target of the first relationship whose kind `matches`, resolved against `base`.
pub(crate) fn target_where(
    rels: &[Relationship],
    base: &str,
    matches: impl Fn(&str) -> bool,
) -> Option<String> {
    rels.iter()
        .find(|rel| matches(&rel.kind))
        .map(|rel| resolve_part(base, &rel.target))
}

/// The part the first relationship whose kind `matches` names, resolved against `base`, or
/// `conventional` when none matches.
pub(crate) fn related_part(
    rels: &[Relationship],
    base: &str,
    matches: impl Fn(&str) -> bool,
    conventional: &str,
) -> String {
    target_where(rels, base, matches).unwrap_or_else(|| conventional.to_owned())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn entries_keep_document_order_both_quotes_and_entities() {
        let declared = parse(
            br#"<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships"><Relationship Id='rId1' Target='a&amp;b.xml'/><Relationship Id="rId2" Type="t" Target="c.xml"/></Relationships>"#,
        )
        .expect("a whole list");
        let entries = declared.entries.expect("a list");
        assert_eq!(entries.len(), 2);
        assert_eq!(entries[0].id, "rId1");
        assert_eq!(entries[0].target, "a&b.xml");
        assert_eq!(entries[1].kind, "t");
        assert!(!declared.cut);
    }

    #[test]
    fn a_part_in_another_namespace_declares_no_entry() {
        let declared = parse(
            br#"<Relationships xmlns="urn:other"><Relationship Id="rId1" Target="a.xml"/></Relationships>"#,
        )
        .expect("well-formed XML");
        assert!(declared.entries.is_none());
    }

    #[test]
    fn a_lenient_parse_accepts_elements_in_any_namespace() {
        let declared = parse_any(
            br#"<Relationships xmlns="urn:other"><Relationship Id="rId1" Target="a.xml"/></Relationships>"#,
        )
        .expect("well-formed XML");
        assert_eq!(declared.entries.expect("a list").len(), 1);
        let bare =
            parse_any(br#"<Relationship Id="rId2" Target="b.xml"/>"#).expect("well-formed XML");
        assert_eq!(bare.entries.expect("a list").len(), 1);
    }

    #[test]
    fn a_cut_list_keeps_what_it_reached_and_names_the_cut() {
        let declared = parse(
            br#"<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships"><Relationship Id="rId1" Target="a.xml"/><Relationship Id="rId2""#,
        )
        .expect("a cut is not a fault");
        assert_eq!(declared.entries.expect("a list").len(), 1);
        assert!(declared.cut);
    }
}
