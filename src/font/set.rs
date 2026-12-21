//! The faces a page may draw with, the choice of one for each shaped unit of a run, and what a drawn
//! run comes out as.
//!
//! # The order a face is chosen in
//!
//! For one shaped unit — a grapheme cluster grown over a joining run or an Indic syllable
//! (`shape::units`) — the face is chosen in this order:
//!
//! 1. a face the **document embeds** whose family is the run's own name for the unit's slot;
//! 2. the face the document **names** for that slot, by family name — its metric-compatible
//!    counterpart when the family itself is not present, and for the Latin slot a carried face of the
//!    family's class when no counterpart covers it — resolved in this set;
//! 3. a face **installed on the machine** that can draw every character of the unit;
//! 4. a face the **engine carries** that can draw every character of the unit;
//! 5. otherwise the unit is drawn in the first candidate that can be read, as that face's missing
//!    glyph, and its characters are named undrawable.
//!
//! A carried face of the family's class is a substitution, and the page names it; so is a family no
//! face of the set answers.
//!
//! Steps 3 and 4 are the two pools the set holds, taken in the order the set holds their sources.
//! A page's set ([`Faces::system`]) is built with the machine's faces first, so a page draws in an
//! installed face where one can; the writer's set ([`Faces::writer`]) is built with the crate's own
//! faces first, so a produced PDF draws in the engine's own face wherever it can. Those two are the
//! sets the engine's surfaces draw with, and they are public for that reason, with the digest that
//! identifies a set: which faces drew a picture is what decides whether it is comparable with one
//! drawn elsewhere.
//!
//! Within 3 and 4 the candidates are ranked by, in order: the script's preference position
//! (`carried`'s table — a family the list does not name ranks after every family it does), whether
//! the face states layout tables for the script — a face that can shape wins over one that cannot,
//! which is what makes an Arabic page joined rather than isolated — whether the family is a hidden
//! one the platform keeps for itself, the family name, the PostScript name, and the file's digest.
//! The last four make the order total, so the same set of faces gives the same picture whatever
//! order the directories listed them in.
//!
//! A family's own bold or italic member is taken where the set holds one — which the five counterpart
//! families always do — and the regular member otherwise, which is when the weight is drawn as a
//! stroke or the text as a lean and the answer says so. A family the set holds in another style is not
//! a substitution: the document's statement of the family is kept, and only the weight is the
//! engine's.
//!
//! # What one drawing keeps
//!
//! The order above is a fact about the set and the unit, not about a page, so a set built for one
//! document ([`Faces::document`], and the set [`Faces::with_document`] builds) keeps what the choice
//! works out while that document is drawn and drops it with the set: the faces it keeps parsed, the
//! pools it ranked for a script and a style, and the decision it made for each unit of text. A face
//! is therefore read for the document rather than for each unit of its text — once, or twice where
//! it was first read only to answer whether it can be read at all — while its bytes fit the bytes one
//! drawing may keep parsed, a pool is ranked once for the document rather than once per run, and a
//! unit a document repeats — a workbook of many cells of the same few values — is answered without a
//! walk. A set the process shares keeps it only for the one call that draws, because it draws for
//! every document in the process.
//!
//! Nothing here moves a glyph: the same text is drawn in the same face whatever is kept. The one thing
//! a page gains is a bound — its face choice, in its drawing and in the measurement a line is broken
//! with, spends what the vocabulary states for it, and the characters it has no bound left for are
//! named undrawn.
//!
//! # One face draws one unit
//!
//! A unit is drawn by one face: an Arabic joining run and an Indic syllable are one unit, so they
//! never split across faces. A Latin word inside a Chinese sentence is its own unit, so it takes the
//! Latin face while its neighbours take the CJK one — the per-unit substitution a page needs to draw
//! mixed text at all.
//!
//! # The slot, and the name a run states
//!
//! The slot is `unicode::slot`'s: the run's Latin face, its East Asian face or its complex-script
//! face. A run that states no name for a slot takes the run's Latin name; a run that states no name
//! at all is asked for the stated default — [`DEFAULT_FAMILY`] for the Latin and complex slots and
//! [`FALLBACK_EAST_ASIAN_FAMILY`] for the East Asian one, which the writer's layout reads from here
//! too. A run that names no family states nothing about faces, so its page says nothing: the default
//! family is drawn in its own face or in its counterpart. A run that names a family the set answers
//! with another face says which face drew it, so a caller can tell a document that names a face from
//! one that leaves the choice to the engine.
//!
//! # What "can draw the character" means
//!
//! `Face::glyph` answers an outline, and a character without one is drawn as the face's missing glyph
//! — its box, at that glyph's own advance — so the text after it sits where an editor puts it, while
//! the character itself is named undrawable. A space and the joiners are characters a face places and
//! never draws, and a face is not refused a unit for them: `places` asks for an outline, or for an
//! advance when the character is blank, or for nothing at all when it is a default ignorable. A
//! placeholder face draws nothing at all and is never chosen.
//!
//! # What a run comes back as
//!
//! `Faces::draw` shapes every unit in the face chosen for it, groups consecutive units that share a
//! face into one stretch, splits each stretch at the visual runs `order::visual` states, shapes
//! each piece, and places the pieces left to right — and inside a right-to-left run right to left,
//! because the shaper answers a run's glyphs in logical order and the first of them is its rightmost.
//! A bracket in a right-to-left run is drawn as its pair, which is what `unicode::mirror` is for.
//! A unit no face can draw contributes its characters to `Drawn::undrawn` and is drawn as the missing
//! glyph of the face the choice reached; a unit whose face draws only some of its characters
//! contributes the ones it can, draws the rest as that glyph, and names them.
//!
//! `Drawn::events` says what the answer must be told: that a named family was drawn in a carried face
//! of its class, that the set holds no face of a named family, that a script's text was drawn in
//! another face, that a weight was synthesised, that a face states no layout for a script, that a face
//! could not be read, that a face's own layout asked for more work than the engine does, or that a
//! face carries a character only as a picture the page cannot place. Events are deduplicated within
//! one run; the page deduplicates across runs.

use std::collections::{BTreeMap, BTreeSet};
use std::ops::Range;
use std::path::PathBuf;
use std::sync::{Arc, LazyLock, Mutex, OnceLock};

use super::Face;
use super::carried;
use super::order::{self, Direction};
use super::shape::{self, Options};
use super::system::{self, FontFile};
use super::unicode::{self, Slot};
use super::{DEFAULT_FAMILY, FALLBACK_EAST_ASIAN_FAMILY};
use crate::vocabulary::vocabulary;

// ── the set ────────────────────────────────────────────────────────────────────────────────────

/// The faces a page may draw with, in the order they are chosen.
///
/// A set is an `Arc` of its entries, so cloning one costs a reference count and every clone draws the
/// same picture. Building one reads the head of every file it holds and parses no face: the faces a
/// page draws with are parsed as it draws.
#[derive(Clone)]
pub struct Faces {
    /// Every face the set holds, in the order it holds them.
    entries: Arc<[Entry]>,
    /// Whether the scan that built the set stopped at its bound with files still to open.
    cut_short: bool,
    /// The files the set could not read, by name, and what about each one cannot be read.
    unreadable: Arc<[(String, String)]>,
    /// The entries by family name, in name order: a name is resolved by halving rather than by
    /// scanning every face.
    by_key: Arc<OnceLock<Vec<usize>>>,
    /// What one drawing keeps, for a set built for one document; `None` for a set the process
    /// shares, which draws for every document in it and so keeps nothing of its own.
    kept: Option<Arc<Mutex<Kept>>>,
}

/// One face a set holds, and where it came from.
#[derive(Clone)]
struct Entry {
    /// The file the face is in, shared with every other face of the same file.
    file: Arc<FontFile>,
    /// Which face of the file it is.
    index: usize,
    /// Whether the document, the machine or the crate supplied it.
    source: Source,
    /// The family name, lowercased: what a lookup by name compares, computed once.
    key: String,
    /// The PostScript name, lowercased: the other name a file may state for the same face.
    postscript_key: String,
    /// The family and the PostScript name with the differences a file's `/BaseFont` and a face's own
    /// name disagree on removed, computed once: a lookup is made per font per page over hundreds of
    /// faces, and folding each of them on every query would allocate for every entry it rejects.
    folded: String,
    /// The PostScript name's own folded form, which need not be the family's: a file may state
    /// either name for the same face.
    postscript_folded: String,
    /// What the document states about a face it embeds, which outranks what the file says about
    /// itself: a document that names its own face is the authority on what it is called.
    stated: Option<Stated>,
}

/// What a document states about a face it embeds.
#[derive(Clone)]
struct Stated {
    family: String,
    bold: bool,
    italic: bool,
}

/// Where a face in a set came from, which is the step of the choice it takes part in.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Source {
    /// The document embeds it: chosen only by the name the run states for a slot.
    Document,
    /// A caller supplied it: a face the machine's own scan found, or one of the files
    /// [`Faces::of`] was handed. Chosen when no face the document states draws the unit.
    Machine,
    /// The crate carries it: chosen after the machine's own.
    Carried,
}

impl Entry {
    /// One face of `file`, with its family name prepared for a lookup.
    fn new(file: Arc<FontFile>, index: usize, source: Source, stated: Option<Stated>) -> Self {
        let family = stated.as_ref().map_or_else(
            || file.head(index).family().to_owned(),
            |stated| stated.family.clone(),
        );
        let postscript = file.head(index).postscript();
        Self {
            key: family.to_lowercase(),
            postscript_key: postscript.to_lowercase(),
            folded: crate::font::name::fold_face(&family),
            postscript_folded: crate::font::name::fold_face(postscript),
            file,
            index,
            source,
            stated,
        }
    }

    /// Whether this face is the one `key` states exactly — its family or its PostScript name.
    fn states(&self, key: &str) -> bool {
        self.key == key || self.postscript_key == key
    }

    /// Whether this face is the one `folded` states, with the differences two hands writing one name
    /// disagree on removed.
    fn folds_to(&self, folded: &str) -> bool {
        !folded.is_empty() && (self.folded == folded || self.postscript_folded == folded)
    }

    /// Whether this face is the one `name` states — its family, its PostScript name, or either with
    /// the differences two hands writing one name disagree on removed.
    ///
    /// `key` and `folded` are the query's own forms of the name, computed once for the whole lookup:
    /// this is the one comparison of "the same face", so the face a lookup chooses and the face an
    /// answer says drew a name cannot disagree about what that means.
    fn is_named(&self, key: &str, folded: &str) -> bool {
        self.states(key) || self.folds_to(folded)
    }

    /// Whether the face is the metric-compatible counterpart of `name`, which answers the name
    /// without a substitution ([`carried::StandIn::Counterpart`]).
    fn is_counterpart_of(&self, name: &str) -> bool {
        carried::counterpart(name).is_some_and(|face| self.key.eq_ignore_ascii_case(face))
    }

    /// The family the face is known by.
    fn family(&self) -> &str {
        self.stated.as_ref().map_or_else(
            || self.file.head(self.index).family(),
            |stated| stated.family.as_str(),
        )
    }

    /// The name a refusal names the face by: the name the file was opened under — the family a
    /// document states for a face it embeds, the file's own name for a scanned one, or `font N` for a
    /// caller's list — and the family the face states when the file has no name.
    fn label(&self) -> &str {
        let name = self.file.name();
        if name.is_empty() { self.family() } else { name }
    }

    /// Whether the face is bold.
    fn is_bold(&self) -> bool {
        self.stated.as_ref().map_or_else(
            || self.file.head(self.index).is_bold(),
            |stated| stated.bold,
        )
    }

    /// Whether the face is slanted.
    fn is_italic(&self) -> bool {
        self.stated.as_ref().map_or_else(
            || self.file.head(self.index).is_italic(),
            |stated| stated.italic,
        )
    }

    /// Whether the face states any layout for `script`.
    fn shapes(&self, script: &str) -> bool {
        self.file.shapes(self.index, script)
    }
}

/// One face a document carries, with what the document states about it.
#[derive(Clone)]
pub struct Embedded {
    /// The family the document says the face is.
    pub family: String,
    /// Whether the document says the face is bold.
    pub bold: bool,
    /// Whether the document says the face is slanted.
    pub italic: bool,
    /// The font program, the obfuscation a package may state removed: both arms hand this the bytes
    /// a set can open, whichever form the package stores them in.
    pub bytes: Vec<u8>,
}

/// How a name a file states resolved in a set: the face the name itself, or its counterpart. The two
/// are kept apart because only one of them is a substitution: see [`carried::StandIn::Counterpart`].
pub(crate) enum Matched {
    /// The set holds a face whose family or PostScript name is the stated one.
    Stated(usize),
    /// The set holds the family's metric-compatible counterpart: the name is answered.
    Counterpart(usize),
}

impl Matched {
    /// The face the match drew, and whether it is the counterpart rather than the name itself.
    pub(crate) fn drawn(&self) -> (usize, bool) {
        match *self {
            Self::Stated(index) => (index, false),
            Self::Counterpart(index) => (index, true),
        }
    }
}

