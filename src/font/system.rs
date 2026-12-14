//! The platform's own faces: the directories this machine installs them in, and what a scan of those
//! directories finds.
//!
//! # What is scanned
//!
//! [`roots`] states the directories each platform installs faces in — the system's own and the ones
//! a user installs for themselves — and [`scan`] walks them:
//!
//! - it recurses into subdirectories and does not follow a symlink that points at a directory,
//!   because a link back up the tree would walk it again; a symlink that points at a file is
//!   followed, since that is how a package manager installs one. A file whose canonical path was
//!   already visited is skipped, so a cycle cannot recur even through two links;
//! - it opens a file whose name ends `.ttf`, `.otf`, `.ttc` or `.otc`, case-insensitively, and
//!   nothing else;
//! - it stops at [`faces_scanned_max`](crate::vocabulary::RenderBounds::faces_scanned_max) files
//!   opened and says that it did, because a directory that holds more is a directory no page is
//!   worth scanning;
//! - it skips a file larger than [`face_bytes_max`](crate::vocabulary::RenderBounds::face_bytes_max)
//!   without opening it, and a file that is not a font at all — the container's own header says so —
//!   is skipped and its name kept, so a render can name what it could not read;
//! - a collection contributes every face it holds, up to
//!   [`collection_faces_max`](crate::vocabulary::RenderBounds::collection_faces_max).
//!
//! # What is read, and when
//!
//! A scan reads a file's header and table directory, and the `name`, `OS/2` and `post` tables at
//! their offsets — never the whole file — because the choice of a face is ranked by the family and
//! PostScript names, the weight, the slant, and whether the face states `GSUB` or `GPOS`. It keeps
//! those, the table directory and where each face starts in a collection; it keeps no bytes. The
//! face itself, with its metrics, character map and outlines, is parsed from its path the first time
//! a page draws with it and then kept: a render that draws Latin text parses one face, not the
//! several hundred a system installs.
//!
//! So a scan of a whole system's font directory holds the heads it read and not the files' bytes — a
//! machine's fonts are hundreds of megabytes, and the set is names and offsets until a page draws. A
//! caller that wants less states the directories it means with
//! [`Faces::from_roots`](super::set::Faces::from_roots);
//! [`Faces::carried`](super::set::Faces::carried) is the crate's own faces and holds nothing else.
//!
//! A face is asked whether it can draw a character before it is parsed: [`FontFile::maps`] reads the
//! face's `cmap` alone.
//!
//! # What the process keeps
//!
//! The page's set is built once per process and lives as long as it, so what it keeps parsed is kept
//! for the process's lifetime. [`Budget`] bounds it: a file read from a path is charged to a
//! process-wide budget of
//! [`faces_retained_max`](crate::vocabulary::RenderBounds::faces_retained_max) files and
//! [`faces_retained_bytes_max`](crate::vocabulary::RenderBounds::faces_retained_bytes_max) bytes
//! when its bytes are first kept. While the budget allows, the bytes and the parsed face are kept as
//! above; once it does not, the file is read and parsed for the call that draws with it and dropped
//! afterwards. Nothing about the picture changes — a face is drawn exactly as it would be — only the
//! caching stops, and [`Faces::retained`](super::set::Faces::retained) says what the process holds.
//! The bytes a caller hands in are the caller's to keep, so they are not charged.
//!
//! # The environment
//!
//! The engine reads the environment only for where a user's own faces live: `HOME` (`USERPROFILE` on
//! Windows) is what a user's font directory is found under, and a set built where it is unset scans
//! the system directories and nothing else. A caller that wants a stated set states it with
//! [`Faces::from_roots`](super::set::Faces::from_roots).

use std::collections::BTreeSet;
use std::fs::File;
use std::io::{Read, Seek, SeekFrom};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, MutexGuard, OnceLock};

