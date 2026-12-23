//! The faces a PDF file states, and how the questions the PDF renderer asks about them are answered.
//!
//! The renderer draws a PDF with hayro, which asks a `FontQuery` for every font a page uses and does
//! not embed. Two shapes reach a resolver:
//!
//! - `Standard`: every *simple* (single-byte) non-embedded font. hayro answers one whose name
//!   contains a standard family's word (`NotoSansCJKsc`, `ArialUnicodeMS`) with that family, and one
//!   whose name matches none of the fourteen with its own fallback face, before any resolver is
//!   consulted. The query carries no name, so the question is traced back to the font that asked it
//!   by the face that font's own name and flags will be asked about as — [`standard_for`], the
//!   renderer's choice restated — and the machine's face for the file's own name then draws the text.
//!   When two fonts ask about one standard face the question cannot be attributed, and it is answered
//!   the way the renderer would have answered it alone.
//! - `Fallback`: a composite (`Type0`) font with no readable program. hayro passes the name the file
//!   states and the character collection, and the set answers it. A composite font is drawn one
//!   character at a time — [`draw`] surveys what each of its codes stands for, plans the face for each
//!   character and builds one program per face the page draws with — so the answer here is the
//!   program that pass built, or, for a page drawn without a survey, the face the file names.
//!
//! # Why a composite font's name is rewritten
//!
//! hayro classifies a composite font whose `/BaseFont` merely *contains* a standard family's word
//! (`NotoSansCJKsc`, `SourceHanSans`, `ArialUnicodeMS`) as that standard face, and the query then
//! never reaches a resolver: a Chinese page is drawn in Helvetica's boxes with nothing said.
//! [`prepare`] therefore rewrites the `/BaseFont` of every such composite font to a token that contains
//! no such word, and records the name the file stated. The query then arrives with the token, which is
//! looked up here. A font whose program hayro could not read arrives the same way, which is how a
//! damaged program is told from a font the file never embedded.
//!
//! The same rewrite tells two fonts apart. A query carries a font's name alone, so two composite fonts
//! stating one name are one font to the renderer and only one of their maps can be drawn: each is given
//! a token of its own, so each map says what its own codes stand for and both are drawn.
//!
//! The rewrite takes one of two paths, and which one is not a matter of taste. A dictionary the file
//! states in its own body has its name replaced in place, keeping the byte length so no offset moves.
//! A dictionary the file compresses into an object stream has no bytes to replace — the shape Word,
//! Acrobat and InDesign write — so the document that already read it is changed and written again,
//! which moves every offset and is therefore only done when the first path cannot reach a font. A
//! file neither path can reach is named (`render_face_unreachable`) rather than drawn in silence.
//!
//! # Which names a rewrite may touch
//!
//! One rule, obeyed by both paths: **only a composite font's own dictionary**. A simple font that
//! states the same name is another font, and the standard face it is asked about is chosen from that
//! name — rewriting it would change what the answer says drew its text, and the answer would then be
//! about a face the file never stated. [`names::base_fonts`] therefore carries, for every `/BaseFont`
//! it finds, whether the dictionary around it states `/Subtype /Type0`, and both the in-place rewrite
//! and the re-save take only those ranges.
//!
//! Nothing is fetched: the bytes handed on are the bytes this call was given, or the same document
//! written again, for this drawing only.

use std::collections::{BTreeMap, BTreeSet};
use std::sync::{Arc, Mutex};

use hayro_current::hayro_interpret::font::{FallbackFontQuery, FontData, FontQuery, StandardFont};
use hayro_current::hayro_interpret::hayro_cmap::{CharacterCollection, CidFamily};
use hayro_current::hayro_interpret::{FontResolverFn, InterpreterSettings};

use super::set::{Faces, Matched};

pub(crate) mod draw;
mod names;
mod synth;
pub(crate) mod warnings;

/// The `/Flags` bit a descriptor sets for a synthetic-bold face: the renderer's own bit, which says
/// the face is to be drawn bold rather than that it is a bold face.
const FORCE_BOLD: i64 = 0x4_0000;
/// The `/Flags` bit a descriptor sets for an italic face.
const ITALIC: i64 = 0x40;

/// What the file states about one of its fonts, as [`prepare`] read it.
#[derive(Clone, Debug)]
pub(crate) struct Stated {
    /// The name the file states for it, before the rewrite.
    pub(crate) name: String,
    /// The family its descriptor states, when it states one.
    pub(crate) family: Option<String>,
    /// Whether the file embeds a program for it: `Some(false)` when the file states none, `None`
    /// when this reader saw no dictionary to tell from.
    pub(crate) program: Option<bool>,
    /// Whether the file states a bold face, by its descriptor's flags and by the name it states,
    /// which is what a face choice ranks by.
    pub(crate) bold: bool,
    /// Whether the file states an italic face, by its descriptor's flags and by the name it states.
    pub(crate) italic: bool,
    /// Whether it is a composite (CID-keyed) font, whose codes name glyphs of the face they were
    /// written for rather than characters another face could draw.
    pub(crate) composite: bool,
    /// The standard face the renderer asks about when this is a simple font with no program — or that
    /// any of them may be asked about, when the file's own statement could not be read. It is the only
    /// way back from a question that carries no name to the font that asked it.
    pub(crate) standard: Option<Asked>,
    /// Whether the file states a `/ToUnicode` map: `None` when this reader saw no dictionary to read
    /// it from, so nothing about the map is claimed either way. A map the file states that states no
    /// character for the codes a page draws is reported through `render_face_map_silent`.
    pub(crate) to_unicode: Option<bool>,
}

/// Which standard face a simple font with no program is asked about, which is how a question carrying
/// no name is traced back to the font that asked it.
#[derive(Clone, Copy, Debug)]
pub(crate) enum Asked {
    /// The face the font's own name and flags state, read from its descriptor.
    Face(StandardFont),
    /// Any of the fourteen: the font's descriptor could not be read, so which face the renderer
    /// classifies it as is not known here.
    Any,
}

impl Asked {
    /// Whether a question about `standard` may be this font's.
    fn asks(self, standard: StandardFont) -> bool {
        match self {
            Self::Face(face) => same_standard(face, standard),
            Self::Any => true,
        }
    }

    /// What is true of both when a file states one name for two fonts that both ask a standard
    /// question: the face both state, or any of them when either is unknown.
    fn merge(self, other: Self) -> Option<Self> {
        match (self, other) {
            (Self::Face(one), Self::Face(two)) if same_standard(one, two) => Some(Self::Face(one)),
            (Self::Any, _) | (_, Self::Any) => Some(Self::Any),
            _ => None,
        }
    }
}

impl Stated {
    /// What is true of both when a file states one name for two fonts.
    ///
    /// A query arrives with the name alone, so the answer cannot say which of the two asked. What is
    /// kept is what is true of either, because losing it would be a claim about a font this reader
    /// did read: a program either of them embeds is the file's own, and a map both state is the
    /// file's. A map one states beside a font that states none is a name whose map this reader cannot
    /// attribute, so nothing is claimed either way. Nothing is claimed that neither states. What each
    /// font's own map says is not lost: the survey reads it from each font's own dictionary, so two
    /// fonts stating one name are each drawn from their own map.
    fn merge(self, other: Self) -> Self {
        Self {
            name: self.name,
            family: self.family.or(other.family),
            bold: self.bold || other.bold,
            italic: self.italic || other.italic,
            program: either_program(self.program, other.program),
            composite: self.composite && other.composite,
            standard: match (self.standard, other.standard) {
                // Only one of the two is a simple font with no program, so it is the only one that asks
                // a standard question: dropping the standard would leave that question unattributed and
                // the machine's face for the file's own name unused.
                (Some(asked), None) | (None, Some(asked)) => Some(asked),
                (Some(one), Some(two)) => one.merge(two),
                (None, None) => None,
            },
            to_unicode: either_map(self.to_unicode, other.to_unicode),
        }
    }
}

/// What a file states about its own fonts: every font it names, the tokens the rewrite installed,
/// the simple faces it names and embeds no program for, and the composite faces it could not reach.
#[derive(Clone, Debug, Default)]
pub(crate) struct Facts {
    /// Every font the file states, by the name it states with any subset tag stripped: the renderer
    /// strips the tag before it compares, so a file's `/ABCDEF+SimSun` is the face a query about
    /// `SimSun` is about.
    declared: BTreeMap<String, Stated>,
    /// The token each rewritten `/BaseFont` now states, and the name the file stated for it.
    tokens: BTreeMap<String, String>,
    /// The names the file states for simple fonts it embeds no program for and that are not one of
    /// the fourteen standard faces — a font the file forgot to carry, which a reader should be told
    /// about rather than shown the standard face in silence.
    missing: BTreeSet<String>,
    /// The composite fonts whose name could not be redirected: the renderer's question about them
    /// arrives without the name, so the face the file names is what the answer states rather than
    /// what the page drew.
    unreachable: BTreeSet<String>,
}

impl Facts {
    /// The faces the file states and embeds no program for, in sorted order: the ones a reader is
    /// told about.
    pub(crate) fn missing(&self) -> impl Iterator<Item = &str> {
        self.missing.iter().map(String::as_str)
    }

    /// The faces the file names that its own bytes cannot be made to state, in sorted order.
    fn unreachable(&self) -> impl Iterator<Item = &str> {
        self.unreachable.iter().map(String::as_str)
    }

    /// What the file states about the font a query is about: the names the renderer carries, in the
    /// order it carries them, and the first of them the file states.
    fn asked(&self, fallback: &FallbackFontQuery) -> Option<&Stated> {
        [
            fallback.post_script_name.as_deref(),
            fallback.font_name.as_deref(),
            fallback.font_family.as_deref(),
        ]
        .into_iter()
        .flatten()
        .find_map(|name| self.stated(name))
    }

