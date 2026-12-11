//! What a package's names mean: the namespace a name belongs to, and the one spelling the engine
//! recognises it by.
//!
//! An OOXML part is XML, so an element or attribute is named by a namespace URI and a local name,
//! and the prefix in front of the local name is only a shorthand the part binds in scope. The same
//! document can be written with any prefixes — and the strict variant spells the same vocabulary
//! under other URIs — so a reader that matches the prefix it happens to see reads a legal package
//! as one holding nothing. This module resolves each name through the part's own declarations and
//! answers the vocabulary's conventional spelling of it ([`Namespaces`](crate::vocabulary::Namespaces)):
//! the readers and the editors then match the conventional name, and the prefix never decides.
//!
//! Two rules keep the answer honest. A name is recognised by its namespace *and* its local name,
//! never by the local name alone: two namespaces can carry the same local name (`c:chart` and
//! `cx:chart`), and merging them would trade one wrong reading for another. And a name in a
//! namespace the vocabulary does not state is content the engine does not recognise: the writing
//! half carries it exactly as the part spells it, and a tree reader names it in Clark notation —
//! `{uri}local` when the part binds a namespace for it, `{}` and the spelling the part gives it when
//! it binds none — so it can never be mistaken for a name the engine does know; it is named where it
//! matters, never refused, so a document that reads today keeps reading. An element with no prefix is
//! in the default namespace in scope, and an attribute with no prefix is in no namespace at all,
//! which is what XML states; the default case is the one a prefix-stripping reader is most likely to
//! miss. A part that declares no default at all, or uses a prefix it never binds, states no
//! namespace the engine knows either, so its names are content the engine does not recognise.
//!
//! A walk that keeps these scopes is bounded twice over, and names the bound it reached: the stack
//! grows no deeper than [`max_depth`], and a declaration whose value cannot be decoded leaves the
//! scope unknown, so both answer [`Fault`] rather than stopping silently.

use std::rc::Rc;

use quick_xml::events::BytesStart;

use crate::vocabulary::vocabulary;

/// The XML namespace every part binds implicitly and no declaration may rebind, as the vocabulary
/// states it.
fn xml_namespace() -> &'static str {
    vocabulary().namespaces.uri("xml", 0)
}

/// The deepest an element may nest, as the vocabulary states it: the same bound the document walk
/// and the page view apply, so a part a document controls cannot grow the scope stack without
/// bound.
fn max_depth() -> usize {
    vocabulary().limits.xml_element_depth_max
}

/// The prefixes in scope in one part, with the namespace each means.
///
/// A tree reader opens one frame per element as it starts and closes it as the element ends; a
/// streaming reader does the same around each event. The root's frame is always present, so a part
/// that declares nothing answers the names it spells and nothing else.
pub(crate) struct Scopes {
    /// One frame per open element, holding the prefixes its own tag declares and the default
    /// namespace in scope after them.
    frames: Vec<Frame>,
    /// Every prefix declared anywhere in scope, with the URI each binding states, innermost last: a
    /// lookup is one map read rather than a scan of every declaration of every open element, so a
    /// part that states a great many declarations costs its readers nothing per name.
    declared: std::collections::HashMap<String, Vec<String>>,
    /// How many elements whose [`Self::open`] was refused for nesting past [`max_depth`] are still
    /// open. They pushed no frame, so closing one must not close the element that did.
    refused: usize,
    /// Whether the part nests past [`max_depth`] anywhere. The walk goes on — the scope it holds is
    /// still the right one for the names below — so the content left out is the walking half's to
    /// name.
    too_deep: bool,
}

/// Why a walk could not go on: the two ways a part stops one, either of which a caller must name
/// rather than stop in silence.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum Fault {
    /// The part nests deeper than [`max_depth`].
    TooDeep,
    /// The part's bytes are not readable XML, with the fault the reader found: a namespace
    /// declaration whose value cannot be decoded leaves every name below it unknown.
    Malformed(String),
}

impl Fault {
    /// The reason a part is named as a malformed one with, or `None` when it is not malformed — it
    /// is merely nested past the bound, which each half names with its own.
    pub(crate) fn malformed(&self) -> Option<&str> {
        match self {
            Self::TooDeep => None,
            Self::Malformed(reason) => Some(reason),
        }
    }
}

/// One element's own declarations, and the default namespace in scope inside it.
#[derive(Default)]
struct Frame {
    /// The prefixes the element's tag declares, in the order it states them: closing the element
    /// pops each one's binding from [`Scopes::declared`].
    prefixes: Vec<String>,
    /// The default namespace in scope inside the element, `None` for no namespace.
    default: Option<Rc<str>>,
}

/// Whether the attribute `name` states a namespace declaration — the only attribute whose value is a
/// namespace, so the only one a part's walk must be able to decode.
pub(crate) fn is_declaration(name: &[u8]) -> bool {
    name == b"xmlns" || name.starts_with(b"xmlns:")
}

/// The namespace the declaration whose raw value is `value` states, decoded, or the fault it states
/// in one line. The one place a declaration's value is decoded: a walk that resolves names through
/// it, the check that reads a part for its shape and the rewrite that carries a declaration into its
/// output must read the same bytes the same way, so a part is refused for the declaration it states
/// and not for the reader that happened to read it — and a prefix the walkers resolve is one the
/// rewrite renames.
pub(crate) fn declaration(value: &[u8]) -> Result<String, String> {
    let value = std::str::from_utf8(value).map_err(crate::support::fault_text)?;
    quick_xml::escape::unescape(value)
        .map(std::borrow::Cow::into_owned)
        .map_err(crate::support::fault_text)
}

impl Scopes {
    /// The scopes of a part, with only the document's own (empty) frame open.
    pub(crate) fn new() -> Self {
        Self {
            frames: vec![Frame::default()],
            declared: std::collections::HashMap::new(),
            refused: 0,
            too_deep: false,
        }
    }

    /// The scopes of a part whose root element is `start`: the frame the document's own scope opens
    /// and the declarations the root states, in the one call a reader that needs nothing but the
    /// root's own names makes.
    ///
    /// # Errors
    ///
    /// As [`Self::open`] states them: [`Fault::Malformed`] for a declaration whose value cannot be
    /// decoded, and [`Fault::TooDeep`] past [`max_depth`], which the root's one frame cannot reach.
    pub(crate) fn of(start: &BytesStart<'_>) -> Result<Self, Fault> {
        let mut scopes = Self::new();
        scopes.open(start)?;
        Ok(scopes)
    }

    /// Whether the part nests past [`max_depth`]: it was read down to the bound, and the half walking
    /// it names the content left out.
    pub(crate) fn too_deep(&self) -> bool {
        self.too_deep
    }

