//! Reading and writing a whole OPC package.
//!
//! A package is read into the exact parts it holds, in the archive's own order, and written back
//! in that same order with a fresh DEFLATE stream. The raw archive bytes are not identical — every
//! part is re-compressed — but the content of every part is, which is what an edit promises for the
//! parts it does not name.
//!
//! A folder entry is not a part: neither the format nor a reader looks one up by name, and the
//! editor's part list skips it. Every path reads under the shared package layer's two vocabulary
//! bounds — one entry by `limits.zip_entry_max_bytes` and the parts together by
//! `render.package_bytes_max`. The total is sized for one package, not the PDF decoder's
//! container ceiling, which sits past what a small host holds.
//!
//! The writing half opens a package through [`read_named`]. An editor then spells each XML part's
//! names the vocabulary's conventional way ([`crate::names::canonicalise`]) in one walk per part,
//! so a document that binds another prefix to the same namespace is edited rather than searched
//! blind, and a part already spelled conventionally keeps its own bytes. A part the rewrite cannot
//! spell without changing what a name means, or that is not well-formed XML, is left as the package
//! states it and refused only when the operation reads or rewrites it, naming that part and the
//! fault. An entry whose name is not valid UTF-8 is the archive's own fault, so the package is
//! refused as unreadable rather than part by part. A fill canonicalises only the parts it renders.

use std::collections::{HashMap, HashSet};
use std::io::{Cursor, Write};
use std::path::Path;

use crate::operation::Failure;
use crate::package::Package;
use crate::package::family::{DOCX_BODY_PART, PRESENTATION, WORKBOOK_PART};
use crate::vocabulary::{Family, vocabulary};

pub(super) use crate::package::family::CONTENT_TYPES;

/// Read every part of `bytes` in archive order, bounded by the vocabulary's per-entry and total
/// bounds.
///
/// # Errors
///
/// The archive cannot be opened or an entry cannot be read, or an entry or the parts together
/// reach a bound; the message is the vocabulary's own for a bound.
pub(crate) fn read_package(bytes: &[u8]) -> Result<Vec<(String, Vec<u8>)>, String> {
    Package::open(bytes)
        .and_then(|mut package| package.read_all())
        .map_err(|error| {
            error
                .bound_note()
                .unwrap_or_else(|| vocabulary().marks.get("package_unreadable").to_owned())
        })
}

/// Why a package could not be written.
#[derive(Debug)]
pub(crate) enum WriteFailure {
    /// Two parts claim the same name: the crate built the package wrong, and the sentence says so.
    Duplicate(String),
    /// The archive library could not write: its own message, which no mark states.
    Archive(String),
}

impl std::fmt::Display for WriteFailure {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Duplicate(message) | Self::Archive(message) => formatter.write_str(message),
        }
    }
}

/// Write `parts` back as one package, in the order given, every part DEFLATEd.
///
/// # Errors
///
/// A part name is stated twice, or the archive cannot be written. The duplicate check is the
/// writer's own guard against silently dropping a part it was handed: no request reaches it — a
/// fill's archive is collapsed by [`read_package`] first, an edit's added part replaces one of the
/// same name, and a created document's part names are constructed — so it states a crate defect
/// rather than a refusal.
pub(crate) fn write_package(parts: &[(String, Vec<u8>)]) -> Result<Vec<u8>, WriteFailure> {
    let mut seen = HashSet::with_capacity(parts.len());
    let mut writer = zip::ZipWriter::new(Cursor::new(Vec::new()));
    let options = zip::write::SimpleFileOptions::default()
        .compression_method(zip::CompressionMethod::Deflated);
    for (name, bytes) in parts {
        if !seen.insert(name.as_str()) {
            return Err(WriteFailure::Duplicate(
                vocabulary()
                    .marks
                    .format("write_part_duplicate", &[("name", name)]),
            ));
        }
        writer
            .start_file(name.as_str(), options)
            .map_err(|error| WriteFailure::Archive(error.to_string()))?;
        writer
            .write_all(bytes)
            .map_err(|error| WriteFailure::Archive(error.to_string()))?;
    }
    writer
        .finish()
        .map_err(|error| WriteFailure::Archive(error.to_string()))
        .map(Cursor::into_inner)
}

/// Whether the package holds a part under `name`.
#[must_use]
pub(super) fn part_exists(parts: &[(String, Vec<u8>)], name: &str) -> bool {
    parts.iter().any(|(part, _)| part == name)
}

/// The family the package's own parts declare, whatever its name says, or `None` when it holds
/// none of the three family parts — a plain ZIP, or a package built on another convention.
#[must_use]
pub(super) fn package_family(parts: &[(String, Vec<u8>)]) -> Option<Family> {
    if part_exists(parts, DOCX_BODY_PART) {
        Some(Family::Docx)
    } else if part_exists(parts, WORKBOOK_PART) {
        Some(Family::Xlsx)
    } else if part_exists(parts, PRESENTATION) {
        Some(Family::Pptx)
    } else {
        None
    }
}

