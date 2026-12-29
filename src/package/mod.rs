//! One home for OOXML package plumbing: the two archive bounds, part access, relationships,
//! content types, family metadata, the cell-address grammar, the workbook's legacy comment stub and
//! the presentation comment encoding rule.
//!
//! A package is bounded twice, both bounds read from the vocabulary: one entry by
//! `limits.zip_entry_max_bytes` and the parts together by `render.package_bytes_max`. A package
//! past either is refused with the bound's sentence; a reading names it as its unreadable reason,
//! an edit and a fill refuse it, and the formula reader notes it.
//!
//! The cut/malformed rule is [`crate::support::xml_cut_short`]'s: a reader names a cut part
//! `part_cut`, a writer refuses a cut or malformed part it must write, and no consumer silently
//! stops on a malformed part. Every reading, rendering and formula walk classifies each step
//! through [`crate::support::step`] (which [`crate::support::events`] wraps): a reading, a formula
//! reader and the spreadsheet renderer state the loss as a note, the other render paths record the
//! bound their package view reached, and the fill's root relationships part refuses through its
//! invalid-XML sentence.

pub(crate) mod address;
pub(crate) mod comments;
pub(crate) mod content_types;
pub(crate) mod family;
pub(crate) mod properties;
pub(crate) mod rels;
pub(crate) mod threaded;

use std::collections::HashMap;
use std::io::{Cursor, Read, Seek};

use zip::ZipArchive;

use crate::vocabulary::vocabulary;

/// A package the reading walk can draw parts from: the ZIP package itself, or the writing
/// half's editor when it asks the reading walk to address revisions and comments.
pub(crate) trait PartSource {
    fn names(&self) -> Vec<String>;
    fn read(&mut self, name: &str) -> Entry;
    fn read_head(&mut self, name: &str, head: usize, accept: impl FnOnce(&[u8]) -> bool) -> Head;
    /// The note naming `name` when the source cannot hand its bytes over.
    fn unreadable_note(&self, name: &str) -> String {
        crate::support::part_unreadable_note(name)
    }
}

impl<R: Read + Seek> PartSource for Package<R> {
    fn names(&self) -> Vec<String> {
        Package::<R>::names(self)
    }
    fn read(&mut self, name: &str) -> Entry {
        Package::<R>::read(self, name).unwrap_or(Entry::Unreadable)
    }
    fn read_head(&mut self, name: &str, head: usize, accept: impl FnOnce(&[u8]) -> bool) -> Head {
        Package::<R>::read_head(self, name, head, accept).unwrap_or(Head::Unreadable)
    }
}

/// An empty package source for standalone part walks and tests.
#[cfg(test)]
pub(crate) struct EmptyArchive;

#[cfg(test)]
impl PartSource for EmptyArchive {
    fn names(&self) -> Vec<String> {
        Vec::new()
    }
    fn read(&mut self, _name: &str) -> Entry {
        Entry::Missing
    }
    fn read_head(
        &mut self,
        _name: &str,
        _head: usize,
        _accept: impl FnOnce(&[u8]) -> bool,
    ) -> Head {
        Head::Missing
    }
}

/// Why a package could not be read: the archive itself, or one of the two bounds.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum PackageError {
    /// The archive cannot be opened or an entry cannot be read.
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

impl PackageError {
    /// The vocabulary sentence naming a bound this error reached, or `None` for an unreadable
    /// archive, which each consumer words itself.
    pub(crate) fn bound_note(&self) -> Option<String> {
        let marks = &vocabulary().marks;
        match self {
            Self::Unreadable => None,
            Self::Part { name, max } => Some(marks.format(
                "package_part_too_large",
                &[
                    ("name", &crate::support::sentence_value(name.clone())),
                    ("max", &max.to_string()),
                ],
            )),
            Self::Whole { max } => {
                Some(marks.format("package_too_large", &[("max", &max.to_string())]))
            }
        }
    }
}

/// One named entry as a streaming read found it.
pub(crate) enum Entry {
    /// The archive has no entry under the name.
    Missing,
    /// The entry is present but cannot be read whole.
    Unreadable,
    /// The entry's bytes.
    Bytes(Vec<u8>),
}