    /// Whether the program the renderer reports under `name` is the file's own: the very face that
    /// drew the glyphs is the file's, so no character of it is named as one nothing drew.
    ///
    /// The name is the one the renderer reports, which is the token a rewritten `/BaseFont` now
    /// states, and it is resolved by [`Facts::stated`] — the one rule that knows about tokens and
    /// subset tags. A font the file states and this reader saw no dictionary for states no program
    /// either way, and it is counted as the file's: the glyph is then judged by what it drew, which is
    /// the only fact left. A file that states no such font at all is not one of its own, and what drew
    /// the text is a face this reader chose.
    pub(crate) fn owns(&self, name: &str) -> bool {
        self.stated(name)
            .is_some_and(|stated| stated.program != Some(false))
    }

    /// Whether the file states a composite font it embeds no program for: the only font whose codes
    /// a survey has to read, since every other font is drawn by a program the file states or by one
    /// face the name resolves to.
    pub(crate) fn surveys(&self) -> bool {
        self.declared
            .values()
            .any(|stated| stated.composite && stated.program == Some(false))
    }

    /// What the file states about the font a query names: the name a rewritten one now stands under,
    /// or its own name when no rewrite was needed. The name is read the way the renderer reads it,
    /// without its subset tag, so a query about `SimSun` finds the font the file states as
    /// `/ABCDEF+SimSun`.
    fn stated(&self, name: &str) -> Option<&Stated> {
        let stated = self.tokens.get(name).map_or(name, String::as_str);
        self.declared
            .get(crate::support::without_subset_prefix(stated))
    }

    /// The simple font the file names and embeds no program for that the renderer asks about as
    /// `standard` — when exactly one font states that face.
    ///
    /// Two fonts that both ask as Helvetica cannot be told apart by a question that carries no name,
    /// and a name guessed between them would be a face the document never drew in, so an ambiguous
    /// question is answered the way the renderer would have answered it alone.
    fn unique_simple(&self, standard: StandardFont) -> Option<&Stated> {
        let mut matching = self
            .declared
            .values()
            .filter(|stated| stated.standard.is_some_and(|asked| asked.asks(standard)));
        let first = matching.next()?;
        matching.next().is_none().then_some(first)
    }
}

/// Whether two standard faces are the same face.
///
/// [`StandardFont`] is hayro's own type and states no equality: every variant is a unit, so the
/// discriminant is its identity, and one helper says so rather than a `mem::discriminant` comparison
/// spelled out at each site.
fn same_standard(one: StandardFont, two: StandardFont) -> bool {
    std::mem::discriminant(&one) == std::mem::discriminant(&two)
}

/// A program either font embeds is the file's own: `Some(false)` only when both say so, and `None`
/// when neither could be read.
fn either_program(one: Option<bool>, two: Option<bool>) -> Option<bool> {
    match (one, two) {
        (Some(true), _) | (_, Some(true)) => Some(true),
        (Some(false), Some(false)) => Some(false),
        _ => None,
    }
}

/// A map either font states is a map the file states, unless the two disagree: a font that states
/// one beside a font that states none is a name whose map this reader cannot attribute, so nothing
/// is claimed either way. A map one states and the other says nothing about is the file's.
fn either_map(one: Option<bool>, two: Option<bool>) -> Option<bool> {
    match (one, two) {
        (Some(true), Some(true) | None) | (None, Some(true)) => Some(true),
        (Some(false), Some(false)) => Some(false),
        _ => None,
    }
}

/// The token each rewritten name now stands under, and the name the file stated for it.
type Tokens = Vec<(String, String)>;

/// What the file's object graph states about its fonts: every font by name, the names that must be
/// rewritten so the renderer's questions reach a resolver and so that two fonts stating one name are
/// told apart, and the simple faces it embeds no program for.
#[derive(Default)]
struct Plan {
    declared: BTreeMap<String, Stated>,
    rewrite: BTreeSet<String>,
    missing: BTreeSet<String>,
    /// The names the file states for its composite fonts, by the name the renderer reports for them,
    /// one entry per font: a name two fonts state is a name each of them needs one of its own.
    composites: BTreeMap<String, Vec<String>>,
}

impl Plan {
    /// Add the composite fonts a query cannot tell apart to the names the rewrite installs a name
    /// for: a query carries a font's name alone, so two fonts stating one name are one font to the
    /// renderer and only one of their maps can be drawn.
    fn tell_twins_apart(&mut self) {
        for names in self.composites.values().filter(|names| names.len() > 1) {
            self.rewrite.extend(names.iter().cloned());
        }
    }
}

/// A file's bytes as the renderer should see them, and what the file states about its fonts.
pub(crate) struct Prepared {
    /// The bytes to hand the renderer: the file's own, or the same document written again with the
    /// names the renderer would misread redirected.
    pub(crate) bytes: Vec<u8>,
    /// The bytes before the document was written again, when `bytes` are not them: the file's own,
    /// with any name the body states redirected in place. Redirecting a name is a picture
    /// improvement, so a renderer that cannot read what the rewrite wrote is given these rather than
    /// refusing a document that was readable.
    pub(crate) original: Option<Vec<u8>>,
    /// What the file states about its fonts.
    pub(crate) facts: Facts,
}

/// What reading one set of a file's bytes answered.
pub(crate) enum Attempt<T> {
    /// The bytes were read.
    Read(T),
    /// The bytes state a refusal of their own — a password — which a rewrite cannot change.
    Refused,
    /// The bytes cannot be read at all.
    Unreadable,
}

impl Prepared {
    /// Read the bytes the renderer should see; when those cannot be read and this file was written
    /// again, read the bytes before the rewrite instead. A rewrite is a picture improvement, so a
    /// document that was readable is never refused because what the rewrite wrote is not — and a
    /// refusal the bytes state themselves is not retried, because the rewrite cannot change it.
    pub(crate) fn read<T>(&mut self, mut parse: impl FnMut(Vec<u8>) -> Attempt<T>) -> Attempt<T> {
        let bytes = std::mem::take(&mut self.bytes);
        match parse(bytes) {
            Attempt::Unreadable => match self.original.take() {
                Some(original) => parse(original),
                None => Attempt::Unreadable,
            },
            read => read,
        }
    }
}

/// Read the file's own font dictionaries and rewrite the names the renderer would misread, so that
/// its questions about them reach a resolver.
///
/// The bytes are returned unchanged when the file states no font of its own, when nothing needs
/// rewriting, or when its objects cannot be read. Reading them is a parse of untrusted bytes, so it
/// is contained: a panic in it leaves the renderer exactly the bytes it was handed.
pub(crate) fn prepare(bytes: Vec<u8>) -> Prepared {
    // One walk of the file answers every question about the names its body states, whether or not
    // its objects can be parsed.
    let body = names::body_names(&bytes);
    let named = names::base_fonts(&body, &bytes);
    // A file whose body states no face of its own and holds no object stream needs no reading: the
    // format states that the standard faces need no program, and nothing about them can be
    // misclassified. A composite font is never one of the fourteen, whatever its name resembles, so
    // a file whose only face is a standard-named composite one still needs reading.
    let own_face = named.iter().any(|(name, ranges)| {
        !name.is_empty()
            && (standard_named(name).is_none() || ranges.iter().any(|(_, composite)| *composite))
    });
    if !own_face && !names::contains(&bytes, b"/ObjStm") {
        return Prepared {
            bytes,
            original: None,
            facts: Facts::default(),
        };
    }
    let document = crate::contained::contain_panics(|| lopdf::Document::load_mem(&bytes).ok())
        .ok()
        .flatten();
    let mut plan = match &document {
        Some(document) => crate::contained::contain_panics(|| plan(document))
            .ok()
            .unwrap_or_default(),
        None => Plan::default(),
    };
    // A file whose index cannot be read states no font the object graph can name, and one whose
    // index points nowhere parses to no object at all: its body is read for the markers it does
    // state, which is enough to redirect the names the renderer misreads.
    if plan.declared.is_empty() {
        plan = crate::contained::contain_panics(|| body_plan(&body, &bytes))
            .ok()
            .unwrap_or_default();
    }
    let Plan {
        declared,
        rewrite,
        missing,
        ..
    } = plan;
    let mut facts = Facts {
        declared,
        missing,
        ..Facts::default()
    };
    if rewrite.is_empty() {
        return Prepared {
            bytes,
            original: None,
            facts,
        };
    }
    // 1. The body. A dictionary the file states in its own bytes has its name replaced by a token of
    //    the same length, so no offset in the file moves and the page's own content is untouched.
    //    Only a composite font's own dictionary is touched: a simple font stating the same name is
    //    another font, and the standard face it is asked about is chosen from that name. Each
    //    composite font gets a token of its own, so two fonts stating one name are told apart.
    let mut rewritten = bytes;
    let mut left = Vec::new();
    let mut next = 0;
    for name in &rewrite {
        let Some(ranges) = named.get(name) else {
            left.push(name.clone());
            continue;
        };
        let composite: Vec<_> = ranges
            .iter()
            .filter(|(_, composite)| *composite)
            .map(|(range, _)| range.clone())
            .collect();
        if composite.is_empty() {
            continue;
        }
        let installed = names::replace_each(&mut rewritten, &composite, next);
        if installed.is_empty() {
            left.push(name.clone());
            continue;
        }
        next += installed.len();
        for token in installed {
            facts.tokens.insert(token, name.clone());
        }
    }
    if left.is_empty() {
        return Prepared {
            bytes: rewritten,
            original: None,
            facts,
        };
    }
    // 2. An object stream. A dictionary the file compresses has no bytes to replace, so the document
    //    that already read it is changed and written again — which moves every offset, and is why it
    //    is the second path rather than the first.
    if let Some(document) = document
        && let Ok(Some((bytes, tokens))) =
            crate::contained::contain_panics(|| resave(document, &rewrite))
    {
        facts.tokens.extend(tokens);
        return Prepared {
            bytes,
            original: Some(rewritten),
            facts,
        };
    }
    // 3. Neither: the faces the body cannot reach are named rather than passed over.
    facts.unreachable.extend(left);
    Prepared {
        bytes: rewritten,
        original: None,
        facts,
    }
}

