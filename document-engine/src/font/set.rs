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
//!    substitute when the family itself is not present — resolved in this set;
//! 3. a face **installed on the machine** that can draw every character of the unit;
//! 4. a face the **engine carries** that can draw every character of the unit;
//! 5. otherwise the unit's characters are named undrawable.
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
//! A family's own bold or italic member is taken where the set holds one, and the regular member
//! otherwise, which is when the weight is drawn as a stroke or the text as a lean and the answer says
//! so. A family the set holds in another style is not a substitution: the document's statement of the
//! family is kept, and only the weight is the engine's.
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
//! too. A set that does not hold the family it is asked for draws the run in
//! the ranked face for its script, and the answer names the face that drew it, so a caller can tell a
//! document that names a face from one that leaves the choice to the engine.
//!
//! # What "can draw the character" means
//!
//! `Face::glyph` answers an outline, and a character without one is not drawn — but a space and the
//! joiners are characters a face places and never draws, and a face is not refused a unit for them:
//! `places` asks for an outline, or for an advance when the character is blank, or for nothing at
//! all when it is a default ignorable. A placeholder face draws nothing at all and is never chosen.
//!
//! # What a run comes back as
//!
//! `Faces::draw` shapes every unit in the face chosen for it, groups consecutive units that share a
//! face into one stretch, splits each stretch at the visual runs `order::visual` states, shapes
//! each piece, and places the pieces left to right — and inside a right-to-left run right to left,
//! because the shaper answers a run's glyphs in logical order and the first of them is its rightmost.
//! A bracket in a right-to-left run is drawn as its pair, which is what `unicode::mirror` is for.
//! A unit no face can draw contributes its characters to `Drawn::undrawn` and no advance; a unit
//! whose face draws only some of its characters contributes the ones it can and names the rest.
//!
//! `Drawn::events` says what the answer must be told: that the default drew a run, that a named
//! face did not, that a script's text was drawn in another face, that a weight was synthesised, that
//! a face states no layout for a script, that a face could not be read, that a face's own layout
//! asked for more work than the engine does, or that a face carries a character only as a picture the
//! page cannot place. Events are deduplicated within one run; the page deduplicates across runs.

use std::collections::{BTreeMap, BTreeSet};
use std::ops::Range;
use std::path::PathBuf;
use std::sync::{Arc, LazyLock};

use super::Face;
use super::carried;
use super::order::{self, Direction};
use super::shape::{self, Options};
use super::system::{self, FontFile};
use super::unicode::{self, Slot};
use super::{DEFAULT_FAMILY, FALLBACK_EAST_ASIAN_FAMILY};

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
            folded: fold(&family),
            postscript_folded: fold(postscript),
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

/// How a name a file states resolved in a set: the face the name itself, or the metric-compatible
/// substitute a suite draws it with.
///
/// The two are kept apart because only one of them is a substitution: a PDF that names a face the set
/// holds draws in that face and says nothing, while one drawn in a substitute is named in the
/// document's notes.
pub(crate) enum Matched {
    /// The set holds a face whose family or PostScript name is the stated one.
    Stated(usize),
    /// The set holds the metric-compatible substitute for the stated name.
    Substituted(usize),
}