impl Entry {
    /// The entry's bytes when read, `None` otherwise — for callers that treat absent and unreadable
    /// alike; a caller that must tell them apart matches on the variant.
    pub(crate) fn bytes(self) -> Option<Vec<u8>> {
        match self {
            Self::Bytes(bytes) => Some(bytes),
            Self::Missing | Self::Unreadable => None,
        }
    }
}

/// One named entry's first bytes, and the rest only when they were wanted.
pub(crate) enum Head {
    /// The archive has no entry under the name.
    Missing,
    /// The entry is present but cannot be read.
    Unreadable,
    /// The head was read and the caller declined the rest; the bytes are the head.
    Declined(Vec<u8>),
    /// The head was accepted and the entry's full bytes are these.
    Bytes(Vec<u8>),
}

/// The two archive bounds the vocabulary states: one entry and the whole package.
#[derive(Clone, Copy)]
pub(crate) struct Bounds {
    /// The most bytes one entry may expand to.
    pub(crate) entry: u64,
    /// The most bytes the parts together may expand to.
    pub(crate) total: u64,
}

impl Bounds {
    /// The bounds the vocabulary states.
    pub(crate) fn vocabulary() -> Self {
        Self {
            entry: vocabulary().limits.zip_entry_max_bytes,
            total: vocabulary().render.package_bytes_max,
        }
    }

    /// The refusal when `name` reaches `bytes` past the entry bound.
    pub(crate) fn entry_error(&self, name: &str, bytes: u64) -> Option<PackageError> {
        (bytes > self.entry).then(|| PackageError::Part {
            name: name.to_owned(),
            max: self.entry,
        })
    }

    /// The refusal when the parts together reach `bytes` past the total bound.
    pub(crate) fn total_error(&self, bytes: u64) -> Option<PackageError> {
        (bytes > self.total).then_some(PackageError::Whole { max: self.total })
    }
}

/// What the parts read so far cost toward the total bound: a streaming read of one name counts
/// once, a declined head is charged again only when a later full read adds the rest, while
/// [`Totals::charge_entry`] counts every archive entry, duplicate names included.
#[derive(Default)]
pub(crate) struct Totals {
    total: u64,
    seen: HashMap<String, u64>,
}

impl Totals {
    /// No part read yet.
    pub(crate) fn new() -> Self {
        Self::default()
    }

    /// The refusal when what has already been read is past `bounds`' total.
    pub(crate) fn over(&self, bounds: Bounds) -> Option<PackageError> {
        bounds.total_error(self.total)
    }

    /// Charge `len` bytes of one archive entry toward the total, without name deduplication.
    pub(crate) fn charge_entry(&mut self, bounds: Bounds, len: u64) -> Result<(), PackageError> {
        if let Some(error) = self.over(bounds) {
            return Err(error);
        }
        let new_total = self.total.saturating_add(len);
        self.total = new_total;
        match bounds.total_error(new_total) {
            Some(error) => Err(error),
            None => Ok(()),
        }
    }

    /// Refuse a declared entry size that would pass `bounds`' total before the entry is inflated.
    pub(crate) fn check_declared_entry(
        &mut self,
        bounds: Bounds,
        name: &str,
        len: u64,
    ) -> Result<(), PackageError> {
        if let Some(error) = self.over(bounds) {
            return Err(error);
        }
        let new_total = self.total.saturating_add(len);
        match bounds.total_error(new_total) {
            Some(error) => {
                self.total = new_total;
                tracing::warn!(%name, declared_bytes = len, "document: ZIP entry exceeds the package bound");
                Err(error)
            }
            None => Ok(()),
        }
    }

    /// [`Totals::check_declared_entry`] for a streaming read, where a repeated name is charged
    /// once and a later full read charges only what the earlier head did not.
    pub(crate) fn check_declared(
        &mut self,
        bounds: Bounds,
        name: &str,
        len: u64,
    ) -> Result<(), PackageError> {
        let already = self.seen.get(name).copied().unwrap_or(0);
        self.check_declared_entry(bounds, name, len.saturating_sub(already))
    }

    /// Charge `len` bytes of `name` toward the total, counting a repeated name once: a full read
    /// after a declined head adds only the bytes the head did not.
    pub(crate) fn charge(
        &mut self,
        bounds: Bounds,
        name: &str,
        len: usize,
    ) -> Result<(), PackageError> {
        let len = u64::try_from(len).unwrap_or(u64::MAX);
        let already = self.seen.get(name).copied().unwrap_or(0);
        self.charge_entry(bounds, len.saturating_sub(already))?;
        self.seen.insert(name.to_owned(), already.max(len));
        Ok(())
    }
}