impl Faces {
    /// The machine's faces and the crate's own: what a render draws with.
    #[must_use]
    pub fn system() -> &'static Faces {
        static SYSTEM: LazyLock<Faces> = LazyLock::new(|| Faces::from_roots(&system::roots()));
        &SYSTEM
    }

    /// Only the crate's own faces, so a test or a machine with none draws the same picture.
    #[must_use]
    pub fn carried() -> &'static Faces {
        static CARRIED: LazyLock<Faces> = LazyLock::new(|| {
            let mut entries: Vec<Entry> = Vec::new();
            for file in carried::files() {
                for index in 0..file.len() {
                    entries.push(Entry::new(Arc::clone(file), index, Source::Carried, None));
                }
            }
            Faces {
                entries: entries.into(),
                cut_short: false,
                unreadable: Arc::from([]),
                by_key: Arc::new(OnceLock::new()),
                kept: None,
            }
        });
        &CARRIED
    }

    /// The crate's own faces and then the machine's: what a produced PDF draws with.
    ///
    /// The writer's own face draws what it can, so a Latin call's bytes and advances are exactly the
    /// ones the engine has always written; a character that face cannot draw comes from a face the
    /// machine installs. It is [`Faces::system`]'s one scan with the crate's faces moved in front of
    /// the machine's, so a produced PDF and a page view see one machine and read one directory once.
    #[must_use]
    pub fn writer() -> &'static Faces {
        static WRITER: LazyLock<Faces> = LazyLock::new(|| {
            let system = Faces::system();
            let mut entries: Vec<Entry> = system.entries.iter().cloned().collect();
            // A stable sort, so the machine's own order inside each source is the scan's.
            entries.sort_by_key(|entry| u8::from(entry.source != Source::Carried));
            Faces {
                entries: entries.into(),
                cut_short: system.cut_short,
                unreadable: Arc::clone(&system.unreadable),
                by_key: Arc::new(OnceLock::new()),
                kept: None,
            }
        });
        &WRITER
    }

    /// The faces in the stated directories, and the crate's own after them.
    ///
    /// This is how a caller names the roots its picture is drawn from: [`Faces::system`] is the
    /// platform's own directories, [`Faces::carried`] is the crate's own programs alone, and a test
    /// that must pin the set builds it from the directories it states.
    #[must_use]
    pub fn from_roots(roots: &[PathBuf]) -> Faces {
        let scan = system::scan(roots);
        let mut entries: Vec<Entry> = Vec::new();
        for file in scan.files {
            let file = Arc::new(file);
            for index in 0..file.len() {
                entries.push(Entry::new(Arc::clone(&file), index, Source::Machine, None));
            }
        }
        for file in carried::files() {
            for index in 0..file.len() {
                entries.push(Entry::new(Arc::clone(file), index, Source::Carried, None));
            }
        }
        Faces {
            entries: entries.into(),
            cut_short: scan.cut_short,
            unreadable: scan.unreadable.into(),
            by_key: Arc::new(OnceLock::new()),
            kept: None,
        }
    }

    /// Exactly these font files, in this order: a set a test or an instrument states, so that a
    /// picture can be asked for without a machine's own faces entering it.
    #[must_use]
    #[cfg(any(test, feature = "test-support"))]
    pub fn of(files: Vec<Vec<u8>>) -> Faces {
        let mut entries: Vec<Entry> = Vec::new();
        let mut unreadable: Vec<(String, String)> = Vec::new();
        for (number, bytes) in files.into_iter().enumerate() {
            let name = format!("font {}", number.saturating_add(1));
            match FontFile::open(Arc::from(bytes), name.clone()) {
                Ok(file) => {
                    let file = Arc::new(file);
                    for index in 0..file.len() {
                        entries.push(Entry::new(Arc::clone(&file), index, Source::Machine, None));
                    }
                }
                Err(reason) => unreadable.push((name, reason.to_string())),
            }
        }
        Faces {
            entries: entries.into(),
            cut_short: false,
            unreadable: unreadable.into(),
            by_key: Arc::new(OnceLock::new()),
            kept: None,
        }
    }

    /// This set plus the faces a document carries, which outrank everything else.
    ///
    /// The faces it carries are prepended, so the set answers with entries of its own; a document
    /// that carries none is this set for one document.
    #[must_use]
    pub(crate) fn with_document(&self, embedded: Vec<Embedded>) -> Faces {
        // A document carrying none changes nothing about the set, so it is the same set for one
        // document: sharing the entries keeps the render from copying every face it scanned.
        if embedded.is_empty() {
            return self.document();
        }
        let mut entries: Vec<Entry> = Vec::new();
        let mut unreadable: Vec<(String, String)> = self.unreadable.to_vec();
        for face in embedded {
            let stated = Stated {
                family: face.family.clone(),
                bold: face.bold,
                italic: face.italic,
            };
            match FontFile::open(Arc::from(face.bytes), face.family.clone()) {
                Ok(file) => {
                    let file = Arc::new(file);
                    for index in 0..file.len() {
                        entries.push(Entry::new(
                            Arc::clone(&file),
                            index,
                            Source::Document,
                            Some(stated.clone()),
                        ));
                    }
                }
                Err(reason) => unreadable.push((face.family, reason.to_string())),
            }
        }
        entries.extend(self.entries.iter().cloned());
        Faces {
            entries: entries.into(),
            cut_short: self.cut_short,
            unreadable: unreadable.into(),
            by_key: Arc::new(OnceLock::new()),
            kept: Some(Arc::new(Mutex::new(Kept::default()))),
        }
    }

    /// This set for one document: it keeps what it works out while it draws (the module's *what one
    /// drawing keeps*) and drops it with the set. A set that already keeps is answered as it stands,
    /// so the arm that draws a document with faces it added itself keeps those.
    #[must_use]
    pub(crate) fn document(&self) -> Faces {
        if self.kept.is_some() {
            return self.clone();
        }
        Faces {
            kept: Some(Arc::new(Mutex::new(Kept::default()))),
            ..self.clone()
        }
    }

    /// What this set keeps while it draws: the document's keep for a set built for one, and a keep
    /// that lasts the call for a set the process shares.
    fn with_kept<R>(&self, draw: impl FnOnce(&mut Kept) -> R) -> R {
        match &self.kept {
            Some(kept) => draw(
                &mut kept
                    .lock()
                    .unwrap_or_else(std::sync::PoisonError::into_inner),
            ),
            None => draw(&mut Kept::default()),
        }
    }

    /// The family name of every face, in the order the set holds them.
    #[must_use]
    #[cfg(any(test, feature = "test-support"))]
    pub fn names(&self) -> Vec<String> {
        self.entries
            .iter()
            .map(|entry| entry.family().to_owned())
            .collect()
    }

    /// One digest over every face's family, PostScript name, weight, slant and file, sorted.
    ///
    /// The digest is the set's identity: two sets holding the same faces answer the same digest
    /// whatever order they were built in, and a set holding one more face answers another one. Each
    /// line states the digest of the file the face is in, so a machine whose copy of a face is
    /// another version answers another digest — which is what makes a picture that depends on the
    /// machine's own files detectable rather than silent. Reading the files is why this is not the
    /// cheap accessor: the scan reads heads and nothing else, and [`Faces::names`] is the identity a
    /// caller can have without reading a byte. The first call reads every file the set holds once,
    /// and the digest of each is kept; [`Faces::writer`] and [`Faces::system`] share the same files,
    /// so the second of the two is nearly free.
    #[must_use]
    #[cfg(any(test, feature = "test-support"))]
    pub fn digest(&self) -> String {
        use sha2::Digest as _;
        let mut lines: Vec<String> = self
            .entries
            .iter()
            .map(|entry| {
                format!(
                    "{}\u{1}{}\u{1}{}\u{1}{}\u{1}{}",
                    entry.family(),
                    entry.file.head(entry.index).postscript(),
                    u8::from(entry.is_bold()),
                    u8::from(entry.is_italic()),
                    entry.file.digest()
                )
            })
            .collect();
        lines.sort_unstable();
        let mut hasher = sha2::Sha256::new();
        for line in &lines {
            sha2::Digest::update(&mut hasher, line.as_bytes());
            sha2::Digest::update(&mut hasher, b"\n");
        }
        format!("{:x}", sha2::Digest::finalize(hasher))
    }

    /// The SHA-256 of the file the face at `face` is in, in hexadecimal, computed once and cached.
    ///
    /// This is what pins the faces a page actually drew with: a caller that reads the face indices
    /// from the segments a page returns records each one's file, so two runs of the same page are
    /// compared by the faces that decided its picture rather than by a directory that may hold
    /// hundreds more.
    ///
    /// An index the set does not hold answers the empty digest rather than panicking: the index is
    /// the caller's, and a caller that kept one across a set rebuilt without that face must be told
    /// nothing rather than taken down.
    #[must_use]
    #[cfg(any(test, feature = "test-support"))]
    pub fn face_digest(&self, face: usize) -> String {
        self.entries
            .get(face)
            .map_or_else(String::new, |entry| entry.file.digest().to_owned())
    }

    /// Whether the scan that built this set was cut short.
    #[must_use]
    pub fn cut_short(&self) -> bool {
        self.cut_short
    }

    /// The files the set could not read: each one's name and what about it cannot be read.
    #[must_use]
    pub fn unreadable(&self) -> Vec<(String, String)> {
        self.unreadable.to_vec()
    }

    /// The index of the face the crate carries under `family`, if the set holds it.
    ///
    /// A caller that states a face of the crate's own — the writer, whose runs name it — asks for the
    /// entry its own bytes are in rather than for a name the machine might also state.
    #[must_use]
    pub(crate) fn carried_index(&self, family: &str) -> Option<usize> {
        self.entries
            .iter()
            .position(|entry| entry.source == Source::Carried && entry.family() == family)
    }

    /// The family name of the face at `face`, and the empty name for an index the set does not
    /// hold: the index is a caller's, so it is answered rather than indexed with.
    #[must_use]
    pub(crate) fn name(&self, face: usize) -> &str {
        self.entries.get(face).map_or("", Entry::family)
    }

    /// The face at `face`, parsed: what a page that draws with it embeds. An index the set does not
    /// hold is refused as a face that cannot be read, which is what a page drawing with it does.
    ///
    /// A face this drawing has already parsed is answered from what it keeps; the face itself is
    /// held by the file it is in, so a file the process's budget does not keep is parsed for this
    /// call alone.
    pub(crate) fn face(&self, face: usize) -> Result<Arc<Face>, super::FontError> {
        self.with_kept(|kept| kept.face(self, face))
    }

    /// The face at `face` parsed from its file, whatever this drawing has already parsed: what the
    /// keep asks for.
    fn parse(&self, face: usize) -> Result<Arc<Face>, super::FontError> {
        let entry = self
            .entries
            .get(face)
            .ok_or(super::FontError::Malformed("the set holds no such face"))?;
        entry.file.face(entry.index)
    }

    /// What the process keeps parsed: the files whose bytes it has kept, and how many bytes they
    /// take. It is the whole process's accounting, not this set's, so it is read after a page has
    /// drawn rather than as a statement about the set.
    #[must_use]
    #[cfg(any(test, feature = "test-support"))]
    pub fn retained() -> (usize, usize) {
        system::retained()
    }

    /// How many faces this set's drawing has parsed: what a document's keep is measured by, since a
    /// face it kept is not parsed again however many units ask for it.
    #[must_use]
    #[cfg(any(test, feature = "test-support"))]
    pub fn parsed(&self) -> usize {
        self.with_kept(|kept| kept.parsed)
    }

    /// The face a stated name resolves to as a *program*: the family or PostScript name the set
    /// holds, else its metric-compatible counterpart ([`carried::StandIn::Counterpart`]).
    ///
    /// This is the resolution the PDF arm applies to a font the file names and does not embed, where
    /// the question is which program draws the file's codes. A carried face of the family's class is
    /// not an answer to it: that is the per-character fallback a run's text takes
    /// ([`Faces::named_candidates`]), and a face of another program draws neither a simple font's
    /// character codes nor a composite font's glyph numbers as the program they name does, where the
    /// counterpart states that program's own advances and shape. The member of the stated weight and
    /// slant is taken where the set holds one, and the regular member otherwise.
    pub(crate) fn face_named(&self, name: &str, bold: bool, italic: bool) -> Option<Matched> {
        let name = crate::support::without_subset_prefix(name);
        if name.is_empty() {
            return None;
        }
        // A file's `/BaseFont` and a face's own family are written by different hands: the file says
        // `SongtiSC-Regular` where the machine installs the family `Songti SC`, and the question is
        // the same one. Only a name that finds nothing exactly is folded, so an exact match is never
        // displaced by a looser one — and each pass asks the predicate [`Entry::is_named`] composes,
        // so the face chosen here and the face an answer says drew the name are one comparison.
        let key = name.to_lowercase();
        let folded = crate::font::name::fold_face(name);
        if let Some(index) = self.best_where(|entry| entry.states(&key), bold, italic) {
            return Some(Matched::Stated(index));
        }
        if let Some(index) = self.best_where(|entry| entry.folds_to(&folded), bold, italic) {
            return Some(Matched::Stated(index));
        }
        match carried::stand_in(name) {
            carried::StandIn::Counterpart(face) => self
                .best(self.held(&face.to_lowercase()), bold, italic)
                .map(Matched::Counterpart),
            carried::StandIn::Class(_) => None,
        }
    }

    /// The best face of the machine's and the crate's own that `test` accepts, ranked as the choice
    /// ranks them. A face the document embeds is not a candidate: it is chosen by the name a run
    /// states, and a file's `/BaseFont` is not one.
    fn best_where(&self, test: impl Fn(&Entry) -> bool, bold: bool, italic: bool) -> Option<usize> {
        let candidates: Vec<usize> = self
            .entries
            .iter()
            .enumerate()
            .filter(|(_, entry)| entry.source != Source::Document && test(entry))
            .map(|(index, _)| index)
            .collect();
        self.best(candidates, bold, italic)
    }

    /// Whether the face at `index` answers the name `name`: it is the face the name states, or its
    /// counterpart. [`Entry::is_named`] is the comparison [`Faces::face_named`] makes, so an answer
    /// that says which face drew a name agrees with the face it chose for it.
    pub(crate) fn drew_named(&self, index: usize, name: &str) -> bool {
        let Some(entry) = self.entries.get(index) else {
            return false;
        };
        let name = crate::support::without_subset_prefix(name);
        if name.is_empty() {
            return false;
        }
        entry.is_named(&name.to_lowercase(), &crate::font::name::fold_face(name))
            || entry.is_counterpart_of(name)
    }

    /// The best of `held` for a requested weight and slant, or nothing when the set holds none.
    fn best(&self, mut held: Vec<usize>, bold: bool, italic: bool) -> Option<usize> {
        held.sort_by_key(|index| style_rank(&self.entries[*index], bold, italic));
        held.first().copied()
    }

    /// The first face the set ranks for `script`, or nothing when it ranks none.
    ///
    /// The ranking is the page view's own ([`Faces::ranked`]), so it is the ranked face for a query
    /// that states no name at all. A caller that needs a face able to draw a given character asks
    /// [`Placing::place`], which is the order a page walks.
    pub(crate) fn face_for_script(
        &self,
        script: &'static str,
        bold: bool,
        italic: bool,
    ) -> Option<usize> {
        self.ranked(script, bold, italic).into_iter().next()
    }

    /// The bytes of the file the face at `face` is in, and the face's index inside that file.
    ///
    /// This is what a PDF renderer hands hayro for a font the file does not embed: the whole file,
    /// because a collection states its members at offsets hayro reads from the same bytes. The index
    /// is the face's own position in the collection, not its position among the members the scan could
    /// read.
    pub(crate) fn font_data(&self, face: usize) -> Option<(Arc<[u8]>, u32)> {
        let entry = self.entries.get(face)?;
        let bytes = entry.file.bytes().ok()?;
        let index = u32::try_from(entry.file.file_index(entry.index)).ok()?;
        Some((bytes, index))
    }

    /// [`FontFile::maps`](super::system::FontFile::maps) of the face's own file: whether it states
    /// any character of `character`'s block, or `None` when no map can answer.
    fn maps(&self, face: usize, character: char) -> Option<bool> {
        let entry = self.entries.get(face)?;
        entry.file.maps(entry.index, character)
    }

    /// The file the face at `face` is in: an identity every face of one collection shares, and the
    /// bytes it holds — what a page's parse budget charges.
    ///
    /// The length is the one the file stated when it was scanned, so charging a page for the faces it
    /// parses never reads a file it will not parse.
    pub(crate) fn file_of(&self, face: usize) -> Option<(usize, usize)> {
        let entry = self.entries.get(face)?;
        let id = Arc::as_ptr(&entry.file) as usize;
        Some((id, entry.file.length()))
    }
}

/// What one document's drawing keeps, and the bounds it keeps them within.
///
/// Every keep is bounded — the faces by the bytes one drawing may keep parsed, the families resolved
/// for a run's slots by the slots, the stated names by the names the document's runs state, the
/// orders and the rankings by the set's own families and by the scripts, the decisions by the count
/// one document may keep — and none of them decides the picture: a face or a decision past its bound
/// is parsed or made again, and the same text is drawn in the same face whatever is kept.
#[derive(Default)]
struct Kept {
    /// The faces read so far, by their entry: the face itself when its bytes fit the keep, `None` for
    /// one read and dropped past it, and what about it cannot be read for one that cannot be.
    faces: BTreeMap<usize, Result<Option<Arc<Face>>, super::FontError>>,
    /// The files those reads are charged for.
    charged: Charged,
    /// How many faces this document read from their file: one it keeps is answered without another
    /// read, which is what a test reads to tell a face kept for the document from one read again.
    #[cfg(any(test, feature = "test-support"))]
    parsed: usize,
    /// The pools ranked for a script and a style.
    rankings: Rankings,
    /// The last family the choice resolved in each of a run's slots: a run's units name one family per
    /// slot, so a run of mixed Latin and East Asian text resolves each once rather than once per unit.
    named: BTreeMap<Slot, Resolved>,
    /// The order the choice walks for a unit, by what the run states and the unit's script and style,
    /// and the position of each in `orders`.
    walked: BTreeMap<Order, usize>,
    /// Each order, holding only the run's own faces: the pools it walks after them are the ranking of
    /// its script and style, shared by every order of that script and style.
    orders: Vec<Candidates>,
    /// The decision made for a unit, by the order it was made in, whether it was a placeholder run,
    /// and the unit's characters: what the walk answered, kept while the count the vocabulary states
    /// allows.
    decisions: BTreeMap<(usize, bool, Vec<char>), Decision>,
    /// What each family a run states means to [`Faces::say`], by the spelling stated: a run says one
    /// family on every unit, so the name's lookup forms and what the set holds under them are worked
    /// out once for the document rather than once for each unit.
    said: BTreeMap<String, Said>,
}

/// What a stated family name means to [`Faces::say`]: the forms the set looks the name up by and the
/// faces it holds under them.
struct Said {
    /// The name the set looks faces up by: without a subset prefix and lowercased.
    key: String,
    /// The name without its subset prefix, as the set compares and names it.
    stripped: String,
    /// The name with the differences two hands writing one name disagree on removed.
    folded: String,
    /// The document's own embedded faces of the name.
    embedded: Arc<[usize]>,
    /// Whether the set holds a face of the name other than the document's own embedding.
    held: bool,
    /// Whether the set holds any face under the name.
    holds: bool,
}

/// What an order is walked for: the family the run states for the unit's slot — empty for a name the
/// set does not hold, so every such name walks the same order — whether the engine chose the family
/// for itself, whether the run stated one at all, and the unit's script and the run's style.
#[derive(PartialEq, Eq, PartialOrd, Ord)]
#[expect(
    clippy::struct_excessive_bools,
    reason = "the family, whose choice it was, and the style are the key"
)]
struct Order {
    /// The family name, in the spelling the set resolves names in.
    family: String,
    /// Whether the engine chose the family for itself, rather than the document stating it.
    carried: bool,
    /// Whether the run stated the family at all.
    stated: bool,
    script: &'static str,
    bold: bool,
    italic: bool,
}

/// The candidates one order walks, in order: the faces the run names, then the pools ranked for the
/// unit's script and style.
#[derive(Clone)]
struct Candidates {
    named: Arc<[usize]>,
    ranking: Arc<[usize]>,
}

/// The family the choice last resolved, and the faces the set holds under it.
struct Resolved {
    name: String,
    carried: bool,
    bold: bool,
    italic: bool,
    held: Arc<[usize]>,
}

/// What the walk answered for one unit: the face that draws it, if one does, and what the candidates
/// it asked said about themselves. What the choice says about the run's own name is not kept, because
/// that sentence names the family the run stated and two runs naming different families walk one
/// order.
#[derive(Clone)]
struct Decision {
    chosen: Option<usize>,
    said: Vec<Event>,
}

impl Kept {
    /// The face at `index` of `faces`, read for this document: kept while its bytes fit the bound, and
    /// read for the call that asks past it. A face that cannot be read is answered with what about it
    /// cannot be, once.
    fn face(&mut self, faces: &Faces, index: usize) -> Result<Arc<Face>, super::FontError> {
        match self.faces.get(&index) {
            Some(Ok(Some(held))) => return Ok(Arc::clone(held)),
            Some(Err(error)) => return Err(*error),
            _ => {}
        }
        self.ask(faces, index, true)
    }

    /// Whether the face at `index` can be read at all, asking it only where nothing is known about it
    /// yet: the answer only decides whether a face passed over is named for being unreadable, so the
    /// read costs the keep nothing.
    fn readable(&mut self, faces: &Faces, index: usize) -> bool {
        match self.faces.get(&index) {
            Some(Ok(_)) => true,
            Some(Err(_)) => false,
            None => self.ask(faces, index, false).is_ok(),
        }
    }

    /// Reads the face at `index` and records what it answered — the face itself where `keep` and its
    /// bytes fit the bound, `None` for one read and dropped — answering the face either way.
    fn ask(
        &mut self,
        faces: &Faces,
        index: usize,
        keep: bool,
    ) -> Result<Arc<Face>, super::FontError> {
        let parsed = faces.parse(index);
        #[cfg(any(test, feature = "test-support"))]
        {
            self.parsed += 1;
        }
        match &parsed {
            Ok(face) => {
                let held = (keep && self.charged.fits(faces, index)).then(|| Arc::clone(face));
                self.faces.insert(index, Ok(held));
            }
            Err(error) => {
                self.faces.insert(index, Err(*error));
            }
        }
        parsed
    }

    /// Whether the face at `index` may be passed over for `character`: only a face whose map states no
    /// character of the character's block can be, and a default ignorable — which a face places
    /// without drawing — is placed by every face.
    ///
    /// A face that cannot be read is asked, which is how the answer names it however little it could
    /// have drawn, so a face passed over is read once for the document first.
    fn skips(&mut self, faces: &Faces, index: usize, character: char) -> bool {
        if unicode::is_default_ignorable(character) {
            return false;
        }
        match self.faces.get(&index) {
            // A face that is held answers for itself.
            Some(Ok(Some(face))) => return !places(face, character),
            // A face read and not held — dropped past the byte keep, or read only to answer whether
            // it can be read at all — is still asked where its map does not rule it out.
            Some(Ok(None)) => return faces.maps(index, character) == Some(false),
            Some(Err(_)) => return false,
            None => {}
        }
        if faces.maps(index, character) != Some(false) {
            return false;
        }
        self.readable(faces, index)
    }

    /// The faces `faces` holds under `name` in `slot`, resolved once for a run's units.
    fn named(
        &mut self,
        faces: &Faces,
        slot: Slot,
        name: &str,
        bold: bool,
        italic: bool,
        carried: bool,
    ) -> Arc<[usize]> {
        if let Some(last) = self.named.get(&slot)
            && last.name == name
            && last.carried == carried
            && last.bold == bold
            && last.italic == italic
        {
            return Arc::clone(&last.held);
        }
        let held: Arc<[usize]> = faces
            .named_candidates(name, slot, bold, italic, carried)
            .0
            .into();
        self.named.insert(
            slot,
            Resolved {
                name: name.to_owned(),
                carried,
                bold,
                italic,
                held: Arc::clone(&held),
            },
        );
        held
    }