/// What the file's object graph states about its fonts.
fn plan(document: &lopdf::Document) -> Plan {
    let mut plan = Plan::default();
    for object in document.objects.values() {
        let Ok(dict) = object.as_dict() else { continue };
        if !dict
            .get(b"Type")
            .is_ok_and(|kind| kind.as_name().is_ok_and(|name| name == b"Font"))
        {
            continue;
        }
        let Ok(subtype) = dict.get(b"Subtype").and_then(lopdf::Object::as_name) else {
            continue;
        };
        let composite = subtype == b"Type0".as_slice();
        let simple = matches!(
            subtype,
            b"Type1" | b"MMType1" | b"TrueType" | b"OpenType" | b"Type3"
        );
        // A composite font's descendant is a `/Type /Font` dictionary of its own, with the same
        // `/BaseFont`: it is not a second font, and a `/CIDFontType2` is not a simple one.
        if !composite && !simple {
            continue;
        }
        let Ok(encoded) = dict.get(b"BaseFont").and_then(lopdf::Object::as_name) else {
            continue;
        };
        // A name is compared and rewritten as its own bytes state it, so the length the token has to
        // keep is the length the file holds.
        let Ok(name) = names::decode_name(encoded) else {
            continue;
        };
        let stated = stated(document, dict, &name, composite);
        let program = stated.program == Some(true);
        let standard = standard_named(&name).is_some();
        // Two fonts may state one name. What can be said of both is said; see [`Stated`].
        let key = crate::support::without_subset_prefix(&name).to_owned();
        match plan.declared.remove(&key) {
            Some(first) => {
                plan.declared.insert(key.clone(), first.merge(stated));
            }
            None => {
                plan.declared.insert(key.clone(), stated);
            }
        }
        if !composite {
            if !program && !standard {
                plan.missing.insert(key);
            }
            continue;
        }
        plan.composites.entry(key).or_default().push(name.clone());
        // Only a name the renderer would take for a standard face needs redirecting: every other
        // name reaches the resolver as the file states it.
        if misread(&name) {
            plan.rewrite.insert(name);
        }
    }
    plan.tell_twins_apart();
    plan
}

/// What a file's body states about its fonts, for a file whose object graph cannot be read.
///
/// The two markers are enough to tell a composite font from a simple one, which is what decides
/// whether its name may be redirected. Nothing about embedding or a character map is claimed here: a
/// file whose index is unreadable states a program and a map this reader cannot attribute to a font,
/// so no face is called missing and no codes are called unmappable.
fn body_plan(body: &[(names::Marker, std::ops::Range<usize>, usize)], bytes: &[u8]) -> Plan {
    let mut plan = Plan::default();
    for (name, ranges) in names::base_fonts(body, bytes) {
        let composite = ranges.iter().any(|(_, composite)| *composite);
        // A composite font is never one of the fourteen, whatever its name resembles: only a simple
        // font stating a standard name needs no program and no reading.
        if !composite && standard_named(&name).is_some() {
            continue;
        }
        // A name two fonts share is composite when either is: a real `Type0` font states its name
        // twice — once on its own dictionary and once on the descendant that states no `/Type0` — so
        // requiring both would leave the name unredirected and the page drawn in the standard face
        // its name resembles. Only the composite range is rewritten, so the descendant and a simple
        // font stating the same name keep what the file says.
        if composite {
            plan.composites
                .entry(crate::support::without_subset_prefix(&name).to_owned())
                .or_default()
                .push(name.clone());
            if misread(&name) {
                plan.rewrite.insert(name.clone());
            }
        }
        plan.declared.insert(
            crate::support::without_subset_prefix(&name).to_owned(),
            Stated {
                name,
                family: None,
                bold: false,
                italic: false,
                program: None,
                composite,
                // A simple font is asked about as a standard face rather than under its own name;
                // which of the fourteen is the renderer's classification, not the file's statement, so
                // the record says that any of them may be asked about and not which.
                standard: (!composite).then_some(Asked::Any),
                to_unicode: None,
            },
        );
    }
    plan.tell_twins_apart();
    plan
}

/// Set each composite font's `/BaseFont` to a token of its own on the document that already read it,
/// and write the document again: the path for a dictionary the file compresses into an object stream.
///
/// Nothing here keeps a length, because the file is written afresh: every offset moves, which is what
/// the caller's second-path comment states. Only a composite font's own dictionary is touched — the
/// module's rule — because a simple font stating the same name is another font whose standard face is
/// chosen from that name. Each font gets its own token, so two fonts stating one name are two fonts
/// to the renderer.
fn resave(mut document: lopdf::Document, rewrite: &BTreeSet<String>) -> Option<(Vec<u8>, Tokens)> {
    let mut tokens: Tokens = Vec::new();
    for object in document.objects.values_mut() {
        let Ok(dict) = object.as_dict_mut() else {
            continue;
        };
        // The module's one rule about which names a rewrite may touch: only a composite font's own
        // dictionary.
        if !dict
            .get(b"Subtype")
            .is_ok_and(|kind| kind.as_name().is_ok_and(|name| name == b"Type0"))
        {
            continue;
        }
        let Ok(encoded) = dict.get(b"BaseFont").and_then(lopdf::Object::as_name) else {
            continue;
        };
        let Ok(name) = names::decode_name(encoded) else {
            continue;
        };
        if !rewrite.contains(&name) {
            continue;
        }
        let token = names::marker(tokens.len());
        dict.set("BaseFont", lopdf::Object::Name(token.clone().into_bytes()));
        tokens.push((token, name));
    }
    let mut out = Vec::new();
    document.save_to(&mut out).ok()?;
    Some((out, tokens))
}

/// Whether the name a file states for a font says it is bold or slanted, the way the renderer's own
/// classification reads it: the words `Bold`, `Italic` or `Oblique` in the name (`Arial-BoldMT`). The
/// descriptor's flags are read beside them, because `/Flags` bit 19 is the synthetic-bold bit rather
/// than a statement that the face is bold.
fn styled_name(name: &str) -> (bool, bool) {
    (
        name.contains("Bold"),
        name.contains("Italic") || name.contains("Oblique"),
    )
}

/// What one font dictionary states: its family, its weight and slant, whether it embeds a program and
/// whether it states a character map.
fn stated(
    document: &lopdf::Document,
    dict: &lopdf::Dictionary,
    name: &str,
    composite: bool,
) -> Stated {
    let descriptor = if composite {
        dict.get(b"DescendantFonts")
            .and_then(lopdf::Object::as_array)
            .ok()
            .and_then(|descendants| descendants.first())
            .and_then(|first| document.dereference(first).ok())
            .and_then(|(_, object)| object.as_dict().ok())
            .and_then(|descendant| descendant.get(b"FontDescriptor").ok())
            .and_then(|descriptor| document.dereference(descriptor).ok())
            .and_then(|(_, object)| object.as_dict().ok())
    } else {
        dict.get(b"FontDescriptor")
            .ok()
            .and_then(|descriptor| document.dereference(descriptor).ok())
            .and_then(|(_, object)| object.as_dict().ok())
    };
    let program = descriptor.is_some_and(|descriptor| {
        descriptor.has(b"FontFile") || descriptor.has(b"FontFile2") || descriptor.has(b"FontFile3")
    });
    let flags = descriptor
        .and_then(|descriptor| descriptor.get(b"Flags").ok())
        .and_then(|flags| flags.as_i64().ok())
        .unwrap_or(0);
    let family = descriptor
        .and_then(|descriptor| descriptor.get(b"FontFamily").ok())
        .and_then(|family| family.as_name().ok())
        .and_then(|family| std::str::from_utf8(family).ok())
        .map(str::to_owned);
    // A simple font with no program is asked about as a standard face, so which one it is asked
    // about as is recorded: that is how a question carrying no name is traced back to the font that
    // asked it.
    let standard = (!composite && !program).then(|| Asked::Face(standard_for(descriptor, name)));
    // The flags and the name both state the style: `/Flags` bit 19 is ForceBold, the synthetic-bold
    // bit rather than "this face is bold", so `/Arial-Bold` without it would rank as regular while
    // the renderer's own name-derived classification says bold.
    let (named_bold, named_italic) = styled_name(name);
    Stated {
        name: name.to_owned(),
        family,
        bold: flags & FORCE_BOLD != 0 || named_bold,
        italic: flags & ITALIC != 0 || named_italic,
        program: Some(program),
        composite,
        standard,
        to_unicode: Some(dict.has(b"ToUnicode")),
    }
}

/// The fourteen standard faces and the standard each of them states, which is the answer a file
/// naming one exactly is asked about as. The only table of the fourteen: the names a viewer draws
/// each with, its weight and its slant are derived from the name it states.
const STANDARD_FACES: [(&str, StandardFont); 14] = [
    ("Times-Roman", StandardFont::TimesRoman),
    ("Times-Bold", StandardFont::TimesBold),
    ("Times-Italic", StandardFont::TimesItalic),
    ("Times-BoldItalic", StandardFont::TimesBoldItalic),
    ("Helvetica", StandardFont::Helvetica),
    ("Helvetica-Bold", StandardFont::HelveticaBold),
    ("Helvetica-Oblique", StandardFont::HelveticaOblique),
    ("Helvetica-BoldOblique", StandardFont::HelveticaBoldOblique),
    ("Courier", StandardFont::Courier),
    ("Courier-Bold", StandardFont::CourierBold),
    ("Courier-Oblique", StandardFont::CourierOblique),
    ("Courier-BoldOblique", StandardFont::CourierBoldOblique),
    ("Symbol", StandardFont::Symbol),
    ("ZapfDingbats", StandardFont::ZapfDingBats),
];

/// The standard a file's exact name for one of the fourteen states.
///
/// The subset prefix is stripped first, because the renderer strips it before it compares: a file
/// stating `/ABCDEF+Helvetica` states the standard face, and a reader that did not strip would call
/// it a face the file forgot to carry.
fn standard_named(name: &str) -> Option<StandardFont> {
    let name = crate::support::without_subset_prefix(name);
    STANDARD_FACES
        .iter()
        .find(|(standard, _)| *standard == name)
        .map(|(_, standard)| *standard)
}

