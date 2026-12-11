//! Reading and writing a whole OPC package.
//!
//! A package is read into the exact parts it holds, in the archive's own order, and written back
//! in that same order with a fresh DEFLATE stream. The raw archive bytes are not identical — every
//! part is re-compressed — but the content of every part is, which is what an edit promises for the
//! parts it does not name.
//!
//! A folder entry is not a part: neither the format nor a reader looks one up by name, and the
//! editor's part list skips it. The producing path reads an entry whole and unbounded: the kit has
//! no per-entry bound of its own, so a writer that refused one would answer a call the product
//! carries out. A path that only draws the package reads it within the reading half's own per-entry
//! bound and the renderer's own bound on the bytes its picture parts may hold
//! ([`read_package_within`]), so neither one entry nor their sum can expand past a stated bound —
//! and the renderer's bound is its own, sized for one rendering, not the PDF decoder's container
//! ceiling, which sits past what a small host holds.
//!
//! The writing half opens a package through [`read_named`], which spells every XML part's names the
//! vocabulary's conventional way ([`crate::names::canonicalise`]). The editors find the tags they
//! name by that spelling, so a document that binds another prefix to the same namespace is edited
//! rather than searched blind, and a part already spelled conventionally keeps its own bytes. An
//! entry whose name is not valid UTF-8 is the archive's own fault, so the package is refused as
//! unreadable rather than part by part. A part the rewrite cannot spell without changing what a
//! name means is refused with its name and the reason, and the parts an operation walks are checked
//! for well-formed XML, so a malformed body is named rather than edited blind.

use std::collections::HashSet;
use std::io::{Cursor, Read, Write};
use std::path::Path;

use crate::deck::PRESENTATION;
use crate::operation::Failure;
use crate::reading::ooxml::{DOCX_BODY_PART, WORKBOOK_PART};
use crate::vocabulary::{Family, vocabulary};

/// The part every OPC package declares its content types in. A package without one cannot state
/// the type of a part it adds, so an edit refuses it rather than writing an undeclared part.
pub(super) const CONTENT_TYPES: &str = "[Content_Types].xml";

/// Read every part of `bytes` in archive order.
///
/// The loop stands beside [`read_package_within`] rather than calling it with no bounds: this is the
/// producing path, whose message is the archive library's own and reaches a user, while the bounded
/// read answers the renderer's own sentence instead. The two read an archive the same way — the same
/// order, the same folder entries skipped — on purpose, and a change to one belongs in the other.
///
/// # Errors
///
/// The archive cannot be opened or an entry cannot be read. The message is the container library's
/// own.
pub(crate) fn read_package(bytes: &[u8]) -> Result<Vec<(String, Vec<u8>)>, String> {
    let mut archive =
        zip::ZipArchive::new(Cursor::new(bytes)).map_err(|error| error.to_string())?;
    let mut parts = Vec::with_capacity(archive.len());
    for index in 0..archive.len() {
        let mut entry = archive.by_index(index).map_err(|error| error.to_string())?;
        if entry.is_dir() {
            continue;
        }
        let name = entry
            .name()
            .map_err(|error| error.to_string())?
            .into_owned();
        let mut content = Vec::new();
        entry
            .read_to_end(&mut content)
            .map_err(|error| error.to_string())?;
        parts.push((name, content));
    }
    Ok(parts)
}

/// Why a package could not be read: the archive itself, or one of the two bounds. Only
/// [`read_package_within`] answers a bound; [`read_package`] passes none and answers the archive's
/// own message, so a bound is never met where no sentence states one.
#[derive(Debug)]
pub(crate) enum PackageError {
    /// The archive cannot be opened or an entry cannot be read. The container library's own message
    /// is the unbounded read's, which states it directly; a caller that draws the package has its
    /// own sentence and does not restate the library's.
    Unreadable,
    /// One part expands past the bytes one part may hold, and the bound it reached.
    Part {
        /// The part's name in the archive.
        name: String,
        /// The bound the part reached.
        max: u64,
    },
    /// The parts together expand past the bytes one package may hold, and the bound they reached.
    Whole {
        /// The bound the parts together reached.
        max: u64,
    },
}