use super::tables::{self, tag_at, u16_at, u32_at};
use super::{Face, FaceFile, FontError, Head, cmap};
use crate::vocabulary::vocabulary;

/// The directories this platform installs faces in, the user's own after the system's.
#[must_use]
pub(crate) fn roots() -> Vec<PathBuf> {
    #[cfg(target_os = "macos")]
    const ROOTS: &[&str] = &[
        "/System/Library/Fonts",
        "/System/Library/Fonts/Supplemental",
        "/Library/Fonts",
    ];
    #[cfg(target_os = "linux")]
    const ROOTS: &[&str] = &["/usr/share/fonts", "/usr/local/share/fonts"];
    #[cfg(target_os = "windows")]
    const ROOTS: &[&str] = &[r"C:\Windows\Fonts"];
    #[cfg(not(any(target_os = "macos", target_os = "linux", target_os = "windows")))]
    const ROOTS: &[&str] = &[];
    let mut roots: Vec<PathBuf> = ROOTS.iter().map(PathBuf::from).collect();
    roots.extend(user_roots());
    roots
}

/// The directories the user running this process installs faces in.
///
/// A face a user installs is installed on the machine as much as a system one is, and the platform
/// keeps them apart only by directory. A home the environment does not state contributes nothing:
/// a process with no home still scans the system's own directories.
fn user_roots() -> Vec<PathBuf> {
    let Some(home) = std::env::var_os(home_variable()).map(PathBuf::from) else {
        return Vec::new();
    };
    #[cfg(target_os = "macos")]
    {
        vec![home.join("Library").join("Fonts")]
    }
    #[cfg(target_os = "linux")]
    {
        // `XDG_DATA_HOME` is where a session states its own data directory; the two others are the
        // default that specification names and the older per-user font directory.
        let data = std::env::var_os("XDG_DATA_HOME")
            .map_or_else(|| home.join(".local").join("share"), PathBuf::from);
        vec![data.join("fonts"), home.join(".fonts")]
    }
    #[cfg(target_os = "windows")]
    {
        // Windows keeps a user's faces in the local application data rather than in the profile.
        let data = std::env::var_os("LOCALAPPDATA")
            .map_or_else(|| home.join("AppData").join("Local"), PathBuf::from);
        vec![data.join("Microsoft").join("Windows").join("Fonts")]
    }
    #[cfg(not(any(target_os = "macos", target_os = "linux", target_os = "windows")))]
    {
        let _ = home;
        Vec::new()
    }
}

/// The variable a platform states a user's home directory in.
#[cfg(target_os = "windows")]
fn home_variable() -> &'static str {
    "USERPROFILE"
}

/// The variable a platform states a user's home directory in.
#[cfg(not(target_os = "windows"))]
fn home_variable() -> &'static str {
    "HOME"
}

/// What the process keeps parsed: the files whose bytes it has kept and how many bytes they take.
///
/// The page's set is built once per process and lives as long as it, so a face parsed for a page is
/// kept for the process's lifetime. This bounds that: a file is charged when its bytes are first
/// kept, and once the budget refuses one, the file is read and parsed for the call that draws with
/// it and dropped afterwards.
pub(crate) struct Budget {
    /// How many files the process keeps.
    files: usize,
    /// How many bytes they take.
    bytes: usize,
}

impl Budget {
    /// A budget that has kept nothing.
    const fn new() -> Self {
        Self { files: 0, bytes: 0 }
    }

    /// Whether a file of `bytes` may be kept, spending what it takes when it may.
    ///
    /// A file larger than the whole byte budget is never kept, whatever the process holds: the
    /// budget is a ceiling on one file as much as on all of them.
    fn spend(&mut self, bytes: usize) -> bool {
        let files = vocabulary().render.faces_retained_max;
        let limit = vocabulary().render.faces_retained_bytes_max;
        if self.files >= files || bytes > limit.saturating_sub(self.bytes) {
            return false;
        }
        self.files = self.files.saturating_add(1);
        self.bytes = self.bytes.saturating_add(bytes);
        true
    }