    /// Whether an element is still open: a walk that ends with one open read a part cut at an
    /// element boundary, which the reader reports as a document that simply ends.
    pub(crate) fn still_open(&self) -> bool {
        self.frames.len() > 1
    }

    /// Open the element `start` names: its declarations take effect for its own name and attributes
    /// as well as for everything below it.
    ///
    /// # Errors
    ///
    /// [`Fault::TooDeep`] when the part nests past [`max_depth`], which leaves the scope as it
    /// stands rather than growing it: the walk may go on, and [`Self::too_deep`] says what it left
    /// out. [`Fault::Malformed`] when a declaration's value cannot be decoded, which leaves the
    /// scope unknown — a caller that resolves names against it cannot then say what a name means, so
    /// the walk stops and names the part with the fault.
    pub(crate) fn open(&mut self, start: &BytesStart<'_>) -> Result<(), Fault> {
        if self.frames.len() >= max_depth() {
            self.refused += 1;
            self.too_deep = true;
            return Err(Fault::TooDeep);
        }
        let mut prefixes = Vec::new();
        let mut default = self.default_rc();
        let mut fault: Option<String> = None;
        for attribute in start.attributes().with_checks(false).flatten() {
            let key = attribute.key.as_ref();
            if !is_declaration(key) {
                // Only a declaration's value is a namespace: every other attribute is read by the
                // walk itself, which reads a value it cannot decode as empty rather than as a part
                // it cannot name.
                continue;
            }
            let declared = key.strip_prefix(b"xmlns:");
            let value = match declaration(attribute.value.as_ref()) {
                Ok(value) => value,
                Err(reason) => {
                    fault = Some(reason);
                    String::new()
                }
            };
            match declared {
                Some(prefix) => {
                    let prefix = String::from_utf8_lossy(prefix).into_owned();
                    self.declared.entry(prefix.clone()).or_default().push(value);
                    prefixes.push(prefix);
                }
                None => default = (!value.is_empty()).then(|| Rc::from(value.as_str())),
            }
        }
        self.frames.push(Frame { prefixes, default });
        match fault {
            Some(reason) => Err(Fault::Malformed(reason)),
            None => Ok(()),
        }
    }

    /// Note one event against the scopes: open or close the scope it states, and answer whether it
    /// closes the element it names.
    ///
    /// # Errors
    ///
    /// The walk cannot go on: the part nests past [`max_depth`] or a declaration's value cannot be
    /// decoded, as [`Self::open`] states them.
    pub(crate) fn note(&mut self, event: &quick_xml::events::Event<'_>) -> Result<bool, Fault> {
        if let quick_xml::events::Event::Start(start) | quick_xml::events::Event::Empty(start) =
            event
        {
            self.open(start)?;
        }
        Ok(matches!(
            event,
            quick_xml::events::Event::End(_) | quick_xml::events::Event::Empty(_)
        ))
    }

    /// Close the element last opened. An element whose [`Self::open`] was refused pushed no frame,
    /// so closing it leaves the scope as it stands rather than closing the element that did open.
    pub(crate) fn close(&mut self) {
        if self.refused > 0 {
            self.refused -= 1;
        } else if self.frames.len() > 1 {
            let frame = self.frames.pop().expect("a frame to close");
            for prefix in frame.prefixes {
                if let Some(bindings) = self.declared.get_mut(&prefix) {
                    bindings.pop();
                    if bindings.is_empty() {
                        self.declared.remove(&prefix);
                    }
                }
            }
        }
    }

    /// The namespace URI `prefix` means in scope, or `None` when the part does not declare it.
    fn uri(&self, prefix: &str) -> Option<&str> {
        if prefix == "xml" {
            return Some(xml_namespace());
        }
        self.declared
            .get(prefix)
            .and_then(|bindings| bindings.last())
            .map(String::as_str)
    }

    /// The default namespace in scope, or `None` when the part states none.
    fn default(&self) -> Option<&str> {
        self.frames
            .last()
            .and_then(|frame| frame.default.as_deref())
    }

    /// The default namespace in scope, shared rather than copied: opening an element costs no
    /// allocation until the element itself declares one.
    fn default_rc(&self) -> Option<Rc<str>> {
        self.frames.last().and_then(|frame| frame.default.clone())
    }

    /// The namespace URI the element `name` is in, from its prefix or the default declaration in
    /// scope, or `None` when it states none.
    fn declared_namespace(&self, name: &[u8]) -> Option<&str> {
        let (prefix, _) = split(name);
        match prefix {
            Some(prefix) => self.uri(&String::from_utf8_lossy(prefix)),
            None => self.default(),
        }
    }