/// Whether the renderer would take `name` for a standard face before any resolver is consulted: its
/// own keyword test, restated here because the rewrite exists to defeat exactly it.
fn misread(name: &str) -> bool {
    let name = crate::support::without_subset_prefix(name);
    standard_named(name).is_some() || family_word(name).is_some()
}

/// The standard family a name's own word states, which is the renderer's keyword test: `Arial` and
/// anything saying `sans` are a Helvetica, `mono` and `Courier` a Courier, `serif` and `Times` a
/// Times, and a `dingbats` name a Zapf Dingbats.
fn family_word(name: &str) -> Option<StandardFont> {
    let lower = name.to_ascii_lowercase();
    if lower.contains("helvetica") || lower.contains("arial") || lower.contains("sans") {
        Some(StandardFont::Helvetica)
    } else if lower.contains("courier") || lower.contains("mono") {
        Some(StandardFont::Courier)
    } else if lower.contains("times") || lower.contains("serif") {
        Some(StandardFont::TimesRoman)
    } else if lower.contains("zapfdingbats") || lower.contains("dingbats") {
        Some(StandardFont::ZapfDingBats)
    } else {
        None
    }
}

/// The standard face the renderer asks about for a simple font that states no program.
///
/// Its own choice, restated, because a question that carries no name can only be answered for the
/// font that asked it if the same choice can be made here. The renderer chooses twice: a name
/// stating a family's word is that family, in the weight and slant the descriptor's weight and
/// italic angle state or the name spells; a name stating none is chosen from the descriptor's flags,
/// where the renderer's own query never states a fixed pitch — so a monospaced font whose name says
/// `mono` or `Courier` is a Courier, and one whose name says neither (Menlo, Consolas) is asked about
/// as a Helvetica whatever its flags state.
fn standard_for(descriptor: Option<&lopdf::Dictionary>, name: &str) -> StandardFont {
    let name = crate::support::without_subset_prefix(name);
    if let Some(standard) = standard_named(name) {
        return standard;
    }
    let number = |key: &[u8]| {
        descriptor
            .and_then(|descriptor| descriptor.get(key).ok())
            .and_then(|value| match value {
                lopdf::Object::Integer(value) => {
                    Some(f64::from(i32::try_from(*value).unwrap_or(i32::MAX)))
                }
                lopdf::Object::Real(value) => Some(f64::from(*value)),
                _ => None,
            })
    };
    let flags = descriptor
        .and_then(|descriptor| descriptor.get(b"Flags").ok())
        .and_then(|flags| flags.as_i64().ok())
        .unwrap_or(0);
    let lower = name.to_ascii_lowercase();
    if let Some(family) = family_word(name) {
        let bold = number(b"FontWeight").is_some_and(|weight| weight >= 700.0)
            || lower.contains("bold")
            || lower.contains("demi");
        let italic = number(b"ItalicAngle").is_some_and(|angle| angle != 0.0)
            || lower.contains("italic")
            || lower.contains("oblique");
        return styled(family, bold, italic);
    }
    // The flags' own numbering: bit 1 is a serif face and bit 7 an italic one.
    let serif = flags & (1 << 1) != 0;
    let italic = flags & 0b0100_0000 != 0 || name.contains("Italic");
    let bold = name.contains("Bold");
    styled(
        if serif {
            StandardFont::TimesRoman
        } else {
            StandardFont::Helvetica
        },
        bold,
        italic,
    )
}

/// The member of a standard family at a weight and slant.
fn styled(family: StandardFont, bold: bool, italic: bool) -> StandardFont {
    let (regular, bold_face, italic_face, bold_italic) = match family {
        StandardFont::TimesRoman => (
            StandardFont::TimesRoman,
            StandardFont::TimesBold,
            StandardFont::TimesItalic,
            StandardFont::TimesBoldItalic,
        ),
        StandardFont::Courier => (
            StandardFont::Courier,
            StandardFont::CourierBold,
            StandardFont::CourierOblique,
            StandardFont::CourierBoldOblique,
        ),
        // A symbol face states no weight or slant, and a name saying `Symbol` is the face itself.
        StandardFont::ZapfDingBats => return StandardFont::ZapfDingBats,
        StandardFont::Symbol => return StandardFont::Symbol,
        _ => (
            StandardFont::Helvetica,
            StandardFont::HelveticaBold,
            StandardFont::HelveticaOblique,
            StandardFont::HelveticaBoldOblique,
        ),
    };
    match (bold, italic) {
        (true, true) => bold_italic,
        (true, false) => bold_face,
        (false, true) => italic_face,
        (false, false) => regular,
    }
}

/// What a resolver answered, as the answer states it: one line per pair, and one per name.
#[derive(Default)]
pub(crate) struct Answers {
    /// The families the drawings since the last [`Answers::take_drawn`] were drawn in, sorted: what a
    /// reading states beside a picture it drew with the machine's faces, so that a record made under
    /// another set can say so.
    drawn: BTreeSet<String>,
    /// The (named, drawn) pairs the resolver supplied, deduplicated.
    substituted: BTreeSet<(String, String)>,
    /// The names the file states and the set holds nothing for.
    absent: BTreeSet<String>,
    /// The names the file states, embeds a program for, and the program could not be read.
    damaged: BTreeSet<String>,
    /// The composite fonts the file states no `/ToUnicode` map for: their codes name glyphs of the
    /// face they were written for and nothing else, so no other face can draw them.
    unmappable: BTreeSet<String>,
    /// The composite fonts whose `/ToUnicode` map the file states and whose codes state no character
    /// the page draws: nothing there is a character to choose a face for, so the codes are the glyph
    /// ids of the face the file names, and a page whose set holds no such face is boxes rather than
    /// text. The name says which font the answer could not read a character from.
    map_silent: BTreeSet<String>,
    /// The composite fonts the page's item bound stopped this reader before it read their text: none
    /// of that font's text is drawn — the characters the record kept are named with the ones it never
    /// saw — and the reason is the reader's own limit rather than the file's map.
    beyond_bound: BTreeSet<String>,
    /// The names the file states that the set drew in the very face they name: a font the file does
    /// not embed and a machine holds needs no sentence about it.
    resolved: BTreeSet<String>,
}

impl Answers {
    /// The families the page just drawn was drawn in, sorted, emptying the record: what a reading
    /// states beside the picture it delivered, so a picture that is not delivered names no face.
    pub(crate) fn take_drawn(&mut self) -> Vec<String> {
        std::mem::take(&mut self.drawn).into_iter().collect()
    }

    /// Whether the answer already says what became of `named`: the very face the file names drew it,
    /// or another family did. Either way the format's standard face did not draw its text, and a
    /// second sentence saying it did would contradict the first.
    ///
    /// The name is compared without its subset tag on both sides: a file states `/ABCDEF+Calibri` and
    /// a simple font's own record is keyed by `Calibri`, and the two are the same face.
    fn answered(&self, named: &str) -> bool {
        let named = crate::support::without_subset_prefix(named);
        self.resolved
            .iter()
            .any(|stated| crate::support::without_subset_prefix(stated) == named)
            || self
                .substituted
                .iter()
                .any(|(stated, _)| crate::support::without_subset_prefix(stated) == named)
    }

    /// The face sentences the document's notes carry, through the marks the face choice already
    /// prints: the family a named face was drawn in instead, a name the set holds nothing for, a
    /// program that could not be read, and the format's standard face where it drew a simple font.
    ///
    /// A name that was answered on one page and not on another is named by what was drawn: a page
    /// that found the face is not made to contradict one that did not. The names are the file's own
    /// `/BaseFont` entries, so each is folded before it joins a line
    /// ([`crate::support::sentence_value`]): a newline or a control character inside one must not
    /// forge a line of the answer. A file may name more faces than a report should print, so the
    /// lines stop at `report_names_max` and one line states how many were not printed.
    pub(crate) fn face_lines(&self, declared: &Facts) -> Vec<String> {
        let marks = &crate::vocabulary::vocabulary().marks;
        let flat = |value: &str| crate::support::sentence_value(value.to_owned());
        let mut faces = Vec::new();
        for (named, drawn) in &self.substituted {
            faces.push(marks.format(
                "render_face_substituted",
                &[("named", &flat(named)), ("drawn", &flat(drawn))],
            ));
        }
        for named in &self.absent {
            if !self.answered(named) {
                faces.push(marks.format("render_face_absent", &[("named", &flat(named))]));
            }
        }
        for named in &self.damaged {
            faces.push(marks.format("render_face_damaged", &[("named", &flat(named))]));
        }
        for named in &self.unmappable {
            faces.push(marks.format("render_face_unmappable", &[("named", &flat(named))]));
        }
        for named in declared.missing() {
            // A simple font the file names and the set drew is not one the format's standard face
            // drew, and the sentence about that would contradict the one already saying what drew it.
            if self.answered(named) {
                continue;
            }
            faces.push(marks.format("render_face_standard", &[("named", &flat(named))]));
        }
        for named in declared.unreachable() {
            faces.push(marks.format("render_face_unreachable", &[("named", &flat(named))]));
        }
        let max = crate::vocabulary::vocabulary().render.report_names_max;
        let (mut faces, omitted) = crate::support::capped(faces, max);
        if !omitted.is_empty() {
            let count = omitted.len();
            faces.push(marks.format(
                "render_faces_more",
                &[
                    ("count", &count.to_string()),
                    ("s", crate::support::plural(count)),
                ],
            ));
        }
        faces
    }

    /// The lines the document's notes carry: what this reader could not draw first, then
    /// [`Answers::face_lines`], each bounded at `report_names_max` with one line naming what was left
    /// out, so a document of many pages cannot grow the answer without bound. The renderer and the
    /// reading's `picture_lines` both print this one composition.
    pub(crate) fn lines(&self, declared: &Facts) -> Vec<String> {
        let max = crate::vocabulary::vocabulary().render.report_names_max;
        let mut lines = draw::counted(self.limits(), max, "render_limits_more", "fonts");
        lines.extend(self.face_lines(declared));
        lines
    }