    /// What the process keeps: files and bytes.
    #[cfg(any(test, feature = "test-support"))]
    fn retained(&self) -> (usize, usize) {
        (self.files, self.bytes)
    }
}

/// The one budget the process has: a face kept by a page is kept for the process, whichever set
/// parsed it.
static BUDGET: Mutex<Budget> = Mutex::new(Budget::new());

/// The process's budget. A panic while it was held leaves its counts as they were rather than
/// stopping every later parse.
fn budget() -> MutexGuard<'static, Budget> {
    BUDGET
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
}

/// What the process keeps parsed: files and bytes.
#[must_use]
#[cfg(any(test, feature = "test-support"))]
pub(crate) fn retained() -> (usize, usize) {
    budget().retained()
}

/// Where a font file's bytes come from.
pub(crate) enum Source {
    /// The bytes are in hand: a document embeds the file, or a caller states them.
    Bytes(Arc<[u8]>),
    /// The bytes are at this path, read when a face is first parsed.
    Path(PathBuf),
}

impl Source {
    /// The file's bytes, read from its path when they are not in hand.
    fn bytes(&self) -> Result<Arc<[u8]>, FontError> {
        match self {
            Self::Bytes(bytes) => Ok(Arc::clone(bytes)),
            Self::Path(path) => {
                let mut reader = Reader::open(path)?;
                let bound = vocabulary().render.face_bytes_max;
                if reader.len() > u64::try_from(bound).unwrap_or(u64::MAX) {
                    return Err(FontError::Bound {
                        what: "bytes",
                        bound,
                    });
                }
                let length = usize::try_from(reader.len()).map_err(|_| {
                    FontError::Malformed("a file larger than this machine can address")
                })?;
                reader.at(0, length).map(Arc::from)
            }
        }
    }
}

/// One font file a scan found: where its bytes are, and the head of every face it holds.
pub(crate) struct FontFile {
    source: Source,
    faces: Vec<Slot>,
    /// The name the file is known by, which is what a refusal names it by.
    name: String,
    digest: OnceLock<String>,
    /// The file's own bytes, read the first time a face of it is parsed and shared by every face of
    /// it: a collection states several faces, and each reads its tables out of the same bytes rather
    /// than holding a copy of them. A file the budget refuses keeps nothing here, so a read that
    /// fails is read again rather than remembered.
    bytes: OnceLock<Arc<[u8]>>,
    /// Whether the file's bytes were charged to the process's budget, decided once: a file the
    /// budget refused is read for each call that draws with it and kept by nothing.
    kept: OnceLock<bool>,
    /// The file's own length, read from the directory entry or the bytes handed in rather than from
    /// the file: a page's parse budget charges a face by the bytes of the file it is in, and reading
    /// every candidate file to find out how large it is would cost a page far more than the faces it
    /// parses.
    length: usize,
}

/// One face of a file: where it starts, what it states about itself, and the face itself when it is
/// first wanted.
struct Slot {
    offset: usize,
    /// The face's index in the file's own collection, which is what a reader asks a collection for.
    /// It differs from the slot's position when an earlier member's names could not be read.
    file_index: usize,
    head: Head,
    face: OnceLock<Result<Arc<Face>, FontError>>,
    /// The script tags the face's `GSUB` and `GPOS` state, read the first time the choice ranks it.
    scripts: OnceLock<BTreeSet<[u8; 4]>>,
    /// The blocks of the code space the face's map states a character in, read the first time the
    /// choice passes a candidate over: `None` for a map this cannot answer from, which is a face the
    /// choice parses and asks exactly rather than passing over.
    buckets: OnceLock<Option<cmap::Buckets>>,
}