    /// The engine's name for the namespace the element `name` is in, or `None` when it states none
    /// or the engine does not recognise it. A walk reads a name only in the namespace it reads that
    /// name in, so the name is what a walk matches — not the prefix, which several namespaces the
    /// engine spells with the default declaration share.
    pub(crate) fn namespace(&self, name: &[u8]) -> Option<&'static str> {
        name_of(self.declared_namespace(name)?)
    }

    /// Whether any prefix in scope means the namespace `namespace`, the default declaration
    /// included: what a scan for a name in that namespace asks before it walks the bytes.
    pub(crate) fn binds(&self, namespace: &str) -> bool {
        self.default().and_then(name_of) == Some(namespace)
            || self
                .declared
                .values()
                .filter_map(|bindings| bindings.last())
                .any(|uri| name_of(uri) == Some(namespace))
    }

    /// An element's conventional name, or `None` when its namespace is one the vocabulary does not
    /// state.
    fn known_element(&self, name: &[u8]) -> Option<String> {
        let (_, local) = split(name);
        canonical(
            self.declared_namespace(name)?,
            &String::from_utf8_lossy(local),
        )
    }

    /// An attribute's conventional name, or `None` when it is in no namespace or one the vocabulary
    /// does not state. An attribute with no prefix is in no namespace, whatever the default states.
    fn known_attribute(&self, name: &[u8]) -> Option<String> {
        let (prefix, local) = split(name);
        let prefix = prefix?;
        canonical(
            self.uri(&String::from_utf8_lossy(prefix))?,
            &String::from_utf8_lossy(local),
        )
    }

    /// An element's name as a tree reader stores it: the conventional spelling when its namespace is
    /// one the vocabulary states, and [`Self::foreign`] otherwise.
    pub(crate) fn element(&self, name: &[u8]) -> String {
        self.known_element(name)
            .unwrap_or_else(|| Self::foreign(name, self.declared_namespace(name)))
    }

    /// An attribute's name as a tree reader stores it, by the same rule as [`Self::element`] — except
    /// for the one XML itself makes: an attribute written without a prefix is in no namespace
    /// whatever the default declaration states, and its local name is the only name it has.
    pub(crate) fn attribute(&self, name: &[u8]) -> String {
        if let Some(known) = self.known_attribute(name) {
            return known;
        }
        if split(name).0.is_none() {
            return String::from_utf8_lossy(name).into_owned();
        }
        Self::foreign(name, self.attribute_namespace(name))
    }

    /// Whether the attribute `name` the part spells is the conventional name `wanted`: the same
    /// local name in the namespace `wanted`'s prefix means. A `wanted` with no prefix names an
    /// attribute in no namespace, which is what XML gives an attribute written without one —
    /// whatever the default declaration in scope says.
    pub(crate) fn attribute_is(&self, name: &[u8], wanted: &str) -> bool {
        let (wanted_prefix, wanted_local) = match wanted.split_once(':') {
            Some((prefix, local)) => (Some(prefix), local.as_bytes()),
            None => (None, wanted.as_bytes()),
        };
        let (prefix, local) = split(name);
        if local != wanted_local {
            return false;
        }
        match (prefix, wanted_prefix) {
            (None, None) => true,
            (Some(prefix), Some(wanted)) => {
                self.uri(&String::from_utf8_lossy(prefix)).and_then(name_of) == Some(wanted)
            }
            _ => false,
        }
    }

    /// Whether the element `name` the part spells is in the namespace the engine calls `namespace`
    /// and carries the local name `local`. An element with no prefix is in the default namespace in
    /// scope, so a part that spells the vocabulary with the default declaration answers the same as
    /// one that spells it with the conventional prefix.
    pub(crate) fn element_is(&self, name: &[u8], namespace: &str, local: &str) -> bool {
        let (_, held) = split(name);
        held == local.as_bytes() && self.namespace(name) == Some(namespace)
    }

    /// A QName list — the space-separated prefixes `mc:Ignorable` names — with each prefix the
    /// vocabulary states replaced by the conventional spelling of the namespace it means in scope. A
    /// prefix the part never binds, one whose namespace the engine does not know, and one whose
    /// namespace has no conventional prefix (it is written with the default declaration) are carried
    /// as written: a QName list names prefixes, so dropping one would change what the list means.
    fn conventional_prefixes(&self, value: &str) -> String {
        let mut out = String::with_capacity(value.len());
        for (index, prefix) in value.split(' ').enumerate() {
            if index > 0 {
                out.push(' ');
            }
            match self.uri(prefix).and_then(namespace_of) {
                Some(namespace) if !namespace.prefix.is_empty() => out.push_str(&namespace.prefix),
                _ => out.push_str(prefix),
            }
        }
        out
    }

    /// An element's name as the writing half's rewrite carries it: the conventional spelling when the
    /// namespace is recognised, and exactly what the part states otherwise.
    fn carried_element(&self, name: &[u8]) -> String {
        self.known_element(name)
            .unwrap_or_else(|| String::from_utf8_lossy(name).into_owned())
    }

    /// An attribute's name as the writing half's rewrite carries it.
    fn carried_attribute(&self, name: &[u8]) -> String {
        self.known_attribute(name)
            .unwrap_or_else(|| String::from_utf8_lossy(name).into_owned())
    }

    /// The namespace URI an attribute `name` is in: the one its prefix means, or `None` — an
    /// attribute with no prefix is in no namespace, whatever the default declaration states.
    fn attribute_namespace(&self, name: &[u8]) -> Option<&str> {
        let (prefix, _) = split(name);
        self.uri(&String::from_utf8_lossy(prefix?))
    }

    /// A name the vocabulary does not recognise, as a tree reader stores it: `{uri}local` when the
    /// part binds a namespace for it, and `{}` and the spelling the part gives it when it binds none
    /// — no prefix and no default, or a prefix the part never binds. The empty namespace is stated
    /// rather than left implicit because several namespaces the vocabulary spells with the default
    /// declaration have conventional names that are their local names, so a bare name could be read
    /// as one of them; and the spelling is kept whole so two names the part distinguishes stay
    /// distinguished.
    fn foreign(name: &[u8], namespace: Option<&str>) -> String {
        let Some(uri) = namespace else {
            return format!("{{}}{}", String::from_utf8_lossy(name));
        };
        let (_, local) = split(name);
        format!("{{{uri}}}{}", String::from_utf8_lossy(local))
    }
}

/// The two spellings of an edge: the strict schema spells a leading edge `w:start` and a trailing
/// one `w:end` where the transitional one spells them `w:left` and `w:right`. A reader tries both,
/// in this order, so one vocabulary's part reads as the other's.
pub(crate) const EDGE_START: [&str; 2] = ["w:start", "w:left"];
/// The trailing edge, in the same two spellings as [`EDGE_START`].
pub(crate) const EDGE_END: [&str; 2] = ["w:end", "w:right"];

/// A qualified name as its prefix and its local name.
fn split(name: &[u8]) -> (Option<&[u8]>, &[u8]) {
    match name.iter().position(|byte| *byte == b':') {
        Some(at) => (Some(&name[..at]), &name[at + 1..]),
        None => (None, name),
    }
}

/// The namespace the URI means, as the vocabulary states it, or `None` when the engine does not
/// recognise it.
fn namespace_of(uri: &str) -> Option<&'static crate::vocabulary::Namespace> {
    static BY_URI: std::sync::OnceLock<
        std::collections::BTreeMap<&'static str, &'static crate::vocabulary::Namespace>,
    > = std::sync::OnceLock::new();
    let by_uri = BY_URI.get_or_init(|| {
        vocabulary()
            .namespaces
            .iter()
            .flat_map(|namespace| {
                namespace
                    .uris
                    .iter()
                    .map(move |uri| (uri.as_str(), namespace))
            })
            .collect()
    });
    by_uri.get(uri).copied()
}

/// The engine's name for the namespace `uri` means, or `None` when it does not recognise it.
fn name_of(uri: &str) -> Option<&'static str> {
    namespace_of(uri).map(|namespace| namespace.name.as_str())
}

/// The conventional spelling of `local` in the namespace `uri`, or `None` when the engine does not
/// recognise the namespace.
fn canonical(uri: &str, local: &str) -> Option<String> {
    let namespace = namespace_of(uri)?;
    Some(if namespace.prefix.is_empty() {
        local.to_owned()
    } else {
        format!("{}:{local}", namespace.prefix)
    })
}