    /// The lines this reader's own bounds raised, each with the font it is about: a map that states no
    /// character for the codes its pages draw, and a font the page's item bound stopped before it read
    /// the font's text.
    ///
    /// A picture drawn from such a font is boxes, and one whose text the bound stopped draws none of
    /// it: the lines are the picture's own statement about what it could not draw, so a raster that
    /// lost text says so rather than dropping it in silence. `lines` carries them too, in the place
    /// the document's notes put them.
    ///
    /// The list is not bounded here: [`Answers::lines`] bounds it once with [`draw::counted`] and
    /// `render_limits_more`, which names the fonts it leaves out, so the same list is never bounded
    /// twice and a relay never drops a limit in silence.
    pub(crate) fn limits(&self) -> Vec<(String, String)> {
        let marks = &crate::vocabulary::vocabulary().marks;
        let items = crate::vocabulary::vocabulary()
            .render
            .items_max_per_page
            .to_string();
        let flat = |value: &str| crate::support::sentence_value(value.to_owned());
        let mut limits: Vec<(String, String)> = Vec::new();
        for named in &self.map_silent {
            limits.push((
                marks.format("render_face_map_silent", &[("named", &flat(named))]),
                flat(named),
            ));
        }
        for named in &self.beyond_bound {
            limits.push((
                marks.format(
                    "render_face_text_beyond_bound",
                    &[("named", &flat(named)), ("max", &items)],
                ),
                flat(named),
            ));
        }
        limits
    }
}

/// The resolver a page is drawn with when nothing collects what it answered: the faces a file names
/// and does not embed, answered from `faces`.
///
/// It is the resolution the Office arms' pages are drawn with — a page of the crate's own writing, in
/// which every face the text was laid out in is embedded — so a page that somehow states a face and
/// embeds none is drawn in a face the set holds rather than in boxes. The page view records what the
/// resolver answered as the document's notes instead.
pub(crate) fn page_resolver(faces: &Faces) -> FontResolverFn {
    resolver(
        Arc::new(faces.clone()),
        Arc::new(Facts::default()),
        Arc::new(Mutex::new(Answers::default())),
        None,
    )
}

/// The resolver a survey is drawn with: the set answers the questions a simple font asks, so the glyph
/// a survey judges is the glyph the picture draws, and a composite font is answered with a program
/// that states no character map.
///
/// A composite font's codes are read from the file's own map, and the index each one falls back to is
/// the renderer's own answer: a program with no character map makes every code take that fallback, so
/// the survey reads the index rather than assuming it. Nothing of what the file states decides it, and
/// no face the set holds does either.
pub(crate) fn survey_resolver(
    faces: Arc<Faces>,
    declared: Arc<Facts>,
    answers: Arc<Mutex<Answers>>,
) -> FontResolverFn {
    let default = InterpreterSettings::default().font_resolver;
    let probe = blank();
    Arc::new(move |query: &FontQuery| match query {
        FontQuery::Standard(standard) => {
            answer_standard(&faces, &declared, &answers, &default, query, *standard)
        }
        FontQuery::Fallback(fallback) => {
            if declared
                .asked(fallback)
                .is_some_and(|stated| stated.composite)
            {
                Some((Arc::clone(&probe), 0))
            } else {
                answer_fallback(&faces, &declared, &answers, &default, query, fallback, None)
            }
        }
    })
}

/// The resolver a PDF's pages are drawn with: hayro's question answered from `faces`.
///
/// The closure is `Send + Sync` because hayro holds it for the whole render, and the answers are
/// collected behind a mutex because the same question may be asked once per page. The state is
/// shared rather than copied, so a page drawn in many passes does not copy the file's facts per pass.
pub(crate) fn resolver(
    faces: Arc<Faces>,
    declared: Arc<Facts>,
    answers: Arc<Mutex<Answers>>,
    pass: Option<Arc<draw::Pass>>,
) -> FontResolverFn {
    // A query the set holds nothing for is answered by hayro's own resolver, so the page is still
    // drawn: the standard-14 faces are hayro's own, and its fallback is the standard face a word
    // processor shows.
    let default = InterpreterSettings::default().font_resolver;
    Arc::new(move |query: &FontQuery| match query {
        FontQuery::Standard(standard) => {
            answer_standard(&faces, &declared, &answers, &default, query, *standard)
        }
        FontQuery::Fallback(fallback) => answer_fallback(
            &faces,
            &declared,
            &answers,
            &default,
            query,
            fallback,
            pass.as_deref(),
        ),
    })
}

/// The face a word processor shows for a standard-14 font, resolved through the set.
///
/// Times is drawn in Times New Roman, Helvetica in Helvetica or Arial, Courier in Courier New, and
/// Symbol and ZapfDingBats in a symbol face.
///
/// The query alone names nothing, because it is the renderer's own classification rather than the
/// file's statement: it arrives for a genuine `/Helvetica` and equally for a `/Baskerville` it could
/// make nothing of. What tells them apart is what each font states, recorded when the file was read —
/// its name and its flags, through [`standard_for`], which is the renderer's own choice restated:
/// when exactly one simple font asks about this face, the machine's face for the file's own name
/// draws the text and is named as the file states it. When two fonts ask about one face, the question
/// is answered the way the renderer would have answered it alone, and the file's name is named only
/// where it is the face the set holds nothing for — [`Facts::missing`], printed as
/// `render_face_standard` — so the answer never names a face the reader invented.
fn answer_standard(
    faces: &Faces,
    declared: &Facts,
    answers: &Mutex<Answers>,
    default: &FontResolverFn,
    query: &FontQuery,
    standard: StandardFont,
) -> Option<(FontData, u32)> {
    let (names, bold, italic) = standard_face(standard);
    // A simple font the file names and embeds no program for is asked about as a standard face, and
    // the flags it states are how that question is traced back to the font that asked it: the
    // machine's face for the file's own name draws the text, not the format's standard face.
    if let Some(stated) = declared.unique_simple(standard)
        && standard_named(&stated.name).is_none()
        && let Some(Matched::Stated(index) | Matched::Counterpart(index)) =
            faces.face_named(&stated.name, bold, italic)
        && let Some(data) = supply(faces, answers, index, Some(&stated.name))
    {
        return Some(data);
    }
    for name in names {
        // Nothing is named here, so a stated face and the counterpart that stands in for it are one
        // answer.
        if let Some(Matched::Stated(index) | Matched::Counterpart(index)) =
            faces.face_named(name, bold, italic)
            && let Some(data) = supply(faces, answers, index, None)
        {
            return Some(data);
        }
    }
    default(query)
}

/// The names a standard-14 font stands for, and its weight and slant: the face's own name states both
/// (`Helvetica-BoldOblique`) and its family is the word before the first hyphen, so the fourteen are
/// not written out a second time.
fn standard_face(standard: StandardFont) -> (&'static [&'static str], bool, bool) {
    let name = STANDARD_FACES
        .iter()
        .find(|(_, face)| same_standard(*face, standard))
        .map_or("", |(name, _)| name);
    let names: &'static [&'static str] = match name.split('-').next().unwrap_or(name) {
        "Times" => &["Times New Roman", "Times"],
        "Courier" => &["Courier New", "Courier"],
        "Symbol" => &["Symbol", "Apple Symbols"],
        "ZapfDingbats" => &["Zapf Dingbats", "ZapfDingbats"],
        _ => &["Helvetica", "Arial"],
    };
    (
        names,
        name.contains("Bold"),
        name.contains("Oblique") || name.contains("Italic"),
    )
}