impl FontFile {
    /// The faces `bytes` states, with their heads read and their glyphs not.
    pub(crate) fn open(bytes: Arc<[u8]>, name: String) -> Result<Self, FontError> {
        let bound = vocabulary().render.face_bytes_max;
        if bytes.len() > bound {
            return Err(FontError::Bound {
                what: "bytes",
                bound,
            });
        }
        let mut faces = Vec::new();
        for (file_index, offset) in FaceFile::offsets(&bytes)?.into_iter().enumerate() {
            // A member whose names cannot be read is a face nothing can be said about: it is not
            // offered to the choice, and the file's other members still are.
            if let Ok(head) = Head::parse(&bytes, offset) {
                faces.push(Slot {
                    offset,
                    file_index,
                    head,
                    face: OnceLock::new(),
                    scripts: OnceLock::new(),
                    buckets: OnceLock::new(),
                });
            }
        }
        if faces.is_empty() {
            return Err(FontError::Malformed("no face of the file states its names"));
        }
        Ok(Self {
            length: bytes.len(),
            source: Source::Bytes(bytes),
            faces,
            name,
            digest: OnceLock::new(),
            bytes: OnceLock::new(),
            kept: OnceLock::new(),
        })
    }

    /// The faces in `file` at `path`, with only what ranking reads: their names, their weight and
    /// slant, the layout tables they state, and where each starts. The file's bytes are not kept
    /// until a face of it is first parsed; a face is read from the path when a page first draws with
    /// it.
    pub(crate) fn scanned(file: File, path: PathBuf, name: String) -> Result<Self, FontError> {
        let mut reader = Reader::from_file(file)?;
        let length = reader.len();
        let bound = vocabulary().render.face_bytes_max;
        if length > u64::try_from(bound).unwrap_or(u64::MAX) {
            return Err(FontError::Bound {
                what: "bytes",
                bound,
            });
        }
        let offsets = FaceFile::offsets_by(|at| reader.u32(at), length)?;
        let mut faces = Vec::new();
        for (file_index, offset) in offsets.into_iter().enumerate() {
            if let Ok(head) = reader.head(offset, length) {
                faces.push(Slot {
                    offset,
                    file_index,
                    head,
                    face: OnceLock::new(),
                    scripts: OnceLock::new(),
                    buckets: OnceLock::new(),
                });
            }
        }
        if faces.is_empty() {
            return Err(FontError::Malformed("no face of the file states its names"));
        }
        Ok(Self {
            length: usize::try_from(length).unwrap_or(usize::MAX),
            source: Source::Path(path),
            faces,
            name,
            digest: OnceLock::new(),
            bytes: OnceLock::new(),
            kept: OnceLock::new(),
        })
    }

    /// The name the file is known by.
    #[must_use]
    pub(crate) fn name(&self) -> &str {
        &self.name
    }

    /// How many bytes the file holds, read without reading the file.
    #[must_use]
    pub(crate) fn length(&self) -> usize {
        self.length
    }

    /// How many faces the file holds.
    #[must_use]
    pub(crate) fn len(&self) -> usize {
        self.faces.len()
    }

    /// What the face at `index` states about itself.
    #[must_use]
    pub(crate) fn head(&self, index: usize) -> &Head {
        &self.faces[index].head
    }

    /// The face's index in the file's own collection, for a reader that asks the file for a face.
    #[must_use]
    pub(crate) fn file_index(&self, index: usize) -> usize {
        self.faces[index].file_index
    }

    /// Whether the face at `index` states any layout for `script`.
    #[must_use]
    pub(crate) fn shapes(&self, index: usize, script: &str) -> bool {
        let slot = &self.faces[index];
        if !slot.head.has(*b"GSUB") && !slot.head.has(*b"GPOS") {
            return false;
        }
        let tags = slot.scripts.get_or_init(|| self.script_tags(index));
        super::shape::states_tags(tags, script)
    }