/// A ZIP package read under the vocabulary's per-entry and total bounds.
pub(crate) struct Package<R: Read + Seek> {
    archive: ZipArchive<R>,
    bounds: Bounds,
    totals: Totals,
    fault: Option<PackageError>,
}

impl<'a> Package<Cursor<&'a [u8]>> {
    /// Open `bytes` under both bounds the vocabulary states.
    ///
    /// # Errors
    ///
    /// The archive cannot be opened.
    pub(crate) fn open(bytes: &'a [u8]) -> Result<Self, PackageError> {
        Self::with_bounds(bytes, Bounds::vocabulary())
    }

    /// Open `bytes` under `bounds`.
    ///
    /// # Errors
    ///
    /// The archive cannot be opened.
    fn with_bounds(bytes: &'a [u8], bounds: Bounds) -> Result<Self, PackageError> {
        let archive = ZipArchive::new(Cursor::new(bytes)).map_err(|_| PackageError::Unreadable)?;
        Ok(Self {
            archive,
            bounds,
            totals: Totals::new(),
            fault: None,
        })
    }

    /// [`Package::with_bounds`] with the bounds stated by the caller, for a test that needs a
    /// package past a bound without building one.
    #[cfg(test)]
    fn open_with(bytes: &'a [u8], entry_max: u64, total_max: u64) -> Result<Self, PackageError> {
        Self::with_bounds(
            bytes,
            Bounds {
                entry: entry_max,
                total: total_max,
            },
        )
    }
}

impl<R: Read + Seek> Package<R> {
    /// Every part's name, in archive order, with folder entries skipped.
    pub(crate) fn names(&self) -> Vec<String> {
        (0..self.archive.len())
            .filter_map(|index| self.archive.name_for_index(index))
            .filter_map(Result::ok)
            .map(std::borrow::Cow::into_owned)
            .filter(|name| !name.ends_with('/'))
            .collect()
    }

    /// Whether the archive holds an entry under `name`, without reading it.
    pub(crate) fn holds(&self, name: &str) -> bool {
        self.archive.index_for_name(name).is_some()
    }

    /// Read the named part, bounded by the per-entry bound and the package's total bound.
    ///
    /// # Errors
    ///
    /// The entry or the package together reaches its bound. The bound fault is also recorded for
    /// [`Package::fault`].
    pub(crate) fn read(&mut self, name: &str) -> Result<Entry, PackageError> {
        if let Some(error) = self.totals.over(self.bounds) {
            self.fault = Some(error.clone());
            return Err(error);
        }
        let result = read_named(&mut self.archive, name, self.bounds, &mut self.totals);
        if let Err(error) = &result {
            self.fault = Some(error.clone());
        }
        result
    }

    /// Read `name`'s first `head` bytes and let `accept` decide whether the rest is wanted. An
    /// entry `accept` declines is charged the bytes read and never inflated past the head.
    ///
    /// # Errors
    ///
    /// The entry or the package together reaches its bound. The bound fault is also recorded for
    /// [`Package::fault`].
    pub(crate) fn read_head(
        &mut self,
        name: &str,
        head: usize,
        accept: impl FnOnce(&[u8]) -> bool,
    ) -> Result<Head, PackageError> {
        if let Some(error) = self.totals.over(self.bounds) {
            self.fault = Some(error.clone());
            return Err(error);
        }
        let result = read_head_named(
            &mut self.archive,
            name,
            head,
            self.bounds,
            &mut self.totals,
            accept,
        );
        if let Err(error) = &result {
            self.fault = Some(error.clone());
        }
        result
    }

    /// Read every part in archive order, bounded by both bounds.
    ///
    /// # Errors
    ///
    /// The archive cannot be read, an entry reaches its bound, or the parts together reach the
    /// package's bound.
    pub(crate) fn read_all(&mut self) -> Result<Vec<(String, Vec<u8>)>, PackageError> {
        let result = self.read_all_entries();
        if let Err(error) = &result {
            self.fault = Some(error.clone());
        }
        result
    }