/// The face a file states for a font it does not embed, resolved through the set.
///
/// A font the file's own name was rewritten for is answered by the name it stated — the family and
/// the PostScript name, and the metric-compatible counterpart a suite draws it with. A query that
/// states no name at all is drawn in the ranked face for the default script, which is what a page
/// view draws a run that names nothing with. A name the set holds nothing for is named absent and
/// left to hayro's own fallback, which still draws the page. A composite font whose map states a
/// character the page draws never reaches the character-level questions here: [`draw::Pass`] answers
/// it with the program `draw::build` made for it, so a face is chosen for each character rather than
/// for the font. One whose map states no character for any of its codes is not answered there — it is
/// drawn by the face the file names, which is what its codes are glyph numbers of.
fn answer_fallback(
    faces: &Faces,
    declared: &Facts,
    answers: &Mutex<Answers>,
    default: &FontResolverFn,
    query: &FontQuery,
    fallback: &FallbackFontQuery,
    pass: Option<&draw::Pass>,
) -> Option<(FontData, u32)> {
    let bold = fallback.is_bold;
    let italic = fallback.is_italic;
    // A pass draws a surveyed composite font with the program the plan built for it: the face this
    // pass draws that font's characters in. Nothing about the name is resolved — the survey already
    // chose the face for each character.
    if let Some(pass) = pass
        && let Some(name) = fallback.post_script_name.as_deref()
        && pass.surveys(name)
    {
        match pass.note(name) {
            Some(note) => record(answers, |answers| {
                answers.drawn.insert(note.family.clone());
                if note.resolved {
                    answers.resolved.insert(note.named.clone());
                } else {
                    answers
                        .substituted
                        .insert((note.named.clone(), note.family.clone()));
                }
            }),
            // No pass draws a character of it, so every character it states is named undrawn. The
            // face the file names is named absent when the set holds nothing for it, which is the
            // same sentence the path below prints: a set that holds the face and cannot draw its
            // characters has already had them named, and a second sentence would say the set lacks
            // a face it has.
            None => {
                if let Some(stated) = declared.stated(name)
                    && faces
                        .face_named(&stated.name, stated.bold, stated.italic)
                        .is_none()
                {
                    record_absent(answers, &stated.name);
                }
            }
        }
        return Some((pass.program(name), 0));
    }
    let stated = declared.asked(fallback);
    // The name the file states is what the set is asked about; a query about a font the file says
    // nothing about is asked about under the name the renderer carries.
    let names: Vec<&str> = match stated {
        Some(stated) => [
            Some(stated.name.as_str()),
            stated.family.as_deref(),
            fallback.font_family.as_deref(),
        ],
        None => [
            fallback.font_family.as_deref(),
            fallback.post_script_name.as_deref(),
            fallback.font_name.as_deref(),
        ],
    }
    .into_iter()
    .flatten()
    .filter(|name| !name.is_empty())
    .collect();
    // A program the file states and hayro could not read is named before the face is chosen: the
    // face that draws the text is then the set's, and the answer says why it had to be.
    if let Some(stated) = stated
        && stated.program == Some(true)
    {
        record(answers, |answers| {
            answers.damaged.insert(stated.name.clone());
        });
    }

    // The same question about the same font at each step of the order: whether its codes are glyphs
    // of one face and nothing else, which is what a reader must be told when no other face can draw
    // its text.
    let unmappable = |answers: &Mutex<Answers>, drawn: Option<usize>| {
        note_unmappable(
            faces,
            answers,
            drawn,
            stated,
            fallback.character_collection.as_ref(),
        );
    };

    // 1. The name the file states, or the face that stands in for it. A composite font the file
    //    does not embed is answered by the pass that draws it before this is reached: the face of a
    //    composite font is chosen for each of its characters, never for the font as a whole.
    //    The name the file states is resolved once, here: its answer is what the sentence below
    //    prints.
    let mut held = stated.is_none();
    for name in &names {
        let matched = faces.face_named(name, bold, italic);
        if stated.is_some_and(|stated| stated.name.as_str() == *name) {
            held = matched.is_some();
        }
        let Some(matched) = matched else { continue };
        let (index, counterpart) = matched.drawn();
        // A counterpart answers a name the file does not state as well as one it does, so the name
        // asked about is recorded either way.
        let recorded = (counterpart || stated.is_some()).then_some(*name);
        if let Some(data) = supply(faces, answers, index, recorded) {
            unmappable(answers, Some(index));
            return Some(data);
        }
    }

    // 2. Neither: the ranked face for the default script, for a query that states no name at all.
    //    A query that names a face the set holds nothing for is absent rather than substituted: the
    //    ranked default face is not what the file named, and saying it was drawn instead would
    //    report a substitution the set never made.
    if names.is_empty()
        && let Some(index) = faces.face_for_script("Latin", bold, italic)
        && let Some(data) = supply(faces, answers, index, None)
    {
        return Some(data);
    }

    // Nothing in the set answers the name the file states: hayro's own fallback still draws the page,
    // and the name is named absent. A carried face of the family's class is no answer for a font the
    // file names — the codes belong to the program it names, and only that program or its counterpart
    // at the same advances and shape answers them — so such a name is named absent rather than
    // substituted. A composite font the file states no character map for is named with it: its codes
    // name glyphs of the face they were written for, so no other face can draw them, and the page's
    // letters are the fallback's rather than the document's. A query the file states no font
    // dictionary for names nothing the document can be said to name, so no absent sentence is raised
    // for it: the ranked fallback face draws it. A name a face of the set answers is not absent
    // either, even where the file's own program could not be read: the damaged program is named
    // instead.
    if let Some(stated) = stated
        && !held
    {
        record_absent(answers, &stated.name);
    }
    unmappable(answers, None);
    default(query)
}

/// Note that the codes of a composite font cannot be drawn in another face — unless the file states a
/// character collection the renderer maps its codes to characters through.
///
/// `collection` is what the renderer passed on the query: `AdobeGB1`, `AdobeCNS1`, `AdobeJapan1` and
/// `AdobeKorea1` each name a UCS-2 map the renderer loads, so a code becomes a character and any face
/// that draws the character draws the text. Identity and a custom registry name no such map, and a
/// code is then a glyph id of one face and nothing else.
fn note_unmappable(
    faces: &Faces,
    answers: &Mutex<Answers>,
    drawn: Option<usize>,
    stated: Option<&Stated>,
    collection: Option<&CharacterCollection>,
) {
    let Some(stated) = stated else {
        return;
    };
    // A map is claimed absent only when the file's own dictionary was read and states none, and only
    // a composite font's codes are glyphs of its own face.
    if !stated.composite || stated.to_unicode != Some(false) {
        return;
    }
    if collection.is_some_and(scripted) {
        return;
    }
    // The face that drew it is the one the file names when the two are the same face — by family,
    // by PostScript name, or by the spelling each states for it — and its glyph order is the one the
    // codes were written for.
    if let Some(index) = drawn
        && faces.drew_named(index, &stated.name)
    {
        return;
    }
    record(answers, |answers| {
        answers.unmappable.insert(stated.name.clone());
    });
}

/// Whether a character collection names a script the renderer maps its codes through: `AdobeGB1`,
/// `AdobeCNS1`, `AdobeJapan1` and `AdobeKorea1` each name a UCS-2 map, so a code becomes a character
/// and any face that draws the character draws the text. Identity and a custom registry name no such
/// map, and a code is then a glyph id of one face and nothing else.
fn scripted(collection: &CharacterCollection) -> bool {
    matches!(
        collection.family,
        CidFamily::AdobeGB1
            | CidFamily::AdobeCNS1
            | CidFamily::AdobeJapan1
            | CidFamily::AdobeKorea1
    )
}

/// The bytes of a font file, as hayro's resolver hands them over.
///
/// A sized container, because a trait object cannot be made from a slice's own `Arc`: the set holds
/// the bytes behind `Arc<[u8]>`, and this borrows them without a copy.
struct FontBytes(Arc<[u8]>);

impl AsRef<[u8]> for FontBytes {
    fn as_ref(&self) -> &[u8] {
        &self.0
    }
}

/// `bytes` in the renderer's own container: the one coercion a program the file embeds and one this
/// engine builds both go through.
pub(super) fn container(bytes: Arc<[u8]>) -> FontData {
    Arc::new(FontBytes(bytes))
}

/// The program that draws nothing: a survey answers a composite font with it so that every one of its
/// codes takes the renderer's own fallback, and a pass answers a font it owns no character of with it.
/// Built once, because every page asks for it.
pub(super) fn blank() -> FontData {
    static BLANK: std::sync::OnceLock<FontData> = std::sync::OnceLock::new();
    Arc::clone(BLANK.get_or_init(|| container(Arc::from(super::sfnt::blank()))))
}

/// The bytes and face index hayro asks for, in its own container.
fn font_data(faces: &Faces, index: usize) -> Option<(FontData, u32)> {
    faces
        .font_data(index)
        .map(|(bytes, index)| (container(bytes), index))
}

/// Answer the face at `index`, recording `named` as substituted when it is the family that was drawn.
///
/// The note is raised only when the bytes are in hand: a face whose file cannot be read any more
/// answers nothing, and the caller falls through to what is left rather than claiming a substitution
/// that was never drawn.
fn supply(
    faces: &Faces,
    answers: &Mutex<Answers>,
    index: usize,
    named: Option<&str>,
) -> Option<(FontData, u32)> {
    let data = font_data(faces, index)?;
    let drawn = faces.name(index).to_owned();
    record(answers, |answers| {
        answers.drawn.insert(drawn.clone());
    });
    // A query answered with the face the file named is not a substitution and is not named. The
    // comparison is the one that chose the face, so the two cannot disagree about what "the same
    // face" means.
    if let Some(named) = named {
        if faces.drew_named(index, named) {
            record(answers, |answers| {
                answers.resolved.insert(named.to_owned());
            });
        } else {
            record(answers, |answers| {
                answers
                    .substituted
                    .insert((named.to_owned(), drawn.clone()));
            });
        }
    }
    Some(data)
}

/// Record that the file names `named` and the set holds nothing for it.
fn record_absent(answers: &Mutex<Answers>, named: &str) {
    record(answers, |answers| {
        answers.absent.insert(named.to_owned());
    });
}

/// Apply one change to the collected answers, ignoring a poisoned mutex: the notes a caller reads
/// are worth more than a panic in a resolver that hayro holds across the whole render.
fn record(answers: &Mutex<Answers>, change: impl FnOnce(&mut Answers)) {
    if let Ok(mut answers) = answers.lock() {
        change(&mut answers);
    }
}

/// The fixtures this module's tests share with [`draw`]'s, which need a file that states fonts
/// without building one.
#[cfg(test)]
pub(crate) mod tests {
    use super::names::*;
    use super::{
        Answers, Asked, Facts, StandardFont, Stated, misread, note_unmappable, same_standard,
        standard_for, survey_resolver,
    };
    use crate::font::set::Faces;
    use crate::test_support::font::{Builder, SQUARE_OUTLINE};
    use hayro_current::hayro_interpret::font::{FallbackFontQuery, FontQuery};
    use hayro_current::hayro_interpret::hayro_cmap::{CharacterCollection, CidFamily};
    use std::sync::{Arc, Mutex};

    /// A file that states `count` composite fonts, each embedding no program and named `Fixture {n}`:
    /// what a page of many composite fonts is surveyed against, where each font's name is a scan of
    /// the set.
    pub(crate) fn composites(count: usize) -> Facts {
        let mut facts = Facts::default();
        for index in 0..count {
            declare(&mut facts, format!("Fixture {index}"), true);
        }
        facts
    }

    /// A file that states one simple font, embedding no program for it.
    pub(crate) fn simple_file(name: &str) -> Facts {
        let mut facts = Facts::default();
        declare(&mut facts, name.to_owned(), false);
        facts
    }

    /// Record a font the file states, named `name`, embedding no program and of the given shape.
    fn declare(facts: &mut Facts, name: String, composite: bool) {
        facts.declared.insert(
            name.clone(),
            Stated {
                name,
                family: None,
                program: Some(false),
                bold: false,
                italic: false,
                composite,
                standard: (!composite).then_some(Asked::Face(StandardFont::Helvetica)),
                to_unicode: Some(true),
            },
        );
    }