    /// Whether the face at `index` states any character of `character`'s block of the code space:
    /// `None` when the file states no map this can answer from.
    ///
    /// Only the map is read, and only the first time the face is asked. A block the map states is not
    /// an answer — the face is parsed and asked exactly, because the block says nothing about this
    /// character.
    #[must_use]
    pub(crate) fn maps(&self, index: usize, character: char) -> Option<bool> {
        let slot = &self.faces[index];
        slot.buckets
            .get_or_init(|| self.map_buckets(index))
            .as_ref()
            .map(|buckets| buckets.has(character))
    }

    /// The blocks the face at `index` states a character in, read from its map alone.
    fn map_buckets(&self, index: usize) -> Option<cmap::Buckets> {
        let slot = &self.faces[index];
        match &self.source {
            Source::Bytes(bytes) => {
                cmap::Buckets::of(tables::find(bytes, slot.head.tables(), *b"cmap")?)
            }
            Source::Path(path) => {
                let table = slot
                    .head
                    .tables()
                    .iter()
                    .find(|table| table.tag == *b"cmap")?;
                let mut reader = Reader::open(path).ok()?;
                let at = u64::try_from(table.offset).ok()?;
                cmap::Buckets::of(&reader.at(at, table.length).ok()?)
            }
        }
    }

    /// The script tags the face at `index` states, read from the source the first time the choice
    /// asks whether it shapes a script.
    fn script_tags(&self, index: usize) -> BTreeSet<[u8; 4]> {
        let slot = &self.faces[index];
        match &self.source {
            Source::Bytes(bytes) => {
                let find = |tag: [u8; 4]| tables::find(bytes, slot.head.tables(), tag);
                super::layout::script_tags(find(*b"GSUB"), find(*b"GPOS"))
            }
            Source::Path(path) => {
                let mut tags = BTreeSet::new();
                let Ok(mut reader) = Reader::open(path) else {
                    return tags;
                };
                for tag in [*b"GSUB", *b"GPOS"] {
                    if let Some(table) = slot.head.tables().iter().find(|table| table.tag == tag) {
                        reader.collect_script_tags(table, &mut tags);
                    }
                }
                tags
            }
        }
    }

    /// The file's bytes: every face of the file reads its tables out of the same copy.
    ///
    /// A file read from a path is charged to the process's budget the first time its bytes are
    /// wanted. While the budget allows, the bytes are kept and every later face of the file shares
    /// them; once it does not, they are read for this call alone and dropped when the face that read
    /// them is. The bytes a caller handed in are already the caller's to keep, so they cost nothing.
    pub(crate) fn bytes(&self) -> Result<Arc<[u8]>, FontError> {
        if let Some(bytes) = self.bytes.get() {
            return Ok(Arc::clone(bytes));
        }
        let bytes = self.source.bytes()?;
        if self.keeps(bytes.len()) {
            let _ = self.bytes.set(Arc::clone(&bytes));
        }
        Ok(bytes)
    }

    /// Whether this file's bytes may be kept, charging the process's budget the first time it is
    /// asked.
    fn keeps(&self, length: usize) -> bool {
        *self.kept.get_or_init(|| match &self.source {
            Source::Bytes(_) => true,
            Source::Path(_) => budget().spend(length),
        })
    }

    /// Whether the file's bytes were kept, which is what decides whether a face parsed from them may
    /// be.
    fn is_kept(&self) -> bool {
        self.kept.get().copied().unwrap_or(false)
    }

    /// The face at `index`, parsed the first time it is asked for.
    ///
    /// The face is kept only while the file it is in is: a file the budget refused is parsed for this
    /// call and the `Arc` that holds its bytes is dropped with it.
    pub(crate) fn face(&self, index: usize) -> Result<Arc<Face>, FontError> {
        let slot = &self.faces[index];
        if let Some(face) = slot.face.get() {
            return face.clone();
        }
        let bytes = self.bytes()?;
        let parsed = Face::parse(bytes, slot.offset).map(Arc::new);
        if self.is_kept() {
            let _ = slot.face.set(parsed.clone());
        }
        parsed
    }