/// The namespace URI the part's root element is in, or `None` when its root states none or the part
/// cannot be followed. The writing half asks this to learn which dialect a part is written in: the
/// strict spelling keeps the conventional prefixes and changes the namespace, so the URI is the only
/// thing that tells the two apart.
pub(crate) fn root_uri(part: &str) -> Option<String> {
    let mut reader = quick_xml::Reader::from_reader(part.as_bytes());
    let mut buffer = Vec::new();
    loop {
        match reader.read_event_into(&mut buffer) {
            Ok(quick_xml::events::Event::Start(start) | quick_xml::events::Event::Empty(start)) => {
                let name = start.name();
                // The root's own declarations are all this asks for; a part whose root nests past
                // the bound or states a declaration it cannot decode has no dialect to answer.
                let scopes = Scopes::of(&start).ok()?;
                let (prefix, _) = split(name.as_ref());
                let uri = match prefix {
                    Some(prefix) => scopes.uri(&String::from_utf8_lossy(prefix)),
                    None => scopes.default(),
                };
                return uri.map(str::to_owned);
            }
            Ok(quick_xml::events::Event::Eof) | Err(_) => return None,
            Ok(_) => {}
        }
        buffer.clear();
    }
}

/// Whether `prefix` is one the vocabulary spells a namespace with.
fn is_conventional(prefix: &str) -> bool {
    static PREFIXES: std::sync::OnceLock<std::collections::BTreeSet<&'static str>> =
        std::sync::OnceLock::new();
    let prefixes = PREFIXES.get_or_init(|| {
        vocabulary()
            .namespaces
            .iter()
            .map(|namespace| namespace.prefix.as_str())
            .filter(|prefix| !prefix.is_empty())
            .collect()
    });
    prefixes.contains(prefix)
}

/// What rewriting a part to the conventional spelling answered.
pub(crate) enum Rewrite {
    /// Every recognised name already has the conventional spelling, so the part's own bytes stand
    /// exactly as they are.
    Conventional,
    /// The part with every recognised name in the conventional spelling.
    Rewritten(String),
    /// The part cannot be rewritten without changing what a name means, with the reason a refusal
    /// states: a conventional prefix rebound to a namespace the engine does not know, a default
    /// declaration two namespaces compete for, or a bare element whose name would stand in a default
    /// declaration that is not its own namespace — another namespace, or none at all.
    Unsafe(String),
}

/// `part` with every recognised name rewritten to the vocabulary's conventional spelling.
///
/// The writing half edits a part by finding the tags it names, so a part that binds the same
/// namespaces to other prefixes — or spells them with the default declaration — would be edited
/// blind. Rewriting it once, on the way in, means every editor finds the conventional spelling and
/// writes a part that says the same thing. Only names and namespace declarations are rewritten:
/// text, attribute values and content in a namespace the engine does not recognise are carried as
/// the part states them.
///
/// A part that is already conventional answers [`Rewrite::Conventional`] and is never copied, so
/// its own bytes — spacing, quoting and all — survive. A rewrite that would change what a name
/// means answers [`Rewrite::Unsafe`] with the reason, and the caller refuses the package rather
/// than edit it as if it were the vocabulary it appears to spell. A part this scan cannot follow —
/// markup that is not well-formed XML, or nesting past
/// [`xml_element_depth_max`](crate::vocabulary::Limits::xml_element_depth_max) — answers
/// [`Rewrite::Conventional`] and keeps its bytes: naming a malformed part is the check that reads
/// it, not this rewrite.
pub(crate) fn canonicalise(part: &str) -> Rewrite {
    // Built only once a name really changes: a part that already spells its names conventionally —
    // the common case — is scanned and left as it is, with no copy of it made.
    let mut out: Option<String> = None;
    let mut scopes = Scopes::new();
    // The default declaration the rewritten part states, one entry per open element: a rewrite can
    // turn a prefixed declaration into the default (and back), so what the output states is not
    // always what the input did.
    let mut output_defaults: Vec<Option<String>> = vec![None];
    let mut cursor = 0;
    while let Some(offset) = part[cursor..].find('<') {
        let open = cursor + offset;
        let rest = &part[open..];
        // A comment, a CDATA section, a processing instruction and a declaration are copied as they
        // stand: only an element's tag carries a name this rewrite can change.
        let close = if rest.starts_with("<!--") {
            rest.find("-->").map(|at| open + at + "-->".len())
        } else if rest.starts_with("<![CDATA[") {
            rest.find("]]>").map(|at| open + at + "]]>".len())
        } else if rest.starts_with("<?") {
            rest.find("?>").map(|at| open + at + "?>".len())
        } else if rest.starts_with("<!") {
            rest.find('>').map(|at| open + at + ">".len())
        } else {
            let Some(close) = tag_end(part, open) else {
                // A tag that never closes is not well-formed XML: leave the bytes as they stand.
                return Rewrite::Conventional;
            };
            let (rewritten, this_changed) =
                match rewrite_tag(part, open, close, &mut scopes, &mut output_defaults) {
                    Ok(tag) => tag,
                    // A tag this scan cannot follow is not well-formed XML: the part keeps its bytes,
                    // and the check that reads a part an operation walks names the malformation.
                    Err(TagFault::Unreadable) => return Rewrite::Conventional,
                    Err(TagFault::Unsafe(reason)) => return Rewrite::Unsafe(reason),
                };
            if this_changed {
                match out.as_mut() {
                    Some(out) => out.push_str(&part[cursor..open]),
                    None => out = Some(part[..open].to_owned()),
                }
                out.as_mut().expect("just filled").push_str(&rewritten);
            } else if let Some(out) = out.as_mut() {
                out.push_str(&part[cursor..open]);
                out.push_str(&part[open..close]);
            }
            cursor = close;
            continue;
        };
        let Some(close) = close else {
            // Not a shape this rewrite can follow: leave the part as it is.
            return Rewrite::Conventional;
        };
        if let Some(out) = out.as_mut() {
            out.push_str(&part[cursor..open]);
            out.push_str(&part[open..close]);
        }
        cursor = close;
    }
    out.map_or(Rewrite::Conventional, |mut out| {
        out.push_str(&part[cursor..]);
        Rewrite::Rewritten(out)
    })
}

/// The offset just past the `>` closing the tag that starts at `open`, with the quotes of its
/// attributes respected.
fn tag_end(part: &str, open: usize) -> Option<usize> {
    let mut quote: Option<u8> = None;
    for (offset, byte) in part.as_bytes()[open + 1..].iter().enumerate() {
        match (*byte, quote) {
            (b'"' | b'\'', None) => quote = Some(*byte),
            (found, Some(quoted)) if found == quoted => quote = None,
            (b'>', None) => return Some(open + 1 + offset + 1),
            _ => {}
        }
    }
    None
}

/// Why one tag could not be rewritten.
enum TagFault {
    /// The tag is not well-formed XML this scan can follow: the part keeps its own bytes, and the
    /// check that reads a part an operation walks names the malformation.
    Unreadable,
    /// The rewrite would change what a name means, with the reason a refusal states.
    Unsafe(String),
}