    /// What `stated` means to [`Faces::say`], derived once for the name and kept for the document.
    fn said(&mut self, faces: &Faces, stated: &str) -> &Said {
        self.said.entry(stated.to_owned()).or_insert_with(|| {
            let stripped = crate::support::without_subset_prefix(stated).to_owned();
            let key = stripped.to_lowercase();
            let keyed = faces.keyed(&key);
            let embedded: Arc<[usize]> = keyed
                .iter()
                .copied()
                .filter(|&at| faces.entries[at].source == Source::Document)
                .collect::<Vec<_>>()
                .into();
            Said {
                folded: crate::font::name::fold_face(&stripped),
                held: keyed.len() > embedded.len(),
                holds: !keyed.is_empty(),
                embedded,
                key,
                stripped,
            }
        })
    }
}

/// The face a document's text is drawn in, one character at a time, with what the caller has already
/// parsed and ranked.
///
/// The order is asked once per character, and every question walks the same names and the same
/// ranked pools: the candidates are resolved once per font by the caller, a pool is ranked once per
/// script and style, and a face is parsed once per `Placing`. The PDF arm shares one across the pages
/// of a document, so a face a page draws with is read once however many pages ask; a page of a
/// hundred thousand characters therefore costs its own item bound rather than a scan of the set and a
/// parse for every one of them, and a face the process's budget does not keep is still parsed at most
/// once for the document.
pub(crate) struct Placing<'a> {
    /// The set the page draws from.
    faces: &'a Faces,
    /// The faces parsed so far, or `None` for one that cannot be read or whose budget refused it.
    parsed: BTreeMap<usize, Option<Arc<Face>>>,
    /// The files whose bytes the parses so far are charged for.
    charged: Charged,
    /// The ranked pools, by script and style.
    rankings: Rankings,
}

impl<'a> Placing<'a> {
    pub(crate) fn new(faces: &'a Faces) -> Self {
        Self {
            faces,
            parsed: BTreeMap::new(),
            charged: Charged::default(),
            rankings: Rankings::default(),
        }
    }

    /// The faces the document's names for one font resolve to, in the order the choice tries them:
    /// each name's own copies, then the named family or the face that stands in for it, deduplicated,
    /// and what the page charges for resolving them — a scan of the set's entries per lookup.
    ///
    /// The page resolves each font's names once, and every character of that font walks the same
    /// list: the cost is the page's own font bound times the set's size, not one scan per character.
    /// The caller charges it to the page's work bound like a face test, because it is work a page of
    /// many composite fonts would otherwise do without limit.
    pub(crate) fn named(&self, names: &[&str], bold: bool, italic: bool) -> (Vec<usize>, usize) {
        let mut order: Vec<usize> = Vec::new();
        let mut seen: BTreeSet<usize> = BTreeSet::new();
        let mut asked = 0;
        for name in names {
            let (candidates, scans) =
                self.faces
                    .named_candidates(name, Slot::Latin, bold, italic, false);
            asked += scans;
            for index in candidates {
                if seen.insert(index) {
                    order.push(index);
                }
            }
        }
        (order, asked)
    }

    /// The face the settled order reaches first for `character` — `named` first, then the ranked
    /// pools of the character's script — and how many faces it asked.
    ///
    /// The walk is the module's rule and the same one [`Faces::choose`] walks: the faces the document
    /// carries under a name, the family the name resolves to or the face that stands in for it, then
    /// the ranked pools. A face that cannot place the character does not stop the walk, which is what
    /// makes a PDF whose composite font is named after a family the set holds but cannot draw a
    /// character agree with the Office arm drawing the same character under the same set.
    pub(crate) fn place(
        &mut self,
        character: char,
        named: &[usize],
        bold: bool,
        italic: bool,
    ) -> (Option<Reached>, usize) {
        self.walk(named, unicode::script(character), bold, italic, |face| {
            places(face, character).then(|| face.glyph(character).unwrap_or(Face::NO_GLYPH))
        })
    }

    /// The face the same order reaches first for a code whose map states `characters` — several of
    /// them, which a face draws only when its own layout forms them into one glyph — and the glyph
    /// that draws them.
    ///
    /// A face that draws them as several glyphs is not a face that draws the code: the page would show
    /// glyphs the file never stated, which is the picture lying about the text. When no face forms them
    /// into one glyph but a face places every character, [`Sequence::Several`] says so: one position
    /// holds one glyph, so the statement is the page's loss rather than the file's silence.
    pub(crate) fn place_sequence(
        &mut self,
        characters: &[char],
        named: &[usize],
        bold: bool,
        italic: bool,
    ) -> (Sequence, usize) {
        let mut several = false;
        let (placed, asked) =
            self.walk(
                named,
                script_of(characters),
                bold,
                italic,
                |face| match ligature(face, characters) {
                    Formed::One(glyph) => Some(glyph),
                    Formed::Several => {
                        several = true;
                        None
                    }
                    Formed::Unknown => None,
                },
            );
        // A face that places every character but forms them into several is the page's loss rather
        // than a box: the statement is text the page cannot hold at one position.
        if several && placed.as_ref().is_none_or(|reached| reached.glyph == 0) {
            (Sequence::Several, asked)
        } else {
            let sequence = placed.map_or(Sequence::None, Sequence::One);
            (sequence, asked)
        }
    }

    /// The walk both of the above share: the document's names for the font, then the ranked pools of
    /// the script the text is in, asking each face in turn until one answers with a glyph. A
    /// statement no face places falls to the first face that can be read, as that face's missing
    /// glyph ([`Reached::glyph`] zero): the box an editor shows, at the glyph's own advance, rather
    /// than a hole.
    fn walk(
        &mut self,
        named: &[usize],
        script: &'static str,
        bold: bool,
        italic: bool,
        mut ask: impl FnMut(&Face) -> Option<u16>,
    ) -> (Option<Reached>, usize) {
        let mut asked = 0;
        let mut readable: Option<Reached> = None;
        for &index in named {
            asked += 1;
            if let Some(placed) = self.asking(index, &mut ask) {
                return (Some(placed), asked);
            }
            if readable.is_none() {
                readable = self.reading(index);
            }
        }
        let ranking = self.rankings.of(self.faces, script, bold, italic);
        for &index in ranking.iter() {
            asked += 1;
            if let Some(placed) = self.asking(index, &mut ask) {
                return (Some(placed), asked);
            }
            if readable.is_none() {
                readable = self.reading(index);
            }
        }
        (readable, asked)
    }

    /// The face at `index`, parsed for this page, when it answers `ask`.
    fn asking(
        &mut self,
        index: usize,
        ask: &mut impl FnMut(&Face) -> Option<u16>,
    ) -> Option<Reached> {
        let held = self.face(index)?;
        let glyph = ask(&held)?;
        Some(Reached {
            face: index,
            held,
            glyph,
        })
    }

    /// The face at `index` parsed for this page, as the face a statement no candidate places is
    /// drawn in: its missing glyph.
    fn reading(&mut self, index: usize) -> Option<Reached> {
        let held = self.face(index)?;
        Some(Reached {
            face: index,
            held,
            glyph: 0,
        })
    }

    /// The face at `index` parsed for this caller, or `None` when it cannot be read or the caller's
    /// own budget refused to parse it.
    ///
    /// One `Placing` keeps at most `render.faces_retained_bytes_max` of font files parsed and charges
    /// a file once however many of its faces it parses. A face past the budget is not parsed at all,
    /// so the character it would have drawn is named rather than costing a parse per character.
    fn face(&mut self, index: usize) -> Option<Arc<Face>> {
        if let Some(parsed) = self.parsed.get(&index) {
            return parsed.clone();
        }
        let fits = self.charged.fits(self.faces, index);
        let parsed = fits.then(|| self.faces.face(index).ok()).flatten();
        self.parsed.insert(index, parsed.clone());
        parsed
    }
}

/// The bytes of font files one drawing keeps parsed, charged once per file.
#[derive(Default)]
struct Charged {
    files: BTreeSet<usize>,
    bytes: usize,
}

impl Charged {
    /// Whether the file the face at `index` is in fits the bytes one drawing may keep parsed,
    /// charging it the first time: a file is charged once however many of its faces are parsed.
    fn fits(&mut self, faces: &Faces, index: usize) -> bool {
        let Some((file, length)) = faces.file_of(index) else {
            return false;
        };
        if self.files.contains(&file) {
            return true;
        }
        if self.bytes.saturating_add(length)
            > crate::vocabulary::vocabulary()
                .render
                .faces_retained_bytes_max
        {
            return false;
        }
        self.bytes += length;
        self.files.insert(file);
        true
    }
}

/// The pools ranked for a script and a style, ranked once for the drawing that asks and shared: a
/// ranking is a fact about the set and the style, not about one character or one page.
#[derive(Default)]
struct Rankings(BTreeMap<(&'static str, bool, bool), Arc<[usize]>>);

impl Rankings {
    /// The pool ranked for `script` and the style, ranked the first time it is asked for.
    fn of(
        &mut self,
        faces: &Faces,
        script: &'static str,
        bold: bool,
        italic: bool,
    ) -> Arc<[usize]> {
        if let Some(ranking) = self.0.get(&(script, bold, italic)) {
            return Arc::clone(ranking);
        }
        let ranking: Arc<[usize]> = faces.ranked(script, bold, italic).into();
        self.0.insert((script, bold, italic), Arc::clone(&ranking));
        ranking
    }
}

/// One candidate a walk asked, and what it answered: how many of the unit's characters it places,
/// and the face as parsed — kept so the characters it cannot draw are named without reading it a
/// second time.
struct Asked {
    index: usize,
    held: Result<Arc<Face>, super::FontError>,
    placed: usize,
}

/// The face the order reached for one character, and that face parsed: what a page draws the
/// character with, without asking the set for the face a second time.
pub(crate) struct Reached {
    /// The face's index in the set, which is what an answer names it by.
    pub(crate) face: usize,
    /// The face itself.
    pub(crate) held: Arc<Face>,
    /// The glyph of that face that draws the character, [`Face::NO_GLYPH`] when the face places it
    /// but draws nothing for it — a space, or a default ignorable — and zero when no face places the
    /// character and the face's missing glyph draws its box.
    pub(crate) glyph: u16,
}

/// What the face order answered for a code whose map states several characters.
pub(crate) enum Sequence {
    /// One face forms them into one glyph: what the page states at the code's index.
    One(Reached),
    /// Faces place every character, but none forms them into one glyph: the code needs more than one
    /// glyph at one position, which a page cannot hold.
    Several,
    /// No face places every character.
    None,
}

/// The script `characters` is in, for the pool the face order ranks: the script of its first
/// character, which is the one a ligature or a syllable is broken and ranked in.
fn script_of(characters: &[char]) -> &'static str {
    characters
        .first()
        .map_or("Unknown", |character| unicode::script(*character))
}

/// What a face's own layout makes of the characters a code states.
enum Formed {
    /// One glyph draws them all: what the page states at the code's index.
    One(u16),
    /// The face places every character and draws them as several glyphs, which one position cannot
    /// hold.
    Several,
    /// The face does not place every character, or its shaper was cut short: nothing is known about
    /// whether it would form them into one glyph.
    Unknown,
}

/// What a face draws `characters` with when its own layout forms them into one — a ligature, or a
/// composed character.
///
/// The file states the code, so the face's own ligature is what the page must draw: the document's
/// ligature setting is not consulted, because the file already decided that these characters are one
/// glyph.
fn ligature(face: &Face, characters: &[char]) -> Formed {
    if face.is_placeholder() || !characters.iter().all(|character| places(face, *character)) {
        return Formed::Unknown;
    }
    let shaped = shape::shape(
        face,
        characters,
        0..characters.len(),
        script_of(characters),
        // The size states the advance, not the glyph: any size answers the same glyphs.
        1.0,
        shape::Options {
            kerning: false,
            ligatures: true,
            missing: false,
            // The direction the code runs in, which is what decides which glyph of a cursive pair
            // carries the attachment.
            direction: characters
                .iter()
                .find_map(|character| Direction::of(*character))
                .unwrap_or(Direction::Ltr),
        },
        &shape::Work::new(),
    );
    if shaped.cut_short {
        return Formed::Unknown;
    }
    match &shaped.glyphs[..] {
        [glyph] if glyph.id != 0 => Formed::One(glyph.id),
        // A statement that shapes to nothing, or to the missing glyph alone, is one the face cannot
        // draw — not one that needs several glyphs at one position.
        [] | [_] => Formed::Unknown,
        _ => Formed::Several,
    }
}

/// One run, chosen: the characters it holds, the stretches each face draws, the characters nothing
/// draws, and the budget its shaping spends.
struct Shaped {
    /// The run's characters, as the document states them.
    characters: Vec<char>,
    /// One stretch per run of consecutive units the same face draws.
    stretches: Vec<(Range<usize>, usize)>,
    /// The characters no face draws.
    undrawn: BTreeSet<char>,
    /// The shaper's own budget for the run.
    work: shape::Work,
}

/// One stretch of a visual run, shaped: the face it is drawn in, the boundary it ends on, and the
/// glyphs the shaper answered for it.
struct Piece {
    /// The entry of the face the stretch is drawn in.
    face: usize,
    /// One past the stretch's last character: the boundary its last unit ends on.
    end: usize,
    /// The glyphs the shaper answered, in logical order.
    glyphs: Vec<shape::Glyph>,
}

/// The advance of the glyphs `pieces` place, with `spacing` added after each placed glyph: a glyph
/// the placer skips draws nothing and moves nothing, so counting its advance would measure a run
/// wider than it is.
fn advance(characters: &[char], pieces: &[Piece], spacing: f64) -> f64 {
    pieces
        .iter()
        .flat_map(|piece| piece.glyphs.iter())
        .filter(|glyph| placed_glyph(characters, glyph))
        .map(|glyph| glyph.advance + spacing)
        .sum()
}

/// Add the advance of the glyphs `pieces` place to `widths` at the boundary the unit they draw ends
/// on: a unit — a grapheme cluster, a joining run, an Indic syllable — ends where the next one
/// begins, and the last unit of a stretch where the stretch ends. A sign drawn ahead of its consonant
/// therefore books with it rather than at a boundary of its own.
fn accumulate(characters: &[char], pieces: &[Piece], spacing: f64, widths: &mut [f64]) {
    // The glyphs are drawn a unit after another, so walking them backwards carries each unit's end
    // into the one before it; a stretch's last unit ends where the stretch does, which is not where
    // the next stretch begins when a character between them is drawn by no face.
    for piece in pieces.iter().rev() {
        let mut boundary = piece.end;
        let mut unit = None;
        for glyph in piece.glyphs.iter().rev() {
            match unit {
                Some(start) if start != glyph.unit => {
                    boundary = start;
                    unit = Some(glyph.unit);
                }
                None => unit = Some(glyph.unit),
                _ => {}
            }
            if placed_glyph(characters, glyph) {
                widths[boundary] += glyph.advance + spacing;
            }
        }
    }
}

// ── the choice ─────────────────────────────────────────────────────────────────────────────────

/// The face names one run states, by the three slots a Word or PowerPoint run holds.
#[derive(Clone, Debug, Default, PartialEq)]
pub(crate) struct Named {
    /// The run's Latin face.
    pub latin: Option<String>,
    /// The run's East Asian face.
    pub east_asian: Option<String>,
    /// The run's complex-script face.
    pub complex: Option<String>,
    /// Whether these names are the engine's own choice rather than the document's. The face the crate
    /// carries under the name is then the one drawn, so a picture the engine draws for itself — an
    /// equation's symbols — is the same whatever the machine installed under that name.
    pub carried: bool,
}

/// One run of text to draw.
#[expect(
    clippy::struct_excessive_bools,
    reason = "a run states four independent settings, and each is the document's own bit"
)]
pub(crate) struct Run<'a> {
    /// The text, as the document states it.
    pub text: &'a str,
    /// The face names the run states, by slot.
    pub named: &'a Named,
    /// Whether the run is bold.
    pub bold: bool,
    /// Whether the run is slanted.
    pub italic: bool,
    /// The direction the run is drawn in.
    pub direction: Direction,
    /// Whether the document states its kerning on.
    pub kerning: bool,
    /// Whether the document states its ligatures on.
    pub ligatures: bool,
    /// Letter spacing, in points, added after each character's own advance.
    pub letter_spacing_pt: f64,
    /// Whether every character is a placeholder box: the run draws its face's missing glyph and
    /// names no character as undrawn.
    pub missing: bool,
}

/// The name a run states for `slot`: its own, else the run's Latin name, which is what a run that
/// states no East Asian or complex-script face draws those characters with — and whether that name is
/// the engine's own choice rather than the document's.
fn named_for(named: &Named, slot: Slot) -> Option<(&str, bool)> {
    let name = match slot {
        Slot::Latin => named.latin.as_deref(),
        Slot::EastAsian => named.east_asian.as_deref().or(named.latin.as_deref()),
        Slot::Complex => named.complex.as_deref().or(named.latin.as_deref()),
    };
    name.map(|name| (name, named.carried))
}

/// The face a slot draws in when the run states none: the layout's own defaults, read from their one
/// home. The complex slot takes the Latin default, because there is one default for
/// everything that is not East Asian.
fn default_family(slot: Slot) -> &'static str {
    match slot {
        Slot::EastAsian => FALLBACK_EAST_ASIAN_FAMILY,
        Slot::Latin | Slot::Complex => DEFAULT_FAMILY,
    }
}

/// How well a face's weight and slant answer the run's: the exact member first, then the regular one,
/// then a member of another style, which is drawn with the weight or the lean synthesised.
fn style_rank(entry: &Entry, bold: bool, italic: bool) -> u8 {
    match (entry.is_bold(), entry.is_italic()) {
        (b, i) if b == bold && i == italic => 0,
        (false, false) => 1,
        _ => 2,
    }
}

/// Whether a face places `character`: it draws an outline for it, or the character is one a face
/// places and never draws — a blank with an advance, or a default ignorable, which is not drawn at
/// all and so cannot be missing from a face. A placeholder face places nothing: every glyph it states
/// is a box, and a box is not the character the document asked for.
pub(crate) fn places(face: &Face, character: char) -> bool {
    if face.is_placeholder() {
        return false;
    }
    if unicode::is_default_ignorable(character) {
        return true;
    }
    face.glyph(character).is_some() || (character.is_whitespace() && face.mapped(character) != 0)
}

