//! A document's own description: the `metadata` value every Office create, edit and fill accepts.
//!
//! The fields are the vocabulary's `office_metadata_fields`; a field the vocabulary does not name
//! is refused, `creator` and `producer` are refused, a value that is not text is refused, a date
//! must be in the format's own form and is written verbatim, and an empty value removes the entry.
//! A created document states only what the caller stated: the engine invents no title or author,
//! and the producing application is stated as the producer. An edit that changes a document
//! advances the modified date, keeps the created one, and advances the revision counter with the
//! modified date; a stated description adds the part where it is absent, and an edit that states
//! none adds nothing.

use serde_json::Value;

use super::Editor;
use super::opc;
use crate::operation::Failure;
use crate::package::family::{
    CONTENT_TYPES, CORE_PART, CORE_PROPERTIES_CONTENT_TYPE, CORE_PROPERTIES_REL_TYPE, ROOT_RELS,
};
use crate::package::properties;
use crate::vocabulary::{
    office_date_format, office_metadata_fields, office_metadata_refused, vocabulary,
};

/// One validated description statement: field key to text, in the request's order; an empty text
/// removes the entry.
pub(crate) type Entries = Vec<(String, String)>;

/// The description a request states, validated, or `None` when it states none.
///
/// A `null` value counts as not stated on both paths.
pub(crate) fn parse(metadata: Option<&Value>) -> Result<Option<Entries>, Failure> {
    let marks = &vocabulary().marks;
    let max = vocabulary().engine.description_chars_max;
    let form = office_date_format();
    match metadata {
        None | Some(Value::Null) => Ok(None),
        Some(Value::Object(entries)) => {
            let mut allowed: Vec<&str> = office_metadata_fields()
                .iter()
                .map(|field| field.key.as_str())
                .collect();
            allowed.extend(office_metadata_refused().iter().map(String::as_str));
            super::refuse_unknown_properties(entries, &allowed, "the metadata")?;
            let mut stated = Vec::new();
            for (key, value) in entries {
                if value.is_null() {
                    continue;
                }
                if office_metadata_refused()
                    .iter()
                    .any(|refused| refused == key)
                {
                    return Err(Failure::usage(
                        marks.format("office_metadata_refused", &[("key", key)]),
                    ));
                }
                let field = office_metadata_fields()
                    .iter()
                    .find(|field| field.key == *key)
                    .ok_or_else(Failure::engine)?;
                let Some(text) = value.as_str() else {
                    return Err(Failure::usage(
                        marks.format("office_metadata_text", &[("key", key)]),
                    ));
                };
                if text.chars().count() > max {
                    return Err(Failure::usage(marks.format(
                        "office_metadata_too_long",
                        &[("key", key), ("max", &max.to_string())],
                    )));
                }
                if field.date && !text.is_empty() && !valid_date(text) {
                    return Err(Failure::usage(marks.format(
                        "office_metadata_date",
                        &[("key", key), ("form", form), ("value", text)],
                    )));
                }
                stated.push((field.key.clone(), text.to_string()));
            }
            Ok(Some(stated))
        }
        Some(other) => Err(Failure::usage(marks.format(
            "office_metadata_shape",
            &[("value", &super::stringified(Some(other)))],
        ))),
    }
}

/// Whether `text` is a date in the form an Office document's core properties state:
/// `YYYY-MM-DDTHH:MM:SS`, optionally a fraction, then `Z` or a `±HH:MM` offset.
pub(crate) fn valid_date(text: &str) -> bool {
    let bytes = text.as_bytes();
    let digits = |at: usize, count: usize| {
        bytes
            .get(at..at.saturating_add(count))
            .is_some_and(|slice| slice.iter().all(u8::is_ascii_digit))
    };
    if bytes.len() < 20
        || !digits(0, 4)
        || bytes[4] != b'-'
        || !digits(5, 2)
        || bytes[7] != b'-'
        || !digits(8, 2)
        || bytes[10] != b'T'
        || !digits(11, 2)
        || bytes[13] != b':'
        || !digits(14, 2)
        || bytes[16] != b':'
        || !digits(17, 2)
    {
        return false;
    }
    let number = |at: usize, count: usize| {
        text.get(at..at.saturating_add(count))
            .and_then(|slice| slice.parse::<u32>().ok())
    };
    let (Some(month), Some(day), Some(hour), Some(minute), Some(second)) = (
        number(5, 2),
        number(8, 2),
        number(11, 2),
        number(14, 2),
        number(17, 2),
    ) else {
        return false;
    };
    if !(1..=12).contains(&month)
        || !(1..=31).contains(&day)
        || hour > 23
        || minute > 59
        || second > 59
    {
        return false;
    }
    let mut at = 19usize;
    if bytes.get(at) == Some(&b'.') {
        at += 1;
        let start = at;
        while bytes.get(at).is_some_and(u8::is_ascii_digit) {
            at += 1;
        }
        if at == start {
            return false;
        }
    }
    match bytes.get(at) {
        Some(b'Z') => at + 1 == bytes.len(),
        Some(b'+' | b'-') => {
            bytes.len() == at + 6
                && digits(at + 1, 2)
                && bytes[at + 3] == b':'
                && digits(at + 4, 2)
                && number(at + 1, 2).is_some_and(|hours| hours <= 23)
                && number(at + 4, 2).is_some_and(|minutes| minutes <= 59)
        }
        _ => false,
    }
}

/// The description's stated entries as changes: an empty text removes the entry.
fn changes(entries: &[(String, String)]) -> Vec<(String, Option<String>)> {
    entries
        .iter()
        .map(|(key, text)| (key.clone(), (!text.is_empty()).then(|| text.clone())))
        .collect()
}

