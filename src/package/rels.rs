//! The one reader of an OOXML `.rels` part: the package-relationships namespace's `Relationship`
//! entries, in document order, with both quote styles and entity references resolved.

use std::collections::HashMap;

use quick_xml::events::{BytesStart, Event};

use crate::names::Scopes;
use crate::support::{Ending, attr, events, resolve_part};

/// One OOXML relationship: the `Id`, its `Type` (empty when absent), and the `Target`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Relationship {
    /// The relationship id.
    pub(crate) id: String,
    /// The relationship type URI.
    pub(crate) kind: String,
    /// The target as the part states it, unresolved.
    pub(crate) target: String,
    /// Whether the relationship names an external resource rather than a package part.
    pub(crate) external: bool,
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

impl Declared {
    /// Note what the list lost, naming `part`.
    pub(crate) fn report(&self, notes: &mut Vec<String>, part: &str) {
        crate::support::note_ending(notes, part, self.cut, self.lost_chunk);
    }
}

/// Note what a parsed relationships part lost, or the fault that stopped its walk, naming `part`;
/// answers the part when it was read, `None` when a fault stopped it.
pub(crate) fn reported(
    result: Result<Declared, crate::names::Fault>,
    part: &str,
    notes: &mut Vec<String>,
) -> Option<Declared> {
    match result {
        Ok(declared) => {
            declared.report(notes, part);
            Some(declared)
        }
        Err(fault) => {
            crate::support::note_fault(notes, part, &fault);
            None
        }
    }
}

/// Why a relationships part was not read: a fault of the walk, or the caller's element bound.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum ParseFault {
    /// The walk stopped: the part nests past the depth bound or is not readable XML.
    Scope(crate::names::Fault),
    /// The part holds more elements than the caller's bound.
    TooMany,
}

/// Parse `xml` as a relationships part in the package-relationships namespace.
///
/// # Errors
///
/// The fault that stopped the walk: a declaration that cannot be unescaped, a part nested past the
/// depth bound, or bytes that are not readable XML.
pub(crate) fn parse(xml: &[u8]) -> Result<Declared, crate::names::Fault> {
    let (entries, ending, _too_many, scopes) = walk_within(xml, false, None);
    if let Some(fault) = ending.fault {
        return Err(fault);
    }
    let ending = ending.finish(&scopes);
    Ok(Declared {
        entries,
        cut: ending.cut,
        lost_chunk: ending.lost_chunk,
    })
}

/// Parse `xml` as a relationships part, accepting its elements in any namespace and, when
/// `elements_max` is stated, refusing it when it holds more elements than that.
///
/// # Errors
///
/// A fault that stopped the walk, or [`ParseFault::TooMany`] when the element bound is reached.
pub(crate) fn parse_any(xml: &[u8], elements_max: Option<usize>) -> Result<Declared, ParseFault> {
    let (entries, ending, too_many, scopes) = walk_within(xml, true, elements_max);
    if too_many {
        return Err(ParseFault::TooMany);
    }
    if let Some(fault) = ending.fault {
        return Err(ParseFault::Scope(fault));
    }
    let ending = ending.finish(&scopes);
    Ok(Declared {
        entries,
        cut: ending.cut,
        lost_chunk: ending.lost_chunk,
    })
}

/// Parse `xml` as a relationships part, naming `part` with what a cut, a lost chunk or a fault
/// states: the declared part, or `None` when a fault stopped the walk.
pub(crate) fn read_declared(xml: &[u8], part: &str, notes: &mut Vec<String>) -> Option<Declared> {
    reported(parse(xml), part, notes)
}

/// Walk `xml`, accepting its elements in any namespace when `lenient` is stated, and stopping past
/// `elements_max` elements when one is stated: the declared entries, the walk's ending, whether the
/// bound stopped it, and the scopes the ending folds into its cut.
fn walk_within(
    xml: &[u8],
    lenient: bool,
    elements_max: Option<usize>,
) -> (Option<Vec<Relationship>>, Ending, bool, Scopes) {
    let mut entries = Vec::new();
    let mut document = false;
    let mut elements = 0_usize;
    let mut too_many = false;
    let (ending, scopes) = events(xml, |scopes, event| {
        if let Event::Start(event) | Event::Empty(event) = &event {
            elements += 1;
            if elements_max.is_some_and(|max| elements > max) {
                too_many = true;
                return false;
            }
            let in_namespace =
                lenient || scopes.namespace(event.name().as_ref()) == Some("package-relationships");
            if in_namespace {
                match event.local_name().as_ref() {
                    "Relationships" => document = true,
                    "Relationship" => {
                        if lenient {
                            document = true;
                        }
                        entries.extend(relationship_entry(scopes, event));
                    }
                    _ => {}
                }
            }
        }
        true
    });
    (document.then_some(entries), ending, too_many, scopes)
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
        external: attr(scopes, event, "TargetMode")
            .is_some_and(|mode| mode.eq_ignore_ascii_case("External")),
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
        .find(|rel| !rel.external && matches(&rel.kind))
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
    fn an_external_relationship_does_not_resolve_to_a_package_part() {
        let declared = parse(
            br#"<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships"><Relationship Id="rId1" Type="t" Target="https://example.com/a" TargetMode="External"/><Relationship Id="rId2" Type="t" Target="a.xml"/></Relationships>"#,
        )
        .expect("a whole list");
        let entries = declared.entries.expect("a list");
        assert!(entries[0].external);
        assert!(!entries[1].external);
        assert_eq!(
            target_where(&entries, "", |kind| kind == "t"),
            Some("a.xml".to_owned())
        );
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
            None,
        )
        .expect("well-formed XML");
        assert_eq!(declared.entries.expect("a list").len(), 1);
        let bare = parse_any(br#"<Relationship Id="rId2" Target="b.xml"/>"#, None)
            .expect("well-formed XML");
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