    #[test]
    fn a_survey_answers_a_simple_fonts_question_with_the_face_the_page_draws_with() {
        // A simple font the file names and the set holds is drawn in the set's face, so the glyph a
        // survey judges must be that face's: a survey that answered with the renderer's own resolver
        // would judge its bundled standard face instead, and name characters the picture drew.
        let bytes = Builder::new("Fixture Face")
            .glyph(1, 250, &[])
            .map(' ', 1)
            .glyph(2, 500, &SQUARE_OUTLINE)
            .map('A', 2)
            .build();
        let survey = |facts: Facts| {
            survey_resolver(
                Arc::new(Faces::of(vec![bytes.clone()])),
                Arc::new(facts),
                Arc::new(Mutex::new(Answers::default())),
            )
        };
        let answered =
            survey(simple_file("Fixture Face"))(&FontQuery::Standard(StandardFont::Helvetica))
                .expect("the set answers");
        assert!(
            answered.0.as_ref().as_ref() == bytes.as_slice(),
            "the survey draws a simple font in the face the page draws it in"
        );
        // A composite font's question is the renderer's, not the set's: what its codes stand for is
        // the file's own map, and no face the set holds may decide it.
        let query = FontQuery::Fallback(FallbackFontQuery {
            post_script_name: Some("Fixture 0".to_owned()),
            ..FallbackFontQuery::default()
        });
        let answered = survey(composites(1))(&query).expect("the renderer answers");
        assert!(
            answered.0.as_ref().as_ref() != bytes.as_slice(),
            "a composite font's question is not answered by the set"
        );
    }

    #[test]
    fn a_survey_resolves_a_font_the_file_says_nothing_about_through_the_set() {
        // A font the file's own dictionaries say nothing about is drawn in the set's face for the name
        // the query carries, so the survey must judge that face's glyph: answered by the renderer's
        // own resolver instead, the survey would name characters the picture drew.
        let bytes = Builder::new("Fixture Face")
            .glyph(1, 250, &[])
            .map(' ', 1)
            .glyph(2, 500, &SQUARE_OUTLINE)
            .map('A', 2)
            .build();
        let survey = survey_resolver(
            Arc::new(Faces::of(vec![bytes.clone()])),
            Arc::new(Facts::default()),
            Arc::new(Mutex::new(Answers::default())),
        );
        let query = FontQuery::Fallback(FallbackFontQuery {
            font_family: Some("Fixture Face".to_owned()),
            ..FallbackFontQuery::default()
        });
        let answered = survey(&query).expect("the set answers");
        assert!(
            answered.0.as_ref().as_ref() == bytes.as_slice(),
            "a font the file says nothing about is judged in the face the page draws it in"
        );
    }

    #[test]
    fn a_font_whose_descriptor_was_not_read_answers_any_standard_question() {
        // The plan for a font whose dictionary is out of reach records that it will be asked about as
        // one of the fourteen, not which: the renderer's classification is not known there, so any
        // standard question may be that font's — and a record naming one face would leave the others
        // unattributed.
        let mut stated = simple("Gone");
        stated.standard = Some(Asked::Any);
        let mut facts = super::Facts::default();
        facts.declared.insert("Gone".to_owned(), stated);
        for standard in [
            StandardFont::TimesRoman,
            StandardFont::Courier,
            StandardFont::Helvetica,
        ] {
            assert_eq!(
                facts
                    .unique_simple(standard)
                    .map(|stated| stated.name.as_str()),
                Some("Gone"),
                "the font is the one that asked"
            );
        }
    }

    #[test]
    fn a_token_keeps_the_length_of_the_name_it_replaces() {
        assert_eq!(token(0, 3), "!0!");
        assert_eq!(token(1, 8).len(), 8);
        assert_eq!(token(35, 6), "!z!!!!");
        assert_eq!(token(36, 6), "!1!0!!");
    }

    #[test]
    fn a_rewritten_name_states_no_standard_family() {
        // The proof rather than a sample: a token separates its digits with `!` and pads with it, so no
        // four letters stand together and the shortest family word (`mono`) cannot be spelled at any
        // index — a contiguous base-36 number spells `sans` at 1 320 184, and a token stating a
        // family's word would be drawn as that standard face, which is the rewrite defeated by its
        // own name.
        for index in [0, 1, 35, 36, 1_295, 46_655, 1_320_184, usize::MAX / 2] {
            for length in 2..=12 {
                let token = token(index, length);
                assert!(
                    token
                        .as_bytes()
                        .windows(4)
                        .all(|window| window.contains(&b'!')),
                    "{token} spells a four-letter word"
                );
                assert!(!misread(&token), "{token} is a name the renderer misreads");
            }
            let marker = marker(index);
            assert!(
                !misread(&marker),
                "{marker} is a name the renderer misreads"
            );
        }
    }

    #[test]
    fn a_name_is_replaced_only_where_a_composite_font_states_it() {
        // A simple font stating the same name is another font, and the standard face it is asked
        // about is chosen from that name: rewriting it would change what the answer says drew it.
        let name = "NotoSansCJKsc";
        let mut bytes = b"<< /Subtype /Type0 /BaseFont /NotoSansCJKsc >> \
                          << /Subtype /Type1 /BaseFont /NotoSansCJKsc >> /FontName /NotoSansCJKsc"
            .to_vec();
        let ranges = base_fonts(&body_names(&bytes), &bytes);
        assert_eq!(ranges[name].len(), 2, "two fonts state it");
        let composite: Vec<_> = ranges[name]
            .iter()
            .filter(|(_, composite)| *composite)
            .map(|(range, _)| range.clone())
            .collect();
        assert_eq!(composite.len(), 1, "only one of them is composite");
        assert_eq!(
            replace_each(&mut bytes, &composite, 0),
            vec![token(0, name.len())]
        );
        assert_eq!(
            String::from_utf8_lossy(&bytes),
            format!(
                "<< /Subtype /Type0 /BaseFont /{} >> << /Subtype /Type1 /BaseFont /NotoSansCJKsc >> \
                 /FontName /NotoSansCJKsc",
                token(0, name.len())
            )
        );
    }

    #[test]
    fn a_name_too_short_for_its_token_is_left_as_the_file_states_it() {
        // A token that did not fit would move every offset after it, so nothing is replaced at all —
        // and the caller is told so, because its second path is the one that can still reach the font.
        let mut bytes = b"<< /Subtype /Type0 /BaseFont /Ab >>".to_vec();
        let ranges = base_fonts(&body_names(&bytes), &bytes);
        let composite: Vec<_> = ranges["Ab"]
            .iter()
            .map(|(range, _)| range.clone())
            .collect();
        assert_eq!(
            replace_each(&mut bytes, &composite, 36),
            Vec::<String>::new()
        );
        assert_eq!(
            String::from_utf8_lossy(&bytes),
            "<< /Subtype /Type0 /BaseFont /Ab >>"
        );
    }

    #[test]
    fn a_name_written_with_escapes_is_replaced_by_a_token_of_the_same_length() {
        let mut bytes = b"<< /Subtype /Type0 /BaseFont /DejaVu#20Sans >>".to_vec();
        let ranges = base_fonts(&body_names(&bytes), &bytes);
        let encoded = &ranges["DejaVu Sans"];
        assert_eq!(encoded[0].0.len(), "DejaVu#20Sans".len());
        let installed = replace_each(&mut bytes, &[encoded[0].0.clone()], 0);
        assert_eq!(installed, vec![token(0, "DejaVu#20Sans".len())]);
        assert_eq!(
            String::from_utf8_lossy(&bytes),
            format!(
                "<< /Subtype /Type0 /BaseFont /{} >>",
                token(0, "DejaVu#20Sans".len())
            )
        );
        let installed = token(0, "DejaVu#20Sans".len());
        assert_eq!(
            decode_name(&bytes[b"<< /Subtype /Type0 /BaseFont /".len()..][..installed.len()])
                .as_deref(),
            Ok(&*installed)
        );
    }

    #[test]
    fn only_a_name_the_renderer_would_misread_is_rewritten() {
        // The rewrite exists to defeat the renderer's keyword test, so a name it reads correctly
        // reaches the resolver as the file states it and costs no rewrite.
        assert!(misread("NotoSansCJKsc-Regular"));
        assert!(misread("ArialUnicodeMS"));
        assert!(misread("Helvetica"));
        assert!(misread("SourceHanSans"));
        assert!(!misread("Baskerville"));
        assert!(!misread("Batang"));
    }

    /// A simple font the file states and embeds no program for, asked about as Helvetica.
    fn simple(name: &str) -> Stated {
        Stated {
            name: name.to_owned(),
            family: None,
            bold: false,
            italic: false,
            program: Some(false),
            composite: false,
            standard: Some(Asked::Face(StandardFont::Helvetica)),
            to_unicode: Some(false),
        }
    }

    #[test]
    fn a_font_the_file_states_with_a_subset_tag_is_found_by_its_own_name() {
        // The renderer strips the six-letter tag a file's `/BaseFont` carries before it compares, so a
        // query about `SimSun` is about the font the file states as `/ABCDEF+SimSun`; a reader that did
        // not strip would find nothing, skip the machine's face and print the standard-face sentence
        // for a face the machine drew.
        let mut facts = super::Facts::default();
        facts
            .declared
            .insert("SimSun".to_owned(), simple("ABCDEF+SimSun"));
        assert_eq!(
            facts.stated("SimSun").map(|stated| stated.name.as_str()),
            Some("ABCDEF+SimSun")
        );
        assert!(
            facts.stated("ABCDEF+SimSun").is_some(),
            "the file's own spelling finds it too"
        );
        // And the token a rewrite installed stands for the name the file stated.
        facts
            .tokens
            .insert("!0!".to_owned(), "ABCDEF+SimSun".to_owned());
        assert!(facts.stated("!0!").is_some());
    }

    #[test]
    fn a_face_answered_under_its_subset_tag_is_not_named_a_second_time() {
        // A file states `/ABCDEF+Calibri` and the set draws it in Carlito: the substitution says what
        // drew it, and the standard-face sentence beside it would contradict that.
        let mut answers = super::Answers::default();
        answers
            .substituted
            .insert(("ABCDEF+Calibri".to_owned(), "Carlito".to_owned()));
        assert!(answers.answered("Calibri"));
        let mut answers = super::Answers::default();
        answers.resolved.insert("ABCDEF+Baskerville".to_owned());
        assert!(answers.answered("Baskerville"));
    }