/// One tag rewritten: its element name and ordinary attribute names in the conventional spelling,
/// and its namespace declarations renamed so the names they bind still mean the same. The scope is
/// fed the part's own declarations, so a name is resolved by what the part says, not by the rewrite.
///
/// [`TagFault::Unsafe`] carries the reason a tag cannot be rewritten without changing what a name
/// means: a conventional prefix bound to a namespace the engine does not know, two declarations
/// competing for one spelling, or an element whose bare conventional name would stand in a default
/// declaration that is not its own — another namespace, or none at all.
#[expect(
    clippy::too_many_lines,
    reason = "one tag's names and declarations are rewritten in one pass, and splitting the pass \
              would resolve a name against declarations another half of it read"
)]
fn rewrite_tag(
    part: &str,
    open: usize,
    close: usize,
    scopes: &mut Scopes,
    output_defaults: &mut Vec<Option<String>>,
) -> Result<(String, bool), TagFault> {
    let raw = &part[open..close];
    if let Some(name) = raw.strip_prefix("</") {
        let Some(name) = name.strip_suffix('>') else {
            return Err(TagFault::Unreadable);
        };
        let name = name.trim_end();
        let rewritten = scopes.carried_element(name.as_bytes());
        scopes.close();
        // An end tag with no start of its own is not well-formed XML: the part keeps its bytes,
        // and the check that reads a part an operation walks names the malformation.
        if output_defaults.len() <= 1 {
            return Err(TagFault::Unreadable);
        }
        output_defaults.pop();
        let changed = rewritten != name;
        return Ok((format!("</{rewritten}>"), changed));
    }
    let self_closing = raw.ends_with("/>");
    let inner = &raw[1..raw.len() - 1];
    let inner = if self_closing {
        let Some(inner) = inner.strip_suffix('/') else {
            return Err(TagFault::Unreadable);
        };
        inner.trim_end()
    } else {
        inner
    };
    let Some(tag) = Tag::of(inner) else {
        return Err(TagFault::Unreadable);
    };
    let start = quick_xml::events::BytesStart::from_content(inner, tag.name.len());
    // The default declaration the rewritten output states before this tag, so a bare element with no
    // declaration of its own is checked against what it will really stand in, not against what the
    // input said.
    let inherited_default = output_defaults.last().cloned().flatten();
    if scopes.open(&start).is_err() {
        // A declaration this scan cannot decode leaves the scope unknown, so no name below it can be
        // resolved: the part is not one this rewrite can follow.
        return Err(TagFault::Unreadable);
    }
    // The default declaration this tag will state once its declarations are rewritten — `Some(None)`
    // when it states no namespace at all (`xmlns=""`) — and the declarations it renames: an element
    // rewritten to its bare conventional name stands in that default, so the two must be the same
    // namespace.
    let mut declared_default: Option<Option<String>> = None;
    let mut declarations: Vec<(String, String)> = Vec::new();
    let mut changed = false;
    let mut out = String::with_capacity(raw.len());
    out.push('<');
    let element = scopes.carried_element(tag.name.as_bytes());
    changed |= element != tag.name;
    out.push_str(&element);
    for attribute in &tag.attributes {
        if !is_declaration(attribute.name.as_bytes()) {
            let rewritten = scopes.carried_attribute(attribute.name.as_bytes());
            changed |= rewritten != attribute.name;
            out.push_str(attribute.gap);
            out.push_str(&rewritten);
            // `mc:Ignorable` names prefixes, and a declaration the rewrite renames must be renamed
            // there too: the prefix it names is spelled conventionally in the output, so the old
            // spelling would dangle and name nothing.
            match (rewritten == "mc:Ignorable", attribute.value) {
                (true, Some((value, at))) => {
                    let conventional = scopes.conventional_prefixes(value);
                    changed |= conventional != value;
                    out.push_str(&attribute.tail[..at]);
                    out.push_str(&conventional);
                    out.push_str(&attribute.tail[at + value.len()..]);
                }
                _ => out.push_str(attribute.tail),
            }
            continue;
        }
        let prefix = attribute.name.strip_prefix("xmlns:").unwrap_or("");
        // Decoded by the one decoder every walker reads a declaration through, so a declaration
        // written with a character reference is renamed like one written plainly: the walkers
        // resolve the prefix it binds, and the output must bind it too.
        let uri = match attribute.value {
            Some((value, _)) => declaration(value.as_bytes()).map_err(|_| TagFault::Unreadable)?,
            None => String::new(),
        };
        let uri = uri.as_str();
        let marks = &vocabulary().marks;
        let conventional = namespace_of(uri).map(|namespace| namespace.prefix.as_str());
        let rewritten = match conventional {
            Some(conventional) if !conventional.is_empty() => {
                if declarations
                    .iter()
                    .any(|(taken, stated)| taken == conventional && stated.as_str() != uri)
                {
                    return Err(TagFault::Unsafe(marks.format(
                        "rewrite_prefix_two_namespaces",
                        &[("prefix", conventional)],
                    )));
                }
                if declarations.iter().any(|(taken, _)| taken == conventional) {
                    changed = true;
                    continue;
                }
                declarations.push((conventional.to_owned(), uri.to_owned()));
                format!("xmlns:{conventional}")
            }
            Some(_) => {
                // The conventional spelling is the default declaration. A second declaration of the
                // same namespace — a prefixed one beside the default — is redundant and is dropped;
                // a tag that undeclares the default, or binds it to another namespace, cannot also
                // state this one.
                if let Some(held) = &declared_default {
                    let Some(held) = held else {
                        return Err(TagFault::Unsafe(
                            marks.format("rewrite_default_undeclared", &[]),
                        ));
                    };
                    if held.as_str() != uri {
                        return Err(TagFault::Unsafe(marks.format(
                            "rewrite_default_two_namespaces",
                            &[("first", held.as_str()), ("second", uri)],
                        )));
                    }
                    changed = true;
                    continue;
                }
                declared_default = Some(Some(uri.to_owned()));
                "xmlns".to_owned()
            }
            None => {
                if is_conventional(prefix) {
                    return Err(TagFault::Unsafe(marks.format(
                        "rewrite_prefix_unknown_namespace",
                        &[("prefix", prefix), ("uri", uri)],
                    )));
                }
                if prefix.is_empty() {
                    // An unknown default declaration stays as it stands, and it is the default this
                    // tag states: an element rewritten to a bare name would move into it. A default
                    // the tag undeclares (`xmlns=""`) states no namespace at all, which is `None` and
                    // not an empty URI.
                    match (&declared_default, uri.is_empty()) {
                        (None, true) => declared_default = Some(None),
                        (None, false) => declared_default = Some(Some(uri.to_owned())),
                        // Already undeclared: nothing to do.
                        (Some(None), true) => {}
                        // A tag that both undeclares the default and states one cannot do both.
                        (Some(None), false) | (Some(Some(_)), true) => {
                            return Err(TagFault::Unsafe(
                                marks.format("rewrite_default_undeclared", &[]),
                            ));
                        }
                        // The same default stated twice is redundant; two different ones cannot both
                        // be stated.
                        (Some(Some(held)), false) if held.as_str() == uri => {}
                        (Some(Some(held)), false) => {
                            return Err(TagFault::Unsafe(marks.format(
                                "rewrite_default_two_namespaces",
                                &[("first", held.as_str()), ("second", uri)],
                            )));
                        }
                    }
                }
                attribute.name.to_owned()
            }
        };
        changed |= rewritten != attribute.name;
        out.push_str(attribute.gap);
        out.push_str(&rewritten);
        out.push_str(attribute.tail);
    }
    // A bare name stands in the default declaration the rewritten output states inside this element
    // — its own if it states one, the inherited one otherwise, and none at all when the tag
    // undeclares it with `xmlns=""`. That default must be the element's own namespace, whether the
    // vocabulary knows it or not: a bare element under any other default would move into it, and one
    // under no default would lose its own.
    let inner_default = match &declared_default {
        Some(stated) => stated.clone(),
        None => inherited_default,
    };
    let own = scopes.declared_namespace(tag.name.as_bytes());
    if !element.contains(':') && inner_default.as_deref() != own {
        let marks = &vocabulary().marks;
        let reason = match inner_default.as_deref() {
            Some(uri) => marks.format(
                "rewrite_element_moves_default",
                &[("element", &element), ("uri", uri)],
            ),
            None => marks.format(
                "rewrite_element_loses_namespace",
                &[("element", &element), ("uri", own.unwrap_or_default())],
            ),
        };
        return Err(TagFault::Unsafe(reason));
    }
    out.push_str(if self_closing { "/>" } else { ">" });
    if self_closing {
        scopes.close();
    } else {
        output_defaults.push(inner_default);
    }
    Ok((out, changed))
}