/// Read every part of `bytes` in archive order, refusing an entry whose content reaches past
/// `entry_max` bytes and a package whose parts together reach past `total_max`. A renderer passes
/// the reading half's own per-entry bound and its own bound on what one render may hold, so the
/// package it draws is bounded by the same per-entry rule the reading applies and by a bound sized
/// to the work it does.
///
/// # Errors
///
/// The archive cannot be opened or an entry cannot be read ([`PackageError::Unreadable`]), or an
/// entry or the package together states or delivers more than its bound ([`PackageError::Part`],
/// [`PackageError::Whole`], carrying the part's name and the bytes it reached). A bound is not a
/// corrupt file, so the two are never the same answer.
pub(crate) fn read_package_within(
    bytes: &[u8],
    entry_max: Option<u64>,
    total_max: Option<u64>,
) -> Result<Vec<(String, Vec<u8>)>, PackageError> {
    let mut archive =
        zip::ZipArchive::new(Cursor::new(bytes)).map_err(|_| PackageError::Unreadable)?;
    let mut parts = Vec::with_capacity(archive.len());
    let mut total = 0_u64;
    for index in 0..archive.len() {
        let mut entry = archive
            .by_index(index)
            .map_err(|_| PackageError::Unreadable)?;
        if entry.is_dir() {
            continue;
        }
        let name = entry
            .name()
            .map_err(|_| PackageError::Unreadable)?
            .into_owned();
        let mut content = Vec::new();
        match entry_max {
            Some(max) if entry.size() > max => {
                return Err(PackageError::Part { name, max });
            }
            Some(max) => {
                // The read is bounded too: a header may understate what the stream delivers.
                entry
                    .by_ref()
                    .take(max.saturating_add(1))
                    .read_to_end(&mut content)
                    .map_err(|_| PackageError::Unreadable)?;
                if u64::try_from(content.len()).unwrap_or(u64::MAX) > max {
                    return Err(PackageError::Part { name, max });
                }
            }
            None => {
                entry
                    .read_to_end(&mut content)
                    .map_err(|_| PackageError::Unreadable)?;
            }
        }
        total = total.saturating_add(u64::try_from(content.len()).unwrap_or(u64::MAX));
        if let Some(max) = total_max
            && total > max
        {
            return Err(PackageError::Whole { max });
        }
        parts.push((name, content));
    }
    Ok(parts)
}

/// Why a package could not be written.
#[derive(Debug)]
pub(super) enum WriteFailure {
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
pub(super) fn write_package(parts: &[(String, Vec<u8>)]) -> Result<Vec<u8>, WriteFailure> {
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
///
/// The parts the operation walks are checked for well-formed XML here, so an operation on a body
/// that is not well-formed — or that states a namespace declaration which cannot be unescaped,
/// which the reading and the page view refuse too — refuses with the part and the fault rather
/// than succeeding with an unreadable output or failing to find the text it was asked to change. A
/// part the rewrite cannot spell the engine's way is refused with its name and the reason.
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
    let parts = canonical_parts(parts).map_err(|(part, reason)| {
        Failure::usage(marks.format(
            "edit_part_rewrite_unsafe",
            &[
                ("name", &part),
                ("reason", &crate::support::fault_text(reason)),
            ],
        ))
    })?;
    let opened = Opened {
        name,
        bytes,
        family: package_family(&parts),
        parts,
    };
    if let Some((part, fault)) = walked_parts(family, &opened.parts).find_map(|(part, bytes)| {
        crate::support::xml_well_formed(bytes)
            .err()
            .map(|fault| (part, fault))
    }) {
        return Err(Failure::usage(crate::support::part_malformed_note(
            part, &fault,
        )));
    }
    Ok(opened)
}

/// The parts one operation of `family` walks, and so the ones whose well-formedness [`read_named`]
/// checks: the family's own part and its sheets or slides. A part the operation does not walk — a
/// custom-XML item, a theme, an embedded object — is not validated here.
fn walked_parts(
    family: Family,
    parts: &[(String, Vec<u8>)],
) -> impl Iterator<Item = (&str, &[u8])> + '_ {
    parts.iter().filter_map(move |(name, bytes)| {
        let xml = crate::support::has_extension(Path::new(name), &["xml"]);
        let walked = match family {
            Family::Docx => name == DOCX_BODY_PART,
            Family::Xlsx => {
                name == WORKBOOK_PART
                    || (xml
                        && (name.starts_with("xl/worksheets/")
                            || name.starts_with("xl/chartsheets/")))
            }
            Family::Pptx => name == PRESENTATION || (xml && name.starts_with("ppt/slides/")),
            Family::Pdf => false,
        };
        walked.then_some((name.as_str(), bytes.as_slice()))
    })
}

