//! Shared part resolution and page naming for a drawing frame's non-picture content.

use std::collections::BTreeMap;

use crate::unshown::UnshownKind;
use crate::vocabulary::vocabulary;

use super::page::Page;
use super::xml::Node;

/// The part a frame's relationship id resolves to in its own relationship list.
pub(crate) fn resolved<'a>(
    rels: &'a BTreeMap<String, String>,
    id: Option<&str>,
) -> Option<&'a str> {
    id.and_then(|id| rels.get(id)).map(String::as_str)
}

/// The ink part a frame's own markup names, resolved through its relationships.
pub(crate) fn ink_part(node: &Node, rels: &BTreeMap<String, String>) -> Option<String> {
    super::frame::ink_element(node)
        .and_then(|ink| ink.attribute("r:embed").or_else(|| ink.attribute("r:id")))
        .and_then(|id| rels.get(id))
        .cloned()
}

/// Name an embedded object on the page: by the kind the document states, or as an embedded object
/// where it states none. A preview the engine could not decode is named too. The object part is
/// named once per page.
pub(crate) fn name_object(
    page: &mut Page,
    part: Option<&str>,
    kind: Option<&str>,
    preview_undecodable: bool,
) {
    let marks = &vocabulary().marks;
    if preview_undecodable {
        page.note(marks.get("render_object_preview_undecodable").to_string());
    }
    match kind.map(str::trim).filter(|kind| !kind.is_empty()) {
        Some(kind) => {
            let kind = crate::support::sentence_value(kind.to_string());
            page.note(marks.format("render_object_kind", &[("kind", &kind)]));
        }
        None => page.note(marks.get("render_object_plain").to_string()),
    }
    if let Some(part) = part {
        page.add_part_unshown(UnshownKind::Object, part);
    } else {
        page.add_unshown(UnshownKind::Object, 1);
    }
}