/// The face's ascent, its descent and the gap it states between one line and the next, at
/// `size_pt`: the first two positive.
fn vertical(face: &Face, size_pt: f64) -> (f64, f64, f64) {
    let em = f64::from(face.units_per_em());
    (
        f64::from(face.ascender()) * size_pt / em,
        -f64::from(face.descender()) * size_pt / em,
        f64::from(face.line_gap()) * size_pt / em,
    )
}

/// Whether a shaped glyph places anything on the page: the missing glyph places the face's box and
/// takes its advance, and a character that is never drawn — a joiner, a direction mark — places
/// nothing even when the face maps it. A glyph that places nothing advances nothing either, which is
/// why the run's own advance is summed from these rather than from every glyph the shaper answered.
fn placed_glyph(characters: &[char], glyph: &shape::Glyph) -> bool {
    !characters
        .get(glyph.cluster)
        .is_some_and(|character| unicode::is_default_ignorable(*character))
}

/// Add `event` unless the run has already said it.
fn push(events: &mut Vec<Event>, event: Event) {
    if !events.contains(&event) {
        events.push(event);
    }
}

/// The face that stands in for `name` in `slot`: only the Latin slot has one, because the counterpart
/// keeps the family's own advances for the Latin repertoire, while a complex-script or East Asian
/// run is drawn in the face its script's own preference names. A counterpart's Greek and Cyrillic
/// are not the named family's own, and a page whose text runs in them names the face that drew it.
fn stand_in_for(name: &str, slot: Slot) -> Option<&'static str> {
    if slot != Slot::Latin {
        return None;
    }
    match carried::stand_in(name) {
        carried::StandIn::Counterpart(face) | carried::StandIn::Class(face) => Some(face),
    }
}

impl Faces {
    /// The face the set holds under `name` that draws a symbol slot, and the character it draws: the
    /// slot's own private-use code when the face maps it, else the mapped character.
    ///
    /// Only a face the name itself answers is tried: no counterpart or class stand-in is used, and a
    /// face that cannot be read is passed over and named through `events`.
    pub(crate) fn symbol_face_holding(
        &self,
        name: &str,
        slot: u8,
        mapped: char,
        bold: bool,
        italic: bool,
        events: &mut Vec<Event>,
    ) -> Option<(String, char)> {
        let slot_character = crate::symbols::slot_char(slot);
        self.symbol_face_pick(name, bold, italic, events, |face| {
            if places(face, slot_character) {
                Some(slot_character)
            } else if places(face, mapped) {
                Some(mapped)
            } else {
                None
            }
        })
    }

    /// The family of the face the set holds under `name` that draws `character`, or `None`.
    pub(crate) fn symbol_face_holding_char(
        &self,
        name: &str,
        character: char,
        bold: bool,
        italic: bool,
        events: &mut Vec<Event>,
    ) -> Option<String> {
        self.symbol_face_pick(name, bold, italic, events, |face| {
            places(face, character).then_some(character)
        })
        .map(|(family, _)| family)
    }

    /// The first face the set holds under `name` that `pick` answers a character for, with that
    /// character. The document's own faces come first, then the rest, each style-ranked as a named
    /// lookup is; no counterpart or class stand-in is used.
    fn symbol_face_pick(
        &self,
        name: &str,
        bold: bool,
        italic: bool,
        events: &mut Vec<Event>,
        mut pick: impl FnMut(&Face) -> Option<char>,
    ) -> Option<(String, char)> {
        let key = name.to_lowercase();
        let folded = crate::font::name::fold_face(name);
        let mut candidates: Vec<usize> = (0..self.entries.len())
            .filter(|index| self.entries[*index].is_named(&key, &folded))
            .collect();
        candidates.sort_by_key(|index| {
            let entry = &self.entries[*index];
            (
                entry.source != Source::Document,
                style_rank(entry, bold, italic),
            )
        });
        self.with_kept(|kept| {
            for index in candidates {
                let entry = &self.entries[index];
                match kept.face(self, index) {
                    Ok(face) => {
                        if let Some(character) = pick(&face) {
                            return Some((entry.family().to_owned(), character));
                        }
                    }
                    Err(error) => push(
                        events,
                        Event::Untrusted {
                            name: entry.label().to_owned(),
                            form: error.to_string(),
                        },
                    ),
                }
            }
            None
        })
    }

    /// The faces a run naming `name` tries first, in the order the choice tries them: the document's
    /// own copies of the family, then — for a name the engine chose for itself — the copy the crate
    /// carries rather than whatever the machine installed under that name, or, for a name the
    /// document states, the family the set holds or the face that stands in for it. It also answers
    /// how many scans of the set's entries that cost, which is what a page charges; a name the engine
    /// chose for itself is resolved for the renderer, and no page is charged for it.
    pub(crate) fn named_candidates(
        &self,
        name: &str,
        slot: Slot,
        bold: bool,
        italic: bool,
        carried: bool,
    ) -> (Vec<usize>, usize) {
        let key = name.to_lowercase();
        let mut order: Vec<usize> = Vec::new();
        let mut scans = 0;

        // 1. what the document carries under the name the run states for the slot.
        let mut document: Vec<usize> = self.matching(&key, Source::Document);
        scans += self.entries.len();
        document.sort_by_key(|index| style_rank(&self.entries[*index], bold, italic));
        order.extend(document);

        // 2. the named family, or the face that stands in for it. A name the engine chose for itself
        // is drawn in the copy the crate carries, so the picture does not depend on what the machine
        // installed under that name, and needs no stand-in.
        let mut held = if carried {
            self.matching(&key, Source::Carried)
        } else {
            let held = self.held(&key);
            scans += self.entries.len();
            if held.is_empty()
                && let Some(face) = stand_in_for(name, slot)
            {
                scans += self.entries.len();
                self.held(&face.to_lowercase())
            } else {
                held
            }
        };
        held.sort_by_key(|index| style_rank(&self.entries[*index], bold, italic));
        order.extend(held);
        (order, scans)
    }

    /// The order the choice walks for a unit of `script` in `named`'s slot, ranked once for the
    /// document, and its position in the keep.
    ///
    /// The order is the module's rule: the document's own faces under the name the run states, the
    /// family the run names or the face that stands in for it, and then the machine's faces and the
    /// crate's, each in the order the set holds their sources and each ranked.
    fn order(
        &self,
        kept: &mut Kept,
        named: Option<(&str, bool)>,
        slot: Slot,
        script: &'static str,
        bold: bool,
        italic: bool,
    ) -> usize {
        let (name, carried) = named.unwrap_or_else(|| (default_family(slot), false));
        let held = kept.named(self, slot, name, bold, italic, carried);
        // A name the set holds walks in its own order, kept as the run states it, so two spellings of
        // one family resolve to one order. A name it does not hold walks the ranked pools alone, so
        // every such name walks one order: the number of orders is bounded by the set rather than by
        // the names a document states.
        let key = Order {
            family: if held.is_empty() {
                String::new()
            } else {
                name.to_lowercase()
            },
            carried,
            stated: !held.is_empty() && named.is_some(),
            script,
            bold,
            italic,
        };
        if let Some(order) = kept.walked.get(&key) {
            return *order;
        }
        // How many of the candidates are faces the run names: everything above the ranked pools. A
        // run that names no family names none of them, so the default family it is drawn in is not
        // counted as one of its own.
        let ranking = kept.rankings.of(self, script, bold, italic);
        let id = kept.orders.len();
        kept.orders.push(Candidates {
            named: held,
            ranking,
        });
        kept.walked.insert(key, id);
        id
    }

    /// The entries whose family name is `key`, in the order the set holds them, found by halving the
    /// set's own name order rather than by scanning every face.
    fn keyed(&self, key: &str) -> &[usize] {
        let order = self.by_key();
        let start = order.partition_point(|at| self.entries[*at].key.as_str() < key);
        let end =
            start + order[start..].partition_point(|at| self.entries[*at].key.as_str() <= key);
        &order[start..end]
    }

    /// The entries by family name, built the first time a name is resolved: a run resolves its name
    /// once and a page asks for hundreds, so a scan of the set per ask is what a page of many runs
    /// cannot afford.
    fn by_key(&self) -> &[usize] {
        self.by_key.get_or_init(|| {
            let mut order: Vec<usize> = (0..self.entries.len()).collect();
            order.sort_unstable_by(|a, b| {
                self.entries[*a]
                    .key
                    .cmp(&self.entries[*b].key)
                    .then(a.cmp(b))
            });
            order
        })
    }

    /// Whether the set holds a face of the family `key`.
    fn holds(&self, key: &str) -> bool {
        !self.keyed(key).is_empty()
    }

    /// The entries of one source whose family is `key`, in the order the set holds them.
    fn matching(&self, key: &str, source: Source) -> Vec<usize> {
        self.keyed(key)
            .iter()
            .copied()
            .filter(|at| self.entries[*at].source == source)
            .collect()
    }

    /// The faces of the set's own two sources whose family is `key`, in the order the set holds them
    /// — a page's set holds the machine's faces first, and the writer's the crate's.
    ///
    /// Every set groups its entries by source, so the order this answers is the order the two pools
    /// are tried in: the machine's face before the crate's for a page, and the reverse for the
    /// writer, whose own face is the one a Latin call's bytes must not move away from.
    fn held(&self, key: &str) -> Vec<usize> {
        self.keyed(key)
            .iter()
            .copied()
            .filter(|at| self.entries[*at].source != Source::Document)
            .collect()
    }

    /// Every face the set holds from the machine and the crate, ranked for `script`.
    ///
    /// The two pools are ranked one after the other in the order the set holds their sources: a
    /// page's set holds the machine's faces first, so a page draws in an installed face where one
    /// can, and the writer's set holds the crate's own first, so a produced PDF draws in the
    /// engine's own face wherever it can.
    fn ranked(&self, script: &'static str, bold: bool, italic: bool) -> Vec<usize> {
        let preference = carried::preferred(script);
        let mut order: Vec<usize> = Vec::new();
        let mut ranked: Vec<Source> = Vec::new();
        for entry in &*self.entries {
            if entry.source == Source::Document || ranked.contains(&entry.source) {
                continue;
            }
            ranked.push(entry.source);
            let mut pool: Vec<usize> = (0..self.entries.len())
                .filter(|index| self.entries[*index].source == entry.source)
                .collect();
            pool.sort_by(|a, b| self.compare(*a, *b, preference, script, bold, italic));
            order.extend(pool);
        }
        // The carried symbol faces are reached only after every ordinary face, in their stated order
        // and stable within each family. A document's own face of one of those names is not a
        // carried face and keeps its ordinary place.
        order.sort_by_key(|index| {
            let entry = &self.entries[*index];
            if entry.source != Source::Carried {
                return 0;
            }
            carried::SYMBOLS
                .iter()
                .position(|name| name.eq_ignore_ascii_case(entry.family()))
                .map_or(0, |rank| rank.saturating_add(1))
        });
        order
    }

    /// The total order two faces are ranked by for `script`.
    ///
    /// Every key but the last is a name or a flag, so the comparison reads no file until two faces
    /// are one family with one PostScript name in one style — two copies of one face, which only the
    /// digest tells apart.
    ///
    /// A family whose name begins with `.` or `#` is a hidden face: the platform holds it for its own
    /// use and offers it to nobody, so it is ranked after every family a document could name. It
    /// would otherwise win by name — `.Al Bayan PUA` sorts before every real family — and a page's
    /// ordinary punctuation and digits would be drawn in a face a reader never sees.
    fn compare(
        &self,
        a: usize,
        b: usize,
        preference: &[&str],
        script: &str,
        bold: bool,
        italic: bool,
    ) -> std::cmp::Ordering {
        let (first, second) = (&self.entries[a], &self.entries[b]);
        let position = |entry: &Entry| {
            preference
                .iter()
                .position(|family| family.eq_ignore_ascii_case(entry.family()))
                .unwrap_or(usize::MAX)
        };
        let hidden = |entry: &Entry| {
            let family = entry.family();
            family.starts_with('.') || family.starts_with('#')
        };
        position(first)
            .cmp(&position(second))
            .then_with(|| second.shapes(script).cmp(&first.shapes(script)))
            .then_with(|| hidden(first).cmp(&hidden(second)))
            .then_with(|| first.key.cmp(&second.key))
            .then_with(|| style_rank(first, bold, italic).cmp(&style_rank(second, bold, italic)))
            .then_with(|| {
                first
                    .file
                    .head(first.index)
                    .postscript()
                    .cmp(second.file.head(second.index).postscript())
            })
            .then_with(|| first.file.digest().cmp(second.file.digest()))
    }

    /// How many characters of `unit` the face at `index` places, parsed for this document if it has
    /// not been parsed yet, and the face it asked — what the answer names the unit's missing
    /// characters with, so a face past the byte keep is not read a second time for the same unit.
    fn places(
        &self,
        kept: &mut Kept,
        index: usize,
        characters: &[char],
        unit: &shape::Unit,
        events: &mut Vec<Event>,
    ) -> Asked {
        let entry = &self.entries[index];
        let face = match kept.face(self, index) {
            Ok(face) => face,
            Err(error) => {
                push(
                    events,
                    Event::Untrusted {
                        name: entry.label().to_owned(),
                        form: error.to_string(),
                    },
                );
                return Asked {
                    index,
                    held: Err(error),
                    placed: 0,
                };
            }
        };
        let placed = unit
            .range
            .clone()
            .filter(|at| places(&face, characters[*at]))
            .count();
        Asked {
            index,
            held: Ok(face),
            placed,
        }
    }

    /// The face that draws `unit`, and the characters of it that face cannot.
    ///
    /// A unit this document has already drawn is answered from what the choice kept, without spending
    /// the page's bound: the bound pays for asking candidates, and a decision the keep already holds
    /// asks none. One the page's bound has nothing left to pay for is named undrawn.
    fn choose(
        &self,
        kept: &mut Kept,
        run: &Run<'_>,
        characters: &[char],
        unit: &shape::Unit,
        work: &mut usize,
        events: &mut Vec<Event>,
    ) -> (Option<usize>, Vec<char>) {
        let slot = unicode::slot(characters[unit.range.start]);
        let named = named_for(run.named, slot);
        let id = self.order(kept, named, slot, unit.script, run.bold, run.italic);
        let key = (id, run.missing, characters[unit.range.clone()].to_vec());
        let (chosen, held) = if let Some(decision) = kept.decisions.get(&key).cloned() {
            for event in &decision.said {
                push(events, event.clone());
            }
            (decision.chosen, None)
        } else {
            let first = events.len();
            let candidates = kept.orders[id].clone();
            let (reached, cut) = self.walk(
                kept,
                &candidates,
                characters,
                unit,
                work,
                events,
                run.missing,
            );
            // A walk the page's bound cut short is not a decision the rest of the document can be
            // answered from, so only a walk that reached the end of the order is kept.
            if !cut && kept.decisions.len() < vocabulary().render.face_decisions_max {
                kept.decisions.insert(
                    key,
                    Decision {
                        chosen: reached.as_ref().map(|asked| asked.index),
                        said: events[first..].to_vec(),
                    },
                );
            }
            match reached {
                Some(asked) => (Some(asked.index), Some(asked.held)),
                None => (None, None),
            }
        };
        let Some(index) = chosen else {
            return (
                None,
                if run.missing {
                    Vec::new()
                } else {
                    characters[unit.range.clone()].to_vec()
                },
            );
        };
        let entry = &self.entries[index];
        self.say(
            kept,
            run,
            named.map(|(name, _)| name),
            entry,
            slot,
            unit.script,
            events,
        );
        let held = held.unwrap_or_else(|| kept.face(self, index));
        let missing = if run.missing {
            Vec::new()
        } else {
            Self::missing(&held, entry, characters, unit, events)
        };
        (Some(index), missing)
    }