/// One tag's element name and attributes, each with the whitespace before it and the text after its
/// name — the `=`, the quotes and the value — so a rewrite changes a name and nothing else.
struct Tag<'a> {
    name: &'a str,
    attributes: Vec<Attribute<'a>>,
}

struct Attribute<'a> {
    /// The whitespace before the attribute.
    gap: &'a str,
    name: &'a str,
    /// Everything after the name through the end of its value.
    tail: &'a str,
    /// The value between its quotes and where it starts in `tail`: a namespace declaration's URI, or
    /// the prefix list `mc:Ignorable` carries.
    value: Option<(&'a str, usize)>,
}

impl<'a> Tag<'a> {
    fn of(inner: &'a str) -> Option<Self> {
        let bytes = inner.as_bytes();
        let name_end = inner
            .find(|character: char| character.is_ascii_whitespace())
            .unwrap_or(inner.len());
        let name = &inner[..name_end];
        if name.is_empty() {
            return None;
        }
        let mut attributes = Vec::new();
        let mut at = name_end;
        loop {
            let gap_start = at;
            while at < inner.len() && bytes[at].is_ascii_whitespace() {
                at += 1;
            }
            let gap = &inner[gap_start..at];
            if at == inner.len() {
                break;
            }
            let name_start = at;
            while at < inner.len() && !bytes[at].is_ascii_whitespace() && bytes[at] != b'=' {
                at += 1;
            }
            let attribute = &inner[name_start..at];
            let mut value_end = at;
            let mut value = None;
            let mut probe = at;
            while probe < inner.len() && bytes[probe].is_ascii_whitespace() {
                probe += 1;
            }
            if probe < inner.len() && bytes[probe] == b'=' {
                probe += 1;
                while probe < inner.len() && bytes[probe].is_ascii_whitespace() {
                    probe += 1;
                }
                if probe < inner.len() && (bytes[probe] == b'"' || bytes[probe] == b'\'') {
                    let quote = bytes[probe];
                    let value_start = probe + 1;
                    let found = inner[value_start..]
                        .bytes()
                        .position(|byte| byte == quote)?;
                    // A declaration's URI and an `mc:Ignorable` prefix list are the only values this
                    // rewrite reads; either way the slice is the part's own bytes, not a copy.
                    value = Some((&inner[value_start..value_start + found], value_start - at));
                    value_end = value_start + found + 1;
                } else {
                    // XML requires an attribute value to be quoted: a tag without quotes is not
                    // well-formed, and this rewrite must not read it as if it were.
                    return None;
                }
            }
            attributes.push(Attribute {
                gap,
                name: attribute,
                tail: &inner[at..value_end],
                value,
            });
            at = value_end;
        }
        Some(Self { name, attributes })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const WORD: &str = "http://schemas.openxmlformats.org/wordprocessingml/2006/main";
    const REL: &str = "http://schemas.openxmlformats.org/officeDocument/2006/relationships";

    /// The part rewritten, or the reason it cannot be.
    fn rewritten(part: &str) -> String {
        match canonicalise(part) {
            Rewrite::Rewritten(text) => text,
            Rewrite::Conventional => panic!("the part is already conventional"),
            Rewrite::Unsafe(reason) => panic!("the part cannot be rewritten: {reason}"),
        }
    }

    /// The reason a part cannot be rewritten.
    fn unsafe_reason(part: &str) -> String {
        match canonicalise(part) {
            Rewrite::Unsafe(reason) => reason,
            Rewrite::Conventional => panic!("the part is conventional"),
            Rewrite::Rewritten(text) => panic!("the part is rewritten: {text}"),
        }
    }

    #[test]
    fn a_declaration_written_with_a_character_reference_is_rewritten_like_one_written_plainly() {
        // A walker decodes a declaration's value, so it resolves `d:` as the Word namespace and
        // rewrites the names it binds. The rewrite must decode it too: carrying the declaration
        // unchanged while renaming the names would leave `w:` bound to nothing.
        let part = r#"<d:document xmlns:d="http&#58;//schemas.openxmlformats.org/wordprocessingml/2006/main"><d:body/></d:document>"#;
        let rewritten = rewritten(part);
        assert!(
            rewritten.starts_with(r#"<w:document xmlns:w=""#),
            "the declaration is renamed with the names it binds: {rewritten}"
        );
        assert!(
            rewritten.contains("<w:body/>"),
            "the names it binds are renamed: {rewritten}"
        );
    }

    #[test]
    fn a_conventional_part_is_left_as_it_is() {
        let part = format!(
            r#"<w:document xmlns:w="{WORD}" xmlns:r="{REL}"><w:body><w:p w:rsidR="1"><w:r><w:t>a</w:t></w:r></w:p></w:body></w:document>"#
        );
        assert!(matches!(canonicalise(&part), Rewrite::Conventional));
    }

    #[test]
    fn a_qname_list_the_rewrite_renames_a_prefix_in_is_renamed_with_it() {
        // `mc:Ignorable` names prefixes, so a declaration the rewrite respells must be respelled
        // there too: the old prefix would name nothing in the rewritten part.
        let part = format!(
            r#"<q:document xmlns:q="{WORD}" xmlns:s="http://schemas.microsoft.com/office/drawing/2010/main" xmlns:mc="http://schemas.openxmlformats.org/markup-compatibility/2006" mc:Ignorable="s"><q:body/></q:document>"#
        );
        assert_eq!(
            rewritten(&part),
            format!(
                r#"<w:document xmlns:w="{WORD}" xmlns:a14="http://schemas.microsoft.com/office/drawing/2010/main" xmlns:mc="http://schemas.openxmlformats.org/markup-compatibility/2006" mc:Ignorable="a14"><w:body/></w:document>"#
            )
        );
        // A prefix the part never binds names nothing either way, so it is carried as written.
        let unbound = format!(r#"<q:document xmlns:q="{WORD}" mc:Ignorable="zzz"/>"#);
        assert!(
            rewritten(&unbound).contains(r#"mc:Ignorable="zzz""#),
            "an unbound prefix is carried, not guessed at"
        );
        // A namespace the engine spells with the default declaration has no conventional prefix to
        // rename the list's entry to, so the entry is carried as written: an empty one would name no
        // prefix at all and change what the list means.
        let default_spelled = format!(
            r#"<q:document xmlns:q="{WORD}" xmlns:s="http://schemas.openxmlformats.org/spreadsheetml/2006/main" xmlns:mc="http://schemas.openxmlformats.org/markup-compatibility/2006" mc:Ignorable="s"><q:body/></q:document>"#
        );
        assert!(
            rewritten(&default_spelled).contains(r#"mc:Ignorable="s""#),
            "a prefix with no conventional spelling is carried: {}",
            rewritten(&default_spelled)
        );
    }

    #[test]
    fn another_prefix_for_the_same_namespace_is_rewritten() {
        let part = format!(
            r#"<q:document xmlns:q="{WORD}" xmlns:s="{REL}"><q:body><q:p><q:r><q:t>a</q:t></q:r></q:p></q:body></q:document>"#
        );
        assert_eq!(
            rewritten(&part),
            format!(
                r#"<w:document xmlns:w="{WORD}" xmlns:r="{REL}"><w:body><w:p><w:r><w:t>a</w:t></w:r></w:p></w:body></w:document>"#
            )
        );
    }

    #[test]
    fn the_default_namespace_is_rewritten_to_the_conventional_prefix() {
        let part =
            format!(r#"<document xmlns="{WORD}"><body><p><r><t>a</t></r></p></body></document>"#);
        assert_eq!(
            rewritten(&part),
            format!(
                r#"<w:document xmlns:w="{WORD}"><w:body><w:p><w:r><w:t>a</w:t></w:r></w:p></w:body></w:document>"#
            )
        );
    }

    #[test]
    fn an_attribute_is_rewritten_by_its_namespace_and_an_unprefixed_one_is_not() {
        let part = format!(r#"<q:p xmlns:q="{WORD}" xmlns:s="{REL}" s:id="rId1" val="x"/>"#);
        let rewritten = rewritten(&part);
        assert!(rewritten.contains(r#"r:id="rId1""#));
        assert!(rewritten.contains(r#"val="x""#), "no namespace, no rewrite");
    }

    #[test]
    fn a_prefixed_spreadsheet_part_is_rewritten_to_the_default_declaration() {
        const SHEET: &str = "http://schemas.openxmlformats.org/spreadsheetml/2006/main";
        let part = format!(
            r#"<x:worksheet xmlns:x="{SHEET}"><x:sheetData><x:row r="1"><x:c r="A1"><x:v>1</x:v></x:c></x:row></x:sheetData></x:worksheet>"#
        );
        assert_eq!(
            rewritten(&part),
            format!(
                r#"<worksheet xmlns="{SHEET}"><sheetData><row r="1"><c r="A1"><v>1</v></c></row></sheetData></worksheet>"#
            )
        );
    }

    #[test]
    fn a_comment_and_a_cdata_section_are_copied_verbatim() {
        let part =
            format!(r#"<q:p xmlns:q="{WORD}"><!-- <q:x/> --><q:t><![CDATA[<q:y/>]]></q:t></q:p>"#);
        let rewritten = rewritten(&part);
        assert!(rewritten.contains("<!-- <q:x/> -->"));
        assert!(rewritten.contains("<![CDATA[<q:y/>]]>"));
    }

    #[test]
    fn a_part_that_needs_no_rewrite_keeps_its_bytes() {
        // The rewrite reproduces a tag from its pieces; a part that needs no name changed must not
        // be handed back at all, so its own spacing survives.
        let part = format!("<w:p  xmlns:w=\"{WORD}\"\n   w:val=\"x\" >\n  <w:r/>\n</w:p >");
        assert!(matches!(canonicalise(&part), Rewrite::Conventional));
    }

    #[test]
    fn an_unquoted_declaration_is_not_a_rewrite_this_scan_can_follow() {
        // XML requires an attribute value to be quoted, so this tag is not well-formed: reading it
        // as a declaration would bind a prefix the part never really stated. The part keeps its
        // bytes, and the check that reads a walked part names the malformation.
        assert!(matches!(
            canonicalise(&format!(r"<p xmlns={WORD}/>")),
            Rewrite::Conventional
        ));
    }

    #[test]
    fn a_foreign_namespace_is_carried_as_the_part_spells_it() {
        let part = format!(r#"<q:p xmlns:q="{WORD}" xmlns:z="urn:other"><z:x z:a="1"/></q:p>"#);
        let rewritten = rewritten(&part);
        assert!(
            rewritten.contains("<z:x z:a=\"1\"/>"),
            "the foreign name is untouched"
        );
        assert!(rewritten.starts_with("<w:p "));
    }

    #[test]
    fn a_conventional_prefix_bound_to_another_namespace_is_refused_with_the_reason() {
        let part = format!(r#"<w:p xmlns:w="urn:other" xmlns:q="{WORD}"><q:r/></w:p>"#);
        let reason = unsafe_reason(&part);
        assert!(
            reason.contains('w') && reason.contains("urn:other"),
            "the reason names the prefix and the namespace: {reason}"
        );
    }

    #[test]
    fn a_default_declaration_two_namespaces_compete_for_is_refused() {
        const SHEET: &str = "http://schemas.openxmlformats.org/spreadsheetml/2006/main";
        let part = format!(r#"<x:worksheet xmlns:x="{SHEET}" xmlns="urn:other"/>"#);
        let reason = unsafe_reason(&part);
        assert!(
            reason.contains("urn:other") && reason.contains(SHEET),
            "the reason names both namespaces: {reason}"
        );
    }

    #[test]
    fn a_namespace_bound_twice_is_rewritten_once() {
        // The same namespace as the default and under a prefix: the default already states it, so
        // the redundant prefixed declaration is dropped and the names go bare.
        const SHEET: &str = "http://schemas.openxmlformats.org/spreadsheetml/2006/main";
        let part = format!(
            r#"<worksheet xmlns="{SHEET}" xmlns:x="{SHEET}"><x:sheetData><x:row r="1"><x:c r="A1"><x:v>1</x:v></x:c></x:row></x:sheetData></worksheet>"#
        );
        assert_eq!(
            rewritten(&part),
            format!(
                r#"<worksheet xmlns="{SHEET}"><sheetData><row r="1"><c r="A1"><v>1</v></c></row></sheetData></worksheet>"#
            )
        );
    }

    #[test]
    fn a_bare_element_that_would_move_into_a_foreign_default_is_refused() {
        // The element is the spreadsheet vocabulary's, by the prefix its ancestor binds, but its own
        // tag declares a default the engine does not know: rewriting it bare would move it there.
        const SHEET: &str = "http://schemas.openxmlformats.org/spreadsheetml/2006/main";
        let part =
            format!(r#"<r:root xmlns:r="{SHEET}"><r:worksheet xmlns="urn:other"/></r:root>"#);
        let reason = unsafe_reason(&part);
        assert!(
            reason.contains("urn:other"),
            "the reason names the namespace the element would move into: {reason}"
        );
    }

    #[test]
    fn a_tag_that_rewrites_its_prefixed_declaration_to_the_default_does_not_move_its_element() {
        // `g` is in the foreign default, and its own tag binds the spreadsheet namespace to a prefix:
        // rewriting that prefix to the default would move `g` into the spreadsheet namespace, so the
        // part cannot be rewritten safely.
        const SHEET: &str = "http://schemas.openxmlformats.org/spreadsheetml/2006/main";
        let part = format!(
            r#"<foreign xmlns="urn:other"><g xmlns:x="{SHEET}"><x:row><x:v>1</x:v></x:row></g></foreign>"#
        );
        let reason = unsafe_reason(&part);
        assert!(
            reason.contains(SHEET),
            "the reason names the default the element would move into: {reason}"
        );
    }

    #[test]
    fn a_default_the_part_undeclares_is_no_namespace_and_not_a_reason_to_refuse() {
        // `xmlns=""` undeclares the default: the elements below it stand in no namespace, which is
        // what the part states, so the rewrite carries them and never reads the empty URI as one.
        let part = format!(r#"<w:data xmlns:w="{WORD}" xmlns=""><row/></w:data>"#);
        assert!(
            !matches!(canonicalise(&part), Rewrite::Unsafe(_)),
            "an undeclared default is legal XML, not a name that moves"
        );
    }

    #[test]
    fn an_undeclaration_beside_a_conventional_default_is_refused_with_the_reason() {
        // The tag undeclares the default and binds the spreadsheet namespace to a prefix whose
        // conventional spelling is the default: the rewritten output cannot state both, so the part
        // is refused as one tag that declares and undeclares the default.
        const SHEET: &str = "http://schemas.openxmlformats.org/spreadsheetml/2006/main";
        let expected = vocabulary().marks.format("rewrite_default_undeclared", &[]);
        for part in [
            format!(r#"<z:root xmlns:z="urn:other" xmlns:x="{SHEET}" xmlns=""/>"#),
            format!(r#"<z:root xmlns:z="urn:other" xmlns="" xmlns:x="{SHEET}"/>"#),
        ] {
            assert_eq!(unsafe_reason(&part), expected);
        }
    }

    #[test]
    fn an_end_tag_with_no_start_keeps_the_part_as_it_stands() {
        // A stray `</x>` is not well-formed XML: the rewrite cannot follow it, so the part keeps its
        // own bytes and the check that reads a walked part names the malformation. It must not pop
        // the document's own frame and answer a later element with a reason about a default that is
        // not there.
        const SHEET: &str = "http://schemas.openxmlformats.org/spreadsheetml/2006/main";
        let part = format!(r#"<x:worksheet xmlns:x="{SHEET}"></x><x:sheetData/></x:worksheet>"#);
        assert!(matches!(canonicalise(&part), Rewrite::Conventional));
    }

    #[test]
    fn only_a_declaration_whose_value_cannot_be_decoded_is_a_fault() {
        // Every other attribute is read by the walk itself, which reads a value it cannot decode as
        // empty: naming the part malformed for one would refuse a document the reading still shows.
        let value = quick_xml::events::BytesStart::from_content(r#"w:p w:val="&undefined;""#, 3);
        assert_eq!(Scopes::new().open(&value), Ok(()));
        let declaration =
            quick_xml::events::BytesStart::from_content(r#"w:p xmlns:x="&undefined;""#, 3);
        assert!(matches!(
            Scopes::new().open(&declaration),
            Err(Fault::Malformed(_))
        ));
    }

    #[test]
    fn a_prefix_rebound_on_an_inner_element_is_restored_when_it_closes() {
        // The map holds every binding of a prefix, innermost last: a declaration on an inner element
        // shadows the outer one for the names below it, and the outer one is what a name after that
        // element resolves to again.
        let part = format!(r#"<w:p xmlns:w="{WORD}"><w:r xmlns:w="urn:other"/><w:r/></w:p>"#);
        let mut reader = quick_xml::Reader::from_reader(part.as_bytes());
        let mut buffer = Vec::new();
        let mut scopes = Scopes::new();
        let mut seen: Vec<String> = Vec::new();
        loop {
            let event = reader.read_event_into(&mut buffer).expect("readable XML");
            let closes = scopes.note(&event).expect("a part within the bound");
            if matches!(
                event,
                quick_xml::events::Event::Start(_) | quick_xml::events::Event::Empty(_)
            ) {
                seen.push(scopes.uri("w").unwrap_or_default().to_owned());
            }
            if closes {
                scopes.close();
            }
            if matches!(event, quick_xml::events::Event::Eof) {
                break;
            }
            buffer.clear();
        }
        assert_eq!(
            seen,
            [WORD.to_owned(), "urn:other".to_owned(), WORD.to_owned()]
        );
    }

    #[test]
    fn closing_an_element_whose_open_was_refused_leaves_the_open_one_in_scope() {
        // Past the bound the scope stops growing, so the element whose open was refused has no frame
        // of its own; closing it must not close the element that does, or every name after the
        // subtree is resolved against the wrong scope.
        let mut scopes = Scopes::new();
        let element = quick_xml::events::BytesStart::from_content("w:p", 3);
        while scopes.open(&element).is_ok() {}
        assert_eq!(scopes.frames.len(), max_depth());
        scopes.close();
        assert_eq!(
            scopes.frames.len(),
            max_depth(),
            "the refused element had no frame to close"
        );
        while scopes.frames.len() > 1 {
            scopes.close();
        }
    }
}