impl Faces {
    /// The machine's faces and the crate's own: what a product draws with.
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
        }
    }

    /// This set plus the faces a document carries, which outrank everything else.
    #[must_use]
    pub(crate) fn with_document(&self, embedded: Vec<Embedded>) -> Faces {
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
    /// The face is held by the file it is in, so a file the process's budget does not keep is parsed
    /// for this call alone.
    pub(crate) fn face(&self, face: usize) -> Result<Arc<Face>, super::FontError> {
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

    /// The face a stated name resolves to: the family or PostScript name the set holds, else the
    /// metric-compatible substitute a suite draws it with.
    ///
    /// This is the resolution a page view applies to a name a run states (step 2 of the module's
    /// rule), read by the PDF arm for a font the file names and does not embed. The member of the
    /// stated weight and slant is taken where the set holds one, and the regular member otherwise.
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
        let folded = fold(name);
        if let Some(index) = self.best_where(|entry| entry.states(&key), bold, italic) {
            return Some(Matched::Stated(index));
        }
        if let Some(index) = self.best_where(|entry| entry.folds_to(&folded), bold, italic) {
            return Some(Matched::Stated(index));
        }
        let substitute = carried::substitute(name)?;
        self.best(self.held(&substitute.to_lowercase()), bold, italic)
            .map(Matched::Substituted)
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

    /// Whether the face at `index` is the one `name` states — [`Entry::is_named`], the comparison
    /// [`Faces::face_named`] makes, so an answer that says which face drew a name agrees with the
    /// face it chose for it.
    pub(crate) fn drew_named(&self, index: usize, name: &str) -> bool {
        let Some(entry) = self.entries.get(index) else {
            return false;
        };
        let name = crate::support::without_subset_prefix(name);
        !name.is_empty() && entry.is_named(&name.to_lowercase(), &fold(name))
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
    charged: BTreeSet<usize>,
    /// How many bytes of font files are kept parsed.
    bytes: usize,
    /// The ranked pools, by script and style: a ranking is a fact about the set and the style, not
    /// about one character or one font.
    rankings: BTreeMap<(&'static str, bool, bool), Arc<[usize]>>,
}

impl<'a> Placing<'a> {
    pub(crate) fn new(faces: &'a Faces) -> Self {
        Self {
            faces,
            parsed: BTreeMap::new(),
            charged: BTreeSet::new(),
            bytes: 0,
            rankings: BTreeMap::new(),
        }
    }

    /// The faces the document's names for one font resolve to, in the order the choice tries them:
    /// each name's own copies, then the family it resolves to or its metric substitute, deduplicated,
    /// and how many comparisons of the set that cost — three scans of every entry per name at most.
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
            let (candidates, scans) = self.faces.named_candidates(name, bold, italic, false);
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
    /// carries under a name, the family the name resolves to or its metric substitute, then the ranked
    /// pools. A face that cannot place the character does not stop the walk, which is what makes a PDF
    /// whose composite font is named after a family the set holds but cannot draw a character agree with
    /// the Office arm drawing the same character under the same set.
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
        match placed {
            Some(reached) => (Sequence::One(reached), asked),
            None if several => (Sequence::Several, asked),
            None => (Sequence::None, asked),
        }
    }

    /// The walk both of the above share: the document's names for the font, then the ranked pools of
    /// the script the text is in, asking each face in turn until one answers with a glyph.
    fn walk(
        &mut self,
        named: &[usize],
        script: &'static str,
        bold: bool,
        italic: bool,
        mut ask: impl FnMut(&Face) -> Option<u16>,
    ) -> (Option<Reached>, usize) {
        let mut asked = 0;
        for &index in named {
            asked += 1;
            if let Some(placed) = self.asking(index, &mut ask) {
                return (Some(placed), asked);
            }
        }
        let key = (script, bold, italic);
        let ranking = if let Some(ranking) = self.rankings.get(&key) {
            Arc::clone(ranking)
        } else {
            let ranking: Arc<[usize]> = self.faces.ranked(key.0, bold, italic).into();
            self.rankings.insert(key, Arc::clone(&ranking));
            ranking
        };
        for &index in ranking.iter() {
            asked += 1;
            if let Some(placed) = self.asking(index, &mut ask) {
                return (Some(placed), asked);
            }
        }
        (None, asked)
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
        let parsed = self
            .charge(index)
            .then(|| self.faces.face(index).ok())
            .flatten();
        self.parsed.insert(index, parsed.clone());
        parsed
    }

    /// Whether the caller may parse the file the face at `index` is in, charging it the first time.
    fn charge(&mut self, index: usize) -> bool {
        let Some((file, length)) = self.faces.file_of(index) else {
            return false;
        };
        if self.charged.contains(&file) {
            return true;
        }
        let bound = crate::vocabulary::vocabulary()
            .render
            .faces_retained_bytes_max;
        if self.bytes.saturating_add(length) > bound {
            return false;
        }
        self.bytes += length;
        self.charged.insert(file);
        true
    }
}

/// The face the order reached for one character, and that face parsed: what a page draws the
/// character with, without asking the set for the face a second time.
pub(crate) struct Reached {
    /// The face's index in the set, which is what an answer names it by.
    pub(crate) face: usize,
    /// The face itself.
    pub(crate) held: Arc<Face>,
    /// The glyph of that face that draws the character, or [`Face::NO_GLYPH`] when the face places
    /// it but draws nothing for it — a space, or a default ignorable.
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
/// home. The complex slot takes the Latin default, because the reference has one default for
/// everything that is not East Asian.
fn default_family(slot: Slot) -> &'static str {
    match slot {
        Slot::EastAsian => FALLBACK_EAST_ASIAN_FAMILY,
        Slot::Latin | Slot::Complex => DEFAULT_FAMILY,
    }
}

/// A name with the differences a file's `/BaseFont` and a face's own family disagree on removed:
/// case, punctuation, and a trailing style word. `SongtiSC-Regular` and `Songti SC` fold alike, which
/// is what lets a file's name find the face a machine installs under another spelling.
fn fold(name: &str) -> String {
    let mut folded: String = name
        .chars()
        .filter(|character| character.is_alphanumeric())
        .flat_map(char::to_lowercase)
        .collect();
    for style in [
        "regular", "book", "roman", "bold", "italic", "oblique", "light", "medium", "black",
        "heavy", "thin",
    ] {
        if let Some(rest) = folded.strip_suffix(style)
            && !rest.is_empty()
        {
            folded.truncate(rest.len());
            break;
        }
    }
    folded
}

/// How well a face's weight and slant answer the run's: the exact member first, then the regular one,
/// then a member of another style, which is drawn with the weight or the lean synthesised.
fn style_rank(entry: &Entry, bold: bool, italic: bool) -> u8 {
    match (entry.is_bold() == bold, entry.is_italic() == italic) {
        (true, true) => 0,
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

/// The face's ascent and descent at `size_pt`, both positive.
fn vertical(face: &Face, size_pt: f64) -> (f64, f64) {
    let em = f64::from(face.units_per_em());
    (
        f64::from(face.ascender()) * size_pt / em,
        -f64::from(face.descender()) * size_pt / em,
    )
}

/// Whether a shaped glyph places anything on the page: the missing glyph draws nothing, and a
/// character that is never drawn — a joiner, a direction mark — places nothing even when the face
/// maps it. A glyph that places nothing advances nothing either, which is why the run's own advance
/// is summed from these rather than from every glyph the shaper answered.
fn placed_glyph(characters: &[char], glyph: &shape::Glyph) -> bool {
    glyph.id != 0
        && !characters
            .get(glyph.cluster)
            .is_some_and(|character| unicode::is_default_ignorable(*character))
}

/// Add `event` unless the run has already said it.
fn push(events: &mut Vec<Event>, event: Event) {
    if !events.contains(&event) {
        events.push(event);
    }
}

impl Faces {
    /// The faces a run naming `name` tries first, in the order the choice tries them: the document's
    /// own copies of the family, then — for a name the engine chose for itself — the copy the crate
    /// carries rather than whatever the machine installed under that name, or, for a name the
    /// document states, the family the set holds or the substitute a suite draws it with. It also
    /// answers how many scans of the set's entries that cost, which is what a page charges; a name
    /// the engine chose for itself is resolved for the renderer, and no page is charged for it.
    pub(crate) fn named_candidates(
        &self,
        name: &str,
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

        // 2. the named family, or the substitute an office suite draws it with. A name the engine
        // chose for itself is drawn in the copy the crate carries, so the picture does not depend on
        // what the machine installed under that name, and needs no substitute.
        let mut held = if carried {
            self.matching(&key, Source::Carried)
        } else {
            let held = self.held(&key);
            scans += self.entries.len();
            match carried::substitute(name) {
                Some(substitute) if held.is_empty() => {
                    scans += self.entries.len();
                    self.held(&substitute.to_lowercase())
                }
                _ => held,
            }
        };
        held.sort_by_key(|index| style_rank(&self.entries[*index], bold, italic));
        order.extend(held);
        (order, scans)
    }

    /// The entries that may draw a unit of `script` from `slot`, in the order they are tried, and how
    /// many of them are faces the run names: its own family's, its metric substitute's, or the
    /// document's own copy of either. The rest come from the machine's and the crate's pools.
    ///
    /// The order is the module's rule: the document's own faces under the name the run states, the
    /// family the run names or the substitute a suite draws it with, and then the machine's faces and
    /// the crate's, each in the order the set holds their sources and each ranked.
    fn candidates(
        &self,
        named: Option<(&str, bool)>,
        slot: Slot,
        script: &'static str,
        bold: bool,
        italic: bool,
        rankings: &mut BTreeMap<&'static str, Vec<usize>>,
    ) -> (Vec<usize>, usize) {
        let (name, carried) = named.unwrap_or_else(|| (default_family(slot), false));
        let (mut order, _) = self.named_candidates(name, bold, italic, carried);
        // How many of the candidates are faces the run names: everything above the ranked pools. A
        // run that names no family names none of them, so the default family it is drawn in is not
        // counted as one of its own.
        let named_count = if named.is_some() { order.len() } else { 0 };
        order.extend(
            rankings
                .entry(script)
                .or_insert_with(|| self.ranked(script, bold, italic))
                .iter()
                .copied(),
        );
        (order, named_count)
    }

    /// The entries of one source whose family is `key`, in the order the set holds them.
    fn matching(&self, key: &str, source: Source) -> Vec<usize> {
        self.entries
            .iter()
            .enumerate()
            .filter(|(_, entry)| entry.source == source && entry.key == key)
            .map(|(index, _)| index)
            .collect()
    }

    /// The faces of the set's own two sources whose family is `key`, in the order the set holds them
    /// — a page's set holds the machine's faces first, and the writer's the crate's.
    ///
    /// Every set groups its entries by source, so the order this answers is the order the two pools
    /// are tried in: the machine's face before the crate's for a page, and the reverse for the
    /// writer, whose own face is the one a Latin call's bytes must not move away from.
    fn held(&self, key: &str) -> Vec<usize> {
        self.entries
            .iter()
            .enumerate()
            .filter(|(_, entry)| entry.source != Source::Document && entry.key == key)
            .map(|(index, _)| index)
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

    /// How many characters of `unit` the face at `index` places.
    fn places(
        &self,
        index: usize,
        characters: &[char],
        unit: &shape::Unit,
        events: &mut Vec<Event>,
    ) -> usize {
        let entry = &self.entries[index];
        let Ok(face) = entry.file.face(entry.index) else {
            let form = entry
                .file
                .face(entry.index)
                .err()
                .map_or_else(String::new, |error| error.to_string());
            push(
                events,
                Event::Untrusted {
                    name: entry.label().to_owned(),
                    form,
                },
            );
            return 0;
        };
        unit.range
            .clone()
            .filter(|at| places(&face, characters[*at]))
            .count()
    }

    /// The face that draws `unit`, and the characters of it that face cannot.
    ///
    /// The walk stops at the first candidate that places every character of the unit. When none does,
    /// the candidate that places the most of them draws what it can: a unit is never given to a face
    /// that draws part of it while another draws all of it.
    fn choose(
        &self,
        run: &Run<'_>,
        characters: &[char],
        unit: &shape::Unit,
        rankings: &mut BTreeMap<&'static str, Vec<usize>>,
        events: &mut Vec<Event>,
    ) -> (Option<usize>, Vec<char>) {
        let slot = unicode::slot(characters[unit.range.start]);
        let named = named_for(run.named, slot);
        let name = named.map_or_else(|| default_family(slot), |(name, _)| name);
        let (order, _) = self.candidates(named, slot, unit.script, run.bold, run.italic, rankings);
        let total = unit.range.len();
        let mut best: Option<(usize, usize)> = None;
        let mut chosen = None;
        for index in order {
            let count = self.places(index, characters, unit, events);
            if count == total {
                chosen = Some(index);
                break;
            }
            if best.is_none_or(|(_, most)| count > most) {
                best = Some((index, count));
            }
        }
        let chosen =
            chosen.or_else(|| best.filter(|(_, count)| *count > 0).map(|(index, _)| index));
        let Some(index) = chosen else {
            return (None, characters[unit.range.clone()].to_vec());
        };
        let entry = &self.entries[index];
        self.say(
            run,
            named.map(|(name, _)| name),
            name,
            entry,
            unit.script,
            events,
        );
        let missing = Self::missing(entry, characters, unit, events);
        (Some(index), missing)
    }

    /// What the choice says about itself: the name the run states, the face that drew the unit, the
    /// weight and slant the face does not state, and whether it states any layout for the script.
    ///
    /// [`Event::Script`] is raised only where it adds what the absent and substituted sentences do
    /// not: the run's named family is held, and this slot's text was drawn by another face because
    /// the named one has no glyphs for the unit's script.
    fn say(
        &self,
        run: &Run<'_>,
        named: Option<&str>,
        name: &str,
        entry: &Entry,
        script: &'static str,
        events: &mut Vec<Event>,
    ) {
        let family = entry.family().to_owned();
        let holds = |key: &str| self.entries.iter().any(|entry| entry.key == key);
        // Whether the set holds a face of the family the run states, or of the substitute a suite
        // draws it with: either answers the name. Whether it holds one *of that family's own name* is
        // a different question, and the only one the script sentence adds to: where the family is
        // absent or substituted, the sentence below has already said why the text was not drawn in it.
        let by_name = holds(&name.to_lowercase());
        let held = by_name
            || carried::substitute(name)
                .is_some_and(|substitute| holds(&substitute.to_lowercase()));
        if named.is_none() {
            push(
                events,
                Event::Default {
                    drawn: family.clone(),
                },
            );
        } else if entry.source != Source::Document {
            if held {
                if !entry.key.eq_ignore_ascii_case(name) {
                    push(
                        events,
                        Event::Substituted {
                            named: name.to_owned(),
                            drawn: family.clone(),
                        },
                    );
                }
            } else {
                push(
                    events,
                    Event::Absent {
                        named: name.to_owned(),
                    },
                );
            }
            // The family the run states is held under its own name and this unit's text was drawn by
            // another face: that family has no glyphs for this script's characters. Where the family
            // is absent or substituted, the sentence above has already said it.
            if by_name && !entry.key.eq_ignore_ascii_case(name) {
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

    /// What the chosen face cannot draw of the unit: a character it maps to a picture it cannot
    /// place is named, and one it does not map at all is simply undrawable.
    fn missing(
        entry: &Entry,
        characters: &[char],
        unit: &shape::Unit,
        events: &mut Vec<Event>,
    ) -> Vec<char> {
        let mut missing = Vec::new();
        match entry.file.face(entry.index) {
            Ok(parsed) => {
                for at in unit.range.clone() {
                    let character = characters[at];
                    if places(&parsed, character) {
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
        // One budget for the whole run: a face whose own layout asks for more than a run may ask for
        // is cut short and named, rather than costing the caller what a crafted table states.
        let work = shape::Work::new();
        let characters: Vec<char> = run.text.chars().collect();
        let units = shape::units(&characters);
        let mut events: Vec<Event> = Vec::new();
        let mut rankings: BTreeMap<&'static str, Vec<usize>> = BTreeMap::new();
        let mut chosen: Vec<Option<usize>> = Vec::with_capacity(units.len());
        let mut undrawn: BTreeSet<char> = BTreeSet::new();
        for unit in &units {
            let (face, missing) = self.choose(run, &characters, unit, &mut rankings, &mut events);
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

        let mut segments: Vec<Segment> = Vec::new();
        let mut pen = 0.0;
        for line in order::visual(&characters, run.direction) {
            let (placed, advance) = self.place(
                run,
                &characters,
                &stretches,
                &line,
                pen,
                size_pt,
                &work,
                &mut events,
            );
            segments.extend(placed);
            pen += advance;
        }
        segments.sort_by(|a, b| a.x_pt.total_cmp(&b.x_pt));
        Drawn {
            segments,
            width: pen,
            undrawn,
            events,
        }
    }

    /// One visual run of the text, shaped and placed from `pen`: the stretches it is drawn as, and
    /// its own advance.
    ///
    /// An even run is drawn left to right from the pen and an odd one right to left, because the
    /// shaper answers a run's glyphs in logical order and the first of a right-to-left run is its
    /// rightmost. A right-to-left run is shaped from the mirrored characters, so a `(` opens towards
    /// the text it encloses rather than away from it.
    ///
    /// The direction a stretch is shaped in is this run's own level's, not the paragraph's: an
    /// embedded run at another level joins its letters the other way, and a cursive lookup states
    /// which glyph of a pair carries the attachment by the direction of the run it draws.
    #[expect(
        clippy::too_many_arguments,
        clippy::too_many_lines,
        reason = "one visual run's placement is the run, its characters, the stretches, the line, the \
                  pen and what it must tell the answer, in one pass"
    )]
    fn place(
        &self,
        run: &Run<'_>,
        characters: &[char],
        stretches: &[(Range<usize>, usize)],
        line: &order::Visual,
        pen: f64,
        size_pt: f64,
        work: &shape::Work,
        events: &mut Vec<Event>,
    ) -> (Vec<Segment>, f64) {
        let options = Options {
            kerning: run.kerning,
            ligatures: run.ligatures,
            direction: if line.level.is_multiple_of(2) {
                Direction::Ltr
            } else {
                Direction::Rtl
            },
        };
        let mirrored;
        let text: &[char] = if line.level.is_multiple_of(2) {
            characters
        } else {
            mirrored = characters
                .iter()
                .map(|character| unicode::mirror(*character))
                .collect::<Vec<char>>();
            &mirrored
        };
        let mut pieces: Vec<(usize, Vec<shape::Glyph>)> = Vec::new();
        for (range, face) in stretches {
            let start = range.start.max(line.range.start);
            let end = range.end.min(line.range.end);
            if start >= end {
                continue;
            }
            let entry = &self.entries[*face];
            let Ok(parsed) = entry.file.face(entry.index) else {
                continue;
            };
            // A stretch may hold two scripts, and each is drawn by its own script's features: the
            // pieces are shaped in order, so a ligature inside one script still spans its clusters.
            let mut glyphs = Vec::new();
            for (piece, script) in shape::by_script(text, start..end) {
                let shaped = shape::shape(&parsed, text, piece, script, size_pt, options, work);
                glyphs.extend(shaped.glyphs);
                // The face's own layout asked for more work than a run may ask for, so the text is
                // drawn as far as the budget reached and the answer says so once per face.
                if shaped.cut_short {
                    push(
                        events,
                        Event::CutShort {
                            face: entry.family().to_owned(),
                        },
                    );
                }
            }
            pieces.push((*face, glyphs));
        }
        // The run's advance is the advance of the glyphs it places: a glyph the placer skips draws
        // nothing and moves nothing, so counting its advance would measure a run wider than it is.
        let total: f64 = pieces
            .iter()
            .flat_map(|(_, glyphs)| glyphs.iter())
            .filter(|glyph| placed_glyph(characters, glyph))
            .map(|glyph| glyph.advance)
            .sum();
        let mut cursor = if line.level.is_multiple_of(2) {
            pen
        } else {
            pen + total
        };
        let mut segments = Vec::with_capacity(pieces.len());
        for (face, glyphs) in pieces {
            let entry = &self.entries[face];
            let Ok(parsed) = entry.file.face(entry.index) else {
                continue;
            };
            let (ascent_pt, descent_pt) = vertical(&parsed, size_pt);
            let start = cursor;
            let mut placed = Vec::with_capacity(glyphs.len());
            for glyph in glyphs {
                if !placed_glyph(characters, &glyph) {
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
                    cursor += glyph.advance;
                } else {
                    cursor -= glyph.advance;
                    placed.push(Placed {
                        id: glyph.id,
                        cluster: glyph.cluster,
                        unit: glyph.unit,
                        x_pt: cursor + glyph.dx,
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
                face,
                level: line.level,
                x_pt: start.min(cursor),
                glyphs: placed,
                ascent_pt,
                descent_pt,
                synthetic_bold: run.bold && !entry.is_bold(),
                synthetic_italic: run.italic && !entry.is_italic(),
            });
        }
        (segments, total)
    }

    /// The width `Faces::draw` would answer, which is what a line breaker measures with.
    pub(crate) fn measure(&self, run: &Run<'_>, size_pt: f64) -> f64 {
        self.draw(run, size_pt).width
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
    /// One line's height is the face's ascent plus its descent: the em above the baseline and the em
    /// below it, which is the band a line's glyphs occupy. The face's line gap is not added — a
    /// paragraph's own spacing is the document's, not the face's. A set whose faces cannot be read at
    /// all answers the crate's own face's metrics, so a line still has a height.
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

    /// [`Faces::metrics`], and the family of the face that set them when the run names a face this
    /// set holds and the line stands on another one's height instead.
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
        let named = named_for(named, slot);
        let mut rankings: BTreeMap<&'static str, Vec<usize>> = BTreeMap::new();
        let (order, named_count) =
            self.candidates(named, slot, script, bold, italic, &mut rankings);
        let parsed = |index: &usize| {
            let entry = &self.entries[*index];
            entry.file.face(entry.index).ok()
        };
        let chosen = strong
            .and_then(|character| {
                order
                    .iter()
                    .find(|index| parsed(index).is_some_and(|face| places(&face, character)))
            })
            .or_else(|| order.iter().find(|index| parsed(index).is_some()));
        let (ascent_pt, descent_pt) = chosen.and_then(parsed).map_or_else(
            || vertical(Face::bundled(), size_pt),
            |face| vertical(&face, size_pt),
        );
        // The face the line stands on, when the run named a family this set holds and that is not it.
        let unnamed = chosen
            .and_then(|index| order.iter().position(|held| held == index))
            .filter(|at| named_count > 0 && *at >= named_count)
            .map(|at| self.name(order[at]));
        (
            Metrics {
                ascent_pt,
                descent_pt,
                line_height_pt: ascent_pt + descent_pt,
            },
            unnamed,
        )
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
    pub(crate) fn glyphs(&self, text: &str) -> Vec<(usize, u16, Option<String>)> {
        // The byte offset of each character, and the text's own end: a unit's characters run from its
        // first character to the next unit's, in the run's own order, whatever face and direction
        // each glyph of it was drawn in.
        let offsets: Vec<usize> = text
            .char_indices()
            .map(|(at, _)| at)
            .chain(std::iter::once(text.len()))
            .collect();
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
            // does not show.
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
                let characters = stated
                    .insert(glyph.unit)
                    .then(|| characters.get(&glyph.unit).cloned())
                    .flatten()
                    .filter(|characters| !characters.is_empty());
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
    /// One line's height at the size, in points.
    pub line_height_pt: f64,
}

/// What a drawn run says about the faces it was drawn in.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum Event {
    /// The document named no face; `drawn` drew the run.
    Default {
        /// The family that drew it.
        drawn: String,
    },
    /// The document named `named` and `drawn` drew it.
    Substituted {
        /// The family the document names.
        named: String,
        /// The family that drew it.
        drawn: String,
    },
    /// The document names `named` and this set holds no such face, nor its substitute.
    Absent {
        /// The family the document names.
        named: String,
    },
    /// A unit of `script` drew in `drawn` because the family the run named is held and has no glyphs
    /// for that script's characters.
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
    use crate::test_support::font::Builder;
    use crate::test_support::layout;
    use crate::vocabulary::vocabulary;

    use crate::test_support::font::SQUARE_OUTLINE;

    /// A face that draws every character of `characters` with its own glyph, five hundred units wide,
    /// and a space it places and never draws.
    fn face(family: &str, characters: &str) -> Builder {
        let mut builder = Builder::new(family).glyph(1, 250, &[]).map(' ', 1);
        for (number, character) in characters.chars().enumerate() {
            let id = u16::try_from(number).expect("a glyph id") + 2;
            builder = builder.glyph(id, 500, &SQUARE_OUTLINE).map(character, id);
        }
        builder
    }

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
    fn a_document_naming_calibri_is_drawn_by_its_metric_substitute() {
        let faces = Faces::of(vec![face("Carlito", "abc").build()]);
        let drawn = faces.draw(&run("abc", &naming("Calibri")), 10.0);
        assert_eq!(families(&faces, &drawn), ["Carlito"]);
        assert!(drawn.events.contains(&Event::Substituted {
            named: "Calibri".to_owned(),
            drawn: "Carlito".to_owned(),
        }));
        assert!(
            !drawn
                .events
                .iter()
                .any(|event| matches!(event, Event::Absent { .. }))
        );
    }

    #[test]
    fn a_run_naming_no_face_is_drawn_in_the_stated_default() {
        // The default is the font layer's own `DEFAULT_FAMILY`, read from its one home.
        let faces = Faces::of(vec![face(DEFAULT_FAMILY, "abc").build()]);
        let drawn = faces.draw(&run("abc", &Named::default()), 10.0);
        assert_eq!(families(&faces, &drawn), [DEFAULT_FAMILY]);
        assert!(drawn.events.contains(&Event::Default {
            drawn: DEFAULT_FAMILY.to_owned(),
        }));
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
    fn a_character_no_face_draws_is_named_undrawn() {
        let faces = Faces::of(vec![face("Latin Test", "abc").build()]);
        let drawn = faces.draw(&run("abx", &Named::default()), 10.0);
        assert_eq!(drawn.undrawn, BTreeSet::from(['x']));
        assert_eq!(drawn.segments[0].glyphs.len(), 2, "the two it can draw");
        assert_eq!(drawn.width, 10.0);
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
            let font = face(&format!("Face {index}"), "a").build();
            std::fs::write(directory.path().join(format!("face{index}.ttf")), font)
                .expect("a face is written");
        }
        let faces = Faces::from_roots(&[directory.path().to_path_buf()]);
        assert_eq!(
            faces.names().len(),
            bound.saturating_add(8) + Faces::carried().names().len()
        );
        // A script no face in the set draws is what makes the choice parse every candidate, so every
        // file is read and each is charged to the budget the first time.
        let drawn = faces.draw(&run("ক", &Named::default()), 10.0);
        assert_eq!(drawn.undrawn, BTreeSet::from(['ক']));
        let (files, _) = Faces::retained();
        assert!(
            files <= bound,
            "the process keeps {files} files, past the {bound} it states"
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
    fn the_carried_set_draws_only_what_it_carries() {
        // The crate carries no Bengali face, so a syllable is one unit no face can draw: its
        // characters are named rather than boxed, and the joiner it holds draws nothing at all.
        let faces = Faces::carried();
        let syllable = "ক্\u{200D}ষ";
        let units = shape::units(&syllable.chars().collect::<Vec<_>>());
        assert_eq!(units.len(), 1, "a syllable is one unit");
        let drawn = faces.draw(&run(syllable, &Named::default()), 10.0);
        assert_eq!(drawn.undrawn, BTreeSet::from(['ক', '্', 'ষ']));
        assert_eq!(drawn.segments, Vec::<Segment>::new());
        // No CJK face is carried either, so a Han character is named undrawable.
        let drawn = faces.draw(&run("東", &Named::default()), 10.0);
        assert_eq!(drawn.undrawn, BTreeSet::from(['東']));
        assert_eq!(drawn.segments, Vec::<Segment>::new());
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
        assert_eq!(latin.line_height_pt, 12.0);

        let han = faces.metrics(&Named::default(), "\u{6F22}", false, false, 10.0);
        assert_eq!(han.ascent_pt, 8.0, "the East Asian face's ascent");
        assert_eq!(han.descent_pt, 2.0);
        assert_eq!(han.line_height_pt, 10.0);

        // A line of no strong character is measured in the Latin slot, which is the face every
        // character outside the other two slots is drawn from.
        let digits = faces.metrics(&Named::default(), "12 34", false, false, 10.0);
        assert_eq!(digits.ascent_pt, 9.0);
    }

    #[test]
    fn a_family_the_document_itself_embeds_is_not_reported_absent() {
        // The document states `Document Face` and embeds a face under that name, but that face cannot
        // draw the unit: the set's own face draws it, and the answer says the named family was
        // substituted rather than that this machine does not have it.
        let faces =
            Faces::of(vec![face("Fallback", "abc").build()]).with_document(vec![Embedded {
                family: "Document Face".to_owned(),
                bold: false,
                italic: false,
                bytes: face("Embedded", "").build(),
            }]);
        let drawn = faces.draw(&run("abc", &naming("Document Face")), 10.0);
        assert_eq!(families(&faces, &drawn), ["Fallback"]);
        assert!(
            !drawn
                .events
                .iter()
                .any(|event| matches!(event, Event::Absent { .. })),
            "{:?}",
            drawn.events
        );
        assert!(drawn.events.contains(&Event::Substituted {
            named: "Document Face".to_owned(),
            drawn: "Fallback".to_owned(),
        }));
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
        assert_eq!(han.line_height_pt, 10.0);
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
}