    /// The candidates of `candidates` walked for `unit`: the face that draws it, if one does, and
    /// whether the page's bound stopped the walk before the candidates ended.
    ///
    /// The walk passes over a candidate that cannot draw the unit and stops at the first one that
    /// places every character of it. When none does, the candidate that places the most of them draws
    /// what it can: a unit is never given to a face that draws part of it while another draws all of
    /// it. A unit no candidate places at all is drawn in the first candidate that can be read, as its
    /// missing glyph: a page shows the box an editor shows rather than a hole, and the characters it
    /// stands for are named.
    #[expect(
        clippy::too_many_arguments,
        reason = "one unit's walk: the keep, candidates, characters, unit, budget, events and whether it is a placeholder"
    )]
    fn walk(
        &self,
        kept: &mut Kept,
        candidates: &Candidates,
        characters: &[char],
        unit: &shape::Unit,
        work: &mut usize,
        events: &mut Vec<Event>,
        missing: bool,
    ) -> (Option<Asked>, bool) {
        if missing {
            for index in candidates
                .named
                .iter()
                .chain(candidates.ranking.iter())
                .copied()
            {
                if let Ok(held) = kept.face(self, index) {
                    return (
                        Some(Asked {
                            index,
                            held: Ok(held),
                            placed: 0,
                        }),
                        false,
                    );
                }
            }
            return (None, false);
        }
        let total = unit.range.len();
        let mut best: Option<Asked> = None;
        let mut readable: Option<usize> = None;
        for index in candidates
            .named
            .iter()
            .chain(candidates.ranking.iter())
            .copied()
        {
            // A face that can draw none of the unit's characters is still the face its missing glyph
            // stands in when no candidate draws the unit at all, so it is noted before it is passed
            // over rather than only once it is asked.
            if readable.is_none() && kept.readable(self, index) {
                readable = Some(index);
            }
            if unit
                .range
                .clone()
                .all(|at| kept.skips(self, index, characters[at]))
            {
                continue;
            }
            if *work == 0 {
                return (best.filter(|asked| asked.placed > 0), true);
            }
            *work -= 1;
            let asked = self.places(kept, index, characters, unit, events);
            if asked.placed == total {
                return (Some(asked), false);
            }
            if best.as_ref().is_none_or(|most| asked.placed > most.placed) {
                best = Some(asked);
            }
        }
        if let Some(most) = best.filter(|asked| asked.placed > 0) {
            return (Some(most), false);
        }
        let missing = readable.map(|index| Asked {
            index,
            held: kept.face(self, index),
            placed: 0,
        });
        (missing, false)
    }

    /// What the choice says about itself: the name the run states, the face that drew the unit, the
    /// weight and slant the face does not state, and whether it states any layout for the script.
    ///
    /// A family drawn in its own face or its counterpart says nothing (see
    /// [`carried::StandIn::Counterpart`]) — a counterpart is no substitution, even where the document
    /// embeds a face of the family that cannot be read. A family drawn in a face of its class — the
    /// stand-in for a name the set holds nothing of — is named substituted, and so is a family whose
    /// only faces are the document's own embedded ones and none of them can be read, where the face
    /// that drew the unit is not a counterpart of the family. A name the set holds neither a face
    /// nor a stand-in for is named absent: all are facts about the whole document.
    ///
    /// [`Event::Script`] says which face drew a unit the family the run names did not: the unit's
    /// script is not the slot the family is named for, the family is held and has no glyphs for the
    /// script's characters, or the script is one a counterpart's advances are not the named
    /// family's own for (Greek and Cyrillic). It is not raised for a face that substituted the
    /// family itself.
    #[expect(
        clippy::too_many_arguments,
        reason = "the face choice's own account of one unit: the keep it asked, the run, the face \
                  that drew it and the slot and script it was drawn for"
    )]
    fn say(
        &self,
        kept: &mut Kept,
        run: &Run<'_>,
        named: Option<&str>,
        entry: &Entry,
        slot: Slot,
        script: &'static str,
        events: &mut Vec<Event>,
    ) {
        let family = entry.family().to_owned();
        // A run that names no family leaves the choice to the engine, so there is no statement of
        // the document's for the page to contradict: the default family is drawn in its own face or
        // in its counterpart, and a document that states nothing says nothing.
        if let Some(stated) = named {
            // A run says one family on every unit: the set's lookup forms of the name and what it
            // holds under them are derived once for the document rather than once for each unit.
            let (diverges, answered, embedded, counterpart, stand_in) = {
                let said = kept.said(self, stated);
                let counterpart = entry.is_counterpart_of(&said.stripped);
                let diverges = entry.source != Source::Document
                    && !entry.is_named(&said.key, &said.folded)
                    && !counterpart;
                let answered = diverges && self.answers(&said.key, &said.stripped, slot);
                let embedded =
                    (diverges && said.holds && !said.held).then(|| Arc::clone(&said.embedded));
                let stand_in = diverges
                    && !said.holds
                    && stand_in_for(&said.stripped, slot)
                        .is_some_and(|face| entry.key.eq_ignore_ascii_case(face));
                (diverges, answered, embedded, counterpart, stand_in)
            };
            if diverges {
                // A face of the family's class — the stand-in for a named family the set holds
                // nothing of — that drew the unit is the whole substitution the document names, and
                // so is any face that drew it where the family the set holds is only the document's
                // own embedded face and that face cannot be read at all: the family's pages are
                // drawn in another face. A family the set holds a readable face of — on this
                // machine, in the crate or in the document's own embedding — is not substituted by a
                // unit that fell to another face: that is a matter of the unit's script.
                let substituted = match embedded {
                    Some(embedded) => embedded.iter().all(|&at| !kept.readable(self, at)),
                    None => stand_in,
                };
                if slot == Slot::Latin {
                    if substituted {
                        push(
                            events,
                            Event::Substituted {
                                named: stated.to_owned(),
                                drawn: family.clone(),
                            },
                        );
                    } else if !answered {
                        push(
                            events,
                            Event::Absent {
                                named: stated.to_owned(),
                            },
                        );
                    }
                }
                // The family the run names — or the face that stands in for it — is not what drew
                // this unit's text: the unit's script is not the slot the family is named for, or
                // the family has no glyphs for it.
                if !substituted && (slot != Slot::Latin || answered) {
                    push(
                        events,
                        Event::Script {
                            script,
                            drawn: family.clone(),
                        },
                    );
                }
            }
            // A counterpart keeps the named family's Latin advances — and is no substitution — but
            // its Greek and Cyrillic advances are not the named family's own, so a page whose text
            // runs in them names the face that drew it.
            if counterpart && matches!(script, "Greek" | "Cyrillic") {
                push(
                    events,
                    Event::Script {
                        script,
                        drawn: family.clone(),
                    },
                );
            }
        }
        if run.bold && !entry.is_bold() {
            push(
                events,
                Event::Synthesised {
                    face: family.clone(),
                    style: Style::Bold,
                },
            );
        }
        if run.italic && !entry.is_italic() {
            push(
                events,
                Event::Synthesised {
                    face: family.clone(),
                    style: Style::Italic,
                },
            );
        }
        if shape::needs_layout(script) && !entry.shapes(script) {
            push(
                events,
                Event::Unshaped {
                    face: family,
                    script,
                },
            );
        }
    }

    /// Whether the set answers the name `key` (the family `name` in its lookup form) in `slot`: it
    /// holds a face of the family, or the face that stands in for it. Where it does, a unit drawn in
    /// another face was drawn there because the family has no glyphs for the unit's script, not
    /// because the set holds nothing of the family.
    fn answers(&self, key: &str, name: &str, slot: Slot) -> bool {
        if self.holds(key) {
            return true;
        }
        stand_in_for(name, slot).is_some_and(|face| self.holds(&face.to_lowercase()))
    }

    /// What the chosen face cannot draw of the unit: a character it maps to a picture it cannot
    /// place is named, and one it does not map at all is simply undrawable.
    fn missing(
        face: &Result<Arc<Face>, super::FontError>,
        entry: &Entry,
        characters: &[char],
        unit: &shape::Unit,
        events: &mut Vec<Event>,
    ) -> Vec<char> {
        let mut missing = Vec::new();
        match face {
            Ok(parsed) => {
                for at in unit.range.clone() {
                    let character = characters[at];
                    if places(parsed, character) {
                        continue;
                    }
                    if parsed.mapped(character) != 0 {
                        push(
                            events,
                            Event::NoOutline {
                                face: entry.family().to_owned(),
                                character,
                            },
                        );
                    }
                    missing.push(character);
                }
            }
            Err(_) => missing.extend(characters[unit.range.clone()].iter().copied()),
        }
        missing
    }

    /// The glyphs `run` is drawn as, in the faces this set chooses for it.
    pub(crate) fn draw(&self, run: &Run<'_>, size_pt: f64) -> Drawn {
        let mut unbounded = usize::MAX;
        self.draw_within(run, size_pt, &mut unbounded)
    }

    /// [`Faces::draw`], spending `work` — the page's face-choice bound — on the candidates it asks.
    pub(crate) fn draw_within(&self, run: &Run<'_>, size_pt: f64, work: &mut usize) -> Drawn {
        self.with_kept(|kept| {
            let mut events: Vec<Event> = Vec::new();
            let shaped = self.shaped(kept, run, work, &mut events);
            let mut segments: Vec<Segment> = Vec::new();
            let mut pen = 0.0;
            for line in order::visual(&shaped.characters, run.direction) {
                let pieces = self.pieces(kept, run, &shaped, &line, size_pt, &mut events);
                let total = advance(&shaped.characters, &pieces, run.letter_spacing_pt);
                segments
                    .extend(self.placed(kept, run, &shaped, &pieces, &line, pen, total, size_pt));
                pen += total;
            }
            segments.sort_by(|a, b| a.x_pt.total_cmp(&b.x_pt));
            Drawn {
                segments,
                width: pen,
                undrawn: shaped.undrawn,
                events,
            }
        })
    }

    /// One run, chosen: its characters, the stretches each face draws, the characters nothing draws,
    /// and the budget the shaper spends on it.
    fn shaped(
        &self,
        kept: &mut Kept,
        run: &Run<'_>,
        work: &mut usize,
        events: &mut Vec<Event>,
    ) -> Shaped {
        // One budget for the whole run: a face whose own layout asks for more than a run may ask for
        // is cut short and named, rather than costing the caller what a crafted table states.
        let shape_work = shape::Work::new();
        let characters: Vec<char> = run.text.chars().collect();
        let units = shape::units(&characters);
        let mut chosen: Vec<Option<usize>> = Vec::with_capacity(units.len());
        let mut undrawn: BTreeSet<char> = BTreeSet::new();
        for unit in &units {
            let (face, missing) = self.choose(kept, run, &characters, unit, work, events);
            chosen.push(face);
            undrawn.extend(missing);
        }
        // One stretch per run of consecutive units the same face draws.
        let mut stretches: Vec<(Range<usize>, usize)> = Vec::new();
        for (unit, face) in units.iter().zip(&chosen) {
            let Some(face) = *face else {
                continue;
            };
            match stretches.last_mut() {
                Some((range, last)) if *last == face && range.end == unit.range.start => {
                    range.end = unit.range.end;
                }
                _ => stretches.push((unit.range.clone(), face)),
            }
        }
        Shaped {
            characters,
            stretches,
            undrawn,
            work: shape_work,
        }
    }

    /// One visual run of the text, shaped: the stretches it is drawn as, each with the boundary it
    /// ends on and the glyphs the shaper answered for it.
    ///
    /// An even run is drawn left to right from the pen and an odd one right to left, because the
    /// shaper answers a run's glyphs in logical order and the first of a right-to-left run is its
    /// rightmost. A right-to-left run is shaped from the mirrored characters, so a `(` opens towards
    /// the text it encloses rather than away from it.
    ///
    /// The direction a stretch is shaped in is this run's own level's, not the paragraph's: an
    /// embedded run at another level joins its letters the other way, and a cursive lookup states
    /// which glyph of a pair carries the attachment by the direction of the run it draws.
    fn pieces(
        &self,
        kept: &mut Kept,
        run: &Run<'_>,
        shaped: &Shaped,
        line: &order::Visual,
        size_pt: f64,
        events: &mut Vec<Event>,
    ) -> Vec<Piece> {
        let options = Options {
            kerning: run.kerning,
            ligatures: run.ligatures,
            missing: run.missing,
            direction: if line.level.is_multiple_of(2) {
                Direction::Ltr
            } else {
                Direction::Rtl
            },
        };
        let mirrored;
        let text: &[char] = if line.level.is_multiple_of(2) {
            &shaped.characters
        } else {
            mirrored = shaped
                .characters
                .iter()
                .map(|character| unicode::mirror(*character))
                .collect::<Vec<char>>();
            &mirrored
        };
        let mut pieces: Vec<Piece> = Vec::new();
        for (range, face) in &shaped.stretches {
            let start = range.start.max(line.range.start);
            let end = range.end.min(line.range.end);
            if start >= end {
                continue;
            }
            let entry = &self.entries[*face];
            let Ok(parsed) = kept.face(self, *face) else {
                continue;
            };
            // A stretch may hold two scripts, and each is drawn by its own script's features: the
            // pieces are shaped in order, so a ligature inside one script still spans its clusters.
            let mut glyphs = Vec::new();
            for (piece, script) in shape::by_script(text, start..end) {
                let run_of_glyphs =
                    shape::shape(&parsed, text, piece, script, size_pt, options, &shaped.work);
                glyphs.extend(run_of_glyphs.glyphs);
                // The face's own layout asked for more work than a run may ask for, so the text is
                // drawn as far as the budget reached and the answer says so once per face.
                if run_of_glyphs.cut_short {
                    push(
                        events,
                        Event::CutShort {
                            face: entry.family().to_owned(),
                        },
                    );
                }
            }
            pieces.push(Piece {
                face: *face,
                end,
                glyphs,
            });
        }
        pieces
    }

    /// One visual run of the shaped pieces, placed from `pen` with its own advance `total`: the
    /// stretches it is drawn as, at the glyphs the shaper answered for them.
    #[expect(
        clippy::too_many_arguments,
        reason = "one visual run's placement is the run, what it is shaped as, the line, the pen and \
                  the advance it takes, in one pass"
    )]
    fn placed(
        &self,
        kept: &mut Kept,
        run: &Run<'_>,
        shaped: &Shaped,
        pieces: &[Piece],
        line: &order::Visual,
        pen: f64,
        total: f64,
        size_pt: f64,
    ) -> Vec<Segment> {
        let characters = &shaped.characters;
        let mut cursor = if line.level.is_multiple_of(2) {
            pen
        } else {
            pen + total
        };
        let mut segments = Vec::with_capacity(pieces.len());
        for piece in pieces {
            let entry = &self.entries[piece.face];
            let Ok(parsed) = kept.face(self, piece.face) else {
                continue;
            };
            let (ascent_pt, descent_pt, line_gap_pt) = vertical(&parsed, size_pt);
            let start = cursor;
            let spacing = run.letter_spacing_pt;
            let mut placed = Vec::with_capacity(piece.glyphs.len());
            for glyph in &piece.glyphs {
                if !placed_glyph(characters, glyph) {
                    continue;
                }
                if line.level.is_multiple_of(2) {
                    placed.push(Placed {
                        id: glyph.id,
                        cluster: glyph.cluster,
                        unit: glyph.unit,
                        x_pt: cursor + glyph.dx,
                        y_pt: glyph.dy,
                    });
                    cursor += glyph.advance + spacing;
                } else {
                    cursor -= glyph.advance + spacing;
                    placed.push(Placed {
                        id: glyph.id,
                        cluster: glyph.cluster,
                        unit: glyph.unit,
                        x_pt: cursor + spacing + glyph.dx,
                        y_pt: glyph.dy,
                    });
                }
            }
            // A stretch whose every glyph is missing draws nothing: it is named undrawn rather than
            // carried as a segment with no glyphs.
            if placed.is_empty() {
                continue;
            }
            segments.push(Segment {
                face: piece.face,
                level: line.level,
                x_pt: start.min(cursor),
                glyphs: placed,
                ascent_pt,
                descent_pt,
                line_gap_pt,
                synthetic_bold: run.bold && !entry.is_bold(),
                synthetic_italic: run.italic && !entry.is_italic(),
            });
        }
        segments
    }

    /// The width [`Faces::draw`] would answer, which is what a line breaker measures with.
    ///
    /// The measurement is the drawing's own — the same faces, the same shaping, and the same sum in
    /// the same order — without the placement: nothing is positioned, so a line breaker measures a
    /// run without paying for a drawing of it, and the width a produced PDF's line breaks and
    /// pagination rest on does not move.
    pub(crate) fn measure(&self, run: &Run<'_>, size_pt: f64) -> f64 {
        let mut unbounded = usize::MAX;
        self.measure_within(run, size_pt, &mut unbounded)
    }

    /// [`Faces::measure`], spending `work` — the page's face-choice bound — on the candidates it asks.
    /// Laying out a line chooses faces, so the measurement spends the bound exactly as the drawing
    /// does: a page whose bound has run out measures as nothing what it draws as nothing.
    pub(crate) fn measure_within(&self, run: &Run<'_>, size_pt: f64, work: &mut usize) -> f64 {
        self.measured(run, size_pt, work, None)
    }

    /// The advance the run's own shaping gives each of its prefixes: `widths[i]` sums the units ending
    /// at or before the run's `i`-th character, so `widths[0]` is nothing and the last is the run's
    /// width. A cut inside a kerning pair, a ligature or a joining run makes a total differ from the
    /// width those characters measure at on their own.
    pub(crate) fn measure_prefixes(
        &self,
        run: &Run<'_>,
        size_pt: f64,
        work: &mut usize,
    ) -> Vec<f64> {
        let mut widths = vec![0.0; run.text.chars().count() + 1];
        let width = self.measured(run, size_pt, work, Some(&mut widths));
        // A unit's advances are summed together, so the totals' last entry is the width only to
        // within that grouping: the width the run is drawn at is the measure's own answer.
        let last = widths.len() - 1;
        widths[last] = width;
        widths
    }

    /// [`Faces::measure_within`], and the running totals of [`Faces::measure_prefixes`] when `widths`
    /// is stated: one shaping answers both, so a line breaker pays for the measure it takes the line's
    /// width with and for nothing else.
    fn measured(
        &self,
        run: &Run<'_>,
        size_pt: f64,
        work: &mut usize,
        mut widths: Option<&mut [f64]>,
    ) -> f64 {
        self.with_kept(|kept| {
            let mut events: Vec<Event> = Vec::new();
            let shaped = self.shaped(kept, run, work, &mut events);
            let mut pen = 0.0;
            for line in order::visual(&shaped.characters, run.direction) {
                let pieces = self.pieces(kept, run, &shaped, &line, size_pt, &mut events);
                pen += advance(&shaped.characters, &pieces, run.letter_spacing_pt);
                if let Some(widths) = &mut widths {
                    accumulate(&shaped.characters, &pieces, run.letter_spacing_pt, widths);
                }
            }
            if let Some(widths) = widths {
                for index in 1..widths.len() {
                    widths[index] += widths[index - 1];
                }
            }
            pen
        })
    }

    /// The metrics of the face `text` is drawn in — what a paragraph measures a line's height with
    /// before its text is placed.
    ///
    /// The slot is the text's own: the first strong character's, which is what decides whether a
    /// line of Chinese or of Devanagari is measured in the run's East Asian or complex-script face
    /// rather than in its Latin one. Text of no strong character — a line of digits or of spaces —
    /// is measured in the Latin slot, which is the face every other character is drawn from.
    ///
    /// The face is the first candidate, in the order the choice tries them, that can draw the text's
    /// first strong character: a set holding the named family but not that character's script is not
    /// what a Han line is measured in. Text of no strong character, and a set in which no face can
    /// draw it, takes the first candidate that can be read.
    ///
    /// This walk is not cut by the page's face-choice bound: a line's height decides where every line
    /// after it lands, so a height cut short would move the glyphs of the whole page.
    ///
    /// A line's height is the face's ascent plus its descent: the em above the baseline and the em
    /// below it, which is the band a line's glyphs occupy — what a deck and a workbook space a line
    /// by. The face's line gap is [`Metrics::line_gap_pt`], answered beside it. A set whose faces
    /// cannot be read at all answers the crate's own face's metrics, so a line still has a height.
    pub(crate) fn metrics(
        &self,
        named: &Named,
        text: &str,
        bold: bool,
        italic: bool,
        size_pt: f64,
    ) -> Metrics {
        self.metrics_face(named, text, bold, italic, size_pt).0
    }

    /// The family of `face` when a run naming `named` does not reach it: the run states a family
    /// the set holds faces of — in any slot it states one — and `face` is none of them, so a line
    /// standing on `face`'s height stands on a face the run does not name. `None` when the run
    /// states no family, when the set holds nothing under the names it states, or when the names
    /// reach `face` — a family drawn in its own face or its counterpart is not unnamed.
    pub(crate) fn unnamed(
        &self,
        named: &Named,
        bold: bool,
        italic: bool,
        face: usize,
    ) -> Option<&str> {
        self.with_kept(|kept| self.unnamed_in(kept, named, bold, italic, face))
    }

    /// [`Faces::unnamed`], on the keep the drawing already holds.
    fn unnamed_in(
        &self,
        kept: &mut Kept,
        named: &Named,
        bold: bool,
        italic: bool,
        face: usize,
    ) -> Option<&str> {
        let mut holds = false;
        for slot in [Slot::Latin, Slot::EastAsian, Slot::Complex] {
            let Some((name, carried)) = named_for(named, slot) else {
                continue;
            };
            let held = kept.named(self, slot, name, bold, italic, carried);
            if held.contains(&face) {
                return None;
            }
            holds |= !held.is_empty();
        }
        holds
            .then(|| self.name(face))
            .filter(|family| !family.is_empty())
    }

    /// [`Faces::metrics`], and the family of the face that set them when the run names a face this
    /// set holds and the line stands on another one's height instead ([`Faces::unnamed`]).
    ///
    /// A run that names a face has said what its text is drawn in, and a line whose height comes
    /// from that face says nothing. A run that names nothing has left the choice to the engine, and
    /// the answer already names the face it drew; but a run that names a family this set holds and
    /// whose text that family cannot draw — a Latin name on a line of Arabic — stands on the height
    /// of the face that did draw it, and this answers that face's family so the page can say so.
    /// A named family the set does not hold at all is the absence and the substitution the drawing
    /// already names, not a line's height, so it is not answered here.
    pub(crate) fn metrics_face(
        &self,
        named: &Named,
        text: &str,
        bold: bool,
        italic: bool,
        size_pt: f64,
    ) -> (Metrics, Option<&str>) {
        let strong = text
            .chars()
            .find(|character| Direction::of(*character).is_some());
        let slot = strong.map_or(Slot::Latin, unicode::slot);
        let script = strong.map_or("Latin", unicode::script);
        let stated = named_for(named, slot);
        self.with_kept(|kept| {
            let id = self.order(kept, stated, slot, script, bold, italic);
            let candidates = kept.orders[id].clone();
            // One walk answers both the face that draws the text's strong character and, when none
            // does, the first candidate that can be read at all.
            let mut readable: Option<usize> = None;
            let mut chosen: Option<usize> = None;
            for index in candidates
                .named
                .iter()
                .chain(candidates.ranking.iter())
                .copied()
            {
                let draws = strong.is_some_and(|character| {
                    !kept.skips(self, index, character)
                        && kept
                            .face(self, index)
                            .is_ok_and(|face| places(&face, character))
                });
                if readable.is_none() && kept.readable(self, index) {
                    readable = Some(index);
                }
                if draws {
                    chosen = Some(index);
                    break;
                }
                // Text of no strong character can be drawn by nothing this walk asks, so the first
                // candidate that can be read is its answer.
                if strong.is_none() && readable.is_some() {
                    break;
                }
            }
            let chosen = chosen.or(readable);
            let (ascent_pt, descent_pt, line_gap_pt) = chosen
                .and_then(|index| kept.face(self, index).ok())
                .map_or_else(
                    || vertical(Face::bundled(), size_pt),
                    |face| vertical(&face, size_pt),
                );
            // The face the line stands on, when the run named a family this set holds and that is
            // not it.
            let unnamed =
                chosen.and_then(|index| self.unnamed_in(kept, named, bold, italic, index));
            (
                Metrics {
                    ascent_pt,
                    descent_pt,
                    line_gap_pt,
                    text_height_pt: ascent_pt + descent_pt,
                },
                unnamed,
            )
        })
    }
}

