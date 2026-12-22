//! A package's parts and the relationships each part's own list states.
//!
//! A Word, spreadsheet or presentation package is read the same way by every arm: a part by its
//! archive name, a part's relationships from its `.rels` list, resolved against the folder the part
//! stands in, and — for the Word and PowerPoint arms — a part as its element tree
//! ([`super::xml`]); the workbook arm streams its worksheet parts itself. The OPC conventions — where
//! a part's relationship list stands and how a target resolves — are the crate's own, so the reading,
//! the producing and the rendering halves agree on one spelling.
//!
//! Two caches keep a package cheap to read: its parts are indexed by name once, and a part's
//! relationships are parsed once however many pictures, slides or headers ask for them. The folders
//! the census walks are built once per root, so a frame asking whether a part is already counted
//! allocates nothing. The picture parts a package holds are decoded once and charged by their
//! decoded samples against the render's own picture-part budget, so a document that references one
//! picture many times is bounded where its pixels are actually held. A part that reaches one of the
//! vocabulary's own bounds — its nesting or its element count — is not read at all, and the arm that
//! asked for it names the bound it reached.

use std::cell::{Cell, RefCell};
use std::collections::{BTreeMap, BTreeSet};
use std::rc::Rc;

use quick_xml::Reader;
use quick_xml::events::{BytesStart, Event};

use super::picture::Embedded;
use crate::names::Scopes;
use crate::picture;
use crate::reading::ooxml::{PackageMedia, is_chart_part, is_numbered_part, package_media};
use crate::support::{Step, part_directory, rels_part_for, resolve_part, step};
use crate::unshown::UnshownKind;
use crate::vocabulary::vocabulary;

use super::xml::{Node, TreeError, tree};

/// The sixteen bytes a package states a font key by, from the GUID the part states: its hex text in
/// the order it is written, which is the order the key is derived from.
///
/// A package obfuscates an embedded face with a GUID: the key an obfuscated program is stored under.
/// A GUID that does not state sixteen bytes is no key, and the caller tries the program as it stands.
pub(crate) fn guid(value: &str) -> Option<[u8; 16]> {
    let digits: Vec<u8> = value
        .trim_matches(|character| character == '{' || character == '}')
        .chars()
        .filter(|character| *character != '-')
        .map(|character| {
            character
                .to_digit(16)
                .and_then(|digit| u8::try_from(digit).ok())
        })
        .collect::<Option<Vec<u8>>>()?;
    let bytes: Vec<u8> = digits
        .chunks(2)
        .filter_map(|pair| match pair {
            [high, low] => Some(high << 4 | low),
            _ => None,
        })
        .collect();
    <[u8; 16]>::try_from(bytes).ok()
}

/// A face a package embeds, as the bytes a set can open: each candidate in turn, the first that
/// parses as a face, and the part's own bytes when none does — which the set then names as a face it
/// cannot read.
///
/// The two families obfuscate a program differently and try their own form first: Word's `odttf` is
/// deobfuscated before the plain bytes are tried, and a deck's `fntdata` the other way round, so a
/// deck that states a key it did not use still draws. A deck's member is an EOT container around its
/// program rather than the program itself, so a candidate that is one is unwrapped to the program
/// its header states and taken where that program parses as a face; a container holding a
/// compressed program is handed on as it stands, and the set names the face it could not read.
pub(crate) fn face_bytes(
    bytes: &[u8],
    key: Option<[u8; 16]>,
    deobfuscate: fn(&[u8], &[u8; 16]) -> Vec<u8>,
    plain_first: bool,
) -> Vec<u8> {
    let mut candidates: Vec<Vec<u8>> = Vec::new();
    if plain_first {
        candidates.push(bytes.to_vec());
    }
    if let Some(key) = key {
        candidates.push(deobfuscate(bytes, &key));
    }
    if !plain_first {
        candidates.push(bytes.to_vec());
    }
    let mut container: Option<Vec<u8>> = None;
    for candidate in candidates {
        if crate::font::FaceFile::offsets(&candidate).is_ok() {
            return candidate;
        }
        if crate::font::FaceFile::is_eot(&candidate) {
            if let Some(program) = crate::font::FaceFile::eot(&candidate)
                && crate::font::FaceFile::offsets(&program).is_ok()
            {
                return program;
            }
            container = Some(candidate);
        }
    }
    container.unwrap_or_else(|| bytes.to_vec())
}