    fn read_all_entries(&mut self) -> Result<Vec<(String, Vec<u8>)>, PackageError> {
        if let Some(error) = &self.fault {
            return Err(error.clone());
        }
        let mut parts = Vec::with_capacity(self.archive.len());
        for index in 0..self.archive.len() {
            let mut entry = self
                .archive
                .by_index(index)
                .map_err(|_| PackageError::Unreadable)?;
            if entry.is_dir() {
                continue;
            }
            let name = entry
                .name()
                .map_err(|_| PackageError::Unreadable)?
                .into_owned();
            let declared = entry.size();
            check_entry_bound(&name, declared, self.bounds)?;
            self.totals
                .check_declared_entry(self.bounds, &name, declared)?;
            let bytes = read_content(&mut entry, &name, self.bounds)?;
            self.totals
                .charge_entry(self.bounds, u64::try_from(bytes.len()).unwrap_or(u64::MAX))?;
            parts.push((name, bytes));
        }
        Ok(parts)
    }

    /// The bound fault the last read met, if any.
    pub(crate) fn fault(&self) -> Option<&PackageError> {
        self.fault.as_ref()
    }
}

/// One archive entry opened by name.
enum Opened<'a, R: Read + ?Sized> {
    Missing,
    Unreadable,
    Entry(zip::read::ZipFile<'a, R>),
}

fn open_entry<'a, R: Read + Seek>(archive: &'a mut ZipArchive<R>, name: &str) -> Opened<'a, R> {
    match archive.by_name(name) {
        Ok(entry) => Opened::Entry(entry),
        Err(zip::result::ZipError::FileNotFound) => Opened::Missing,
        Err(_) => Opened::Unreadable,
    }
}

/// Read the named entry from `archive`, charging it toward `totals`.
fn read_named<R: Read + Seek>(
    archive: &mut ZipArchive<R>,
    name: &str,
    bounds: Bounds,
    totals: &mut Totals,
) -> Result<Entry, PackageError> {
    let mut entry = match open_entry(archive, name) {
        Opened::Missing => return Ok(Entry::Missing),
        Opened::Unreadable => return Ok(Entry::Unreadable),
        Opened::Entry(entry) => entry,
    };
    let declared = entry.size();
    check_entry_bound(name, declared, bounds)?;
    totals.check_declared(bounds, name, declared)?;
    let bytes = match read_content(&mut entry, name, bounds) {
        Ok(bytes) => bytes,
        Err(PackageError::Unreadable) => return Ok(Entry::Unreadable),
        Err(error) => return Err(error),
    };
    totals.charge(bounds, name, bytes.len())?;
    Ok(Entry::Bytes(bytes))
}

/// Read the first `head` bytes of `name` and the rest only when `accept` takes the head.
fn read_head_named<R: Read + Seek>(
    archive: &mut ZipArchive<R>,
    name: &str,
    head: usize,
    bounds: Bounds,
    totals: &mut Totals,
    accept: impl FnOnce(&[u8]) -> bool,
) -> Result<Head, PackageError> {
    let mut entry = match open_entry(archive, name) {
        Opened::Missing => return Ok(Head::Missing),
        Opened::Unreadable => return Ok(Head::Unreadable),
        Opened::Entry(entry) => entry,
    };
    let mut content = Vec::new();
    let want = u64::try_from(head)
        .unwrap_or(u64::MAX)
        .min(bounds.entry.saturating_add(1));
    if entry.by_ref().take(want).read_to_end(&mut content).is_err() {
        return Ok(Head::Unreadable);
    }
    if let Some(error) = bounds.entry_error(name, u64::try_from(content.len()).unwrap_or(u64::MAX))
    {
        return Err(error);
    }
    if !accept(&content) {
        totals.charge(bounds, name, content.len())?;
        return Ok(Head::Declined(content));
    }
    let declared = entry.size();
    check_entry_bound(name, declared, bounds)?;
    totals.check_declared(bounds, name, declared)?;
    let remaining = bounds
        .entry
        .saturating_add(1)
        .saturating_sub(u64::try_from(content.len()).unwrap_or(u64::MAX));
    if entry
        .by_ref()
        .take(remaining)
        .read_to_end(&mut content)
        .is_err()
    {
        return Ok(Head::Unreadable);
    }
    let read = u64::try_from(content.len()).unwrap_or(u64::MAX);
    if let Some(error) = bounds.entry_error(name, read) {
        tracing::warn!(%name, "document: ZIP entry exceeds the decompression bound");
        return Err(error);
    }
    totals.charge(bounds, name, content.len())?;
    Ok(Head::Bytes(content))
}