/// A part the rewrite cannot spell the engine's way: its name, and the reason the refusal states.
type PartFault = (String, String);

/// The package's XML parts with their names in the vocabulary's conventional spelling, so every
/// editor finds the tag it names whatever prefix the document happens to bind the namespace to. A
/// part that already spells them that way, or that is not XML this crate can follow, keeps its own
/// bytes; a part in another family's namespace is untouched, because the rewrite only knows the
/// namespaces the vocabulary states.
///
/// # Errors
///
/// A part the rewrite cannot spell safely, with the part's name and the reason: the caller refuses
/// the package rather than edit it blind.
fn canonical_parts(parts: Vec<(String, Vec<u8>)>) -> Result<Vec<(String, Vec<u8>)>, PartFault> {
    let mut rewritten = Vec::with_capacity(parts.len());
    for (name, bytes) in parts {
        let markup = crate::support::has_extension(std::path::Path::new(&name), &["xml", "rels"]);
        let text = markup.then(|| std::str::from_utf8(&bytes).ok()).flatten();
        match text.map(crate::names::canonicalise) {
            Some(crate::names::Rewrite::Conventional) | None => rewritten.push((name, bytes)),
            Some(crate::names::Rewrite::Rewritten(text)) => {
                rewritten.push((name, text.into_bytes()));
            }
            Some(crate::names::Rewrite::Unsafe(reason)) => return Err((name, reason)),
        }
    }
    Ok(rewritten)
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
        assert_eq!(canonical_parts(parts).as_ref(), Ok(&before));
    }

    /// Whether `[Content_Types].xml` declares `part` through an `<Override>`, the one declaration
    /// OPC gives a part. The comparison folds case, as the kit's own lookup does.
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
    fn a_package_past_a_bound_names_the_bound_and_the_part() {
        // The two refusals a rendering can reach, with numbers small enough to test: one part past
        // the per-part bound, and parts together past the package's own. A bound is not a corrupt
        // archive, so each states which it is and what reached it.
        let package = build::docx_basic();
        match read_package_within(&package, Some(8), Some(u64::MAX)) {
            Err(PackageError::Part { name, max }) => {
                assert!(!name.is_empty(), "the refusal names the part");
                assert_eq!(max, 8, "the refusal states the bound it reached");
            }
            other => panic!("a part past its bound is refused as one: {other:?}"),
        }
        match read_package_within(&package, Some(u64::MAX), Some(16)) {
            Err(PackageError::Whole { max }) => assert_eq!(max, 16),
            other => panic!("a package past its bound is refused as one: {other:?}"),
        }
        assert!(
            matches!(
                read_package_within(b"not a zip", None, None),
                Err(PackageError::Unreadable)
            ),
            "an archive that does not open is unreadable, not past a bound"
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