// ── what a run comes back as ───────────────────────────────────────────────────────────────────

/// One glyph of a drawn run, positioned from the run's left edge.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Placed {
    /// The glyph the face draws.
    pub id: u16,
    /// The index of the character this glyph stands for, in the run's own text.
    pub cluster: usize,
    /// The first character of the unit this glyph draws — a grapheme cluster, or the syllable an
    /// Indic script reorders as one — which is the text a `/ToUnicode` map states for it.
    pub unit: usize,
    /// The glyph's left edge, from the run's left edge, in points.
    pub x_pt: f64,
    /// The glyph's offset above the baseline, in points.
    pub y_pt: f64,
}

/// One stretch of a drawn run in one face, at one direction level, in visual order.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Segment {
    /// The index of the face in the set, for [`Faces::name`].
    pub face: usize,
    /// The embedding level the stretch sits at: even for left-to-right, odd for right-to-left.
    pub level: u8,
    /// The stretch's left edge, from the run's left edge, in points.
    pub x_pt: f64,
    /// The glyphs of the stretch, in the order they are drawn.
    pub glyphs: Vec<Placed>,
    /// The face's ascent at the run's size, in points.
    pub ascent_pt: f64,
    /// The face's descent at the run's size, in points, positive below the baseline.
    pub descent_pt: f64,
    /// The gap the face states between one line and the next at the run's size, in points.
    pub line_gap_pt: f64,
    /// Whether the run's bold was drawn as a stroke rather than by the face.
    pub synthetic_bold: bool,
    /// Whether the run's slant was drawn as a lean rather than by the face.
    pub synthetic_italic: bool,
}

/// What a run drew, and what the answer must say about it.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Drawn {
    /// The stretches the run is drawn as, in visual order.
    pub segments: Vec<Segment>,
    /// The run's advance, in points.
    pub width: f64,
    /// The characters no face could draw, each once, in code-point order: a set rather than a list
    /// because the page view filters a whole run's characters through it, and a run of a script no
    /// face draws may hold thousands.
    pub undrawn: BTreeSet<char>,
    /// What the answer must be told about the choice, deduplicated within the run.
    pub events: Vec<Event>,
}

impl Drawn {
    /// Every glyph the run draws, in the order it draws them, with the face that draws it and the
    /// characters of the unit it stands for.
    ///
    /// A unit is one grapheme cluster, one joining run or one Indic syllable: the shaper draws `हि` as
    /// a pre-base sign and a consonant, and both belong to the two characters `हि`. The
    /// characters are therefore stated at the first glyph that draws the unit and at no other, because
    /// a map stating one character per glyph would lose the virama of a conjunct and would read a
    /// pre-base sign before its base. A ligature's characters are stated by the same rule, which is
    /// what makes the map's text the text the page shows. This is the one answer a writer's
    /// `/ToUnicode` map and the page view's own embedding both read.
    ///
    /// A glyph of the missing glyph states the character at its own cluster — the box stands for it —
    /// and one no face maps for a blank states nothing.
    pub(crate) fn glyphs(&self, text: &str) -> Vec<(usize, u16, Option<String>)> {
        // The byte offset of each character, and the text's own end: a unit's characters run from its
        // first character to the next unit's, in the run's own order, whatever face and direction
        // each glyph of it was drawn in.
        let offsets: Vec<usize> = text
            .char_indices()
            .map(|(at, _)| at)
            .chain(std::iter::once(text.len()))
            .collect();
        let chars: Vec<char> = text.chars().collect();
        let mut starts: Vec<usize> = self
            .segments
            .iter()
            .flat_map(|segment| segment.glyphs.iter().map(|glyph| glyph.unit))
            .collect();
        starts.sort_unstable();
        starts.dedup();
        let mut characters: BTreeMap<usize, String> = BTreeMap::new();
        for (index, &start) in starts.iter().enumerate() {
            let end = starts.get(index + 1).copied().unwrap_or(offsets.len() - 1);
            let (from, to) = (
                offsets.get(start).copied().unwrap_or(text.len()),
                offsets.get(end).copied().unwrap_or(text.len()),
            );
            // A character no face drew is not one this unit's glyphs draw, so the map does not state
            // it: the answer names it instead, and a map claiming it would be a character the picture
            // does not show. A box the character is drawn as states it at its own glyph.
            let drawn: String = text
                .get(from..to)
                .unwrap_or_default()
                .chars()
                .filter(|character| !self.undrawn.contains(character))
                .collect();
            characters.insert(start, drawn);
        }
        let mut stated: BTreeSet<usize> = BTreeSet::new();
        let mut glyphs = Vec::new();
        for segment in &self.segments {
            for glyph in &segment.glyphs {
                let characters = if glyph.id == 0 {
                    // The missing glyph is the box a character no face drew stands on: the map
                    // states the character there, so the box is no null in the text. A blank no
                    // face maps draws nothing and states nothing.
                    chars
                        .get(glyph.cluster)
                        .filter(|character| !crate::font::blank(glyph.id, **character))
                        .map(char::to_string)
                } else {
                    stated
                        .insert(glyph.unit)
                        .then(|| characters.get(&glyph.unit).cloned())
                        .flatten()
                        .filter(|characters| !characters.is_empty())
                };
                glyphs.push((segment.face, glyph.id, characters));
            }
        }
        glyphs
    }
}

/// A weight or a slant the face does not state.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Style {
    /// A weight drawn as a stroke.
    Bold,
    /// A slant drawn as a lean.
    Italic,
}

/// The metrics a paragraph measures a line's height with.
#[derive(Clone, Copy, Debug, PartialEq)]
#[expect(
    clippy::struct_field_names,
    reason = "every field is a length in points, which is what the name says"
)]
pub(crate) struct Metrics {
    /// The face's ascent at the size, in points.
    pub ascent_pt: f64,
    /// The face's descent at the size, in points, positive below the baseline.
    pub descent_pt: f64,
    /// The gap the face states between one line and the next at the size, in points.
    pub line_gap_pt: f64,
    /// The face's ascent plus its descent at the size, in points, without the gap it states.
    pub text_height_pt: f64,
}