/// Apply a caller's description to a fresh package's core part, which states the engine's own
/// revision and moments unless the caller overrides or clears them. The family's own date spelling
/// is kept: an entry the caller does not state stays as the family's writer wrote it.
///
/// # Errors
///
/// The description is refused, or the package carries no content-types part to declare a core
/// part in.
pub(crate) fn apply_create(
    parts: &mut Vec<(String, Vec<u8>)>,
    metadata: Option<&Value>,
) -> Result<(), Failure> {
    let stated = parse(metadata)?.unwrap_or_default();
    let changes = changes(&stated);
    if let Some((_, bytes)) = parts.iter_mut().find(|(name, _)| name == CORE_PART) {
        if !changes.is_empty() {
            let before = String::from_utf8_lossy(bytes).into_owned();
            *bytes = properties::update(&before, &changes)
                .ok_or_else(|| super::package::unreadable_failure(CORE_PART))?
                .into_bytes();
        }
    } else {
        let mut xml = properties::build(&changes);
        xml = properties::set_revision(&xml, "1")
            .ok_or_else(|| super::package::unreadable_failure(CORE_PART))?;
        parts.push((CORE_PART.to_string(), xml.into_bytes()));
        declare_core_part(parts, CORE_PART)?;
    }
    Ok(())
}

/// The core-properties part `rels` names, resolved the way the reading resolves it, or
/// `CORE_PART` when no root relationship names one.
fn core_part_from_rels(rels: Option<&str>) -> String {
    let Some(rels) = rels else {
        return CORE_PART.to_string();
    };
    let entries = opc::relationships(rels);
    crate::package::rels::related_part(
        &entries,
        "",
        |kind| kind.ends_with("/metadata/core-properties"),
        CORE_PART,
    )
}

/// The core-properties part a parts list's root relationships name.
fn core_part_in_parts(parts: &[(String, Vec<u8>)]) -> String {
    let rels = parts
        .iter()
        .find(|(name, _)| name == ROOT_RELS)
        .map(|(_, bytes)| String::from_utf8_lossy(bytes).into_owned());
    core_part_from_rels(rels.as_deref())
}

/// The core-properties part the edited package's root relationships name.
fn core_part_in_editor(editor: &mut Editor) -> Result<String, Failure> {
    let rels = editor.scan(ROOT_RELS)?;
    Ok(core_part_from_rels(rels.as_deref()))
}

/// Declare the core-properties part `part` in the content types when they declare none for it.
fn ensure_core_override(editor: &mut Editor, part: &str) -> Result<(), Failure> {
    if !editor.holds(CONTENT_TYPES) {
        return Ok(());
    }
    editor.part_edit(CONTENT_TYPES, |types| {
        opc::with_override(types, part, CORE_PROPERTIES_CONTENT_TYPE)
    })
}

/// Apply a caller's description to an edited package, advancing the modified date and the revision
/// counter when the call changed the document or the description.
///
/// # Errors
///
/// The description is refused, the core part cannot be read or written, or a part the new core part
/// needs cannot be declared.
pub(crate) fn apply_edit(editor: &mut Editor, metadata: Option<&Value>) -> Result<(), Failure> {
    let stated = parse(metadata)?;
    let core_part = core_part_in_editor(editor)?;
    let modified = office_metadata_fields()
        .iter()
        .find(|field| field.element.ends_with(":modified"))
        .expect("the vocabulary states the modified metadata field")
        .key
        .as_str();
    if !editor.holds(&core_part) {
        let Some(entries) = stated else {
            return Ok(());
        };
        if !entries.iter().any(|(_, text)| !text.is_empty()) {
            return Ok(());
        }
        let changes = changes(&entries);
        let mut xml = properties::build(&changes);
        if changes
            .iter()
            .any(|(key, value)| key == modified && value.is_some())
        {
            xml = properties::set_revision(&xml, "1")
                .ok_or_else(|| super::package::unreadable_failure(&core_part))?;
        }
        editor.add(&core_part, xml)?;
        ensure_core_override(editor, &core_part)?;
        add_root_relationship(editor, &core_part)?;
        return Ok(());
    }
    let Some(before) = editor.read(&core_part)? else {
        return Ok(());
    };
    let changes = changes(&stated.unwrap_or_default());
    let stated_modified = changes.iter().any(|(key, _)| key == modified);
    let mut after = if changes.is_empty() {
        before.clone()
    } else {
        properties::update(&before, &changes)
            .ok_or_else(|| super::package::unreadable_failure(&core_part))?
    };
    if after == before && !editor.changed {
        return Ok(());
    }
    ensure_core_override(editor, &core_part)?;
    if !stated_modified {
        after = properties::update(
            &after,
            &[(
                modified.to_string(),
                Some(crate::writing::date::now_w3cdtf_millis()),
            )],
        )
        .ok_or_else(|| super::package::unreadable_failure(&core_part))?;
    }
    let modified_present = properties::read(after.as_bytes())
        .iter()
        .any(|(key, _)| key == modified);
    if modified_present {
        after = properties::advance_revision(&after)
            .ok_or_else(|| super::package::unreadable_failure(&core_part))?;
    }
    editor.rewrite(&core_part, &before, &after);
    Ok(())
}