/// One cached relationship list with the refused-part notes its first parse produced, replayed when
/// the list is used again so a shared part's loss is not lost with its first reader.
struct CachedRelationships {
    list: Rc<BTreeMap<String, ResolvedRelationship>>,
    refusals: Vec<(String, super::PartBound)>,
}

/// One relationship as the page view reads it: its type and its target resolved against the part's
/// directory, with an external target — a link's own URL — carried as stated.
#[derive(Clone, Debug)]
pub(crate) struct ResolvedRelationship {
    /// The relationship type URI.
    pub(crate) kind: String,
    /// The target resolved against the part's directory.
    pub(crate) target: String,
    /// Its position in the relationships part, so first-in-document-order lookups match reading.
    pub(crate) order: usize,
}

/// The bytes and format a picture part is decoded from, through a metafile's carried bitmap when it
/// is a vector drawing, and whether it was reached through that bitmap.
fn picture_source(bytes: &[u8]) -> Option<(std::borrow::Cow<'_, [u8]>, picture::Format, bool)> {
    let format = picture::sniff(bytes);
    if format.drawing() {
        let bitmap = picture::metafile_bitmap(bytes, format)?;
        let format = picture::sniff(&bitmap);
        Some((std::borrow::Cow::Owned(bitmap), format, true))
    } else if format.decodable() {
        Some((std::borrow::Cow::Borrowed(bytes), format, false))
    } else {
        None
    }
}

/// One picture part decoded once and charged to the budget: its decoded samples.
#[derive(Clone)]
struct CachedPicture {
    picture: Rc<Embedded>,
    bytes: u64,
    previewed: bool,
}

/// The parts of a package, by their archive names.
pub(crate) struct Package<'a> {
    parts: BTreeMap<&'a str, &'a [u8]>,
    /// Each readable part's element tree, parsed once and shared by every reader of it.
    trees: RefCell<BTreeMap<String, Rc<Node>>>,
    relationships: RefCell<BTreeMap<String, Rc<CachedRelationships>>>,
    /// The same lists as the target each id names, built once per part: a part that reaches another
    /// part by id asks for this view rather than a fresh map every time.
    targets: RefCell<BTreeMap<String, Rc<BTreeMap<String, String>>>>,
    /// The census's own view of the folders under each root it was asked about, built once.
    folders: RefCell<BTreeMap<String, Rc<Folders>>>,
    /// The decoded samples of the picture parts this render has drawn, against its picture budget.
    picture_parts: Cell<u64>,
    /// Each drawn picture part decoded once and charged to the budget.
    picture_cache: RefCell<BTreeMap<String, CachedPicture>>,
    /// The decoded sample bytes of each probed picture part, or `None` when it is not decodable.
    picture_probes: RefCell<BTreeMap<String, Option<u64>>>,
    /// The media parts a page placed, drawn or not: the census counts only the parts no page places.
    placed: RefCell<BTreeSet<String>>,
    /// The media parts a page drew through the raster a metafile carries.
    previewed: RefCell<BTreeSet<String>>,
    /// Whether each part's bytes are a vector drawing, read once per part.
    drawing_parts: RefCell<BTreeMap<String, bool>>,
    /// Every part refused for reaching one of its own bounds, with which, in the order the render
    /// reached them: a part that is not read is named rather than passed off as absent, and each one
    /// is named — the reading half names each, so the page does too.
    refused: RefCell<Vec<(String, super::PartBound)>>,
}

impl<'a> Package<'a> {
    /// The package holding `parts`.
    pub(crate) fn new(parts: &'a [(String, Vec<u8>)]) -> Self {
        Self {
            parts: parts
                .iter()
                .map(|(name, bytes)| (name.as_str(), bytes.as_slice()))
                .collect(),
            trees: RefCell::new(BTreeMap::new()),
            relationships: RefCell::new(BTreeMap::new()),
            targets: RefCell::new(BTreeMap::new()),
            folders: RefCell::new(BTreeMap::new()),
            picture_parts: Cell::new(0),
            picture_cache: RefCell::new(BTreeMap::new()),
            picture_probes: RefCell::new(BTreeMap::new()),
            placed: RefCell::new(BTreeSet::new()),
            previewed: RefCell::new(BTreeSet::new()),
            drawing_parts: RefCell::new(BTreeMap::new()),
            refused: RefCell::new(Vec::new()),
        }
    }