    #[test]
    fn a_page_of_more_limits_than_a_report_names_is_counted() {
        // A file may state more fonts than a report line names: the first `report_names_max` limits
        // are named and the rest is counted in one line with the fonts it left out, so a crafted file
        // cannot grow a picture's limits without bound and a reader can tell which text is missing.
        let max = crate::vocabulary::vocabulary().render.report_names_max;
        let mut answers = super::Answers::default();
        for index in 0..=max {
            answers.map_silent.insert(format!("Silent {index}"));
        }
        let lines = answers.lines(&super::Facts::default());
        assert_eq!(
            lines.len(),
            max + 1,
            "the names a line prints, and the line counting the rest: {lines:?}"
        );
        let last = lines.last().expect("the counting line");
        assert!(
            last.contains("1 more limit"),
            "the rest is counted: {lines:?}"
        );
        assert!(
            last.contains(&format!("Silent {max}")),
            "the font the count left out is named: {lines:?}"
        );
    }

    #[test]
    fn a_font_stating_its_name_before_its_subtype_is_still_a_composite_one() {
        // A dictionary's keys come in any order: a walk that took the last `/Subtype` it met would
        // call this font by the previous dictionary's kind and leave its name unredirected.
        let bytes = b"<< /Type /Font /Subtype /TrueType /BaseFont /Baskerville >> \
                      << /Type /Font /BaseFont /NotoSansCJKsc /Subtype /Type0 >>";
        let fonts = base_fonts(&body_names(bytes), bytes);
        assert!(fonts["NotoSansCJKsc"][0].1, "the composite font");
        assert!(!fonts["Baskerville"][0].1, "the simple one before it");
    }

    #[test]
    fn a_real_composite_font_states_its_name_twice_and_is_still_redirected() {
        // A `Type0` font states its name on its own dictionary and again on the descendant that states
        // no `/Type0`. Requiring both to be composite would leave the name unredirected, and the page
        // would be drawn in the standard face the name resembles with nothing said.
        let bytes = b"<< /Type /Font /Subtype /Type0 /BaseFont /NotoSansCJKsc /DescendantFonts \
                      [7 0 R] >> << /Type /Font /Subtype /CIDFontType2 /BaseFont /NotoSansCJKsc >>";
        let plan = super::body_plan(&body_names(bytes), bytes);
        assert!(plan.rewrite.contains("NotoSansCJKsc"));
    }

    #[test]
    fn a_standard_question_two_fonts_could_have_asked_is_left_to_the_renderer() {
        // Two simple fonts the renderer asks about as one standard face cannot be told apart by a
        // question that carries no name: answering either name would be a face the document never
        // drew in, so the question is answered the way the renderer would have answered it alone.
        let stated = simple;
        let mut two = super::Facts::default();
        for name in ["Baskerville", "Futura"] {
            two.declared.insert(name.to_owned(), stated(name));
        }
        assert!(two.unique_simple(super::StandardFont::Helvetica).is_none());
        let mut one = super::Facts::default();
        one.declared
            .insert("Baskerville".to_owned(), stated("Baskerville"));
        assert_eq!(
            one.unique_simple(super::StandardFont::Helvetica)
                .map(|stated| stated.name.as_str()),
            Some("Baskerville")
        );
    }

    #[test]
    fn a_simple_and_a_composite_font_stating_one_name_keep_the_simple_ones_question() {
        // A file may state one name for a `Type0` font and a simple one. Only the simple font asks a
        // standard question, so merging the two must keep it: dropped, the question is unattributed
        // and the machine's face for the file's own name is never used.
        let simple = simple("SimSun");
        // What [`stated`] records for a composite font: no standard question, because the renderer
        // asks one only about a simple font.
        let composite = Stated {
            composite: true,
            standard: None,
            ..simple.clone()
        };
        let mut facts = super::Facts::default();
        facts
            .declared
            .insert("SimSun".to_owned(), simple.merge(composite));
        assert!(facts.unique_simple(StandardFont::Helvetica).is_some());
    }

    #[test]
    fn a_name_drawn_as_text_is_not_a_font_the_file_states() {
        // A content stream may display the bytes of a name; rewriting those would change what the
        // page draws, which is worse than drawing it in the wrong face.
        let bytes =
            b"BT (/BaseFont /NotoSansCJKsc) Tj ET <2F42617365466F6E742F> Tj % /BaseFont /Gone\n \
                      << /Type /Font /Subtype /Type0 /BaseFont /Batang >>";
        let found = base_fonts(&body_names(bytes), bytes);
        assert_eq!(found.keys().collect::<Vec<_>>(), ["Batang"]);
    }

    #[test]
    fn a_stream_whose_data_spells_endstream_is_skipped_whole() {
        // Binary data may spell the keyword that closes a stream. A walk that ends the stream at the
        // first one reads the rest of the data as syntax, and a `/BaseFont` a page draws there would
        // be rewritten: the length the dictionary states is what says where the data ends.
        let content: &[u8] = b"\x00\x01endstream\x02 /BaseFont /Gone";
        let mut bytes = format!("<< /Length {} >>\nstream\n", content.len()).into_bytes();
        bytes.extend_from_slice(content);
        bytes.extend_from_slice(
            b"\nendstream\n<< /Type /Font /Subtype /Type0 /BaseFont /NotoSansCJKsc >>",
        );
        let found = base_fonts(&body_names(&bytes), &bytes);
        assert_eq!(found.keys().collect::<Vec<_>>(), ["NotoSansCJKsc"]);
    }

    #[test]
    fn a_stream_whose_length_is_stated_elsewhere_ends_at_its_own_endstream() {
        // `/Length 12 0 R` states the data's length in another object, which this walk does not
        // resolve: the data then ends at the first `endstream` after it, and a `/BaseFont` the data
        // spells is never read as syntax.
        let bytes = b"<< /Length 12 0 R >>\nstream\n\x00/BaseFont /Gone\nendstream\n\
                      << /Type /Font /Subtype /Type0 /BaseFont /NotoSansCJKsc >>";
        let found = base_fonts(&body_names(bytes), bytes);
        assert_eq!(found.keys().collect::<Vec<_>>(), ["NotoSansCJKsc"]);
    }

    #[test]
    fn a_font_the_body_states_is_told_from_a_composite_one_without_an_index() {
        let bytes = b"<< /Type /Font /Subtype /Type0 /BaseFont /NotoSansCJKsc >> \
                      << /Type /Font /Subtype /TrueType /BaseFont /Baskerville >>";
        let fonts = base_fonts(&body_names(bytes), bytes);
        assert!(fonts["NotoSansCJKsc"][0].1);
        assert!(!fonts["Baskerville"][0].1);
    }

    /// A font descriptor stating `flags` and nothing else.
    fn descriptor(flags: i64) -> lopdf::Dictionary {
        lopdf::Dictionary::from_iter([("Flags", lopdf::Object::Integer(flags))])
    }

    #[test]
    fn a_simple_fonts_standard_face_is_the_renderers_own_choice() {
        // The renderer chooses by the name's own word before it looks at the flags, and its fallback
        // never states a fixed pitch. Restating it wrongly leaves the question untraced and the page
        // drawn in the format's standard face instead of the machine's.
        // The face is hayro's own type and states no equality of its own.
        let is = |name: &str, descriptor: Option<&lopdf::Dictionary>, expected| {
            let chosen = standard_for(descriptor, name);
            assert!(
                same_standard(chosen, expected),
                "{name} is asked about as {chosen:?}, not {expected:?}"
            );
        };
        is("TimesNewRoman", None, StandardFont::TimesRoman);
        is("CourierNew", None, StandardFont::Courier);
        is("Arial-Bold", None, StandardFont::HelveticaBold);
        // A name stating `Oblique` with no italic angle is not italic to the renderer's fallback,
        // which reads only `Italic` there: tracing it as one would never find the font.
        is("Foo-Oblique", None, StandardFont::Helvetica);
        // The flags decide only where the name states no family, and a fixed pitch is not among the
        // facts the renderer's own query carries: a monospaced font with no family word is a Helvetica.
        let fixed = descriptor(1);
        is("Menlo", Some(&fixed), StandardFont::Helvetica);
        let serif = descriptor(1 << 1);
        is("Charter", Some(&serif), StandardFont::TimesRoman);
        // Serif and italic together: the italic flag alone leaves the family a Helvetica.
        let serif_italic = descriptor((1 << 1) | 0b0100_0000);
        is("Charter", Some(&serif_italic), StandardFont::TimesItalic);
        // A subset tag is the file's own bookkeeping, and the renderer strips it before comparing.
        is("ABCDEF+Helvetica-Bold", None, StandardFont::HelveticaBold);
        assert!(misread("ABCDEF+Helvetica"));
        assert!(!misread("ABCDEF+Baskerville"));
    }

    #[test]
    fn a_collection_the_renderer_maps_codes_through_is_not_named_unmappable() {
        // `AdobeGB1` and its three siblings name a UCS-2 map the renderer loads, so a code becomes a
        // character and any face that draws the character draws the text. Identity and a custom
        // registry name no such map: a code is then a glyph id of one face and nothing else.
        let stated = Stated {
            name: "SimSun".to_owned(),
            family: None,
            bold: false,
            italic: false,
            program: Some(false),
            composite: true,
            standard: None,
            to_unicode: Some(false),
        };
        let notes = |family: CidFamily| {
            let answers = Mutex::new(Answers::default());
            let collection = CharacterCollection {
                family,
                supplement: 0,
            };
            note_unmappable(
                super::super::set::Faces::carried(),
                &answers,
                None,
                Some(&stated),
                Some(&collection),
            );
            let answers = answers.into_inner().expect("the mutex is not poisoned");
            answers.unmappable.len()
        };
        assert_eq!(
            notes(CidFamily::AdobeGB1),
            0,
            "a collection names its characters"
        );
        assert_eq!(notes(CidFamily::AdobeIdentity), 1, "Identity names none");
    }
}