/// Apply a caller's description to a filled package, overriding template placeholders for the same
/// field and noting which fields came from the template and which from the request.
///
/// # Errors
///
/// The description is refused, or a part the new core part needs cannot be declared.
pub(crate) fn apply_fill(
    parts: &mut Vec<(String, Vec<u8>)>,
    metadata: Option<&Value>,
    notes: &mut Vec<String>,
) -> Result<(), Failure> {
    let Some(stated) = parse(metadata)? else {
        return Ok(());
    };
    let core_part = core_part_in_parts(parts);
    let template_xml = parts
        .iter()
        .find(|(name, _)| name == &core_part)
        .map(|(_, bytes)| bytes.clone());
    let template_fields: Vec<String> = template_xml
        .as_deref()
        .map(|xml| {
            properties::read(xml)
                .into_iter()
                .map(|(key, _)| key)
                .collect()
        })
        .unwrap_or_default();
    let changes = changes(&stated);
    let request_fields: Vec<String> = stated
        .iter()
        .filter(|(key, value)| !value.is_empty() || template_fields.contains(key))
        .map(|(key, _)| key.clone())
        .collect();
    let from_template: Vec<String> = office_metadata_fields()
        .iter()
        .map(|field| field.key.clone())
        .filter(|key| template_fields.contains(key) && !stated.iter().any(|(held, _)| held == key))
        .collect();
    let marks = &vocabulary().marks;
    if !from_template.is_empty() {
        notes.push(marks.format(
            "note_fill_description_template",
            &[("fields", &from_template.join(", "))],
        ));
    }
    if !request_fields.is_empty() {
        notes.push(marks.format(
            "note_fill_description_request",
            &[("fields", &request_fields.join(", "))],
        ));
    }
    let xml = if let Some(bytes) = &template_xml {
        let before = String::from_utf8_lossy(bytes).into_owned();
        properties::update(&before, &changes)
            .ok_or_else(|| super::package::unreadable_failure(&core_part))?
    } else {
        if !changes.iter().any(|(_, value)| value.is_some()) {
            return Ok(());
        }
        properties::build(&changes)
    };
    set_part(parts, &core_part, xml.into_bytes());
    declare_core_part(parts, &core_part)?;
    Ok(())
}

/// Put `bytes` as `part`, replacing the part in place or appending it.
fn set_part(parts: &mut Vec<(String, Vec<u8>)>, part: &str, bytes: Vec<u8>) {
    match parts.iter_mut().find(|(name, _)| name == part) {
        Some((_, held)) => *held = bytes,
        None => parts.push((part.to_string(), bytes)),
    }
}

/// A fresh root relationship list naming the core-properties part `part`.
fn fresh_root_rels(part: &str) -> String {
    let element = opc::relationship_element("rId1", CORE_PROPERTIES_REL_TYPE, part);
    opc::fresh_rels(&element)
}

/// Declare the core part in the content types and the root relationships of a parts list.
fn declare_core_part(parts: &mut Vec<(String, Vec<u8>)>, part: &str) -> Result<(), Failure> {
    if let Some((_, bytes)) = parts.iter_mut().find(|(name, _)| name == CONTENT_TYPES) {
        let text = String::from_utf8_lossy(bytes).into_owned();
        *bytes = opc::with_override(&text, part, CORE_PROPERTIES_CONTENT_TYPE)?.into_bytes();
    }
    let rels = parts
        .iter()
        .find(|(name, _)| name == ROOT_RELS)
        .map(|(_, bytes)| String::from_utf8_lossy(bytes).into_owned());
    let written = match rels {
        Some(text) => with_core_relationship(&text, part)?,
        None => fresh_root_rels(part),
    };
    set_part(parts, ROOT_RELS, written.into_bytes());
    Ok(())
}

/// Add the core-properties relationship to the edited package's root relationships when it names
/// none.
fn add_root_relationship(editor: &mut Editor, part: &str) -> Result<(), Failure> {
    if editor.holds(ROOT_RELS) {
        editor.part_edit(ROOT_RELS, |rels| with_core_relationship(rels, part))?;
    } else {
        editor.add(ROOT_RELS, fresh_root_rels(part))?;
    }
    Ok(())
}