    /// One part's bytes.
    pub(crate) fn part(&self, name: &str) -> Option<&'a [u8]> {
        self.parts.get(name).copied()
    }

    /// Every part's archive name, in name order.
    pub(crate) fn names(&self) -> impl Iterator<Item = &'a str> {
        self.parts.keys().copied()
    }

    /// One part read as its element tree, or `None` when the package holds no such part, its bytes
    /// are not readable XML, or it holds more elements than the element bound. An auxiliary part that
    /// does not read is absent to the arm — the body is what decides whether the package is a document
    /// at all — and what stopped it is noted: a part that nests past the depth bound is read down to
    /// it, and the arm names the content it left out; a part that is not readable XML is noted with
    /// the fault the reader found, so the arm names the part and what is wrong with it; a part cut
    /// short answers what it reached, and the cut is named with the part; a part holding a chunk that
    /// is not valid UTF-8 answers what it states around the hole, and the hole is named with the part.
    pub(crate) fn tree(&self, name: &str) -> Option<Rc<Node>> {
        if let Some(cached) = self.trees.borrow().get(name) {
            return Some(Rc::clone(cached));
        }
        let bytes = self.part(name)?;
        match tree(bytes) {
            Ok((node, clipped)) => {
                if clipped.depth {
                    self.reach(name, super::PartBound::Depth);
                }
                if clipped.cut {
                    self.reach(name, super::PartBound::CutShort);
                }
                if clipped.lost_chunk {
                    self.reach(name, super::PartBound::LostChunk);
                }
                let node = Rc::new(node);
                if !clipped.depth && !clipped.cut && !clipped.lost_chunk {
                    self.trees
                        .borrow_mut()
                        .insert(name.to_string(), Rc::clone(&node));
                }
                Some(node)
            }
            Err(error) => {
                let bound = match error {
                    TreeError::TooMany => super::PartBound::Elements,
                    TreeError::Unreadable(reason) => super::PartBound::Malformed(reason),
                };
                self.reach(name, bound);
                None
            }
        }
    }

    /// Note that `name` reached `bound`, once: a part reached for the same bound twice is one line,
    /// and a part that is both cut short and holed states both — they are different losses, as
    /// [`crate::support::note_ending`] states them for a report.
    pub(super) fn reach(&self, name: &str, bound: super::PartBound) {
        let mut refused = self.refused.borrow_mut();
        if !refused
            .iter()
            .any(|(held, reached)| held == name && *reached == bound)
        {
            refused.push((name.to_string(), bound));
        }
    }

    /// The refused-part list as it stands, so a rejected alternate-content choice can give back
    /// what reading it noted.
    pub(crate) fn refused_mark(&self) -> usize {
        self.refused.borrow().len()
    }

    /// Drop the refused-part notes added since `mark`.
    pub(crate) fn refused_restore(&self, mark: usize) {
        self.refused.borrow_mut().truncate(mark);
    }

    /// Drop and return the refused-part notes added since `mark`.
    pub(crate) fn refused_take(&self, mark: usize) -> Vec<(String, super::PartBound)> {
        let mut refused = self.refused.borrow_mut();
        let mark = mark.min(refused.len());
        refused.split_off(mark)
    }

    /// The first part this render refused for reaching one of its bounds, and which: the part whose
    /// absence decides whether the package is a document at all. A part cut short, and one holding a
    /// chunk that is not valid UTF-8, are not parts the package could not open — their own content is
    /// read, and what they left out is named beside the pages — so neither answers that question.
    pub(crate) fn refused(&self) -> Option<(String, super::PartBound)> {
        self.refused
            .borrow()
            .iter()
            .find(|(_, bound)| {
                !matches!(
                    bound,
                    super::PartBound::CutShort | super::PartBound::LostChunk
                )
            })
            .cloned()
    }

    /// The line naming every part this render refused, each part's bound once: what an arm states in
    /// its unshown report, so all three families name the same losses the same way. A part that
    /// reached two bounds states two lines, because they are two losses.
    pub(crate) fn refused_lines(&self) -> Vec<String> {
        self.refused
            .borrow()
            .iter()
            .map(|(part, bound)| bound.line(part))
            .collect()
    }

    /// The bound the part named `name` was refused for, when it was that part.
    pub(crate) fn refused_for(&self, name: &str) -> Option<super::PartBound> {
        self.refused
            .borrow()
            .iter()
            .find(|(part, _)| part == name)
            .map(|(_, bound)| bound.clone())
    }

    /// Note that `name` is not readable XML, with the fault the reader found.
    pub(crate) fn malformed(&self, name: &str, reason: String) {
        self.reach(name, super::PartBound::Malformed(reason));
    }

    /// Note that `name` reached the bound the scope fault its walk stopped on states: a part nested
    /// past the depth bound is named as one too deep, and one whose declaration could not be
    /// unescaped as malformed.
    pub(crate) fn faulted(&self, name: &str, fault: &crate::names::Fault) {
        self.reach(name, super::PartBound::of(fault));
    }

    /// One part as the picture it is, or `None` when the part is absent, its bytes are not a picture
    /// this crate decodes, its raster is past the reading's envelope, or it would take the render
    /// past the bytes of picture parts it may decode. A metafile is drawn through the bitmap record
    /// it carries when it carries one, and `previewed` says so.
    ///
    /// The part is decoded once and every placement shares the picture; its decoded samples are
    /// charged once, so a document that references one picture thousands of times cannot grow the
    /// render without limit and a compressed picture costs what it decodes to.
    pub(crate) fn picture(&self, part: &str) -> Option<Rc<Embedded>> {
        self.placed.borrow_mut().insert(part.to_string());
        if let Some(cached) = self.picture_cache.borrow().get(part) {
            return Some(Rc::clone(&cached.picture));
        }
        let budget = self.remaining_picture_budget();
        if let Some(probe) = self.picture_probes.borrow().get(part)
            && probe.is_none_or(|bytes| bytes > budget)
        {
            return None;
        }
        let entry = self.resolve_picture(part, budget)?;
        self.picture_parts
            .set(self.picture_parts.get().saturating_add(entry.bytes));
        if entry.previewed {
            self.previewed.borrow_mut().insert(part.to_string());
        }
        let picture = Rc::clone(&entry.picture);
        self.picture_cache
            .borrow_mut()
            .insert(part.to_string(), entry);
        Some(picture)
    }

    /// Whether the package holds a picture part the renderer could decode within the remaining
    /// picture budget, without marking it placed, spending the budget or retaining its samples.
    pub(crate) fn picture_drawable(&self, part: &str) -> bool {
        if self.picture_cache.borrow().contains_key(part) {
            return true;
        }
        let budget = self.remaining_picture_budget();
        if let Some(probe) = self.picture_probes.borrow().get(part) {
            return probe.is_some_and(|bytes| bytes <= budget);
        }
        let probe = self
            .resolve_picture(part, budget)
            .map(|picture| picture.bytes);
        let drawable = probe.is_some_and(|bytes| bytes <= budget);
        self.picture_probes
            .borrow_mut()
            .insert(part.to_string(), probe);
        drawable
    }

    /// The bytes of picture samples the render may still draw.
    fn remaining_picture_budget(&self) -> u64 {
        vocabulary()
            .render
            .picture_part_bytes_max
            .saturating_sub(self.picture_parts.get())
    }

    /// Resolve one picture part, decoding within `budget`.
    fn resolve_picture(&self, part: &str, budget: u64) -> Option<CachedPicture> {
        let bytes = self.part(part)?;
        let (bytes, format, previewed) = picture_source(bytes)?;
        let decoded = picture::decode_within(&bytes, budget).ok()?;
        let decoded_bytes = u64::from(decoded.image.width())
            .saturating_mul(u64::from(decoded.image.height()))
            .saturating_mul(4);
        Some(CachedPicture {
            picture: Rc::new(Embedded::new(
                part.to_string(),
                format,
                bytes.into_owned(),
                decoded.image,
                decoded.images,
            )),
            bytes: decoded_bytes,
            previewed,
        })
    }

    /// Whether a picture part was drawn through the bitmap record its metafile carries.
    pub(crate) fn previewed(&self, part: &str) -> bool {
        self.previewed.borrow().contains(part)
    }

    /// Whether a part's bytes are a vector drawing, read once per part.
    pub(crate) fn is_drawing_part(&self, part: &str) -> bool {
        if let Some(&known) = self.drawing_parts.borrow().get(part) {
            return known;
        }
        let drawing = self
            .part(part)
            .is_some_and(|bytes| picture::sniff(bytes).drawing());
        self.drawing_parts
            .borrow_mut()
            .insert(part.to_string(), drawing);
        drawing
    }

    /// Note that `part` was placed, even when the page could not draw it, so the census does not
    /// count it a second time.
    pub(crate) fn mark_placed(&self, part: &str) {
        self.placed.borrow_mut().insert(part.to_string());
    }

    /// Note that `part` was drawn through the raster preview another part carries.
    pub(crate) fn mark_previewed(&self, part: &str) {
        self.placed.borrow_mut().insert(part.to_string());
        self.previewed.borrow_mut().insert(part.to_string());
    }

    /// Whether any page placed a media part, drawn or named.
    pub(crate) fn placed(&self, part: &str) -> bool {
        self.placed.borrow().contains(part)
    }

    /// The relationships a part's own list states, by id, with each target resolved against the
    /// part's directory, parsed once per part. A part stating none answers an empty list, so every
    /// lookup by id falls back to the part's conventional name — and a list cut short answers the
    /// entries it reached, so a part it named before the cut is still found, with the cut named
    /// beside the pages as the reading of the same bytes names it. The map is ordered by id, so a
    /// pass that walks it draws the same pictures in the same order every run.
    pub(crate) fn relationships(&self, part: &str) -> Rc<BTreeMap<String, ResolvedRelationship>> {
        if let Some(cached) = self.relationships.borrow().get(part) {
            let list = Rc::clone(&cached.list);
            self.replay_refusals(part);
            return list;
        }
        let before = self.refused.borrow().len();
        let mut relationships = BTreeMap::new();
        let rels_part = rels_part_for(part);
        if let Some(xml) = self.part(&rels_part) {
            match crate::package::rels::parse_any(xml, Some(vocabulary().render.part_elements_max))
            {
                Ok(declared) => {
                    if declared.cut {
                        self.reach(&rels_part, super::PartBound::CutShort);
                    }
                    if declared.lost_chunk {
                        self.reach(&rels_part, super::PartBound::LostChunk);
                    }
                    let base = part_directory(part);
                    for (order, relationship) in
                        declared.entries.unwrap_or_default().into_iter().enumerate()
                    {
                        // An external target — a link's own URL — is not a part name and is carried
                        // as stated.
                        let target = if relationship.target.contains("://") {
                            relationship.target
                        } else {
                            resolve_part(base, &relationship.target)
                        };
                        relationships.insert(
                            relationship.id,
                            ResolvedRelationship {
                                kind: relationship.kind,
                                target,
                                order,
                            },
                        );
                    }
                }
                Err(crate::package::rels::ParseFault::Scope(fault)) => {
                    self.faulted(&rels_part, &fault);
                }
                Err(crate::package::rels::ParseFault::TooMany) => {
                    self.reach(&rels_part, super::PartBound::Elements);
                }
            }
        }
        let refusals = {
            let refused = self.refused.borrow();
            refused[before..].to_vec()
        };
        let cached = Rc::new(CachedRelationships {
            list: Rc::new(relationships),
            refusals,
        });
        self.relationships
            .borrow_mut()
            .insert(part.to_string(), Rc::clone(&cached));
        Rc::clone(&cached.list)
    }

    /// Replay the refused-part notes the first parse of `part`'s relationship list produced.
    fn replay_refusals(&self, part: &str) {
        if let Some(cached) = self.relationships.borrow().get(part) {
            for (name, bound) in &cached.refusals {
                self.reach(name, bound.clone());
            }
        }
    }

    /// The target each relationship a part's own list states names, by id: what a part that reaches
    /// another part by id — a picture, a header, a slide — reads. Built once per part and shared, so
    /// a part read for every header, footer and slide allocates nothing after the first.
    pub(crate) fn targets(&self, part: &str) -> Rc<BTreeMap<String, String>> {
        if let Some(cached) = self.targets.borrow().get(part) {
            self.replay_refusals(part);
            return Rc::clone(cached);
        }
        let targets = Rc::new(
            self.relationships(part)
                .iter()
                .map(|(id, relationship)| (id.clone(), relationship.target.clone()))
                .collect(),
        );
        self.targets
            .borrow_mut()
            .insert(part.to_string(), Rc::clone(&targets));
        targets
    }

    /// The census's own view of the folders under `root` — the media, diagrams, charts and embedded
    /// objects it walks — built once per root, so a frame asking whether a part is already counted
    /// allocates nothing.
    pub(crate) fn folders(&self, root: &str) -> Rc<Folders> {
        if let Some(cached) = self.folders.borrow().get(root) {
            return Rc::clone(cached);
        }
        let folders = Rc::new(Folders::new(root));
        self.folders
            .borrow_mut()
            .insert(root.to_string(), Rc::clone(&folders));
        folders
    }
}