    /// The digest of the file's bytes, in hexadecimal, computed the first time it is asked for.
    ///
    /// A file read from a path is read whole here, once, because this is what pins a face: the set's
    /// own [`Faces::digest`](super::set::Faces::digest) folds it in, and the choice reaches it to
    /// tell two otherwise identical faces apart. The read is not charged to the budget and keeps
    /// nothing: a caller that only asks what the set is must not stop the faces a page draws with
    /// from being kept.
    #[must_use]
    pub(crate) fn digest(&self) -> &str {
        self.digest.get_or_init(|| {
            use sha2::Digest as _;
            let bytes = match self.source.bytes() {
                Ok(bytes) => bytes,
                // A file that cannot be read is still pinned, by where it is, so the order two
                // faces are ranked by stays total.
                Err(_) => match &self.source {
                    Source::Path(path) => Arc::from(path.as_os_str().to_string_lossy().as_bytes()),
                    Source::Bytes(_) => Arc::from(&[][..]),
                },
            };
            format!("{:x}", sha2::Sha256::digest(&bytes))
        })
    }
}

/// A file read at offsets: the header, the table directory and the tables that state a head, never
/// the whole file.
struct Reader {
    file: File,
    len: u64,
}

impl Reader {
    /// `path`, open for reading at offsets.
    fn open(path: &Path) -> Result<Self, FontError> {
        let file =
            File::open(path).map_err(|_| FontError::Malformed("the file cannot be opened"))?;
        Self::from_file(file)
    }

    /// `file`, read at offsets.
    fn from_file(file: File) -> Result<Self, FontError> {
        let len = file
            .metadata()
            .map_err(|_| FontError::Malformed("the file cannot be read"))?
            .len();
        Ok(Self { file, len })
    }

    /// How many bytes the file states.
    fn len(&self) -> u64 {
        self.len
    }

    /// `length` bytes at `offset`.
    fn at(&mut self, offset: u64, length: usize) -> Result<Vec<u8>, FontError> {
        let mut bytes = vec![0; length];
        self.file
            .seek(SeekFrom::Start(offset))
            .map_err(|_| FontError::Malformed("the file cannot be read"))?;
        self.file
            .read_exact(&mut bytes)
            .map_err(|_| FontError::Malformed("the file is shorter than it states"))?;
        Ok(bytes)
    }

    /// The big-endian `u32` at `offset`, or nothing when the file ends first.
    fn u32(&mut self, offset: usize) -> Option<u32> {
        let bytes = self.at(u64::try_from(offset).ok()?, 4).ok()?;
        u32_at(&bytes, 0)
    }

    /// The head of the face whose directory starts at `offset`, read from the file's offsets.
    fn head(&mut self, offset: usize, length: u64) -> Result<Head, FontError> {
        let tables = self.directory(offset, length)?;
        let name = self.table(&tables, *b"name", length)?;
        let os2 = self.table(&tables, *b"OS/2", length)?;
        let post = self.table(&tables, *b"post", length)?;
        Ok(Head::from_tables(
            tables,
            name.as_deref(),
            os2.as_deref(),
            post.as_deref(),
        ))
    }