/// One package read from a path, named as the open's sentences name it and identified by its own
/// parts.
pub(super) struct Opened {
    /// The file's base name, as the open's sentences name it.
    pub name: String,
    /// The package's own bytes, which a presentation edit keeps as its source.
    pub bytes: Vec<u8>,
    pub parts: Vec<(String, Vec<u8>)>,
    /// The family the parts really are, when they declare one.
    pub family: Option<Family>,
}

/// Read the package at `path` for `family`, answering the shared open sentence when the file cannot
/// be read. The wrong-family refusal stays with the caller: an edit and a fill word it differently.
/// The parts are answered as the archive holds them; the editor or fill spells the parts it reads
/// the vocabulary's conventional way ([`canonical_parts`], [`canonicalise_part`]).
pub(super) fn read_named(path: &Path, family: Family) -> Result<Opened, Failure> {
    let marks = &vocabulary().marks;
    let name = crate::support::file_name_or_path(&path.to_string_lossy()).to_string();
    let unreadable = |message: &str| {
        Failure::usage(marks.format(
            "edit_open_unreadable",
            &[
                ("name", &name),
                ("kind", family.as_str()),
                ("message", message),
            ],
        ))
    };
    let bytes = std::fs::read(path).map_err(|error| unreadable(&error.to_string()))?;
    let parts = read_package(&bytes).map_err(|message| unreadable(&message))?;
    Ok(Opened {
        name,
        bytes,
        family: package_family(&parts),
        parts,
    })
}

/// `name`'s bytes rewritten to the vocabulary's conventional spelling, or why not; `None` when the
/// part is not XML text this rewrite can follow.
pub(super) fn rewrite_part(name: &str, bytes: &[u8]) -> Option<crate::names::Rewrite> {
    if !crate::support::has_extension(std::path::Path::new(name), &["xml", "rels"]) {
        return None;
    }
    let text = match std::str::from_utf8(bytes) {
        Ok(text) => text,
        Err(error) => {
            return Some(crate::names::Rewrite::Malformed(
                crate::support::utf8_fault(error),
            ));
        }
    };
    Some(crate::names::canonicalise(text))
}

/// The refusal naming `part` as one the rewrite cannot spell safely.
pub(super) fn unsafe_failure(part: &str, reason: &str) -> Failure {
    Failure::usage(vocabulary().marks.format(
        "edit_part_rewrite_unsafe",
        &[
            ("name", part),
            ("reason", &crate::support::fault_text(reason)),
        ],
    ))
}

/// The refusal naming `part` as one that is not well-formed XML.
pub(super) fn malformed_failure(part: &str, reason: &str) -> Failure {
    Failure::usage(crate::support::part_malformed_note(part, reason))
}
/// The refusal naming `part` as one the writer could not read.
pub(super) fn unreadable_failure(part: &str) -> Failure {
    Failure::usage(crate::support::part_unreadable_note(part))
}

/// Why a held part cannot be read back safely.
#[derive(Clone)]
pub(super) enum HeldReason {
    Unsafe(String),
    Malformed(String),
}

impl HeldReason {
    /// The refusal naming `part` with this reason.
    pub(super) fn failure(&self, part: &str) -> Failure {
        match self {
            Self::Unsafe(reason) => unsafe_failure(part, reason),
            Self::Malformed(reason) => malformed_failure(part, reason),
        }
    }
}

/// One package's parts after the one rewrite pass an edit opens with.
pub(super) struct Canonical {
    /// Every part, safe ones in the conventional spelling and the others as the archive held them.
    pub parts: Vec<(String, Vec<u8>)>,
    /// The parts that cannot be read back safely, with why.
    pub held: HashMap<String, HeldReason>,
}

/// Spell every XML part's names the vocabulary's conventional way in one walk per part, recording
/// the parts that cannot be rewritten safely or are not well-formed XML rather than refusing the
/// package: an operation refuses only a part it reads or rewrites, naming that part.
pub(super) fn canonical_parts(parts: Vec<(String, Vec<u8>)>) -> Canonical {
    let mut canonical = Canonical {
        parts: Vec::with_capacity(parts.len()),
        held: HashMap::new(),
    };
    for (name, bytes) in parts {
        match rewrite_part(&name, &bytes) {
            None | Some(crate::names::Rewrite::Conventional) => canonical.parts.push((name, bytes)),
            Some(crate::names::Rewrite::Rewritten(text)) => {
                canonical.parts.push((name, text.into_bytes()));
            }
            Some(crate::names::Rewrite::Unsafe(reason)) => {
                canonical
                    .held
                    .insert(name.clone(), HeldReason::Unsafe(reason));
                canonical.parts.push((name, bytes));
            }
            Some(crate::names::Rewrite::Malformed(reason)) => {
                canonical
                    .held
                    .insert(name.clone(), HeldReason::Malformed(reason));
                canonical.parts.push((name, bytes));
            }
        }
    }
    canonical
}