/// Whether a relationship names a part a package embeds as an object.
pub(crate) fn is_object_part(kind: &str) -> bool {
    kind.ends_with(crate::package::family::REL_OLE_OBJECT)
        || kind.ends_with(crate::package::family::REL_PACKAGE)
}

/// The elements a package states an embedded object by, and where its own part and its preview stand.
pub(crate) struct Objects<'a> {
    /// The elements a package states an object by, each as the namespace the engine calls it and its
    /// local name: the one frame each stands for. The census reads the same elements the arm
    /// classifies its frames by, so a preview written in any of them is the object's — and an element
    /// of that local name in another namespace, in no namespace or under a prefix the part never
    /// binds is not one of them, exactly as the arm reads it.
    pub(crate) owners: &'a [(&'a str, &'a str)],
    /// The element that names the object's own part — its namespace and local name — and the
    /// conventional name of the attribute it names it by. The owner itself is read too, when it is
    /// written as a paired element, for a family that states it there; a self-closing owner holds no
    /// preview and so records nothing.
    pub(crate) object: (&'a str, &'a str, &'a str),
    /// The elements that name the object's preview, each with the attribute it names it by.
    pub(crate) preview: &'a [(&'a str, &'a str, &'a str)],
}

/// The part each object a package embeds stands for, from the document's own statement: for every
/// part under `root` whose relationship list names an object, the preview its `owners` element names
/// — but only where the census counts the object from its own part ([`counted_by_census`]), because
/// an object the census does not count is no object and its preview is a part like any other. The
/// same rule the arms' own frames are classified by, so the census and the page cannot disagree.
///
/// Streamed rather than read as a tree, and by name only: an object's preview is not decoded, so
/// content no page draws cannot spend the bytes a drawn page's pictures are held to. A hidden sheet
/// or slide, one past the page bound, one whose part will not parse and one no page draws are counted
/// exactly as a drawn page is — but only for the objects a part states: a part that will not parse
/// states none, so the frame its preview belongs to is no object the document names, and the preview
/// is counted as the drawing or picture it is. A part the arm already holds as a tree is streamed a
/// second time here rather than shared, because the census must reach parts the arm never reads. A
/// part holding a chunk that is not valid UTF-8 is counted from what stands around the hole, and the
/// part is named with the hole ([`super::PartBound::LostChunk`]) — once, however many walks read it.
#[expect(
    clippy::too_many_lines,
    reason = "one streamed pass over a part, whose state is the open owners, the depth and the \
              part's own scopes"
)]
pub(crate) fn object_previews(
    package: &Package<'_>,
    root: &str,
    objects: &Objects<'_>,
) -> BTreeSet<String> {
    /// The part one element names through `attribute`, resolved by the part's own relationship list.
    fn named(
        scopes: &Scopes,
        element: &BytesStart<'_>,
        attribute: &str,
        targets: &BTreeMap<String, String>,
    ) -> Option<String> {
        let id = crate::support::attr(scopes, element, attribute)?;
        targets.get(&id).cloned()
    }

    /// Note what one element inside an object states: the object's own part, or its preview.
    fn read(
        scopes: &Scopes,
        element: &BytesStart<'_>,
        objects: &Objects<'_>,
        targets: &BTreeMap<String, String>,
        own: &mut Option<String>,
        preview: &mut Option<String>,
    ) {
        let name = element.name();
        let name = name.as_ref();
        let (namespace, local, attribute) = objects.object;
        if scopes.element_is(name, namespace, local) {
            *own = named(scopes, element, attribute, targets);
        }
        if let Some((_, _, attribute)) = objects
            .preview
            .iter()
            .find(|(namespace, local, _)| scopes.element_is(name, namespace, local))
        {
            *preview = named(scopes, element, attribute, targets);
        }
    }

    let mut previews = BTreeSet::new();
    for name in package.names() {
        if !name.starts_with(root) || name.contains("/_rels/") || !crate::support::is_xml(name) {
            continue;
        }
        if !package
            .relationships(name)
            .values()
            .any(|relationship| is_object_part(&relationship.kind))
        {
            continue;
        }
        let Some(xml) = package.part(name) else {
            continue;
        };
        let targets = package.targets(name);
        let mut reader = Reader::from_reader(xml);
        let mut buffer = Vec::new();
        // How many elements are open, and the owners open with them — the object's own part and the
        // preview it names, each from the depth its owner entered at. An owner's state is its own
        // from the moment it is entered, so a nested owner never carries one into another: one frame
        // holds one preview, and it is recorded when that frame closes.
        let mut depth = 0_usize;
        let mut scopes = Scopes::new();
        let mut open: Vec<(usize, Option<String>, Option<String>)> = Vec::new();
        let mut lost_chunk = false;
        loop {
            let event = match step(&mut reader, &mut buffer) {
                Step::Event(event) => event,
                // A chunk that is not valid UTF-8 costs the object it stands in and no other: the
                // census goes on past it, and the part is named with the hole.
                Step::LostChunk => {
                    lost_chunk = true;
                    continue;
                }
                Step::Cut(_) | Step::Malformed(_) => break,
            };
            // The part's own declarations are in scope before a name is resolved, so a preview
            // attribute is read in the namespace the part binds it to. A part whose scope cannot be
            // resolved stops the census here, named rather than counted as one holding nothing.
            let closes = match scopes.note(&event) {
                Ok(closes) => closes,
                Err(fault) => {
                    package.faulted(name, &fault);
                    break;
                }
            };
            match &event {
                Event::Start(event) => {
                    depth += 1;
                    if objects.owners.iter().any(|(namespace, local)| {
                        scopes.element_is(event.name().as_ref(), namespace, local)
                    }) {
                        open.push((depth, None, None));
                    }
                    if let Some((_, own, preview)) = open.last_mut() {
                        read(&scopes, event, objects, &targets, own, preview);
                    }
                }
                Event::Empty(event) => {
                    if let Some((_, own, preview)) = open.last_mut() {
                        read(&scopes, event, objects, &targets, own, preview);
                    }
                }
                Event::Eof => break,
                Event::End(_) => {
                    if open.last().is_some_and(|(start, ..)| *start == depth)
                        && let Some((_, own, preview)) = open.pop()
                        && let (Some(part), Some(preview)) = (own, preview)
                        && counted_by_census(package, root, &part)
                    {
                        previews.insert(preview);
                    }
                    depth = depth.saturating_sub(1);
                }
                _ => {}
            }
            if closes {
                scopes.close();
            }
            buffer.clear();
        }
        if lost_chunk {
            package.reach(name, super::PartBound::LostChunk);
        }
    }
    previews
}