    /// The table directory at `offset`, with every record checked against the file's length.
    fn directory(&mut self, offset: usize, length: u64) -> Result<Vec<tables::Table>, FontError> {
        let truncated = FontError::Malformed("the table directory is truncated");
        let header = self
            .at(u64::try_from(offset).unwrap_or(u64::MAX), 12)
            .map_err(|_| truncated)?;
        let count = usize::from(u16_at(&header, 4).ok_or(truncated)?);
        let bound = vocabulary().render.face_tables_max;
        if count > bound {
            return Err(FontError::Bound {
                what: "tables",
                bound,
            });
        }
        let records = self
            .at(
                u64::try_from(offset).unwrap_or(u64::MAX).saturating_add(12),
                count.saturating_mul(16),
            )
            .map_err(|_| truncated)?;
        let mut tables = Vec::with_capacity(count);
        for index in 0..count {
            let at = index.saturating_mul(16);
            let tag = tag_at(&records, at).ok_or(truncated)?;
            let start = usize::try_from(u32_at(&records, at.saturating_add(8)).unwrap_or(0))
                .unwrap_or(usize::MAX);
            let table_length =
                usize::try_from(u32_at(&records, at.saturating_add(12)).unwrap_or(0))
                    .unwrap_or(usize::MAX);
            let end = u64::try_from(start)
                .unwrap_or(u64::MAX)
                .saturating_add(u64::try_from(table_length).unwrap_or(u64::MAX));
            if end > length {
                return Err(FontError::Malformed("a table states bytes past the file"));
            }
            tables.push(tables::Table {
                tag,
                offset: start,
                length: table_length,
            });
        }
        Ok(tables)
    }

    /// The bytes of the table `tag` names, or `None` when the face does not state it.
    fn table(
        &mut self,
        tables: &[tables::Table],
        tag: [u8; 4],
        length: u64,
    ) -> Result<Option<Vec<u8>>, FontError> {
        let Some(table) = tables.iter().find(|table| table.tag == tag) else {
            return Ok(None);
        };
        let end = u64::try_from(table.offset)
            .unwrap_or(u64::MAX)
            .saturating_add(u64::try_from(table.length).unwrap_or(u64::MAX));
        if end > length {
            return Err(FontError::Malformed("a table states bytes past the file"));
        }
        self.at(
            u64::try_from(table.offset).unwrap_or(u64::MAX),
            table.length,
        )
        .map(Some)
    }

    /// The script tags `table` states, added to `tags`: its header and script list only.
    fn collect_script_tags(&mut self, table: &tables::Table, tags: &mut BTreeSet<[u8; 4]>) {
        if table.length < 10 {
            return;
        }
        let Some(header) = self
            .at(u64::try_from(table.offset).unwrap_or(u64::MAX), 10)
            .ok()
        else {
            return;
        };
        if !matches!(u32_at(&header, 0), Some(0x0001_0000 | 0x0001_0001)) {
            return;
        }
        let Some(scripts) = u16_at(&header, 4) else {
            return;
        };
        if u64::from(scripts).saturating_add(2) > u64::try_from(table.length).unwrap_or(u64::MAX) {
            return;
        }
        let base = u64::try_from(table.offset)
            .unwrap_or(u64::MAX)
            .saturating_add(u64::from(scripts));
        let Some(count) = self.at(base, 2).ok().and_then(|bytes| u16_at(&bytes, 0)) else {
            return;
        };
        // A count that claims more records than the table holds is read for the records that fit,
        // which is what `layout::states` does with the same table.
        let available = table
            .length
            .saturating_sub(usize::from(scripts).saturating_add(2))
            .saturating_div(6);
        let records = usize::from(count).min(available);
        let Some(bytes) = self
            .at(base.saturating_add(2), records.saturating_mul(6))
            .ok()
        else {
            return;
        };
        for index in 0..records {
            if let Some(tag) = tag_at(&bytes, index.saturating_mul(6)) {
                tags.insert(tag);
            }
        }
    }
}

/// What one scan found: the files it opened, whether it stopped before it ran out of them, and the
/// files it could not read.
pub(crate) struct Scan {
    /// Every file that holds a face, in the order the directories listed them.
    pub(crate) files: Vec<FontFile>,
    /// Whether the scan stopped at the bound with files still to open.
    pub(crate) cut_short: bool,
    /// The files that are not fonts, or whose names cannot be read: each one's name and the form
    /// that was refused.
    pub(crate) unreadable: Vec<(String, String)>,
}