/// `part` in `parts` rewritten in place to the vocabulary's conventional spelling, refusing the
/// part when it cannot be rewritten safely or is not well-formed XML.
///
/// # Errors
///
/// The part cannot be rewritten safely, or is not well-formed XML; the refusal names the part.
pub(super) fn canonicalise_part(
    parts: &mut [(String, Vec<u8>)],
    part: &str,
) -> Result<(), Failure> {
    let Some(index) = parts.iter().position(|(name, _)| name == part) else {
        return Ok(());
    };
    match rewrite_part(part, &parts[index].1) {
        None | Some(crate::names::Rewrite::Conventional) => Ok(()),
        Some(crate::names::Rewrite::Rewritten(text)) => {
            parts[index].1 = text.into_bytes();
            Ok(())
        }
        Some(crate::names::Rewrite::Unsafe(reason)) => Err(unsafe_failure(part, &reason)),
        Some(crate::names::Rewrite::Malformed(reason)) => Err(malformed_failure(part, &reason)),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_support::build;

    #[test]
    fn a_package_the_writer_produced_keeps_its_parts_bytes() {
        // The canonical spelling is what the writer writes, so opening its own package rewrites
        // nothing: an edit's output differs only where the edit changed it.
        let parts = read_package(&build::docx_justified()).expect("a produced package");
        let before = parts.clone();
        let canonical = canonical_parts(parts);
        assert_eq!(canonical.parts, before);
        assert!(canonical.held.is_empty());
    }

    /// Whether `[Content_Types].xml` declares `part` through an `<Override>`, the one declaration
    /// OPC gives a part. The comparison folds case, as OPC does.
    fn content_types_has_part(parts: &[(String, Vec<u8>)], part: &str) -> bool {
        let Some((_, bytes)) = parts.iter().find(|(name, _)| name == CONTENT_TYPES) else {
            return false;
        };
        let xml = String::from_utf8_lossy(bytes);
        let wanted = format!("/{part}");
        xml.split('<').any(|tag| {
            let Some(rest) = tag.strip_prefix("Override") else {
                return false;
            };
            if !rest.starts_with(|character: char| {
                character.is_whitespace() || matches!(character, '/' | '>')
            }) {
                return false;
            }
            super::super::xml::attribute_value(tag, "PartName")
                .is_some_and(|value| value.eq_ignore_ascii_case(&wanted))
        })
    }

    #[test]
    fn a_package_round_trips_every_part_in_archive_order() {
        let original = build::xlsx_basic();
        let parts = read_package(&original).expect("a workbook");
        let names: Vec<&str> = parts.iter().map(|(name, _)| name.as_str()).collect();
        assert_eq!(
            names,
            [
                "[Content_Types].xml",
                "_rels/.rels",
                "xl/workbook.xml",
                "xl/_rels/workbook.xml.rels",
                "xl/worksheets/sheet1.xml",
                "xl/worksheets/sheet2.xml",
                "xl/styles.xml",
                "xl/sharedStrings.xml",
            ]
        );
        let rebuilt = write_package(&parts).expect("a written package");
        assert_eq!(
            read_package(&rebuilt).expect("the rebuilt package"),
            parts,
            "every part's content survives the round trip"
        );
    }

    #[test]
    fn a_folder_entry_is_not_a_part() {
        let mut writer = zip::ZipWriter::new(Cursor::new(Vec::new()));
        let options = zip::write::SimpleFileOptions::default();
        writer
            .start_file("folder/", options)
            .expect("a folder entry");
        writer.start_file("a.xml", options).expect("a part");
        writer.write_all(b"<a/>").expect("a part's bytes");
        let bytes = writer.finish().expect("a package").into_inner();
        let parts = read_package(&bytes).expect("a package");
        assert_eq!(parts, vec![("a.xml".to_string(), b"<a/>".to_vec())]);
    }

    #[test]
    fn a_part_name_stated_twice_is_refused() {
        let parts = vec![
            ("a.xml".to_string(), b"<a/>".to_vec()),
            ("a.xml".to_string(), b"<b/>".to_vec()),
        ];
        let failure = write_package(&parts).expect_err("a duplicate");
        assert!(failure.to_string().contains("twice"), "{failure}");
    }

    #[test]
    fn the_family_is_read_from_the_parts_and_not_the_name() {
        let workbook = read_package(&build::xlsx_basic()).expect("a workbook");
        assert_eq!(package_family(&workbook), Some(Family::Xlsx));
        let document = read_package(&build::docx_basic()).expect("a document");
        assert_eq!(package_family(&document), Some(Family::Docx));
        let presentation = read_package(&build::pptx_basic()).expect("a presentation");
        assert_eq!(package_family(&presentation), Some(Family::Pptx));
        assert_eq!(
            package_family(&[("[Content_Types].xml".to_string(), Vec::new())]),
            None
        );
    }

    #[test]
    fn the_content_types_declare_a_part_the_package_holds() {
        let parts = read_package(&build::xlsx_basic()).expect("a workbook");
        assert!(part_exists(&parts, CONTENT_TYPES));
        assert!(content_types_has_part(&parts, "xl/workbook.xml"));
        assert!(!content_types_has_part(&parts, "xl/missing.xml"));
    }
}