/// The folders the census walks under one family's root, and what it counts a part in each as.
pub(crate) struct Folders {
    media: String,
    diagrams: String,
    charts: String,
    embeddings: String,
    ink: String,
}

impl Folders {
    fn new(root: &str) -> Self {
        Self {
            media: format!("{root}media/"),
            diagrams: format!("{root}diagrams/"),
            charts: format!("{root}charts/"),
            embeddings: format!("{root}embeddings/"),
            ink: format!("{root}ink/"),
        }
    }

    /// What the census counts one part as, from its bytes and folder: `None` for a part no line of
    /// the census names.
    fn kind(&self, package: &Package<'_>, name: &str) -> Option<UnshownKind> {
        if name.ends_with('/') {
            return None;
        }
        if name.starts_with(&self.media) {
            if std::path::Path::new(name)
                .extension()
                .is_some_and(|extension| {
                    extension.eq_ignore_ascii_case("glb") || extension.eq_ignore_ascii_case("gltf")
                })
            {
                return Some(UnshownKind::Model);
            }
            if let Some(bytes) = package.part(name) {
                match picture::sniff(bytes).kind() {
                    picture::Kind::Raster(_) => return None,
                    picture::Kind::Drawing(_) => return Some(UnshownKind::Drawing),
                    picture::Kind::Undecodable(_) => return Some(UnshownKind::Media),
                    picture::Kind::Unrecognised => {}
                }
            }
            return match package_media(name) {
                PackageMedia::Unshown(kind) => Some(kind),
                PackageMedia::Image => Some(UnshownKind::Media),
            };
        }
        // A diagram's numbered data parts are the diagram: one diagram, however many parts state it.
        if is_numbered_part(name, &self.diagrams, "data") {
            return Some(UnshownKind::Diagram);
        }
        if is_chart_part(name, &self.charts) {
            return Some(UnshownKind::Chart);
        }
        if name.starts_with(&self.embeddings) {
            return Some(UnshownKind::Object);
        }
        if name.starts_with(&self.ink) {
            return Some(UnshownKind::Ink);
        }
        None
    }
}