/// `rels` with a relationship to the core-properties part `target` added when it names none.
fn with_core_relationship(rels: &str, target: &str) -> Result<String, Failure> {
    if opc::relationships(rels)
        .iter()
        .any(|rel| rel.kind.ends_with("/metadata/core-properties"))
    {
        return Ok(rels.to_string());
    }
    let element = opc::relationship_element(
        &opc::next_relationship_id(rels),
        CORE_PROPERTIES_REL_TYPE,
        target,
    );
    opc::with_relationship_element(rels, &element).ok_or_else(|| {
        Failure::usage(
            vocabulary()
                .marks
                .get("edit_relationships_unreadable")
                .to_string(),
        )
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::operation::{Destination, Request, execute};
    use crate::package::properties;
    use serde_json::{Map, Value, json};

    #[expect(
        clippy::needless_pass_by_value,
        reason = "a test helper is called with a fresh request value"
    )]
    fn request(operation: &str, values: Value, out: &std::path::Path, base: &str) -> Request {
        Request {
            operation: operation.to_string(),
            values: values.as_object().cloned().unwrap_or_else(Map::new),
            destination: Destination {
                directory: out.to_path_buf(),
                base_name: base.to_string(),
            },
        }
    }

    fn core_of(path: &std::path::Path) -> Vec<(String, String)> {
        let text = crate::test_support::part(path, "docProps/core.xml");
        properties::read(text.as_bytes())
    }

    fn value<'a>(entries: &'a [(String, String)], key: &str) -> Option<&'a str> {
        entries
            .iter()
            .find(|(held, _)| held == key)
            .map(|(_, value)| value.as_str())
    }

    #[test]
    fn a_created_document_states_only_what_the_caller_stated() {
        let directory = crate::testing::scratch();
        let out = directory.path();
        for (format, content) in [
            (
                "docx",
                json!({ "format": "docx", "content": [{ "type": "paragraph", "text": "Body" }] }),
            ),
            (
                "xlsx",
                json!({ "format": "xlsx", "sheets": [{ "name": "S", "rows": [[1]] }] }),
            ),
            (
                "pptx",
                json!({ "format": "pptx", "content": [{ "type": "paragraph", "text": "Body" }] }),
            ),
        ] {
            let outcome = execute(&request("create", content, out, format));
            assert!(outcome.failure.is_none(), "{format}: {:?}", outcome.failure);
            let path = out.join(format!("{format}.{format}"));
            let entries = core_of(&path);
            for invented in ["title", "author", "last_modified_by"] {
                assert_eq!(value(&entries, invented), None, "{format}: {invented}");
            }
            let app = crate::test_support::part(&path, "docProps/app.xml");
            assert!(
                app.contains("<Application>mahbot</Application>"),
                "{format}: the producer is stated: {app}"
            );
        }
        let outcome = execute(&request(
            "create",
            json!({
                "format": "docx",
                "content": [{ "type": "paragraph", "text": "Body" }],
                "metadata": {
                    "title": "Stated",
                    "author": "Anna",
                    "keywords": "one, two",
                    "category": "Report",
                    "comment": "A note",
                    "last_modified_by": "Ivan",
                    "created": "2024-01-02T03:04:05Z",
                    "modified": "2024-01-03T04:05:06Z",
                },
            }),
            out,
            "described",
        ));
        assert!(outcome.failure.is_none(), "{:?}", outcome.failure);
        let entries = core_of(&out.join("described.docx"));
        assert_eq!(value(&entries, "title"), Some("Stated"));
        assert_eq!(value(&entries, "author"), Some("Anna"));
        assert_eq!(value(&entries, "keywords"), Some("one, two"));
        assert_eq!(value(&entries, "category"), Some("Report"));
        assert_eq!(value(&entries, "comment"), Some("A note"));
        assert_eq!(value(&entries, "last_modified_by"), Some("Ivan"));
        assert_eq!(value(&entries, "created"), Some("2024-01-02T03:04:05Z"));
        assert_eq!(value(&entries, "modified"), Some("2024-01-03T04:05:06Z"));
    }

    #[test]
    fn a_description_added_to_a_package_without_a_core_part_declares_it() {
        let mut parts = vec![
            (
                "[Content_Types].xml".to_string(),
                br#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?><Types xmlns="http://schemas.openxmlformats.org/package/2006/content-types"><Default Extension="rels" ContentType="application/vnd.openxmlformats-package.relationships+xml"/><Default Extension="xml" ContentType="application/xml"/></Types>"#.to_vec(),
            ),
            (
                "_rels/.rels".to_string(),
                br#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?><Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships"><Relationship Id="rId1" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/officeDocument" Target="word/document.xml"/></Relationships>"#.to_vec(),
            ),
        ];
        apply_create(&mut parts, Some(&json!({ "title": "Stated" }))).expect("a described package");
        let core = &parts
            .iter()
            .find(|(name, _)| name == CORE_PART)
            .expect("the core part")
            .1;
        let entries = properties::read(core);
        assert_eq!(value(&entries, "title"), Some("Stated"));
        assert_eq!(properties::revision(core).as_deref(), Some("1"));
        let types = String::from_utf8_lossy(
            &parts
                .iter()
                .find(|(name, _)| name == CONTENT_TYPES)
                .expect("the content types")
                .1,
        );
        assert!(
            types.contains(&format!(
                "PartName=\"/{CORE_PART}\" ContentType=\"{CORE_PROPERTIES_CONTENT_TYPE}\""
            )),
            "{types}"
        );
        let rels = String::from_utf8_lossy(
            &parts
                .iter()
                .find(|(name, _)| name == ROOT_RELS)
                .expect("the root relationships")
                .1,
        );
        assert!(
            rels.contains(&format!(
                "Type=\"{CORE_PROPERTIES_REL_TYPE}\" Target=\"{CORE_PART}\""
            )),
            "{rels}"
        );
    }

    #[test]
    fn a_description_date_is_written_verbatim_and_another_spelling_is_refused() {
        let directory = crate::testing::scratch();
        let out = directory.path();
        for bad in [
            "2024-01-02",
            "D:20240102030405Z",
            "02/01/2024",
            "2024-13-02T03:04:05Z",
        ] {
            let outcome = execute(&request(
                "create",
                json!({
                    "format": "docx",
                    "content": [{ "type": "paragraph", "text": "Body" }],
                    "metadata": { "created": bad },
                }),
                out,
                "bad",
            ));
            let failure = outcome.failure.expect("a refused date");
            assert!(failure.is_usage(), "{bad}: {failure:?}");
            assert!(
                failure.reason.contains("must be a date"),
                "{bad}: {failure:?}"
            );
        }
        let outcome = execute(&request(
            "create",
            json!({
                "format": "docx",
                "content": [{ "type": "paragraph", "text": "Body" }],
                "metadata": { "created": "2024-01-02T03:04:05.123+02:00" },
            }),
            out,
            "verbatim",
        ));
        assert!(outcome.failure.is_none(), "{:?}", outcome.failure);
        let entries = core_of(&out.join("verbatim.docx"));
        assert_eq!(
            value(&entries, "created"),
            Some("2024-01-02T03:04:05.123+02:00")
        );
    }

    #[test]
    fn an_edit_advances_the_modified_date_and_the_revision_counter_and_keeps_the_created_one() {
        let directory = crate::testing::scratch();
        let out = directory.path();
        let created = execute(&request(
            "create",
            json!({
                "format": "docx",
                "content": [{ "type": "paragraph", "text": "Body" }],
                "metadata": {
                    "title": "Kept",
                    "created": "2024-01-02T03:04:05Z",
                    "modified": "2024-01-03T04:05:06Z",
                },
            }),
            out,
            "source",
        ));
        assert!(created.failure.is_none(), "{:?}", created.failure);
        let source = out.join("source.docx");
        let edited = execute(&request(
            "docx_edit",
            json!({
                "input": source.to_string_lossy(),
                "edits": [{ "op": "replace_text", "find": "Body", "replace": "Changed" }],
            }),
            out,
            "edited",
        ));
        assert!(edited.failure.is_none(), "{:?}", edited.failure);
        let entries = core_of(&out.join("edited.docx"));
        assert_eq!(value(&entries, "created"), Some("2024-01-02T03:04:05Z"));
        assert_eq!(value(&entries, "title"), Some("Kept"));
        let modified = value(&entries, "modified").expect("a modified date");
        assert_ne!(modified, "2024-01-03T04:05:06Z");
        assert!(valid_date(modified), "{modified}");
        let core = crate::test_support::part(&out.join("edited.docx"), "docProps/core.xml");
        assert_eq!(properties::revision(core.as_bytes()).as_deref(), Some("2"));
        // A stated description wins over the existing entry and an empty value removes it.
        let restated = execute(&request(
            "docx_edit",
            json!({
                "input": out.join("edited.docx").to_string_lossy(),
                "edits": [],
                "metadata": { "title": "", "category": "New", "modified": "2025-02-03T04:05:06Z" },
            }),
            out,
            "restated",
        ));
        assert!(restated.failure.is_none(), "{:?}", restated.failure);
        let entries = core_of(&out.join("restated.docx"));
        assert_eq!(value(&entries, "title"), None);
        assert_eq!(value(&entries, "category"), Some("New"));
        assert_eq!(value(&entries, "modified"), Some("2025-02-03T04:05:06Z"));
        let core = crate::test_support::part(&out.join("restated.docx"), "docProps/core.xml");
        assert_eq!(properties::revision(core.as_bytes()).as_deref(), Some("3"));
    }

    #[test]
    fn a_stated_description_adds_the_part_where_it_is_absent_and_an_edit_states_none_adds_nothing()
    {
        // A package without docProps/core.xml: built from the crate's fixture with the part removed.
        let directory = crate::testing::scratch();
        let out = directory.path();
        let bytes = crate::test_support::build::docx_basic();
        let source = out.join("bare.docx");
        std::fs::write(&source, strip_part(&bytes, "docProps/core.xml")).expect("a fixture");
        let edited = execute(&request(
            "docx_edit",
            json!({
                "input": source.to_string_lossy(),
                "edits": [{ "op": "replace_text", "find": "Alpha", "replace": "Beta" }],
            }),
            out,
            "no_description",
        ));
        assert!(edited.failure.is_none(), "{:?}", edited.failure);
        assert!(
            crate::test_support::try_part(&out.join("no_description.docx"), "docProps/core.xml")
                .is_none()
        );
        let added = execute(&request(
            "docx_edit",
            json!({
                "input": source.to_string_lossy(),
                "edits": [],
                "metadata": { "title": "Added" },
            }),
            out,
            "added",
        ));
        assert!(added.failure.is_none(), "{:?}", added.failure);
        let entries = core_of(&out.join("added.docx"));
        assert_eq!(value(&entries, "title"), Some("Added"));
        assert_eq!(value(&entries, "created"), None);
        assert_eq!(value(&entries, "modified"), None);
    }

    /// A package's bytes rebuilt with `transform` applied to every entry: `None` drops the entry.
    fn rebuild<F>(bytes: &[u8], mut transform: F) -> Vec<u8>
    where
        F: FnMut(&str, Vec<u8>) -> Option<(String, Vec<u8>)>,
    {
        let mut archive =
            zip::ZipArchive::new(std::io::Cursor::new(bytes)).expect("a readable package");
        let mut writer = zip::ZipWriter::new(std::io::Cursor::new(Vec::new()));
        let options = zip::write::SimpleFileOptions::default()
            .compression_method(zip::CompressionMethod::Deflated);
        for index in 0..archive.len() {
            let mut entry = archive.by_index(index).expect("an entry");
            let name = entry.name().expect("an entry name").to_string();
            if entry.is_dir() {
                continue;
            }
            let mut content = Vec::new();
            std::io::Read::read_to_end(&mut entry, &mut content).expect("the entry");
            if let Some((name, content)) = transform(&name, content) {
                writer.start_file(name, options).expect("a part");
                std::io::Write::write_all(&mut writer, &content).expect("the bytes");
            }
        }
        writer.finish().expect("the archive").into_inner()
    }

    /// A package's bytes with `part` removed from the archive.
    fn strip_part(bytes: &[u8], part: &str) -> Vec<u8> {
        rebuild(bytes, |name, content| {
            (name != part).then(|| (name.to_string(), content))
        })
    }

    /// A package's bytes with the core part moved to `part`, along with its content-type
    /// override and root relationship.
    fn move_core_part(bytes: &[u8], part: &str) -> Vec<u8> {
        rebuild(bytes, |name, content| {
            let (name, content) = match name {
                "docProps/core.xml" => (part.to_string(), content),
                "[Content_Types].xml" => {
                    let text = String::from_utf8_lossy(&content).into_owned();
                    let moved = text.replace(
                        "PartName=\"/docProps/core.xml\"",
                        &format!("PartName=\"/{part}\""),
                    );
                    (name.to_string(), moved.into_bytes())
                }
                "_rels/.rels" => {
                    let text = String::from_utf8_lossy(&content).into_owned();
                    let moved = if text.contains("Target=\"docProps/core.xml\"") {
                        text.replace(
                            "Target=\"docProps/core.xml\"",
                            &format!("Target=\"{part}\""),
                        )
                    } else {
                        let relationship = format!(
                            "<Relationship Id=\"rId99\" Type=\"http://schemas.openxmlformats.org/package/2006/relationships/metadata/core-properties\" Target=\"{part}\"/>"
                        );
                        let close = text.find("</Relationships>").expect("a relationship close");
                        format!("{}{relationship}{}", &text[..close], &text[close..])
                    };
                    (name.to_string(), moved.into_bytes())
                }
                _ => (name.to_string(), content),
            };
            Some((name, content))
        })
    }

    /// A package's bytes with `part` replaced by `content`.
    fn with_part(bytes: &[u8], part: &str, content: &str) -> Vec<u8> {
        rebuild(bytes, |name, held| {
            Some((
                name.to_string(),
                if name == part {
                    content.as_bytes().to_vec()
                } else {
                    held
                },
            ))
        })
    }

    /// A package's bytes with the core part's content-type override removed.
    fn without_core_override(bytes: &[u8]) -> Vec<u8> {
        rebuild(bytes, |name, content| {
            if name == "[Content_Types].xml" {
                let text = String::from_utf8_lossy(&content).into_owned();
                let stripped = crate::writing::opc::without_override(&text, "docProps/core.xml");
                Some((name.to_string(), stripped.into_bytes()))
            } else {
                Some((name.to_string(), content))
            }
        })
    }

    #[test]
    fn an_edit_updates_the_core_part_the_root_relationship_names() {
        let directory = crate::testing::scratch();
        let out = directory.path();
        let created = execute(&request(
            "create",
            json!({
                "format": "docx",
                "content": [{ "type": "paragraph", "text": "Body" }],
                "metadata": {
                    "title": "Before",
                    "created": "2024-01-02T03:04:05Z",
                    "modified": "2024-01-03T04:05:06Z",
                },
            }),
            out,
            "source",
        ));
        assert!(created.failure.is_none(), "{:?}", created.failure);
        let bytes = std::fs::read(out.join("source.docx")).expect("a source");
        let custom = "docProps/custom-core.xml";
        let source = out.join("custom-core.docx");
        std::fs::write(&source, move_core_part(&bytes, custom)).expect("a fixture");
        let edited = execute(&request(
            "docx_edit",
            json!({
                "input": source.to_string_lossy(),
                "edits": [{ "op": "replace_text", "find": "Body", "replace": "Changed" }],
                "metadata": { "title": "After" },
            }),
            out,
            "edited",
        ));
        assert!(edited.failure.is_none(), "{:?}", edited.failure);
        let path = out.join("edited.docx");
        assert!(crate::test_support::try_part(&path, "docProps/core.xml").is_none());
        let text = crate::test_support::part(&path, custom);
        let entries = properties::read(text.as_bytes());
        assert_eq!(value(&entries, "title"), Some("After"));
        assert_eq!(value(&entries, "created"), Some("2024-01-02T03:04:05Z"));
        assert_ne!(value(&entries, "modified"), Some("2024-01-03T04:05:06Z"));
        assert_eq!(properties::revision(text.as_bytes()).as_deref(), Some("2"));
        let types = crate::test_support::part(&path, "[Content_Types].xml");
        assert!(
            types.contains(&format!("PartName=\"/{custom}\"")),
            "{types}"
        );
        assert!(
            !types.contains("PartName=\"/docProps/core.xml\""),
            "{types}"
        );
    }

    #[test]
    fn a_fill_updates_the_core_part_the_root_relationship_names() {
        let directory = crate::testing::scratch();
        let out = directory.path();
        let custom = "docProps/custom-core.xml";
        let template = out.join("template.docx");
        std::fs::write(
            &template,
            move_core_part(&crate::test_support::build::docx_fill_parts(), custom),
        )
        .expect("a template");
        let outcome = execute(&request(
            "fill_template",
            json!({
                "template": template.to_string_lossy(),
                "format": "docx",
                "values": { "core": "From values" },
                "metadata": { "category": "Request category" },
            }),
            out,
            "filled",
        ));
        assert!(outcome.failure.is_none(), "{:?}", outcome.failure);
        let path = out.join("filled.docx");
        assert!(crate::test_support::try_part(&path, "docProps/core.xml").is_none());
        let text = crate::test_support::part(&path, custom);
        let entries = properties::read(text.as_bytes());
        assert_eq!(value(&entries, "title"), Some("From values"));
        assert_eq!(value(&entries, "category"), Some("Request category"));
        let types = crate::test_support::part(&path, "[Content_Types].xml");
        assert!(
            types.contains(&format!("PartName=\"/{custom}\"")),
            "{types}"
        );
        assert!(
            !types.contains("PartName=\"/docProps/core.xml\""),
            "{types}"
        );
        let notes = outcome.notes.join("\n");
        assert!(
            notes.contains("description fields from the template: title"),
            "{notes}"
        );
        assert!(
            notes.contains("description fields from the request: category"),
            "{notes}"
        );
    }

    #[test]
    fn creator_and_producer_are_refused_for_an_office_document() {
        let directory = crate::testing::scratch();
        let out = directory.path();
        for key in ["creator", "producer"] {
            let outcome = execute(&request(
                "create",
                json!({
                    "format": "docx",
                    "content": [{ "type": "paragraph", "text": "Body" }],
                    "metadata": { key: "X" },
                }),
                out,
                key,
            ));
            let failure = outcome.failure.expect("a refusal");
            assert!(failure.is_usage(), "{key}: {failure:?}");
            assert!(
                failure.reason.contains("not a property"),
                "{key}: {failure:?}"
            );
        }
    }

    #[test]
    fn a_fill_states_which_description_fields_came_from_the_template_and_which_from_the_request() {
        let directory = crate::testing::scratch();
        let out = directory.path();
        let template = crate::test_support::build::docx_fill_parts();
        let path = directory.path().join("template.docx");
        std::fs::write(&path, template).expect("a template");
        let outcome = execute(&request(
            "fill_template",
            json!({
                "template": path.to_string_lossy(),
                "format": "docx",
                "values": { "core": "From values" },
                "metadata": { "category": "Request category" },
            }),
            out,
            "filled",
        ));
        assert!(outcome.failure.is_none(), "{:?}", outcome.failure);
        let entries = core_of(&out.join("filled.docx"));
        assert_eq!(value(&entries, "title"), Some("From values"));
        assert_eq!(value(&entries, "category"), Some("Request category"));
        let notes = outcome.notes.join("\n");
        assert!(
            notes.contains("description fields from the template: title"),
            "{notes}"
        );
        assert!(
            notes.contains("description fields from the request: category"),
            "{notes}"
        );
    }

    #[test]
    fn a_fill_clearing_a_template_field_names_it_from_the_request() {
        let directory = crate::testing::scratch();
        let out = directory.path();
        let template = crate::test_support::build::docx_fill_parts();
        let path = directory.path().join("template.docx");
        std::fs::write(&path, template).expect("a template");
        let outcome = execute(&request(
            "fill_template",
            json!({
                "template": path.to_string_lossy(),
                "format": "docx",
                "values": { "core": "From values" },
                "metadata": { "title": "" },
            }),
            out,
            "filled",
        ));
        assert!(outcome.failure.is_none(), "{:?}", outcome.failure);
        let entries = core_of(&out.join("filled.docx"));
        assert_eq!(value(&entries, "title"), None);
        let notes = outcome.notes.join("\n");
        assert!(
            notes.contains("description fields from the request: title"),
            "{notes}"
        );
        assert!(
            !notes.contains("description fields from the template"),
            "{notes}"
        );
    }

    #[test]
    fn a_self_closing_core_root_is_updated() {
        let directory = crate::testing::scratch();
        let out = directory.path();
        let created = execute(&request(
            "create",
            json!({
                "format": "docx",
                "content": [{ "type": "paragraph", "text": "Body" }],
            }),
            out,
            "source",
        ));
        assert!(created.failure.is_none(), "{:?}", created.failure);
        let bytes = std::fs::read(out.join("source.docx")).expect("a source");
        let core = concat!(
            r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>"#,
            r#"<cp:coreProperties xmlns:cp="http://schemas.openxmlformats.org/package/2006/metadata/core-properties" "#,
            r#"xmlns:dc="http://purl.org/dc/elements/1.1/"/>"#,
        );
        let source = out.join("self-closing.docx");
        std::fs::write(&source, with_part(&bytes, "docProps/core.xml", core)).expect("a fixture");
        let edited = execute(&request(
            "docx_edit",
            json!({
                "input": source.to_string_lossy(),
                "edits": [],
                "metadata": { "title": "Added" },
            }),
            out,
            "edited",
        ));
        assert!(edited.failure.is_none(), "{:?}", edited.failure);
        let text = crate::test_support::part(&out.join("edited.docx"), "docProps/core.xml");
        let entries = properties::read(text.as_bytes());
        assert_eq!(value(&entries, "title"), Some("Added"));
        assert!(text.contains("</cp:coreProperties>"), "{text}");
        assert!(crate::support::xml_well_formed(text.as_bytes()).is_ok());
    }

    #[test]
    fn a_core_part_prefix_collision_declares_a_fresh_prefix() {
        let directory = crate::testing::scratch();
        let out = directory.path();
        let created = execute(&request(
            "create",
            json!({
                "format": "docx",
                "content": [{ "type": "paragraph", "text": "Body" }],
            }),
            out,
            "source",
        ));
        assert!(created.failure.is_none(), "{:?}", created.failure);
        let bytes = std::fs::read(out.join("source.docx")).expect("a source");
        let core = concat!(
            r#"<cp:coreProperties xmlns:cp="http://schemas.openxmlformats.org/package/2006/metadata/core-properties" "#,
            r#"xmlns:dc="urn:another" xmlns:ns3="urn:third"/>"#,
        );
        let source = out.join("collision.docx");
        std::fs::write(&source, with_part(&bytes, "docProps/core.xml", core)).expect("a fixture");
        let edited = execute(&request(
            "docx_edit",
            json!({
                "input": source.to_string_lossy(),
                "edits": [],
                "metadata": { "title": "Added" },
            }),
            out,
            "edited",
        ));
        assert!(edited.failure.is_none(), "{:?}", edited.failure);
        let text = crate::test_support::part(&out.join("edited.docx"), "docProps/core.xml");
        let entries = properties::read(text.as_bytes());
        assert_eq!(value(&entries, "title"), Some("Added"));
        assert!(text.contains("<ns4:title>Added</ns4:title>"), "{text}");
        assert_eq!(text.matches("xmlns:ns3=").count(), 1, "{text}");
        assert!(crate::support::xml_well_formed(text.as_bytes()).is_ok());
    }

    #[test]
    fn an_unparseable_core_part_refuses_an_edit_and_a_fill() {
        let directory = crate::testing::scratch();
        let out = directory.path();
        let created = execute(&request(
            "create",
            json!({
                "format": "docx",
                "content": [{ "type": "paragraph", "text": "Body" }],
            }),
            out,
            "source",
        ));
        assert!(created.failure.is_none(), "{:?}", created.failure);
        let bytes = std::fs::read(out.join("source.docx")).expect("a source");
        let source = out.join("unparseable.docx");
        std::fs::write(
            &source,
            with_part(&bytes, "docProps/core.xml", "<!-- no root -->"),
        )
        .expect("a fixture");
        let edited = execute(&request(
            "docx_edit",
            json!({
                "input": source.to_string_lossy(),
                "edits": [],
                "metadata": { "title": "Added" },
            }),
            out,
            "edited",
        ));
        let failure = edited.failure.expect("a refusal");
        assert!(failure.is_usage(), "{failure:?}");
        assert!(failure.reason.contains("docProps/core.xml"), "{failure:?}");

        let template = out.join("template.docx");
        let fill_template = with_part(
            &crate::test_support::build::docx_fill_parts(),
            "docProps/core.xml",
            "<!-- no root -->",
        );
        std::fs::write(&template, without_core_override(&fill_template)).expect("a template");
        let filled = execute(&request(
            "fill_template",
            json!({
                "template": template.to_string_lossy(),
                "format": "docx",
                "values": {},
                "metadata": { "category": "Added" },
            }),
            out,
            "filled",
        ));
        let failure = filled.failure.expect("a refusal");
        assert!(failure.is_usage(), "{failure:?}");
        assert!(failure.reason.contains("docProps/core.xml"), "{failure:?}");
    }

    #[test]
    fn a_non_object_metadata_is_refused_and_null_is_unstated() {
        assert!(parse(None).expect("unstated").is_none());
        assert!(
            parse(Some(&Value::Null))
                .expect("null is unstated")
                .is_none()
        );
        for value in [json!("text"), json!([1]), json!(5), json!(true)] {
            let failure = parse(Some(&value)).expect_err("a non-object metadata value");
            assert!(
                failure
                    .reason
                    .contains("metadata must be an object of document properties"),
                "{failure:?}"
            );
        }
        let directory = crate::testing::scratch();
        let out = directory.path();
        for (format, content) in [
            (
                "docx",
                json!({ "format": "docx", "content": [{ "type": "paragraph", "text": "Body" }] }),
            ),
            (
                "xlsx",
                json!({ "format": "xlsx", "sheets": [{ "name": "S", "rows": [[1]] }] }),
            ),
            (
                "pptx",
                json!({ "format": "pptx", "content": [{ "type": "paragraph", "text": "Body" }] }),
            ),
        ] {
            let mut create = content.clone();
            create["metadata"] = json!("not an object");
            let failure = execute(&request("create", create, out, "refused"))
                .failure
                .expect("a refusal");
            assert!(
                failure
                    .reason
                    .contains("metadata must be an object of document properties"),
                "{format}: {failure:?}"
            );
            let source = execute(&request("create", content, out, "source"));
            assert!(source.failure.is_none(), "{format}: {:?}", source.failure);
            let op = match format {
                "docx" => "docx_edit",
                "xlsx" => "xlsx_edit",
                _ => "pptx_edit",
            };
            let failure = execute(&request(
                op,
                json!({
                    "input": out.join(format!("source.{format}")).to_string_lossy(),
                    "edits": [],
                    "metadata": "not an object",
                }),
                out,
                "edited",
            ))
            .failure
            .expect("a refusal");
            assert!(
                failure
                    .reason
                    .contains("metadata must be an object of document properties"),
                "{format}: {failure:?}"
            );
        }
        let template = out.join("template.docx");
        std::fs::write(&template, crate::test_support::build::docx_fill_parts())
            .expect("a template");
        let failure = execute(&request(
            "fill_template",
            json!({
                "template": template.to_string_lossy(),
                "format": "docx",
                "values": {},
                "metadata": "not an object",
            }),
            out,
            "filled",
        ))
        .failure
        .expect("a refusal");
        assert!(
            failure
                .reason
                .contains("metadata must be an object of document properties"),
            "{failure:?}"
        );
    }

    #[test]
    fn a_conventional_core_part_missing_its_override_gets_the_override() {
        let directory = crate::testing::scratch();
        let out = directory.path();
        let created = execute(&request(
            "create",
            json!({
                "format": "docx",
                "content": [{ "type": "paragraph", "text": "Body" }],
            }),
            out,
            "source",
        ));
        assert!(created.failure.is_none(), "{:?}", created.failure);
        let bytes = std::fs::read(out.join("source.docx")).expect("a source");
        let source = out.join("undeclared.docx");
        std::fs::write(&source, without_core_override(&bytes)).expect("a fixture");
        let edited = execute(&request(
            "docx_edit",
            json!({
                "input": source.to_string_lossy(),
                "edits": [],
                "metadata": { "title": "Added" },
            }),
            out,
            "edited",
        ));
        assert!(edited.failure.is_none(), "{:?}", edited.failure);
        let types = crate::test_support::part(&out.join("edited.docx"), "[Content_Types].xml");
        assert!(types.contains("PartName=\"/docProps/core.xml\""), "{types}");
    }

    #[test]
    fn a_revision_above_the_machine_integer_advances_on_edit() {
        let directory = crate::testing::scratch();
        let out = directory.path();
        let created = execute(&request(
            "create",
            json!({
                "format": "docx",
                "content": [{ "type": "paragraph", "text": "Body" }],
            }),
            out,
            "source",
        ));
        assert!(created.failure.is_none(), "{:?}", created.failure);
        let bytes = std::fs::read(out.join("source.docx")).expect("a source");
        let core = crate::test_support::part(&out.join("source.docx"), "docProps/core.xml");
        let huge = core.replace(
            "<cp:revision>1</cp:revision>",
            "<cp:revision>18446744073709551616</cp:revision>",
        );
        assert!(huge.contains("18446744073709551616"), "{huge}");
        let source = out.join("huge.docx");
        std::fs::write(&source, with_part(&bytes, "docProps/core.xml", &huge)).expect("a fixture");
        let edited = execute(&request(
            "docx_edit",
            json!({
                "input": source.to_string_lossy(),
                "edits": [],
                "metadata": { "category": "Added" },
            }),
            out,
            "edited",
        ));
        assert!(edited.failure.is_none(), "{:?}", edited.failure);
        let core = crate::test_support::part(&out.join("edited.docx"), "docProps/core.xml");
        assert_eq!(
            properties::revision(core.as_bytes()).as_deref(),
            Some("18446744073709551617")
        );
    }

    #[test]
    fn a_fill_stating_an_empty_field_the_template_lacks_names_nothing_from_the_request() {
        let directory = crate::testing::scratch();
        let out = directory.path();
        let template = crate::test_support::build::docx_fill_parts();
        let path = directory.path().join("template.docx");
        std::fs::write(&path, template).expect("a template");
        let outcome = execute(&request(
            "fill_template",
            json!({
                "template": path.to_string_lossy(),
                "format": "docx",
                "values": { "core": "From values" },
                "metadata": { "category": "" },
            }),
            out,
            "filled",
        ));
        assert!(outcome.failure.is_none(), "{:?}", outcome.failure);
        let notes = outcome.notes.join("\n");
        assert!(
            !notes.contains("description fields from the request"),
            "{notes}"
        );
        let entries = core_of(&out.join("filled.docx"));
        assert_eq!(value(&entries, "category"), None);
    }
}