/// Every font file below `roots`, as the head of each face it holds and where its bytes are.
#[must_use]
pub(crate) fn scan(roots: &[PathBuf]) -> Scan {
    let bound = vocabulary().render.faces_scanned_max;
    let largest = u64::try_from(vocabulary().render.face_bytes_max).unwrap_or(u64::MAX);
    let mut found = Scan {
        files: Vec::new(),
        cut_short: false,
        unreadable: Vec::new(),
    };
    let mut visited: BTreeSet<PathBuf> = BTreeSet::new();
    let mut pending: Vec<PathBuf> = roots.iter().rev().cloned().collect();
    let mut opened = 0;
    'walk: while let Some(directory) = pending.pop() {
        let Ok(entries) = std::fs::read_dir(&directory) else {
            continue;
        };
        let mut paths: Vec<PathBuf> = entries
            .filter_map(|entry| entry.ok().map(|entry| entry.path()))
            .collect();
        paths.sort();
        let mut below = Vec::new();
        for path in paths {
            let Ok(link) = std::fs::symlink_metadata(&path) else {
                continue;
            };
            let kind = link.file_type();
            if kind.is_dir() {
                below.push(path);
                continue;
            }
            if !kind.is_file() {
                // A symlink: a directory one would walk the tree twice, and a file one is the way a
                // package manager installs a face.
                if !std::fs::metadata(&path).is_ok_and(|meta| meta.is_file()) {
                    continue;
                }
            }
            if !is_font_file(&path) {
                continue;
            }
            let Ok(canonical) = std::fs::canonicalize(&path) else {
                continue;
            };
            if !visited.insert(canonical) {
                continue;
            }
            if opened >= bound {
                found.cut_short = true;
                break 'walk;
            }
            let Ok(meta) = std::fs::metadata(&path) else {
                continue;
            };
            if meta.len() > largest {
                continue;
            }
            let Ok(file) = File::open(&path) else {
                continue;
            };
            opened += 1;
            let label = name(&path);
            match FontFile::scanned(file, path, label.clone()) {
                Ok(file) => found.files.push(file),
                Err(reason) => found.unreadable.push((label, reason.to_string())),
            }
        }
        // A stack, so a directory's own subdirectories are walked in the order they were listed.
        pending.extend(below.into_iter().rev());
    }
    found
}

/// Whether `path` names a file a face may be in: its extension, case-insensitively, is one of the
/// four a font file states.
fn is_font_file(path: &Path) -> bool {
    path.extension()
        .and_then(|extension| extension.to_str())
        .is_some_and(|extension| {
            ["ttf", "otf", "ttc", "otc"].contains(&extension.to_ascii_lowercase().as_str())
        })
}

/// The name a file is known by: its own, without the directory it sits in.
fn name(path: &Path) -> String {
    path.file_name().map_or_else(
        || path.display().to_string(),
        |name| name.to_string_lossy().into_owned(),
    )
}

#[cfg(test)]
mod tests {
    use super::Budget;
    use crate::vocabulary::vocabulary;

    #[test]
    fn the_budget_refuses_a_file_past_its_byte_ceiling_and_stops_at_its_file_count() {
        let ceiling = vocabulary().render.faces_retained_bytes_max;
        let mut budget = Budget::new();
        // One file larger than the whole budget is never kept, whatever the process holds.
        assert!(!budget.spend(ceiling.saturating_add(1)));
        assert_eq!(budget.retained(), (0, 0), "a refused file spends nothing");
        // The file count is the other half of the bound: the budget keeps the files it states and
        // refuses the next one, however small it is.
        let mut kept = 0_usize;
        while budget.spend(1) {
            kept = kept.saturating_add(1);
        }
        assert_eq!(kept, vocabulary().render.faces_retained_max);
        assert_eq!(budget.retained(), (kept, kept));
    }
}