/// Refuse an entry whose declared size passes `bounds.entry`.
fn check_entry_bound(name: &str, declared: u64, bounds: Bounds) -> Result<(), PackageError> {
    if let Some(error) = bounds.entry_error(name, declared) {
        tracing::warn!(%name, declared_bytes = declared, "document: ZIP entry exceeds the decompression bound");
        return Err(error);
    }
    Ok(())
}

/// Read `entry`'s bytes, refusing an entry whose read bytes pass `bounds.entry`.
fn read_content(
    entry: &mut impl Read,
    name: &str,
    bounds: Bounds,
) -> Result<Vec<u8>, PackageError> {
    let mut content = Vec::new();
    entry
        .by_ref()
        .take(bounds.entry.saturating_add(1))
        .read_to_end(&mut content)
        .map_err(|_| PackageError::Unreadable)?;
    let read = u64::try_from(content.len()).unwrap_or(u64::MAX);
    if let Some(error) = bounds.entry_error(name, read) {
        tracing::warn!(%name, "document: ZIP entry exceeds the decompression bound");
        return Err(error);
    }
    Ok(content)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_support::build;

    #[test]
    fn a_package_past_a_bound_names_the_bound_and_the_part() {
        let package = build::docx_basic();
        match Package::open_with(&package, 8, u64::MAX).and_then(|mut package| package.read_all()) {
            Err(PackageError::Part { name, max }) => {
                assert!(!name.is_empty(), "the refusal names the part");
                assert_eq!(max, 8);
            }
            other => panic!("a part past its bound is refused as one: {other:?}"),
        }
        match Package::open_with(&package, u64::MAX, 16).and_then(|mut package| package.read_all())
        {
            Err(PackageError::Whole { max }) => assert_eq!(max, 16),
            other => panic!("a package past its bound is refused as one: {other:?}"),
        }
        assert!(matches!(
            Package::open_with(b"not a zip", u64::MAX, u64::MAX),
            Err(PackageError::Unreadable)
        ));
    }

    #[test]
    fn a_streaming_read_counts_each_part_once_toward_the_total() {
        let bytes = build::docx_basic();
        let parts = Package::open_with(&bytes, u64::MAX, u64::MAX)
            .and_then(|mut package| package.read_all())
            .expect("a package");
        let (first, other) = parts
            .iter()
            .find(|(_, bytes)| !bytes.is_empty())
            .and_then(|first| {
                parts
                    .iter()
                    .find(|(name, bytes)| name != &first.0 && !bytes.is_empty())
                    .map(|other| (first, other))
            })
            .expect("two parts");
        let total = u64::try_from(first.1.len()).expect("a part size");
        let mut package = Package::open_with(&bytes, u64::MAX, total).expect("a package");
        assert!(
            matches!(package.read(&first.0), Ok(Entry::Bytes(_))),
            "the first read fits the total"
        );
        assert!(
            matches!(package.read(&first.0), Ok(Entry::Bytes(_))),
            "a repeated read of the same part counts once"
        );
        assert!(matches!(
            package.read(&other.0),
            Err(PackageError::Whole { max }) if max == total
        ));
        assert!(matches!(
            package.fault(),
            Some(PackageError::Whole { max }) if *max == total
        ));
    }

    #[test]
    fn a_full_read_after_a_declined_head_charges_the_whole_entry() {
        let mut totals = Totals::new();
        let bounds = Bounds {
            entry: u64::MAX,
            total: 10,
        };
        totals.charge(bounds, "part", 4).expect("the declined head");
        assert!(matches!(
            totals.charge(bounds, "part", 12),
            Err(PackageError::Whole { max: 10 })
        ));
    }

    #[test]
    fn every_archive_entry_is_charged_even_when_names_repeat() {
        let mut totals = Totals::new();
        let bounds = Bounds {
            entry: u64::MAX,
            total: 16,
        };
        totals.charge_entry(bounds, 10).expect("the first entry");
        assert!(matches!(
            totals.charge_entry(bounds, 10),
            Err(PackageError::Whole { max: 16 })
        ));
    }
}