/// The kind the census counts `part` as, when the package holds it: a part no line of the census
/// names answers `None`.
pub(crate) fn census_kind(package: &Package<'_>, root: &str, part: &str) -> Option<UnshownKind> {
    package.part(part)?;
    package.folders(root).kind(package, part)
}

/// Whether the document's report counts a part from the package itself — a vector drawing, video,
/// audio or media of no known kind under the family's media folder, a diagram's data part, a chart
/// part, an embedded object. Derived from the census's own walk, so a part of a kind the census does
/// not visit is never claimed as counted and left named by nothing.
pub(crate) fn counted_by_census(package: &Package<'_>, root: &str, part: &str) -> bool {
    census_kind(package, root, part).is_some()
}

/// The parts of a package under `root` that no page draws, counted once each from the parts
/// themselves rather than from where a body happens to reference them: the media that is not a
/// raster this renderer draws (a vector drawing, video, audio, a three-dimensional model, media of
/// no kind), a diagram's numbered data parts, a chart part, an ink part and a part the package
/// embeds as an object — a chart's own data workbook being the chart's, not an object of its own.
///
/// Every family keeps these under the same folder names beneath its own root — `word/`, `ppt/`,
/// `xl/` — so one pass counts them for all three, through [`Folders`], the same walk
/// [`counted_by_census`] answers from. `skip` names the parts another line of the report already
/// accounts for: the preview image of an object whose frame the document names and whose own part
/// the census counts, which is the object and not a drawing of its own.
///
/// A raster is a page's content rather than a part of this census, so it is never named here; and a
/// raster on a page the render does not draw is named by no line at all — the sheet or slide it
/// stands on is what the report names, in the reading's words and the render's alike.
pub(crate) fn unopened(
    package: &Package<'_>,
    root: &str,
    skip: &BTreeSet<String>,
) -> crate::unshown::Unshown {
    use crate::unshown::Unshown;
    let folders = package.folders(root);
    // A chart's own data workbook is the chart's, not an object of its own.
    let mut data = BTreeSet::new();
    for chart in package
        .names()
        .filter(|name| is_chart_part(name, &folders.charts))
    {
        data.extend(
            package
                .relationships(chart)
                .values()
                .filter(|relationship| {
                    relationship
                        .kind
                        .ends_with(crate::package::family::REL_PACKAGE)
                        || relationship
                            .kind
                            .ends_with(crate::package::family::REL_OLE_OBJECT)
                })
                .map(|relationship| relationship.target.clone()),
        );
    }
    let mut unshown = Unshown::default();
    for name in package.names() {
        if skip.contains(name) || data.contains(name) || package.placed(name) {
            continue;
        }
        if let Some(kind) = folders.kind(package, name) {
            unshown.add(kind, 1);
        }
    }
    unshown
}