/// What a drawn run says about the faces it was drawn in.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum Event {
    /// The document named `named` and `drawn` drew its text: the set holds nothing under the name
    /// and `drawn` is the carried face of the family's class, or the family's only faces are the
    /// document's own embedding and none of them can be read. A counterpart that draws the family
    /// says nothing (see [`carried::StandIn::Counterpart`]). A fact about the whole document, stated
    /// once in its notes.
    Substituted {
        /// The family the document names.
        named: String,
        /// The family that drew it.
        drawn: String,
    },
    /// The document names `named` and this set holds no such face, nor its stand-in.
    Absent {
        /// The family the document names.
        named: String,
    },
    /// A unit of `script` drew in `drawn` rather than in the family the run named: the script is
    /// not the slot that family is named for, or the family is held and has no glyphs for the
    /// script's characters, or the script lies beyond the Latin repertoire a counterpart keeps the
    /// family's advances for.
    Script {
        /// The script of the unit.
        script: &'static str,
        /// The family that drew it.
        drawn: String,
    },
    /// `face` states no bold, or no italic, and the weight was drawn as a stroke or a lean.
    Synthesised {
        /// The family whose member states no such style.
        face: String,
        /// The style that was synthesised.
        style: Style,
    },
    /// `face` states no layout for `script`, so the run was drawn as it stands.
    Unshaped {
        /// The family that drew it.
        face: String,
        /// The script it states no layout for.
        script: &'static str,
    },
    /// A face in the set could not be read, so it draws nothing.
    Untrusted {
        /// The name the face is known by.
        name: String,
        /// What about it cannot be read.
        form: String,
    },
    /// `face` carries `character` only as a picture this page cannot place.
    NoOutline {
        /// The family that carries it.
        face: String,
        /// The character it cannot draw.
        character: char,
    },
    /// `face`'s layout asked for more lookup applications than one shaped run may ask for, so the
    /// text was drawn as it stands.
    CutShort {
        /// The family whose layout was cut short.
        face: String,
    },
    /// `face` draws a run on the page and could not be embedded in it, so the text in it is not
    /// drawn at all.
    Unembedded {
        /// The family that could not be embedded.
        face: String,
        /// What about it cannot be embedded.
        reason: String,
    },
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_support::font::{Builder, SQUARE_OUTLINE, face};
    use crate::test_support::layout;
    use crate::vocabulary::vocabulary;

    /// One run of `text` that names no face and is drawn plainly.
    fn run<'a>(text: &'a str, named: &'a Named) -> Run<'a> {
        Run {
            text,
            named,
            bold: false,
            italic: false,
            direction: Direction::Ltr,
            kerning: false,
            ligatures: false,
            letter_spacing_pt: 0.0,
            missing: false,
        }
    }

    /// The family that draws each stretch of `drawn`, in visual order.
    fn families<'a>(faces: &'a Faces, drawn: &Drawn) -> Vec<&'a str> {
        drawn
            .segments
            .iter()
            .map(|segment| faces.name(segment.face))
            .collect()
    }

    /// A named face, stated for the Latin slot.
    fn naming(family: &str) -> Named {
        Named {
            latin: Some(family.to_owned()),
            ..Named::default()
        }
    }

    #[test]
    fn a_measurement_is_the_width_the_drawing_answers() {
        // What a line breaker measures and what the page draws are one answer: a faster measurement
        // that moved a break would move a produced PDF's pagination.
        let faces = Faces::of(vec![
            face("Latin Test", "abc").build(),
            face("Arabic Test", "ابت").build(),
        ])
        .document();
        let named = Named::default();
        for text in ["abc", "abcابت", "abc ابت abc", "\u{10FFFD}"] {
            for direction in [Direction::Ltr, Direction::Rtl] {
                let run = Run {
                    direction,
                    ..run(text, &named)
                };
                assert_eq!(
                    faces.measure(&run, 10.0),
                    faces.draw(&run, 10.0).width,
                    "{text:?} drawn {direction:?}"
                );
            }
        }
    }

    #[test]
    fn a_run_s_running_totals_are_the_advances_of_its_prefixes() {
        // One shaping answers the advance of every prefix of a run, and a line breaker reads those
        // totals rather than measuring each prefix again. A face that states no adjustment gives the
        // width measuring the prefix on its own does — whatever order the run's scripts are drawn in;
        // a kerning pair at the cut is what makes the two differ.
        let faces = Faces::of(vec![
            face("Latin Test", "abc\u{05D0}\u{05D1}\u{05D2}").build(),
        ])
        .document();
        let named = Named::default();
        for text in ["abc cab", "abc \u{05D0}\u{05D1}\u{05D2} abc"] {
            let characters: Vec<char> = text.chars().collect();
            for direction in [Direction::Ltr, Direction::Rtl] {
                let whole = Run {
                    direction,
                    ..run(text, &named)
                };
                let mut work = usize::MAX;
                let widths = faces.measure_prefixes(&whole, 10.0, &mut work);
                assert_eq!(widths.len(), characters.len() + 1);
                assert!(
                    widths[0].abs() <= f64::EPSILON,
                    "nothing stands before the first character"
                );
                for at in 1..=characters.len() {
                    let prefix: String = characters[..at].iter().collect();
                    let measured = faces.measure(
                        &Run {
                            direction,
                            ..run(&prefix, &named)
                        },
                        10.0,
                    );
                    assert!(
                        (widths[at] - measured).abs() <= f64::EPSILON,
                        "the total at {at} of {text:?} drawn {direction:?} is {} and that prefix \
                         measures {measured}",
                        widths[at]
                    );
                }
            }
        }
    }

    #[test]
    fn a_syllable_s_advance_is_booked_where_the_syllable_ends() {
        // An Indic syllable is drawn with its vowel sign ahead of its consonant, so a glyph's cluster
        // does not order the text: the syllable's advance is booked where the syllable ends, and the
        // boundary inside it stands empty.
        let faces = crate::test_support::font::uniform("\u{0915}\u{093F}\u{0915}");
        let named = Named::default();
        let mut work = usize::MAX;
        let widths =
            faces.measure_prefixes(&run("\u{0915}\u{093F}\u{0915}", &named), 10.0, &mut work);
        assert_eq!(widths.len(), 4);
        assert_eq!(widths[0], 0.0);
        assert_eq!(widths[1], 0.0, "the sign stands inside the syllable");
        assert_eq!(
            widths[2],
            faces.measure(&run("\u{0915}\u{093F}", &named), 10.0)
        );
    }

    #[test]
    fn a_kerned_pair_makes_a_total_narrower_than_its_prefix_measures() {
        // The face narrows the first glyph of a kerned pair, and the run's shaping applies it: the
        // total before the second character is narrower than the width the first character is
        // measured at, which is why a line breaker confirms the candidate its totals propose.
        let gpos = layout::gpos(
            *b"latn",
            &[(b"kern", &[0])],
            &[layout::Lookup {
                flag: 0,
                subtables: vec![layout::Subtable::Pair {
                    glyphs: vec![1],
                    first: vec![(1, 1)],
                    second: vec![(2, 1)],
                    columns: 2,
                    advances: vec![0, 0, 0, -80],
                }],
            }],
        );
        let faces = Faces::of(vec![
            Builder::new("Kerning")
                .glyph(1, 500, &SQUARE_OUTLINE)
                .glyph(2, 400, &SQUARE_OUTLINE)
                .map('A', 1)
                .map('V', 2)
                .gpos(&gpos)
                .build(),
        ])
        .document();
        let named = Named::default();
        let mut work = usize::MAX;
        let kerned = Run {
            kerning: true,
            ..run("AV", &named)
        };
        let widths = faces.measure_prefixes(&kerned, 10.0, &mut work);
        let first = faces.measure(&run("A", &named), 10.0);
        assert!(
            widths[1] < first,
            "the total before V is {} and A alone measures {first}",
            widths[1]
        );
        assert_eq!(widths[2], faces.measure(&kerned, 10.0));
    }

    #[test]
    fn a_candidate_that_states_no_character_of_the_block_is_read_once_and_no_more() {
        // The Lao letter and the Latin one are in different blocks of the code space, so the face
        // that states the Latin one cannot draw the Lao one. It is read once for the document — a
        // face that cannot be read is named, so the read is not skipped — and passed over for every
        // later unit without another.
        let faces = Faces::of(vec![
            face("Alpha", "ab").build(),
            face("Beta", "ລພ").build(),
        ])
        .document();
        let before = faces.parsed();
        let drawn = faces.draw(&run("ລພ", &Named::default()), 10.0);
        assert_eq!(families(&faces, &drawn), ["Beta"]);
        assert_eq!(
            faces.parsed() - before,
            2,
            "the face that states the characters and the one passed over are each read once"
        );
        let once = faces.parsed();
        faces.draw(&run("ລພ", &Named::default()), 10.0);
        assert_eq!(
            faces.parsed(),
            once,
            "no face is read twice for the document"
        );
    }

    #[test]
    fn a_face_that_cannot_be_read_is_named_though_its_map_states_nothing_of_the_text() {
        // A face whose map states no character of the drawn text cannot draw it, so the choice passes
        // it over — but a face that cannot be read is still asked and still named, however little it
        // could have drawn: the skip spares the read per unit, not the read that tells a broken face
        // from an irrelevant one.
        let directory = tempfile::TempDir::new().expect("a directory");
        let path = directory.path().join("broken.ttf");
        std::fs::write(&path, face("Broken", "a").build()).expect("a face is written");
        let faces = Faces::from_roots(&[directory.path().to_path_buf()]);
        // The file keeps its map but loses its table directory: the map still answers that the face
        // states nothing here, and the face itself cannot be read.
        let mut broken = face("Broken", "a").build();
        broken[4..6].copy_from_slice(&u16::MAX.to_be_bytes());
        std::fs::write(&path, broken).expect("the file is broken");
        let drawn = faces.draw(&run("ক", &Named::default()), 10.0);
        assert_eq!(drawn.undrawn, BTreeSet::from(['ক']));
        assert!(
            drawn
                .events
                .iter()
                .any(|event| matches!(event, Event::Untrusted { .. })),
            "the face that could not be read is named: {:?}",
            drawn.events
        );
    }

    #[test]
    fn a_face_read_and_not_held_still_draws_where_its_map_states_the_character() {
        // A face whose map states nothing of a character is read once for the document and dropped,
        // and the drop decides nothing: where its map does state a character, the face is asked
        // again. The keep decides what is parsed twice, never what is drawn.
        let faces = Faces::of(vec![face("Latin", "b").build()]).document();
        let drawn = faces.draw(&run("あb", &Named::default()), 10.0);
        assert_eq!(drawn.undrawn, BTreeSet::from(['あ']));
        assert_eq!(families(&faces, &drawn), ["Latin"]);
    }

    #[test]
    fn a_face_dropped_past_the_byte_keep_still_draws() {
        // A face the keep has no room for is parsed for the call that asks it, and the characters it
        // draws are drawn: the byte keep costs work, never a glyph.
        let faces = Faces::of(vec![face("Alpha", "ab").build()]).document();
        faces
            .kept
            .as_ref()
            .expect("a document's keep")
            .lock()
            .expect("the keep")
            .charged
            .bytes = vocabulary().render.faces_retained_bytes_max;
        let drawn = faces.draw(&run("ab", &Named::default()), 10.0);
        assert!(drawn.undrawn.is_empty(), "{:?}", drawn.undrawn);
        assert_eq!(families(&faces, &drawn), ["Alpha"]);
    }

    #[test]
    fn the_same_text_naming_another_family_draws_in_that_family() {
        // The order a unit is walked is the run's own, so a decision kept for one run must not answer
        // another that names a face of its own.
        let faces = Faces::of(vec![
            face("Alpha", "ab").build(),
            face("Beta", "ab").build(),
        ])
        .document();
        let alpha = naming("Alpha");
        let beta = naming("Beta");
        assert_eq!(
            families(&faces, &faces.draw(&run("ab", &alpha), 10.0)),
            ["Alpha"]
        );
        assert_eq!(
            families(&faces, &faces.draw(&run("ab", &beta), 10.0)),
            ["Beta"]
        );
    }

    #[test]
    fn the_same_character_between_another_script_draws_in_that_script_s_face() {
        // A digit states no script of its own: it is drawn in the script of the text around it. The
        // Lao face ranks first for a Lao unit and the other for a Latin one, so the same digit is two
        // units in two runs and a decision kept for one must not answer the other.
        let faces = Faces::of(vec![
            face("Alpha", "a5").build(),
            face("Beta", "ລ5")
                .gsub(&layout::gsub(*b"lao ", &[], &[]))
                .build(),
        ])
        .document();
        assert_eq!(
            families(&faces, &faces.draw(&run("a5", &Named::default()), 10.0)),
            ["Alpha"]
        );
        assert_eq!(
            families(&faces, &faces.draw(&run("ລ5", &Named::default()), 10.0)),
            ["Beta"]
        );
    }

    #[test]
    fn a_unit_the_page_s_face_choice_has_no_bound_left_for_is_named_undrawn() {
        let faces = Faces::of(vec![face("Alpha", "ab").build()]).document();
        let named = Named::default();
        let mut work = 1;
        let drawn = faces.draw_within(&run("ab", &named), 10.0, &mut work);
        assert_eq!(
            work, 0,
            "the bound is spent on the face the first unit asked"
        );
        assert_eq!(drawn.segments.len(), 1, "the first unit is drawn");
        assert_eq!(
            drawn.undrawn.iter().copied().collect::<Vec<char>>(),
            ['b'],
            "the unit the bound left no face for is named undrawn"
        );
    }

    #[test]
    fn a_latin_word_inside_an_arabic_run_takes_the_latin_face() {
        // One run of two scripts: the per-unit substitution is what makes it drawable at all.
        let faces = Faces::of(vec![
            face("Latin Test", "abc").build(),
            face("Arabic Test", "ابت").build(),
        ]);
        let drawn = faces.draw(&run("abcابت", &Named::default()), 10.0);
        assert_eq!(families(&faces, &drawn), ["Latin Test", "Arabic Test"]);
        assert_eq!(drawn.segments[0].glyphs.len(), 3, "one glyph a letter");
        // Three glyphs of five hundred units at ten points over a thousand units to the em.
        assert_eq!(drawn.segments[1].x_pt, 15.0);
        assert_eq!(drawn.width, 30.0);
    }

    #[test]
    fn a_face_the_set_does_not_hold_is_named_and_the_ranked_face_draws_it() {
        let faces = Faces::of(vec![face("Latin Test", "abc").build()]);
        let drawn = faces.draw(&run("abc", &naming("Calibri")), 10.0);
        assert_eq!(families(&faces, &drawn), ["Latin Test"]);
        assert!(drawn.events.contains(&Event::Absent {
            named: "Calibri".to_owned()
        }));
        // The absence is the whole statement: the family is not held, so there is no face it could
        // have drawn this script's text in and no second sentence to say.
        assert!(
            !drawn
                .events
                .iter()
                .any(|event| matches!(event, Event::Script { .. }))
        );
    }

    #[test]
    fn a_document_naming_calibri_is_drawn_by_its_counterpart_and_says_nothing() {
        // The counterpart is the family's own shape at its own advances, so the document's statement
        // stands and the page has nothing to report.
        let faces = Faces::of(vec![face("Carlito", "abc").build()]);
        let drawn = faces.draw(&run("abc", &naming("Calibri")), 10.0);
        assert_eq!(families(&faces, &drawn), ["Carlito"]);
        assert!(drawn.events.is_empty(), "{:?}", drawn.events);
    }

    #[test]
    fn greek_text_in_a_counterpart_names_the_face_that_drew_it() {
        // A counterpart keeps the named family's Latin advances, not its Greek ones: the page says
        // which face drew the Greek.
        let faces = Faces::of(vec![face("Carlito", "αβγ").build()]);
        let drawn = faces.draw(&run("αβγ", &naming("Calibri")), 10.0);
        assert_eq!(families(&faces, &drawn), ["Carlito"]);
        assert_eq!(
            drawn.events,
            [Event::Script {
                script: "Greek",
                drawn: "Carlito".to_owned(),
            }]
        );
    }

    #[test]
    fn a_bold_run_in_a_family_with_no_bold_member_is_drawn_in_its_regular_member() {
        // The regular face with the weight synthesised keeps the run upright; the family's italic
        // member would lean text the run never asked to lean.
        let faces = Faces::of(vec![
            Builder::new("Latin Test")
                .glyph(2, 500, &SQUARE_OUTLINE)
                .map('a', 2)
                .build(),
            Builder::new("Latin Test")
                .glyph(2, 700, &SQUARE_OUTLINE)
                .map('a', 2)
                .italic()
                .build(),
        ]);
        let drawn = faces.draw(
            &Run {
                bold: true,
                ..run("a", &naming("Latin Test"))
            },
            10.0,
        );
        assert_eq!(drawn.width, 5.0);
        assert!(drawn.events.contains(&Event::Synthesised {
            face: "Latin Test".to_owned(),
            style: Style::Bold,
        }));
    }

    #[test]
    fn a_document_naming_a_family_with_no_counterpart_is_drawn_in_its_class_and_says_so() {
        let faces = Faces::of(vec![face("Liberation Serif", "abc").build()]);
        let drawn = faces.draw(&run("abc", &naming("Georgia")), 10.0);
        assert_eq!(families(&faces, &drawn), ["Liberation Serif"]);
        assert!(drawn.events.contains(&Event::Substituted {
            named: "Georgia".to_owned(),
            drawn: "Liberation Serif".to_owned(),
        }));
    }

    #[test]
    fn a_glyph_that_falls_to_another_face_names_the_script_and_not_a_substitution() {
        // The run names a family the set draws in its counterpart: the counterpart draws the text,
        // and one Greek character it has no glyph for falls to another face. That is a fact about
        // the character's script, stated with the face that drew it — not a substitution of the
        // family its pages are drawn in.
        let faces = Faces::of(vec![
            face("Carlito", "a").build(),
            face("Alpha", "\u{03B1}").build(),
        ]);
        let drawn = faces.draw(&run("a\u{03B1}", &naming("Calibri")), 10.0);
        assert_eq!(families(&faces, &drawn), ["Carlito", "Alpha"]);
        assert!(
            !drawn
                .events
                .iter()
                .any(|event| matches!(event, Event::Substituted { .. })),
            "{:?}",
            drawn.events
        );
        assert!(drawn.events.contains(&Event::Script {
            script: "Greek",
            drawn: "Alpha".to_owned(),
        }));
    }

    #[test]
    fn a_run_naming_a_family_in_another_case_is_drawn_in_it_and_says_nothing() {
        // The name a run states is compared the way the lookup compares it — lowercased and folded —
        // so a family with a non-ASCII letter is the one its run named whatever the case it is
        // written in, and the page says nothing.
        let faces = Faces::of(vec![face("Épreuve", "abc").build()]);
        let drawn = faces.draw(&run("abc", &naming("ÉPREUVE")), 10.0);
        assert_eq!(families(&faces, &drawn), ["Épreuve"]);
        assert!(drawn.events.is_empty(), "{:?}", drawn.events);
    }

    #[test]
    fn a_run_naming_no_face_is_drawn_in_the_stated_default() {
        // The default is the font layer's own `DEFAULT_FAMILY`, read from its one home. A document
        // that states no face states nothing for the page to report.
        let faces = Faces::of(vec![face(DEFAULT_FAMILY, "abc").build()]);
        let drawn = faces.draw(&run("abc", &Named::default()), 10.0);
        assert_eq!(families(&faces, &drawn), [DEFAULT_FAMILY]);
        assert!(drawn.events.is_empty(), "{:?}", drawn.events);
    }

    #[test]
    fn two_sets_holding_the_same_faces_in_another_order_draw_the_same_picture() {
        let alpha = face("Alpha", "abc").build();
        let beta = face("Beta", "abc").build();
        let one = Faces::of(vec![alpha.clone(), beta.clone()]);
        let other = Faces::of(vec![beta, alpha]);
        assert_eq!(
            one.digest(),
            other.digest(),
            "the digest is the set's identity"
        );
        let first = one.draw(&run("abc", &Named::default()), 10.0);
        let second = other.draw(&run("abc", &Named::default()), 10.0);
        assert_eq!(
            one.name(first.segments[0].face),
            other.name(second.segments[0].face)
        );
        assert_eq!(first.segments[0].glyphs, second.segments[0].glyphs);
        assert_eq!(first.width, second.width);
        // The ranking's family key decides it, not the order the files were given in.
        assert_eq!(one.name(first.segments[0].face), "Alpha");
    }

    #[test]
    fn letter_spacing_moves_each_placed_glyph() {
        let faces = Faces::of(vec![face("Latin Test", "abc").build()]);
        let plain = faces.draw(&run("ab", &Named::default()), 10.0);
        let spaced = faces.draw(
            &Run {
                letter_spacing_pt: 2.0,
                missing: false,
                ..run("ab", &Named::default())
            },
            10.0,
        );
        let plain_glyphs = &plain.segments[0].glyphs;
        let spaced_glyphs = &spaced.segments[0].glyphs;
        let plain_step = plain_glyphs[1].x_pt - plain_glyphs[0].x_pt;
        let spaced_step = spaced_glyphs[1].x_pt - spaced_glyphs[0].x_pt;
        assert!((spaced_step - plain_step - 2.0).abs() < 0.001);
        assert!((spaced.width - plain.width - 4.0).abs() < 0.001);
    }

    #[test]
    fn a_face_that_draws_part_of_a_unit_does_not_take_it() {
        // `اب` is one joining run, so it is one unit: the face that draws only its first letter must
        // not take it while another face draws both.
        let faces = Faces::of(vec![
            face("Arabic Test", "ا").build(),
            face("Zebra Arabic", "اب").build(),
        ]);
        let drawn = faces.draw(&run("اب", &Named::default()), 10.0);
        assert_eq!(families(&faces, &drawn), ["Zebra Arabic"]);
        assert_eq!(drawn.undrawn, BTreeSet::<char>::new());
    }

    #[test]
    fn a_character_no_face_draws_is_named_undrawn_and_drawn_as_the_missing_glyph() {
        let faces = Faces::of(vec![face("Latin Test", "abc").build()]);
        let drawn = faces.draw(&run("abx", &Named::default()), 10.0);
        assert_eq!(drawn.undrawn, BTreeSet::from(['x']));
        let glyphs = &drawn.segments[0].glyphs;
        assert_eq!(
            glyphs.len(),
            3,
            "the two it can draw and the box for the third"
        );
        assert_eq!(glyphs[2].id, 0, "the box is the face's missing glyph");
    }

    #[test]
    fn a_set_holding_the_familys_bold_member_draws_it_without_synthesising() {
        let faces = Faces::of(vec![
            face("Bold Test", "abc").build(),
            face("Bold Test", "abc").bold().build(),
        ]);
        let unnamed = Named::default();
        let bold = Run {
            bold: true,
            ..run("abc", &unnamed)
        };
        let drawn = faces.draw(&bold, 10.0);
        assert!(!drawn.segments[0].synthetic_bold);
        assert!(
            !drawn
                .events
                .iter()
                .any(|event| matches!(event, Event::Synthesised { .. }))
        );
    }

    #[test]
    fn a_set_holding_only_the_regular_member_synthesises_the_weight() {
        let faces = Faces::of(vec![face("Bold Test", "abc").build()]);
        let unnamed = Named::default();
        let bold = Run {
            bold: true,
            ..run("abc", &unnamed)
        };
        let drawn = faces.draw(&bold, 10.0);
        assert!(drawn.segments[0].synthetic_bold);
        assert!(drawn.events.contains(&Event::Synthesised {
            face: "Bold Test".to_owned(),
            style: Style::Bold,
        }));
    }

    #[test]
    fn a_placeholder_face_is_never_chosen() {
        let faces = Faces::of(vec![
            Builder::new("Aaa Placeholder").placeholder().build(),
            face("Zzz Real", "abc").build(),
        ]);
        let drawn = faces.draw(&run("abc", &Named::default()), 10.0);
        assert_eq!(families(&faces, &drawn), ["Zzz Real"]);
        assert_eq!(drawn.undrawn, BTreeSet::<char>::new());
    }

    #[test]
    fn a_script_whose_faces_state_no_layout_is_named_unshaped() {
        let faces = Faces::of(vec![face("Arabic Test", "اب").build()]);
        let drawn = faces.draw(&run("اب", &Named::default()), 10.0);
        assert!(drawn.events.contains(&Event::Unshaped {
            face: "Arabic Test".to_owned(),
            script: "Arabic",
        }));

        // A face that states an Arabic record shapes the same run, and nothing is said.
        let shaped = face("Arabic Test", "اب")
            .gsub(&layout::gsub(*b"arab", &[], &[]))
            .build();
        let faces = Faces::of(vec![shaped]);
        let drawn = faces.draw(&run("اب", &Named::default()), 10.0);
        assert!(
            !drawn
                .events
                .iter()
                .any(|event| matches!(event, Event::Unshaped { .. }))
        );
    }

    #[test]
    fn a_face_the_document_carries_outranks_the_named_face_and_the_machines() {
        let faces =
            Faces::of(vec![face("Latin Test", "abc").build()]).with_document(vec![Embedded {
                family: "Calibri".to_owned(),
                bold: false,
                italic: false,
                bytes: face("Something Else", "abc").build(),
            }]);
        let drawn = faces.draw(&run("abc", &naming("Calibri")), 10.0);
        // The document's own statement of the family is the name it is known by.
        assert_eq!(families(&faces, &drawn), ["Calibri"]);
        assert!(drawn.events.is_empty(), "{:?}", drawn.events);
    }

    #[test]
    fn a_bracket_in_a_right_to_left_run_is_drawn_as_its_pair() {
        // The run's characters are mirrored, so the glyph the page draws is the pair's.
        let faces = Faces::of(vec![face("Hebrew Test", "אב()").build()]);
        let unnamed = Named::default();
        let rtl = Run {
            direction: Direction::Rtl,
            ..run("(אב)", &unnamed)
        };
        let drawn = faces.draw(&rtl, 10.0);
        assert_eq!(drawn.segments[0].level % 2, 1, "the run is right-to-left");
        let ids: Vec<u16> = drawn.segments[0]
            .glyphs
            .iter()
            .map(|glyph| glyph.id)
            .collect();
        // `(` maps to glyph 4 and `)` to glyph 5; the mirrored run draws 5 first and 4 last.
        assert_eq!(ids.first(), Some(&5));
        assert_eq!(ids.last(), Some(&4));
        assert!(
            drawn.segments[0].glyphs[0].x_pt > drawn.segments[0].glyphs[1].x_pt,
            "the first glyph of a right-to-left run is its rightmost"
        );
    }

    #[test]
    fn a_hidden_face_does_not_take_the_characters_a_real_face_draws() {
        // The platform's hidden faces — `.Al Bayan PUA`, `.ADT Slab Numeric` — sort before every real
        // family by name. A bracket and a digit state no script of their own, so they are ranked for
        // the script around them and the real face draws them; the hidden one draws nothing here.
        let faces = Faces::of(vec![
            face(".Hidden", "()0123456789%").build(),
            face("Real Test", "first(a)42%").build(),
        ]);
        let drawn = faces.draw(&run("first (a) 42%", &Named::default()), 10.0);
        assert_eq!(drawn.undrawn, BTreeSet::<char>::new());
        for segment in &drawn.segments {
            assert_eq!(
                faces.name(segment.face),
                "Real Test",
                "every character is drawn by the real face"
            );
        }
    }

    #[test]
    fn a_process_keeps_at_most_the_files_the_vocabulary_states() {
        // The budget is the process's, not this set's, so the assertion is the bound and not a count:
        // another test may already have spent what the process may keep.
        let bound = vocabulary().render.faces_retained_max;
        let directory = tempfile::TempDir::new().expect("a directory");
        for index in 0..bound.saturating_add(8) {
            let font = face(&format!("Face {index}"), "ক").build();
            std::fs::write(directory.path().join(format!("face{index}.ttf")), font)
                .expect("a face is written");
        }
        let faces = Faces::from_roots(&[directory.path().to_path_buf()]);
        assert_eq!(
            faces.names().len(),
            bound.saturating_add(8) + Faces::carried().names().len()
        );
        // A character in the same block as the faces' own maps is what makes the choice parse every
        // candidate — a face that states the block is asked — and no face maps this one, so every file
        // is read and each is charged to the budget the first time.
        let drawn = faces.draw(&run("খ", &Named::default()), 10.0);
        assert_eq!(drawn.undrawn, BTreeSet::from(['খ']));
        let (files, _) = Faces::retained();
        assert_eq!(
            files, bound,
            "the process keeps at most the {bound} files it states, and keeps {files}"
        );
    }

    // ── the faces the crate carries ───────────────────────────────────────────────────────────

    #[test]
    fn a_carried_arabic_word_is_one_joined_unit_in_the_arabic_face() {
        let faces = Faces::carried();
        let drawn = faces.draw(&run("ببب", &Named::default()), 10.0);
        assert_eq!(drawn.segments.len(), 1, "one joining run, one stretch");
        assert_eq!(faces.name(drawn.segments[0].face), "Noto Sans Arabic");
        assert_eq!(drawn.segments[0].glyphs.len(), 3);
        let ids: Vec<u16> = drawn.segments[0]
            .glyphs
            .iter()
            .map(|glyph| glyph.id)
            .collect();
        assert!(
            ids.iter().any(|id| *id != ids[0]),
            "a joined run takes a form of its own, not the isolated glyph three times: {ids:?}"
        );
        assert_eq!(drawn.undrawn, BTreeSet::<char>::new());
    }

    #[test]
    fn a_carried_hebrew_word_is_drawn_right_to_left() {
        let faces = Faces::carried();
        let unnamed = Named::default();
        let rtl = Run {
            direction: Direction::Rtl,
            ..run("אב", &unnamed)
        };
        let drawn = faces.draw(&rtl, 10.0);
        assert_eq!(drawn.segments.len(), 1);
        assert_eq!(faces.name(drawn.segments[0].face), "Noto Sans Hebrew");
        let glyphs = &drawn.segments[0].glyphs;
        assert_eq!(glyphs.len(), 2);
        assert!(
            glyphs[0].x_pt > glyphs[1].x_pt,
            "the first glyph of a right-to-left run is its rightmost"
        );
    }

    #[test]
    fn the_carried_set_draws_the_scripts_it_carries() {
        // The set carries one face per script group, so a document in any of them draws on a machine
        // with no fonts at all: a Devanagari syllable, a Thai word and an Ethiopic one each come out
        // as glyphs of the face carried for them.
        let faces = Faces::carried();
        for (text, family) in [
            ("क्\u{200D}ष", "Noto Sans Devanagari"),
            ("ไทย", "Noto Sans Thai"),
            ("ኢትዮጵያ", "Noto Sans Ethiopic"),
        ] {
            let drawn = faces.draw(&run(text, &Named::default()), 10.0);
            assert_eq!(drawn.undrawn, BTreeSet::<char>::new(), "`{text}` is drawn");
            assert_eq!(families(faces, &drawn), [family], "`{text}`");
            assert!(
                drawn
                    .segments
                    .iter()
                    .all(|segment| !segment.glyphs.is_empty()),
                "`{text}` is drawn as glyphs rather than as empty stretches"
            );
        }
    }

    #[test]
    fn the_carried_set_draws_what_it_cannot_hold_as_the_missing_glyph() {
        // The crate carries no Bengali face, so a syllable is one unit no face can draw: its
        // characters are named, and the page draws the face's missing glyph for them at its own
        // advance rather than leaving a hole. The joiner it holds draws nothing at all.
        let faces = Faces::carried();
        let syllable = "ক্\u{200D}ষ";
        let units = shape::units(&syllable.chars().collect::<Vec<_>>());
        assert_eq!(units.len(), 1, "a syllable is one unit");
        let drawn = faces.draw(&run(syllable, &Named::default()), 10.0);
        assert_eq!(drawn.undrawn, BTreeSet::from(['ক', '্', 'ষ']));
        assert!(
            drawn
                .segments
                .iter()
                .flat_map(|segment| &segment.glyphs)
                .all(|glyph| glyph.id == 0),
            "every glyph is the face's missing glyph"
        );
        // No CJK face is carried either, so a Han character is named undrawable and drawn the same.
        let drawn = faces.draw(&run("東", &Named::default()), 10.0);
        assert_eq!(drawn.undrawn, BTreeSet::from(['東']));
        assert!(drawn.width > 0.0, "the missing glyph takes its own advance");
    }

    #[test]
    fn a_run_is_shaped_in_its_own_directions_level_not_the_paragraphs() {
        // A paragraph of Hebrew text that states itself left to right: the letters are drawn
        // right-to-left at an odd level, and a cursive lookup states which glyph of a pair carries
        // the attachment by the direction of the run it draws — the run's own, not the paragraph's.
        // The two glyphs' exit anchors stand at different heights, so the one the attachment takes
        // is visible in the second glyph's offset.
        let gpos = layout::gpos(
            *b"hebr",
            &[(b"curs", &[0])],
            &[layout::Lookup {
                flag: 0,
                subtables: vec![layout::Subtable::Cursive {
                    glyphs: vec![1, 2],
                    anchors: vec![
                        (Some((0, 0)), Some((500, 100))),
                        (Some((0, 0)), Some((500, 200))),
                    ],
                }],
            }],
        );
        let faces = Faces::of(vec![
            Builder::new("Hebrew Test")
                .glyph(1, 500, &SQUARE_OUTLINE)
                .map('\u{05D0}', 1)
                .glyph(2, 500, &SQUARE_OUTLINE)
                .map('\u{05D1}', 2)
                .gpos(&gpos)
                .build(),
        ]);
        let drawn = faces.draw(&run("\u{05D0}\u{05D1}", &Named::default()), 1000.0);
        assert_eq!(drawn.segments[0].level % 2, 1, "the run is right-to-left");
        let second = drawn.segments[0]
            .glyphs
            .iter()
            .find(|glyph| glyph.id == 2)
            .expect("the second letter is drawn");
        assert_eq!(
            second.y_pt, 200.0,
            "the pair attaches the way a right-to-left run states"
        );
    }

    #[test]
    fn a_line_is_measured_in_the_face_its_own_text_is_drawn_in() {
        // Two faces of one set, each with its own vertical metrics: a line of Latin is measured in
        // the Latin face and a line of Han in the East Asian one, whatever the run's Latin name is.
        // Each face is the one its own slot states by default, so the choice is the document's own
        // statement rather than a ranking: the Latin slot's default and the East Asian slot's.
        let faces = Faces::of(vec![
            face(DEFAULT_FAMILY, "abc").metrics(900, -300, 0).build(),
            face(FALLBACK_EAST_ASIAN_FAMILY, "\u{6F22}")
                .metrics(800, -200, 0)
                .build(),
        ]);
        let latin = faces.metrics(&Named::default(), "abc", false, false, 10.0);
        assert_eq!(latin.ascent_pt, 9.0);
        assert_eq!(latin.descent_pt, 3.0);
        assert_eq!(latin.text_height_pt, 12.0);

        let han = faces.metrics(&Named::default(), "\u{6F22}", false, false, 10.0);
        assert_eq!(han.ascent_pt, 8.0, "the East Asian face's ascent");
        assert_eq!(han.descent_pt, 2.0);
        assert_eq!(han.text_height_pt, 10.0);

        // A line of no strong character is measured in the Latin slot, which is the face every
        // character outside the other two slots is drawn from.
        let digits = faces.metrics(&Named::default(), "12 34", false, false, 10.0);
        assert_eq!(digits.ascent_pt, 9.0);
    }

    #[test]
    fn a_family_the_document_embeds_that_draws_nothing_is_named_as_a_script_fallback() {
        // The document states `Document Face` and embeds a face under that name, but that face cannot
        // draw the unit: the set's own face draws it, and the answer says which script it drew there.
        // The family is not absent — the document states it — and no substitution is named: its text
        // fell to another face for this unit's script.
        let faces =
            Faces::of(vec![face("Fallback", "abc").build()]).with_document(vec![Embedded {
                family: "Document Face".to_owned(),
                bold: false,
                italic: false,
                bytes: face("Embedded", "").build(),
            }]);
        let drawn = faces.draw(&run("abc", &naming("Document Face")), 10.0);
        assert_eq!(families(&faces, &drawn), ["Fallback"]);
        assert_eq!(
            drawn.events,
            [Event::Script {
                script: "Latin",
                drawn: "Fallback".to_owned(),
            }]
        );
    }

    #[test]
    fn a_line_is_measured_in_the_face_that_draws_its_first_strong_character() {
        // Two faces ranked by name, and only the second draws the line's first strong character: the
        // line is measured in the face that draws it, not in the first face the set can parse.
        let faces = Faces::of(vec![
            face("Alpha", "abc").metrics(900, -300, 0).build(),
            face("Zeta", "\u{6F22}").metrics(800, -200, 0).build(),
        ]);
        let han = faces.metrics(&Named::default(), "\u{6F22}", false, false, 10.0);
        assert_eq!(han.ascent_pt, 8.0, "the face that draws the Han character");
        assert_eq!(han.descent_pt, 2.0);
        assert_eq!(han.text_height_pt, 10.0);
        // A line the first-ranked face draws is measured in it.
        let latin = faces.metrics(&Named::default(), "abc", false, false, 10.0);
        assert_eq!(latin.ascent_pt, 9.0);
    }

    #[test]
    fn an_index_the_set_does_not_hold_answers_nothing() {
        let faces = Faces::of(vec![face("Latin Test", "abc").build()]);
        assert_eq!(faces.name(1), "");
        assert_eq!(faces.name(usize::MAX), "");
        assert!(faces.face(1).is_err());
    }

    #[test]
    fn a_stretch_of_one_face_is_shaped_in_each_script_it_holds() {
        // One face draws a Latin word and the Han character after it: the stretch is one, and each
        // piece is shaped by its own script's record — the Han one substitutes, the Latin one does
        // not.
        let gsub = layout::gsub(
            *b"hani",
            &[(b"ccmp", &[0])],
            &[layout::Lookup {
                flag: 0,
                subtables: vec![layout::Subtable::Single {
                    glyphs: vec![3],
                    substitutes: vec![4],
                }],
            }],
        );
        let faces = Faces::of(vec![
            Builder::new("Mixed Test")
                .glyph(1, 250, &[])
                .map(' ', 1)
                .glyph(2, 500, &SQUARE_OUTLINE)
                .map('a', 2)
                .glyph(3, 500, &SQUARE_OUTLINE)
                .map('\u{6F22}', 3)
                .glyph(4, 500, &SQUARE_OUTLINE)
                .gsub(&gsub)
                .build(),
        ]);
        let drawn = faces.draw(&run("a\u{6F22}", &Named::default()), 10.0);
        assert_eq!(drawn.segments.len(), 1, "one stretch of one face");
        let ids: Vec<u16> = drawn.segments[0]
            .glyphs
            .iter()
            .map(|glyph| glyph.id)
            .collect();
        assert_eq!(ids, vec![2, 4], "the Han glyph is the one the record made");
    }

    #[test]
    fn a_run_measures_the_glyphs_it_places() {
        // A character that is never drawn — a joiner — places nothing and moves nothing: the run is
        // as wide as the two letters it draws, not as wide as its glyphs' advances together.
        let faces = Faces::of(vec![
            Builder::new("Joiners")
                .glyph(1, 500, &SQUARE_OUTLINE)
                .map('a', 1)
                .glyph(2, 300, &SQUARE_OUTLINE)
                .map('\u{200D}', 2)
                .glyph(3, 500, &SQUARE_OUTLINE)
                .map('b', 3)
                .build(),
        ]);
        let drawn = faces.draw(&run("a\u{200D}b", &Named::default()), 10.0);
        assert_eq!(
            drawn.segments[0].glyphs.len(),
            2,
            "the joiner draws nothing"
        );
        assert_eq!(
            drawn.width, 10.0,
            "two glyphs of five hundred units at ten points"
        );
    }

    #[test]
    fn the_width_a_run_measures_is_the_width_its_glyphs_take() {
        // What a line breaker measures with is what the page draws: a kern pair, a ligature and a
        // mark placed on its anchor each draw a run the glyphs' own advances do not state, and the
        // width answers the right edge of the last glyph placed.
        let faces = Faces::carried();
        let size = 12.0;
        for text in ["AV", "fi", "a\u{0301}", "AVA", "office"] {
            let drawn = faces.draw(&run(text, &Named::default()), size);
            let mut right: f64 = 0.0;
            for segment in &drawn.segments {
                let Ok(face) = faces.face(segment.face) else {
                    continue;
                };
                let units = f64::from(face.units_per_em());
                for glyph in &segment.glyphs {
                    let advance = f64::from(face.advance(glyph.id)) * size / units;
                    right = right.max(glyph.x_pt + advance);
                }
            }
            assert!(
                (drawn.width - right).abs() < 1e-9,
                "{text}: the run measures {} and draws {right}",
                drawn.width
            );
        }
    }

    #[test]
    fn a_name_tagged_with_a_subset_prefix_is_the_face_it_names() {
        // A PDF that embeds a face's subset names it `ABCDEF+Baskerville`, and the machine installs
        // `Baskerville`: the tag is the file's own bookkeeping, so the name it is attached to is the
        // name the set is asked about — and the face that answers it is the one the answer says drew
        // it, not one it reports as substituted or unmappable.
        let faces = Faces::of(vec![face("Baskerville", "abc").build()]);
        let Some(Matched::Stated(index)) = faces.face_named("ABCDEF+Baskerville", false, false)
        else {
            panic!("the face is held under its own name");
        };
        assert!(faces.drew_named(index, "ABCDEF+Baskerville"));
    }

    #[test]
    fn a_cluster_states_its_characters_at_one_glyph() {
        // A syllable drawn as two glyphs — a pre-base sign and its base — states the characters of the
        // cluster at the first glyph and at no other: a `/ToUnicode` map built from this answer keeps
        // the virama of a conjunct and reads the syllable in the order it was written.
        let drawn = Drawn {
            segments: vec![Segment {
                face: 0,
                level: 0,
                x_pt: 0.0,
                glyphs: vec![
                    Placed {
                        id: 3,
                        cluster: 1,
                        unit: 0,
                        x_pt: 0.0,
                        y_pt: 0.0,
                    },
                    Placed {
                        id: 4,
                        cluster: 0,
                        unit: 0,
                        x_pt: 5.0,
                        y_pt: 0.0,
                    },
                    Placed {
                        id: 5,
                        cluster: 2,
                        unit: 2,
                        x_pt: 10.0,
                        y_pt: 0.0,
                    },
                ],
                ascent_pt: 8.0,
                descent_pt: 2.0,
                line_gap_pt: 0.0,
                synthetic_bold: false,
                synthetic_italic: false,
            }],
            width: 15.0,
            undrawn: BTreeSet::new(),
            events: Vec::new(),
        };
        assert_eq!(
            drawn.glyphs("हिन्दी"),
            vec![
                (0, 3, Some("हि".to_owned())),
                (0, 4, None),
                (0, 5, Some("न्दी".to_owned())),
            ]
        );
    }

    #[test]
    fn an_unreadable_symbol_face_is_named_untrusted() {
        let mut bytes = Builder::new("Wingdings")
            .glyph(1, 500, &SQUARE_OUTLINE)
            .map('a', 1)
            .build();
        let tables = usize::from(u16::from_be_bytes([bytes[4], bytes[5]]));
        let mut cmap = None;
        for index in 0..tables {
            let entry = 12 + index * 16;
            if &bytes[entry..entry + 4] == b"cmap" {
                let offset = u32::from_be_bytes(
                    bytes[entry + 8..entry + 12]
                        .try_into()
                        .expect("a table offset"),
                ) as usize;
                cmap = Some(offset);
            }
        }
        let offset = cmap.expect("the builder states a cmap table");
        bytes[offset + 2..offset + 4].fill(0);
        let faces = Faces::of(vec![bytes]);
        let mut events = Vec::new();
        assert_eq!(
            faces.symbol_face_holding("Wingdings", 0xFE, '\u{2611}', false, false, &mut events,),
            None,
            "an unreadable face draws nothing"
        );
        assert!(
            events
                .iter()
                .any(|event| matches!(event, Event::Untrusted { .. })),
            "the unreadable symbol face is named: {events:?}"
        );
    }

    #[test]
    fn a_named_symbol_face_is_found_by_the_slot_it_draws() {
        let font = Builder::new("Symbol Fixture")
            .glyph(1, 500, &SQUARE_OUTLINE)
            .map('\u{F0FE}', 1)
            .build();
        let faces = Faces::of(vec![font]).document();
        assert_eq!(
            faces.symbol_face_holding(
                "Symbol Fixture",
                0xFE,
                '\u{2611}',
                false,
                false,
                &mut Vec::new(),
            ),
            Some(("Symbol Fixture".to_owned(), '\u{F0FE}')),
            "the face places the slot it maps"
        );
        assert_eq!(
            faces.symbol_face_holding(
                "Symbol Fixture",
                0xFD,
                '\u{2611}',
                false,
                false,
                &mut Vec::new(),
            ),
            None,
            "the face states no glyph for that slot"
        );
    }

    #[test]
    fn a_machine_face_named_like_a_carried_symbol_face_keeps_its_place() {
        let faces = Faces::of(vec![
            face("Noto Sans Symbols", "abc").build(),
            face("Zzz Test", "abc").build(),
        ]);
        let order = faces.ranked("Common", false, false);
        let position = |family: &str| {
            order
                .iter()
                .position(|index| faces.entries[*index].family() == family)
                .unwrap_or_else(|| panic!("{family} is in the set"))
        };
        assert!(
            position("Noto Sans Symbols") < position("Zzz Test"),
            "a machine face named like a carried symbol face is not demoted"
        );
    }

    #[test]
    fn carried_symbol_faces_rank_after_the_ordinary_faces() {
        let faces = Faces::carried();
        let order = faces.ranked("Common", false, false);
        let position = |family: &str| {
            order
                .iter()
                .position(|index| faces.entries[*index].family() == family)
                .unwrap_or_else(|| panic!("{family} is in the carried set"))
        };
        let dejavu = position("DejaVu Sans");
        let math = position("Noto Sans Math");
        let symbols2 = position("Noto Sans Symbols 2");
        let symbols = position("Noto Sans Symbols");
        assert!(
            symbols2 > dejavu && symbols2 > math,
            "Symbols 2 ranks after the ordinary symbol faces"
        );
        assert!(symbols > symbols2, "Symbols ranks after Symbols 2");
    }
}
