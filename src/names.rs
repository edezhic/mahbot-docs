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
//! A walk that keeps these scopes is bounded twice over, and names the bound it reached: no element
//! nests deeper than [`max_depth`], and a declaration whose value cannot be unescaped leaves the
//! scope unknown, so both answer [`Fault`] rather than stopping silently.

use std::borrow::Cow;
use std::rc::Rc;

use quick_xml::errors::{IllFormedError, SyntaxError};
use quick_xml::events::BytesStart;
use quick_xml::events::attributes::AttrError;

use crate::support::{fault_text, reader_position, xml_well_formed};
use crate::vocabulary::vocabulary;

/// The XML namespace every part binds implicitly and no declaration may rebind, as the vocabulary
/// states it.
fn xml_namespace() -> &'static str {
    vocabulary().namespaces.uri("xml", 0)
}

/// The Markup Compatibility namespace, as the vocabulary states it.
fn mc_namespace() -> &'static str {
    vocabulary().namespaces.uri("mc", 0)
}

/// What an attribute value whose tokens name namespace prefixes is a list of.
#[derive(Clone, Copy)]
enum ValueShape {
    /// Prefixes, as `mc:Ignorable` and `mc:MustUnderstand` state them.
    Prefixes,
    /// Qualified names, as `mc:ProcessContent`, the preserve lists and `xsi:type` state them.
    QNames,
}

/// The deepest an element may nest, as the vocabulary states it: the same bound the document walk
/// and the page view apply, so a part a document controls cannot nest elements without bound.
fn max_depth() -> usize {
    vocabulary().limits.xml_element_depth_max
}

/// The prefixes in scope in one part, with the namespace each means.
///
/// A walk advances one frame per element with [`Self::advance`]. The root's frame is always
/// present, so a part that declares nothing answers the names it spells and nothing else.
#[derive(Clone)]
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
    /// The frame the previous event left to close, so an end or empty element's own declarations
    /// stay in scope for its name and close before the next event.
    pending: Pending,
    /// Whether the previous event was a start element whose open was refused for depth, so a
    /// subtree consumed whole gives its refusal back rather than closing the enclosing frame.
    refused_start: bool,
    /// Whether the part nests past [`max_depth`] anywhere. The walk goes on — the scope it holds is
    /// still the right one for the names below — so the content left out is the walking half's to
    /// name.
    too_deep: bool,
    /// Counts scope changes, so a caller caching derived bindings rebuilds only when the
    /// declarations in scope change.
    version: u64,
}

/// What the previous event left for the next one to close.
#[derive(Clone, Copy, Default, PartialEq, Eq)]
enum Pending {
    /// Nothing.
    #[default]
    None,
    /// A frame this walk opened for an empty element or is ending.
    Frame,
    /// A refused element whose counter must be given back.
    Refused,
}

/// Why a walk could not go on: the two ways a part stops one, either of which a caller must name
/// rather than stop in silence.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum Fault {
    /// The part nests deeper than [`max_depth`].
    TooDeep,
    /// The part's bytes are not readable XML, with the fault the reader found: a namespace
    /// declaration whose value cannot be unescaped leaves every name below it unknown.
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
#[derive(Clone, Default)]
struct Frame {
    /// The prefixes the element's tag declares, in the order it states them: closing the element
    /// pops each one's binding from [`Scopes::declared`].
    prefixes: Vec<String>,
    /// The default namespace in scope inside the element, `None` for no namespace.
    default: Option<Rc<str>>,
    /// Whether the element declares any namespace, so closing it is a scope change.
    declares: bool,
}

/// Whether the attribute `name` states a namespace declaration — the only attribute whose value is a
/// namespace, so the only one a part's walk must be able to unescape.
pub(crate) fn is_declaration(name: &str) -> bool {
    name == "xmlns" || name.starts_with("xmlns:")
}

/// The namespace the declaration whose raw value is `value` states, unescaped, or the fault it
/// states in one line. The one place a declaration's value is unescaped: a walk that resolves names
/// through it, the check that reads a part for its shape and the rewrite that carries a declaration
/// into its output must read the same value the same way, so a part is refused for the declaration
/// it states and not for the reader that happened to read it — and a prefix the walkers resolve is
/// one the rewrite renames.
pub(crate) fn declaration(value: &str) -> Result<String, String> {
    quick_xml::escape::unescape(value)
        .map(std::borrow::Cow::into_owned)
        .map_err(fault_text)
}

impl Scopes {
    /// The scopes of a part, with only the document's own (empty) frame open.
    pub(crate) fn new() -> Self {
        Self {
            frames: vec![Frame::default()],
            declared: std::collections::HashMap::new(),
            refused: 0,
            pending: Pending::None,
            refused_start: false,
            too_deep: false,
            version: 0,
        }
    }

    /// The scopes of a part whose root element is `start`: the frame the document's own scope opens
    /// and the declarations the root states, in the one call a reader that needs nothing but the
    /// root's own names makes.
    ///
    /// # Errors
    ///
    /// As [`Self::advance`] states them: [`Fault::Malformed`] for a declaration whose value cannot
    /// be unescaped, and [`Fault::TooDeep`] past [`max_depth`], which the root's one frame cannot
    /// reach.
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
    /// out. [`Fault::Malformed`] when a declaration's value cannot be unescaped, which leaves the
    /// scope unknown — a caller that resolves names against it cannot then say what a name means, so
    /// the walk stops and names the part with the fault.
    fn open(&mut self, start: &BytesStart<'_>) -> Result<(), Fault> {
        if self.frames.len() > max_depth() {
            self.refused += 1;
            self.too_deep = true;
            return Err(Fault::TooDeep);
        }
        let mut prefixes = Vec::new();
        let mut default = self.default_rc();
        let mut fault: Option<String> = None;
        let mut has_namespaces = false;
        for attribute in start.attributes().with_checks(false).flatten() {
            let key = attribute.key.as_ref();
            if !is_declaration(key) {
                // Only a declaration's value is a namespace: every other attribute is read by the
                // walk itself, which reads a value it cannot unescape as empty rather than as a
                // part it cannot name.
                continue;
            }
            has_namespaces = true;
            let declared = key.strip_prefix("xmlns:");
            let value = match declaration(attribute.value.as_ref()) {
                Ok(value) => value,
                Err(reason) => {
                    fault = Some(reason);
                    String::new()
                }
            };
            match declared {
                Some(prefix) => {
                    let prefix = prefix.to_owned();
                    self.declared.entry(prefix.clone()).or_default().push(value);
                    prefixes.push(prefix);
                }
                None => default = (!value.is_empty()).then(|| Rc::from(value.as_str())),
            }
        }
        self.frames.push(Frame {
            prefixes,
            default,
            declares: has_namespaces,
        });
        if has_namespaces {
            self.version = self.version.wrapping_add(1);
        }
        match fault {
            Some(reason) => Err(Fault::Malformed(reason)),
            None => Ok(()),
        }
    }

    /// Apply one event to the scopes: close the frame the previous event left, then open the
    /// element this event starts. The frame an end or empty event names stays in scope for its
    /// own name and closes before the next event, so no caller opens or closes a frame itself.
    ///
    /// # Errors
    ///
    /// As [`Self::open`]: [`Fault::TooDeep`] for an element past [`max_depth`], whose scope is the
    /// enclosing one and whose content is named by [`Self::too_deep`], and [`Fault::Malformed`] for
    /// a declaration whose value cannot be unescaped.
    pub(crate) fn advance(&mut self, event: &quick_xml::events::Event<'_>) -> Result<(), Fault> {
        self.settle();
        self.refused_start = false;
        match event {
            quick_xml::events::Event::Start(start) => match self.open(start) {
                Ok(()) => Ok(()),
                Err(Fault::Malformed(reason)) => {
                    self.close();
                    Err(Fault::Malformed(reason))
                }
                Err(fault) => {
                    self.refused_start = true;
                    Err(fault)
                }
            },
            quick_xml::events::Event::Empty(start) => match self.open(start) {
                Ok(()) => {
                    self.pending = Pending::Frame;
                    Ok(())
                }
                Err(Fault::Malformed(reason)) => {
                    self.close();
                    Err(Fault::Malformed(reason))
                }
                Err(fault) => {
                    self.pending = Pending::Refused;
                    Err(fault)
                }
            },
            quick_xml::events::Event::End(_) => {
                self.pending = if self.refused > 0 {
                    Pending::Refused
                } else {
                    Pending::Frame
                };
                Ok(())
            }
            _ => Ok(()),
        }
    }

    /// The element this walk last opened was consumed whole by another reader, so its end tag will
    /// not reach this walk: close its scope at once — or, when its open was refused for depth, give
    /// its refusal back without touching the enclosing frame.
    pub(crate) fn consumed(&mut self) {
        if self.pending == Pending::None {
            if self.refused_start {
                self.refused = self.refused.saturating_sub(1);
                self.refused_start = false;
            } else {
                self.close();
            }
        } else {
            self.settle();
        }
    }

    /// Close or give back what the previous event left.
    fn settle(&mut self) {
        match self.pending {
            Pending::None => {}
            Pending::Frame => self.close(),
            Pending::Refused => self.refused = self.refused.saturating_sub(1),
        }
        self.pending = Pending::None;
    }

    /// Close the frame the previous event left.
    fn close(&mut self) {
        if self.frames.len() > 1 {
            let frame = self.frames.pop().expect("a frame to close");
            if frame.declares {
                self.version = self.version.wrapping_add(1);
            }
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

    pub(crate) fn version(&self) -> u64 {
        self.version
    }

    /// The declarations in scope, innermost binding per prefix, the default declaration first.
    pub(crate) fn bindings(&self) -> Vec<(String, String)> {
        let mut out = Vec::new();
        if let Some(default) = self.default() {
            out.push((String::new(), default.to_string()));
        }
        let mut prefixes: Vec<&String> = self.declared.keys().collect();
        prefixes.sort();
        for prefix in prefixes {
            if let Some(uri) = self
                .declared
                .get(prefix)
                .and_then(|bindings| bindings.last())
            {
                out.push((prefix.clone(), uri.clone()));
            }
        }
        out
    }

    /// The default namespace in scope, shared rather than copied: opening an element costs no
    /// allocation until the element itself declares one.
    fn default_rc(&self) -> Option<Rc<str>> {
        self.frames.last().and_then(|frame| frame.default.clone())
    }

    /// The namespace URI the element `name` is in, from its prefix or the default declaration in
    /// scope, or `None` when it states none.
    fn declared_namespace(&self, name: &str) -> Option<&str> {
        declared_uri(name, self.default(), |prefix| self.uri(prefix))
    }

    /// The engine's name for the namespace the element `name` is in, or `None` when it states none
    /// or the engine does not recognise it. A walk reads a name only in the namespace it reads that
    /// name in, so the name is what a walk matches — not the prefix, which several namespaces the
    /// engine spells with the default declaration share.
    pub(crate) fn namespace(&self, name: &str) -> Option<&'static str> {
        name_of(self.declared_namespace(name)?)
    }

    /// The namespace URI the element `name` is in, when it states one: a reader of a vocabulary
    /// outside the OOXML namespaces resolves its own elements by this.
    pub(crate) fn namespace_uri(&self, name: &str) -> Option<&str> {
        self.declared_namespace(name)
    }

    /// An element's conventional name, or `None` when its namespace is one the vocabulary does not
    /// state.
    fn known_element(&self, name: &str) -> Option<String> {
        let (_, local) = split(name);
        canonical(self.declared_namespace(name)?, local)
    }

    /// An attribute's conventional name, or `None` when it is in no namespace or one the vocabulary
    /// does not state. An attribute with no prefix is in no namespace, whatever the default states.
    fn known_attribute(&self, name: &str) -> Option<String> {
        let (prefix, local) = split(name);
        let prefix = prefix?;
        canonical(self.uri(prefix)?, local)
    }

    /// An element's name as a tree reader stores it: the conventional spelling when its namespace is
    /// one the vocabulary states, and [`Self::foreign`] otherwise.
    pub(crate) fn element(&self, name: &str) -> String {
        self.known_element(name)
            .unwrap_or_else(|| Self::foreign(name, self.declared_namespace(name)))
    }

    /// An attribute's name as a tree reader stores it, by the same rule as [`Self::element`] — except
    /// for the one XML itself makes: an attribute written without a prefix is in no namespace
    /// whatever the default declaration states, and its local name is the only name it has.
    pub(crate) fn attribute(&self, name: &str) -> String {
        if let Some(known) = self.known_attribute(name) {
            return known;
        }
        if split(name).0.is_none() {
            return name.to_owned();
        }
        Self::foreign(name, self.attribute_namespace(name))
    }

    /// Whether the attribute `name` the part spells is the conventional name `wanted`: the same
    /// local name in the namespace `wanted`'s prefix means. A `wanted` with no prefix names an
    /// attribute in no namespace, which is what XML gives an attribute written without one —
    /// whatever the default declaration in scope says.
    pub(crate) fn attribute_is(&self, name: &str, wanted: &str) -> bool {
        let (wanted_prefix, wanted_local) = match wanted.split_once(':') {
            Some((prefix, local)) => (Some(prefix), local),
            None => (None, wanted),
        };
        let (prefix, local) = split(name);
        if local != wanted_local {
            return false;
        }
        match (prefix, wanted_prefix) {
            (None, None) => true,
            (Some(prefix), Some(wanted)) => self.uri(prefix).and_then(name_of) == Some(wanted),
            _ => false,
        }
    }

    /// Whether the element `name` the part spells is in the namespace the engine calls `namespace`
    /// and carries the local name `local`. An element with no prefix is in the default namespace in
    /// scope, so a part that spells the vocabulary with the default declaration answers the same as
    /// one that spells it with the conventional prefix.
    pub(crate) fn element_is(&self, name: &str, namespace: &str, local: &str) -> bool {
        let (_, held) = split(name);
        held == local && self.namespace(name) == Some(namespace)
    }

    /// The shape of an attribute's value when the format states it carries namespace prefixes.
    fn value_shape(&self, name: &str, element: &str) -> Option<ValueShape> {
        let (_, local) = split(name);
        let namespace = self.attribute_namespace(name);
        if namespace == Some(mc_namespace()) {
            return match local {
                "Ignorable" | "MustUnderstand" => Some(ValueShape::Prefixes),
                "ProcessContent" | "PreserveElements" | "PreserveAttributes" => {
                    Some(ValueShape::QNames)
                }
                _ => None,
            };
        }
        if namespace == Some(vocabulary().namespaces.uri("xsi", 0)) && local == "type" {
            return Some(ValueShape::QNames);
        }
        (namespace.is_none() && local == "Requires" && element == "mc:Choice")
            .then_some(ValueShape::Prefixes)
    }

    /// An attribute value whose tokens name namespace prefixes, with each prefix the vocabulary
    /// states replaced by the conventional spelling of the namespace it means in scope. A prefix the
    /// part never binds and one whose namespace the engine does not know are carried as written:
    /// the value names prefixes, so dropping one would change what it means. A prefix whose
    /// namespace has no conventional prefix (it is written with the default declaration) is carried
    /// as written and added to `retained` so the tag states its declaration too. A QName written
    /// without a prefix names the default namespace, and is rewritten to the conventional prefix
    /// when that namespace has one; otherwise it is carried as written. A QName's local name is
    /// kept, and the whitespace between tokens is carried as the part states it.
    fn conventional_tokens(
        &self,
        value: &str,
        shape: ValueShape,
        retained: &mut Vec<(String, String)>,
    ) -> String {
        let mut out = String::with_capacity(value.len());
        let mut token = String::new();
        for character in value.chars() {
            if character.is_ascii_whitespace() {
                if !token.is_empty() {
                    out.push_str(&self.conventional_token(&token, shape, retained));
                    token.clear();
                }
                out.push(character);
            } else {
                token.push(character);
            }
        }
        if !token.is_empty() {
            out.push_str(&self.conventional_token(&token, shape, retained));
        }
        out
    }

    /// One token of a prefix or QName list in the conventional spelling.
    fn conventional_token(
        &self,
        token: &str,
        shape: ValueShape,
        retained: &mut Vec<(String, String)>,
    ) -> String {
        let (prefix, local) = match shape {
            ValueShape::Prefixes => (token, None),
            ValueShape::QNames => {
                let Some((prefix, local)) = token.split_once(':') else {
                    if token == "*" {
                        return token.to_owned();
                    }
                    let Some(namespace) = self.default().and_then(namespace_of) else {
                        return token.to_owned();
                    };
                    return if namespace.prefix.is_empty() {
                        token.to_owned()
                    } else {
                        format!("{}:{token}", namespace.prefix)
                    };
                };
                (prefix, Some(local))
            }
        };
        match self.uri(prefix).and_then(namespace_of) {
            Some(namespace) if !namespace.prefix.is_empty() => match local {
                Some(local) => format!("{}:{local}", namespace.prefix),
                None => namespace.prefix.clone(),
            },
            Some(_) => {
                if let Some(uri) = self.uri(prefix)
                    && !retained.iter().any(|(held, _)| held == prefix)
                {
                    retained.push((prefix.to_owned(), uri.to_owned()));
                }
                token.to_owned()
            }
            None => token.to_owned(),
        }
    }

    /// An element's name as the writing half's rewrite carries it: the conventional spelling when the
    /// namespace is recognised, and exactly what the part states otherwise. A name already in its
    /// conventional spelling is borrowed, so the common part allocates no name per element.
    fn carried_element<'a>(&self, name: &'a str) -> Cow<'a, str> {
        let Some(namespace) = self.declared_namespace(name).and_then(namespace_of) else {
            return Cow::Borrowed(name);
        };
        let (prefix, local) = split(name);
        if prefix.unwrap_or("") == namespace.prefix {
            Cow::Borrowed(name)
        } else if namespace.prefix.is_empty() {
            Cow::Owned(local.to_owned())
        } else {
            Cow::Owned(format!("{}:{local}", namespace.prefix))
        }
    }

    /// An attribute's name as the writing half's rewrite carries it, borrowed when already
    /// conventional.
    fn carried_attribute<'a>(&self, name: &'a str) -> Cow<'a, str> {
        let (prefix, local) = split(name);
        let Some(prefix) = prefix else {
            return Cow::Borrowed(name);
        };
        let Some(namespace) = self.uri(prefix).and_then(namespace_of) else {
            return Cow::Borrowed(name);
        };
        if prefix == namespace.prefix {
            Cow::Borrowed(name)
        } else if namespace.prefix.is_empty() {
            Cow::Owned(local.to_owned())
        } else {
            Cow::Owned(format!("{}:{local}", namespace.prefix))
        }
    }

    /// The namespace URI an attribute `name` is in: the one its prefix means, or `None` — an
    /// attribute with no prefix is in no namespace, whatever the default declaration states.
    fn attribute_namespace(&self, name: &str) -> Option<&str> {
        let (prefix, _) = split(name);
        self.uri(prefix?)
    }

    /// A name the vocabulary does not recognise, as a tree reader stores it: `{uri}local` when the
    /// part binds a namespace for it, and `{}` and the spelling the part gives it when it binds none
    /// — no prefix and no default, or a prefix the part never binds. The empty namespace is stated
    /// rather than left implicit because several namespaces the vocabulary spells with the default
    /// declaration have conventional names that are their local names, so a bare name could be read
    /// as one of them; and the spelling is kept whole so two names the part distinguishes stay
    /// distinguished.
    fn foreign(name: &str, namespace: Option<&str>) -> String {
        let Some(uri) = namespace else {
            return format!("{{}}{name}");
        };
        let (_, local) = split(name);
        format!("{{{uri}}}{local}")
    }
}

/// The two spellings of an edge: the strict schema spells a leading edge `w:start` and a trailing
/// one `w:end` where the transitional one spells them `w:left` and `w:right`. A reader tries both,
/// in this order, so one vocabulary's part reads as the other's.
pub(crate) const EDGE_START: [&str; 2] = ["w:start", "w:left"];
/// The trailing edge, in the same two spellings as [`EDGE_START`].
pub(crate) const EDGE_END: [&str; 2] = ["w:end", "w:right"];

/// A qualified name as its prefix and its local name.
fn split(name: &str) -> (Option<&str>, &str) {
    match name.find(':') {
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
pub(crate) fn name_of(uri: &str) -> Option<&'static str> {
    namespace_of(uri).map(|namespace| namespace.name.as_str())
}

/// The namespace URI the element `name` is in under the default namespace `default` and the prefix
/// lookup `declared`, or `None` when it states none. The one element-name resolution the reading,
/// writing and rendering walks share: a prefix resolves through the lookup, and a bare name through
/// the default declaration.
pub(crate) fn declared_uri<'a>(
    name: &str,
    default: Option<&'a str>,
    declared: impl Fn(&str) -> Option<&'a str>,
) -> Option<&'a str> {
    match split(name).0 {
        Some(prefix) => declared(prefix),
        None => default,
    }
}

/// Whether `uri` is one the vocabulary states for the namespace `namespace`.
pub(crate) fn uri_in_namespace(uri: &str, namespace: &str) -> bool {
    vocabulary()
        .namespaces
        .uris(namespace)
        .iter()
        .any(|known| known == uri)
}

/// Whether an element whose prefix the part does not declare belongs to `namespace`: the part's own
/// spelling of the namespace when its root is unprefixed (a synthetic part), or the vocabulary's
/// conventional prefix for a namespace foreign to the spreadsheet vocabulary.
pub(crate) fn synthetic_namespace(prefix: &str, namespace: &str, root_prefix: &str) -> bool {
    if namespace == "spreadsheetml" {
        if root_prefix.is_empty() {
            prefix.is_empty()
        } else {
            prefix == root_prefix
        }
    } else {
        vocabulary().namespaces.get(namespace).prefix == prefix
    }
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
    root_uri_scanned(part).0
}

/// [`root_uri`], with the number of bytes read to reach the root element, so a caller charging a
/// walk over the part charges only what it read.
pub(crate) fn root_uri_scanned(part: &str) -> (Option<String>, usize) {
    root_uri_scanned_bytes(part.as_bytes())
}

/// [`root_uri_scanned`] over a part's bytes: the root is read without validating the whole part
/// as UTF-8, which no dialect lookup needs.
pub(crate) fn root_uri_scanned_bytes(part: &[u8]) -> (Option<String>, usize) {
    let mut reader = quick_xml::Reader::from_reader(part);
    let mut buffer = Vec::new();
    loop {
        match reader.read_event_into(&mut buffer) {
            Ok(quick_xml::events::Event::Start(start) | quick_xml::events::Event::Empty(start)) => {
                let scanned = reader_position(&reader);
                let name = start.name();
                // The root's own declarations are all this asks for; a part whose root nests past
                // the bound or states a declaration it cannot unescape has no dialect to answer.
                let Ok(scopes) = Scopes::of(&start) else {
                    return (None, scanned);
                };
                let (prefix, _) = split(name.as_ref());
                let uri = match prefix {
                    Some(prefix) => scopes.uri(prefix),
                    None => scopes.default(),
                };
                return (uri.map(str::to_owned), scanned);
            }
            Ok(quick_xml::events::Event::Eof) | Err(_) => {
                return (None, reader_position(&reader));
            }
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
    /// states: an element or attribute name written with a conventional prefix bound to a namespace
    /// the engine does not know, a binding shadowing a name rewritten to its prefix, a default
    /// declaration two namespaces compete for, or a bare element whose name would stand in a default
    /// declaration that is not its own namespace — another namespace, or none at all.
    Unsafe(String),
    /// The part is not well-formed XML, with the fault the reader found: the rewrite cannot follow
    /// it, and a writer refuses to edit it blind.
    Malformed(String),
}

/// `part` with every recognised name rewritten to the vocabulary's conventional spelling.
///
/// The writing half edits a part by finding the tags it names, so a part that binds the same
/// namespaces to other prefixes — or spells them with the default declaration — would be edited
/// blind. Rewriting it once, on the way in, means every editor finds the conventional spelling and
/// writes a part that says the same thing. Only names, namespace declarations and the attribute
/// values the format states carry namespace prefixes are rewritten: text and every other attribute
/// value are carried as the part states them.
///
/// A part that is already conventional answers [`Rewrite::Conventional`] and is never copied, so
/// its own bytes — spacing, quoting and all — survive. A conventional prefix bound to a namespace
/// the engine does not know is carried as stated while no name uses it, and answers
/// [`Rewrite::Unsafe`] — with the reason — when a name does or its binding would shadow one the
/// rewrite spells. A rewrite that would otherwise change what a name means answers
/// [`Rewrite::Unsafe`] too, and the caller refuses the package rather than edit it as if it were
/// the vocabulary it appears to spell. A part that is not well-formed XML answers
/// [`Rewrite::Malformed`] with the fault the reader found, so the one walk that reads a part for
/// its shape also names a malformed one; a part nesting past
/// [`xml_element_depth_max`](crate::vocabulary::Limits::xml_element_depth_max) keeps its bytes.
pub(crate) fn canonicalise(part: &str) -> Rewrite {
    // Built only once a name really changes: a part that already spells its names conventionally —
    // the common case — is scanned and left as it is, with no copy of it made.
    let mut out: Option<String> = None;
    let mut scopes = Scopes::new();
    // The default declaration the rewritten part states, one entry per open element: a rewrite can
    // turn a prefixed declaration into the default (and back), so what the output states is not
    // always what the input did.
    let mut output_defaults: Vec<Option<Rc<str>>> = vec![None];
    // The prefixed declarations the rewritten part states, one entry per open element: a rewrite
    // renames declarations and carries unknown ones as stated, so a rewritten name must resolve
    // through these, not through the input's declarations.
    let mut output_prefixes: Vec<Vec<(String, String)>> = vec![Vec::new()];
    // The raw name of every element still open, so an end tag must close the element it names.
    let mut open_elements: Vec<(usize, usize)> = Vec::new();
    let mut cursor = 0;
    while let Some(offset) = part[cursor..].find('<') {
        let open = cursor + offset;
        let rest = &part[open..];
        if let Err(error) = quick_xml::escape::unescape(&part[cursor..open]) {
            return Rewrite::Malformed(fault_text(quick_xml::Error::Escape(error)));
        }
        // A comment, a CDATA section, a processing instruction and a declaration are copied as they
        // stand: only an element's tag carries a name this rewrite can change. Each is checked the
        // way the shared reader reads it, so a malformed one is refused with that reader's fault.
        let close = if rest.starts_with("<!--")
            || rest.starts_with("<![CDATA[")
            || rest.starts_with("<?")
            || rest.starts_with("<!")
        {
            match markup_end(rest, open) {
                Ok(close) => close,
                Err(reason) => return Rewrite::Malformed(malformed(part, || reason)),
            }
        } else {
            let close = match tag_end(part, open) {
                Ok(close) => close,
                Err(reason) => return Rewrite::Malformed(malformed(part, || reason)),
            };
            let rewritten = match rewrite_tag(
                part,
                open,
                close,
                &mut scopes,
                &mut output_defaults,
                &mut output_prefixes,
                &mut open_elements,
            ) {
                Ok(tag) => tag,
                Err(TagFault::Malformed(reason)) => return Rewrite::Malformed(reason),
                Err(TagFault::TooDeep) => return Rewrite::Conventional,
                Err(TagFault::Unsafe(reason)) => return Rewrite::Unsafe(reason),
            };
            if let Some(rewritten) = rewritten {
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
        if let Some(out) = out.as_mut() {
            out.push_str(&part[cursor..open]);
            out.push_str(&part[open..close]);
        }
        cursor = close;
    }
    if let Err(error) = quick_xml::escape::unescape(&part[cursor..]) {
        return Rewrite::Malformed(fault_text(quick_xml::Error::Escape(error)));
    }
    if let Some((start, end)) = open_elements.last() {
        let name = part.get(*start..*end).unwrap_or_default().to_owned();
        return Rewrite::Malformed(malformed(part, || {
            fault(quick_xml::Error::IllFormed(IllFormedError::MissingEndTag(
                name,
            )))
        }));
    }
    out.map_or(Rewrite::Conventional, |mut out| {
        out.push_str(&part[cursor..]);
        Rewrite::Rewritten(out)
    })
}

/// The offset just past the markup construct that starts at `open`, copied as it stands.
fn markup_end(rest: &str, open: usize) -> Result<usize, String> {
    if let Some(body) = rest.strip_prefix("<!--") {
        let Some(at) = body.find("-->") else {
            return Err(fault(quick_xml::Error::Syntax(
                SyntaxError::UnclosedComment,
            )));
        };
        let comment = &body[..at];
        if comment.contains("--") || comment.ends_with('-') {
            return Err(fault(quick_xml::Error::IllFormed(
                IllFormedError::DoubleHyphenInComment,
            )));
        }
        return Ok(open + "<!--".len() + at + "-->".len());
    }
    if let Some(body) = rest.strip_prefix("<![CDATA[") {
        let Some(at) = body.find("]]>") else {
            return Err(fault(quick_xml::Error::Syntax(SyntaxError::UnclosedCData)));
        };
        return Ok(open + "<![CDATA[".len() + at + "]]>".len());
    }
    if let Some(body) = rest.strip_prefix("<?") {
        let Some(at) = body.find("?>") else {
            let error = if is_xml_declaration(rest) {
                SyntaxError::UnclosedXmlDecl
            } else {
                SyntaxError::UnclosedPI
            };
            return Err(fault(quick_xml::Error::Syntax(error)));
        };
        return Ok(open + "<?".len() + at + "?>".len());
    }
    if !starts_doctype(rest) {
        return Err(fault(quick_xml::Error::Syntax(
            SyntaxError::InvalidBangMarkup,
        )));
    }
    let Some(at) = rest.find('>') else {
        return Err(fault(quick_xml::Error::Syntax(
            SyntaxError::UnclosedDoctype,
        )));
    };
    if rest[9..at].bytes().all(|byte| byte.is_ascii_whitespace()) {
        return Err(fault(quick_xml::Error::IllFormed(
            IllFormedError::MissingDoctypeName,
        )));
    }
    Ok(open + at + ">".len())
}

/// The fault a malformed part states, folded and bounded as every sentence names it.
fn fault(error: quick_xml::Error) -> String {
    fault_text(error)
}

/// The fault a malformed part states: the shared reader's own fault when it names one, else the
/// fault the scan found where it rejected the part.
fn malformed(part: &str, found: impl FnOnce() -> String) -> String {
    xml_well_formed(part.as_bytes()).err().unwrap_or_else(found)
}

/// Whether `rest` opens an XML declaration rather than another processing instruction.
fn is_xml_declaration(rest: &str) -> bool {
    rest.starts_with("<?xml")
        && matches!(
            rest.as_bytes().get(5),
            None | Some(b' ' | b'\t' | b'\r' | b'\n' | b'?')
        )
}

/// Whether `rest` opens a DOCTYPE declaration, as the shared reader accepts it.
fn starts_doctype(rest: &str) -> bool {
    rest.as_bytes()
        .get(..9)
        .is_some_and(|prefix| prefix.eq_ignore_ascii_case(b"<!DOCTYPE"))
}

/// The offset just past the `>` closing the tag that starts at `open`, with the quotes of its
/// attributes respected; the fault the reader states when the tag never closes.
fn tag_end(part: &str, open: usize) -> Result<usize, String> {
    let mut quote: Option<u8> = None;
    for (offset, byte) in part.as_bytes()[open + 1..].iter().enumerate() {
        match (*byte, quote) {
            (b'"' | b'\'', None) => quote = Some(*byte),
            (found, Some(quoted)) if found == quoted => quote = None,
            (b'>', None) => return Ok(open + 1 + offset + 1),
            _ => {}
        }
    }
    Err(fault(quick_xml::Error::Syntax(match quote {
        Some(b'\'') => SyntaxError::UnclosedSingleQuotedAttributeValue,
        Some(_) => SyntaxError::UnclosedDoubleQuotedAttributeValue,
        None => SyntaxError::UnclosedTag,
    })))
}

/// Why one tag could not be rewritten.
enum TagFault {
    /// The tag is not well-formed XML, with the fault the reader found.
    Malformed(String),
    /// The part nests past [`max_depth`], which this scan leaves as it stands.
    TooDeep,
    /// The rewrite would change what a name means, with the reason a refusal states.
    Unsafe(String),
}

/// One tag rewritten: its element name and ordinary attribute names in the conventional spelling,
/// and its namespace declarations renamed so the names they bind still mean the same. The scope is
/// fed the part's own declarations, so a name is resolved by what the part says, not by the rewrite.
///
/// [`TagFault::Unsafe`] carries the reason a tag cannot be rewritten without changing what a name
/// means: an element or attribute name using a conventional prefix bound to a namespace the engine
/// does not know, a binding shadowing a name rewritten to that prefix, two declarations competing
/// for one spelling, or an element whose bare conventional name would stand in a default declaration
/// that is not its own — another namespace, or none at all.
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
    output_defaults: &mut Vec<Option<Rc<str>>>,
    output_prefixes: &mut Vec<Vec<(String, String)>>,
    open_elements: &mut Vec<(usize, usize)>,
) -> Result<Option<String>, TagFault> {
    let raw = &part[open..close];
    if let Some(name) = raw.strip_prefix("</") {
        let Some(name) = name.strip_suffix('>') else {
            return Err(TagFault::Malformed(malformed(part, || {
                fault(quick_xml::Error::Syntax(SyntaxError::UnclosedTag))
            })));
        };
        let name = name.trim_end();
        // Close what the previous event left before resolving this end tag's name: an empty element
        // beside it must not lend its declarations to the element the end tag closes.
        let _ = scopes.advance(&quick_xml::events::Event::End(
            quick_xml::events::BytesEnd::new(name),
        ));
        let rewritten = scopes.carried_element(name);
        // An end tag must close the element it names, and have a start of its own.
        let Some((start, end)) = open_elements.pop() else {
            return Err(TagFault::Malformed(malformed(part, || {
                fault(quick_xml::Error::IllFormed(
                    IllFormedError::UnmatchedEndTag(name.to_owned()),
                ))
            })));
        };
        let opened = part.get(start..end).unwrap_or_default();
        if opened != name {
            return Err(TagFault::Malformed(malformed(part, || {
                fault(quick_xml::Error::IllFormed(
                    IllFormedError::MismatchedEndTag {
                        expected: opened.to_owned(),
                        found: name.to_owned(),
                    },
                ))
            })));
        }
        output_defaults.pop();
        output_prefixes.pop();
        return Ok((rewritten.as_ref() != name).then(|| format!("</{}>", rewritten.as_ref())));
    }
    let self_closing = raw.ends_with("/>");
    let inner = &raw[1..raw.len() - 1];
    let inner = if self_closing {
        let Some(inner) = inner.strip_suffix('/') else {
            return Err(TagFault::Malformed(malformed(part, || {
                fault(quick_xml::Error::Syntax(SyntaxError::UnclosedTag))
            })));
        };
        inner.trim_end()
    } else {
        inner
    };
    let (name, name_end) = match tag_name(inner) {
        Ok(tag) => tag,
        Err(error) => return Err(TagFault::Malformed(malformed(part, || fault(error)))),
    };
    let start = quick_xml::events::BytesStart::from_content(inner, name.len());
    // The default declaration the rewritten output states before this tag, so a bare element with no
    // declaration of its own is checked against what it will really stand in, not against what the
    // input said.
    let inherited_default = output_defaults.last().cloned().flatten();
    let event = if self_closing {
        quick_xml::events::Event::Empty(start)
    } else {
        quick_xml::events::Event::Start(start)
    };
    if let Err(fault) = scopes.advance(&event) {
        // A declaration this scan cannot unescape leaves the scope unknown, so no name below it can
        // be resolved: the part is not one this rewrite can follow. Past the depth bound the scan
        // keeps the part as it stands rather than naming a malformation the bound did not state.
        return Err(match fault {
            Fault::TooDeep => TagFault::TooDeep,
            Fault::Malformed(reason) => TagFault::Malformed(reason),
        });
    }
    if let Some(reason) = unknown_conventional_name(scopes, name) {
        return Err(TagFault::Unsafe(reason));
    }
    // The default declaration this tag will state once its declarations are rewritten — `Some(None)`
    // when it states no namespace at all (`xmlns=""`) — and the declarations it renames: an element
    // rewritten to its bare conventional name stands in that default, so the two must be the same
    // namespace.
    let mut declared_default: Option<Option<Rc<str>>> = None;
    let mut declarations: Vec<(String, String)> = Vec::new();
    let mut retained: Vec<(String, String)> = Vec::new();
    let mut out: Option<String> = None;
    let mut cursor = 0usize;
    let offset = |slice: &str| slice.as_ptr() as usize - raw.as_ptr() as usize;
    let splice =
        |out: &mut Option<String>, cursor: &mut usize, from: usize, to: usize, text: &str| {
            if let Some(held) = out.as_mut() {
                held.push_str(&raw[*cursor..from]);
                held.push_str(text);
                *cursor = to;
            } else {
                let mut held = String::with_capacity(raw.len().saturating_add(text.len()));
                held.push_str(&raw[..from]);
                held.push_str(text);
                *out = Some(held);
                *cursor = to;
            }
        };
    let element = scopes.carried_element(name);
    if element.as_ref() != name {
        splice(&mut out, &mut cursor, 1, 1 + name.len(), element.as_ref());
    }
    let element_input = scopes.declared_namespace(name);
    let mut checked_values: Vec<(ValueShape, String, String)> = Vec::new();
    let mut content_end = 1 + name.len();
    let mut attr_at = name_end;
    while let Some(attribute) = next_attribute(inner, &mut attr_at)
        .map_err(|error| TagFault::Malformed(malformed(part, || fault(error))))?
    {
        let name_start = offset(attribute.name);
        let name_end = name_start + attribute.name.len();
        let tail_start = offset(attribute.tail);
        let tail_end = tail_start + attribute.tail.len();
        content_end = tail_end;
        if !is_declaration(attribute.name) {
            if let Some(reason) = unknown_conventional_name(scopes, attribute.name) {
                return Err(TagFault::Unsafe(reason));
            }
            let rewritten = scopes.carried_attribute(attribute.name);
            if rewritten.as_ref() != attribute.name {
                splice(
                    &mut out,
                    &mut cursor,
                    name_start,
                    name_end,
                    rewritten.as_ref(),
                );
            }
            // An attribute whose value names prefixes — the ignorable and must-understand lists, the
            // process-content and preserve lists, a choice's required prefixes and `xsi:type` — has
            // each prefix renamed with the declaration it names: the old spelling would dangle and
            // name nothing.
            let (value, at) = attribute.value;
            let value_start = tail_start + at;
            let value_end = value_start + value.len();
            if let Some(shape) = scopes.value_shape(attribute.name, &element) {
                let decoded = match quick_xml::escape::unescape(value) {
                    Ok(decoded) => decoded,
                    Err(error) => {
                        return Err(TagFault::Malformed(malformed(part, || {
                            fault(quick_xml::Error::Escape(error))
                        })));
                    }
                };
                let conventional = scopes.conventional_tokens(&decoded, shape, &mut retained);
                if conventional != decoded.as_ref() {
                    let escaped = quick_xml::escape::escape(&conventional);
                    splice(&mut out, &mut cursor, value_start, value_end, &escaped);
                }
                checked_values.push((shape, decoded.into_owned(), conventional));
            }
            continue;
        }
        let gap_start = offset(attribute.gap);
        let prefix = attribute.name.strip_prefix("xmlns:").unwrap_or("");
        // Unescaped the way every walker reads a declaration, so a declaration written with a
        // character reference is renamed like one written plainly: the walkers resolve the prefix
        // it binds, and the output must bind it too.
        let (value, _) = attribute.value;
        let uri =
            declaration(value).map_err(|reason| TagFault::Malformed(malformed(part, || reason)))?;
        let uri = uri.as_str();
        let marks = &vocabulary().marks;
        let conventional = namespace_of(uri).map(|namespace| namespace.prefix.as_str());
        match conventional {
            Some(conventional) if !conventional.is_empty() => {
                if let Some((_, stated)) =
                    declarations.iter().find(|(taken, _)| taken == conventional)
                {
                    if stated.as_str() != uri {
                        return Err(TagFault::Unsafe(conflicting_prefix_reason(
                            conventional,
                            stated,
                            uri,
                        )));
                    }
                    splice(&mut out, &mut cursor, gap_start, tail_end, "");
                    continue;
                }
                declarations.push((conventional.to_owned(), uri.to_owned()));
                let renamed = format!("xmlns:{conventional}");
                if attribute.name != renamed {
                    splice(&mut out, &mut cursor, name_start, name_end, &renamed);
                }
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
                    if held.as_ref() != uri {
                        return Err(TagFault::Unsafe(marks.format(
                            "rewrite_default_two_namespaces",
                            &[("first", held.as_ref()), ("second", uri)],
                        )));
                    }
                    splice(&mut out, &mut cursor, gap_start, tail_end, "");
                    continue;
                }
                declared_default = Some(Some(Rc::from(uri)));
                if attribute.name != "xmlns" {
                    splice(&mut out, &mut cursor, name_start, name_end, "xmlns");
                }
            }
            None => {
                if prefix.is_empty() {
                    // An unknown default declaration stays as it stands, and it is the default this
                    // tag states: an element rewritten to a bare name would move into it. A default
                    // the tag undeclares (`xmlns=""`) states no namespace at all, which is `None` and
                    // not an empty URI.
                    match (&declared_default, uri.is_empty()) {
                        (None, true) => declared_default = Some(None),
                        (None, false) => declared_default = Some(Some(Rc::from(uri))),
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
                        (Some(Some(held)), false) if held.as_ref() == uri => {}
                        (Some(Some(held)), false) => {
                            return Err(TagFault::Unsafe(marks.format(
                                "rewrite_default_two_namespaces",
                                &[("first", held.as_ref()), ("second", uri)],
                            )));
                        }
                    }
                } else {
                    // A prefixed declaration of a namespace the engine does not know is carried as
                    // stated, conventional prefix or not: only a name that uses it, or a conflict
                    // with a declaration the rewrite renames, makes it unsafe.
                    if let Some((_, stated)) =
                        declarations.iter().find(|(taken, _)| taken == prefix)
                    {
                        if stated.as_str() != uri {
                            return Err(TagFault::Unsafe(conflicting_prefix_reason(
                                prefix, stated, uri,
                            )));
                        }
                        splice(&mut out, &mut cursor, gap_start, tail_end, "");
                        continue;
                    }
                    declarations.push((prefix.to_owned(), uri.to_owned()));
                }
            }
        }
    }
    // A bare name stands in the default declaration the rewritten output states inside this element
    // — its own if it states one, the inherited one otherwise, and none at all when the tag
    // undeclares it with `xmlns=""`. That default must be the element's own namespace, whether the
    // vocabulary knows it or not: a bare element under any other default would move into it, and one
    // under no default would lose its own.
    let inner_default: Option<Rc<str>> = match declared_default {
        Some(stated) => stated,
        None => inherited_default,
    };
    let own = scopes.declared_namespace(name);
    if !element.contains(':') && inner_default.as_deref() != own {
        let marks = &vocabulary().marks;
        let reason = match inner_default.as_deref() {
            Some(uri) => marks.format(
                "rewrite_element_moves_default",
                &[("element", element.as_ref()), ("uri", uri)],
            ),
            None => marks.format(
                "rewrite_element_loses_namespace",
                &[
                    ("element", element.as_ref()),
                    ("uri", own.unwrap_or_default()),
                ],
            ),
        };
        return Err(TagFault::Unsafe(reason));
    }
    for (prefix, uri) in retained {
        if let Some((_, stated)) = declarations.iter().find(|(taken, _)| taken == &prefix) {
            if stated != &uri {
                return Err(TagFault::Unsafe(conflicting_prefix_reason(
                    &prefix, stated, &uri,
                )));
            }
            continue;
        }
        declarations.push((prefix.clone(), uri.clone()));
        if let Some(held) = out.as_mut() {
            held.push_str(&raw[cursor..content_end]);
        } else {
            out = Some(raw[..content_end].to_owned());
        }
        cursor = content_end;
        let held = out.as_mut().expect("an output is being built");
        held.push_str(" xmlns:");
        held.push_str(&prefix);
        held.push_str("=\"");
        held.push_str(&quick_xml::escape::escape(&uri));
        held.push('"');
    }
    // Every rewritten name and prefix token must still resolve to the namespace it did in the input:
    // the declarations the output states, carried unknown ones included, are what decide it.
    let output_element = match split(element.as_ref()).0 {
        Some(prefix) => output_prefix_uri(output_prefixes, &declarations, prefix),
        None => inner_default.as_deref(),
    };
    if element_input != output_element {
        let prefix = split(element.as_ref()).0.unwrap_or_default();
        return Err(TagFault::Unsafe(rewritten_prefix_reason(
            prefix,
            output_element,
        )));
    }
    let mut validate_at = name_end;
    while let Some(attribute) = next_attribute(inner, &mut validate_at)
        .map_err(|error| TagFault::Malformed(malformed(part, || fault(error))))?
    {
        if is_declaration(attribute.name) {
            continue;
        }
        let rewritten = scopes.carried_attribute(attribute.name);
        let output = match split(rewritten.as_ref()).0 {
            Some(prefix) => output_prefix_uri(output_prefixes, &declarations, prefix),
            None => None,
        };
        if scopes.attribute_namespace(attribute.name) != output {
            let prefix = split(rewritten.as_ref()).0.unwrap_or_default();
            return Err(TagFault::Unsafe(rewritten_prefix_reason(prefix, output)));
        }
    }
    for (shape, input_value, output_value) in checked_values {
        if let Some(reason) = changed_value_reason(
            scopes,
            shape,
            &input_value,
            &output_value,
            inner_default.as_deref(),
            output_prefixes,
            &declarations,
        ) {
            return Err(TagFault::Unsafe(reason));
        }
    }
    if !self_closing {
        open_elements.push((open + 1, open + 1 + name.len()));
        output_defaults.push(inner_default);
        output_prefixes.push(declarations);
    }
    Ok(out.map(|mut held| {
        if cursor < content_end {
            held.push_str(&raw[cursor..content_end]);
        }
        held.push_str(if self_closing { "/>" } else { ">" });
        held
    }))
}

/// The refusal a name states when it is written with a conventional prefix bound to a namespace the
/// engine does not know: the binding is carried as stated while no name uses it, but a name using
/// it would be read as the vocabulary the prefix usually spells.
fn unknown_conventional_name(scopes: &Scopes, name: &str) -> Option<String> {
    let (prefix, _) = split(name);
    let prefix = prefix?;
    let uri = scopes.uri(prefix)?;
    if !is_conventional(prefix) || namespace_of(uri).is_some() {
        return None;
    }
    Some(prefix_conflict_reason(prefix, Some(uri)))
}

/// The refusal a prefix bound to two namespaces states: the unknown namespace is named with the
/// prefix, and when both are known only the contested prefix is.
fn prefix_conflict_reason(prefix: &str, unknown: Option<&str>) -> String {
    let marks = &vocabulary().marks;
    match unknown {
        Some(uri) => marks.format(
            "rewrite_prefix_unknown_namespace",
            &[("prefix", prefix), ("uri", uri)],
        ),
        None => marks.format("rewrite_prefix_two_namespaces", &[("prefix", prefix)]),
    }
}

/// The refusal two declarations binding one prefix to different namespaces states: the foreign
/// namespace is named with the prefix, and when both are known only the contested prefix is.
fn conflicting_prefix_reason(prefix: &str, stated: &str, uri: &str) -> String {
    let unknown = [stated, uri]
        .into_iter()
        .find(|candidate| namespace_of(candidate).is_none());
    prefix_conflict_reason(prefix, unknown)
}

/// The namespace URI `prefix` names in the rewritten output: this tag's own declarations first, then
/// the open elements', innermost last.
fn output_prefix_uri<'a>(
    open: &'a [Vec<(String, String)>],
    local: &'a [(String, String)],
    prefix: &str,
) -> Option<&'a str> {
    if prefix == "xml" {
        return Some(xml_namespace());
    }
    local
        .iter()
        .rev()
        .find(|(held, _)| held == prefix)
        .or_else(|| {
            open.iter()
                .rev()
                .flat_map(|frame| frame.iter().rev())
                .find(|(held, _)| held == prefix)
        })
        .map(|(_, uri)| uri.as_str())
}

/// The refusal a rewritten name states when its prefix resolves to another namespace in the output
/// than it did in the input.
fn rewritten_prefix_reason(prefix: &str, output_uri: Option<&str>) -> String {
    prefix_conflict_reason(prefix, output_uri.filter(|uri| namespace_of(uri).is_none()))
}

/// Why a prefix-naming attribute value would mean something else in the output, if it would: every
/// token the rewrite respells must still name the namespace its input prefix named.
fn changed_value_reason(
    scopes: &Scopes,
    shape: ValueShape,
    input: &str,
    output: &str,
    inner_default: Option<&str>,
    open: &[Vec<(String, String)>],
    local: &[(String, String)],
) -> Option<String> {
    for (input_token, output_token) in input
        .split_ascii_whitespace()
        .zip(output.split_ascii_whitespace())
    {
        if input_token == "*" || output_token == "*" {
            continue;
        }
        let input_uri = match shape {
            ValueShape::Prefixes => scopes.uri(input_token),
            ValueShape::QNames => match input_token.split_once(':') {
                Some((prefix, _)) => scopes.uri(prefix),
                None => scopes.default(),
            },
        };
        let (output_uri, output_prefix) = match shape {
            ValueShape::Prefixes => (
                output_prefix_uri(open, local, output_token),
                Some(output_token),
            ),
            ValueShape::QNames => match output_token.split_once(':') {
                Some((prefix, _)) => (output_prefix_uri(open, local, prefix), Some(prefix)),
                None => (inner_default, None),
            },
        };
        if input_uri != output_uri {
            return Some(match output_prefix {
                Some(prefix) => rewritten_prefix_reason(prefix, output_uri),
                None => vocabulary().marks.format(
                    "rewrite_default_two_namespaces",
                    &[
                        ("first", input_uri.unwrap_or_default()),
                        ("second", output_uri.unwrap_or_default()),
                    ],
                ),
            });
        }
    }
    None
}

/// One attribute with the whitespace before it and the text after its name — the `=`, the quotes
/// and the value — so a rewrite changes a name and nothing else.
struct Attribute<'a> {
    /// The whitespace before the attribute.
    gap: &'a str,
    name: &'a str,
    /// Everything after the name through the end of its value.
    tail: &'a str,
    /// The value between its quotes and where it starts in `tail`: a namespace declaration's URI, or
    /// the prefix list `mc:Ignorable` carries.
    value: (&'a str, usize),
}

/// The tag's name and the offset just past it, or the fault an empty tag states.
fn tag_name(inner: &str) -> Result<(&str, usize), quick_xml::Error> {
    let name_end = inner
        .find(|character: char| character.is_ascii_whitespace())
        .unwrap_or(inner.len());
    let name = &inner[..name_end];
    if name.is_empty() {
        return Err(quick_xml::Error::Syntax(SyntaxError::InvalidBangMarkup));
    }
    Ok((name, name_end))
}

/// One attribute starting at `at`, advancing `at` past it: `None` when the tag has no more.
fn next_attribute<'a>(
    inner: &'a str,
    at: &mut usize,
) -> Result<Option<Attribute<'a>>, quick_xml::Error> {
    let bytes = inner.as_bytes();
    let gap_start = *at;
    while *at < inner.len() && bytes[*at].is_ascii_whitespace() {
        *at += 1;
    }
    let gap = &inner[gap_start..*at];
    if *at == inner.len() {
        return Ok(None);
    }
    let name_start = *at;
    while *at < inner.len() && !bytes[*at].is_ascii_whitespace() && bytes[*at] != b'=' {
        *at += 1;
    }
    let attribute = &inner[name_start..*at];
    if attribute.is_empty() {
        return Err(quick_xml::Error::InvalidAttr(AttrError::ExpectedEq(*at)));
    }
    let mut probe = *at;
    while probe < inner.len() && bytes[probe].is_ascii_whitespace() {
        probe += 1;
    }
    if probe >= inner.len() || bytes[probe] != b'=' {
        return Err(quick_xml::Error::InvalidAttr(AttrError::ExpectedEq(*at)));
    }
    probe += 1;
    while probe < inner.len() && bytes[probe].is_ascii_whitespace() {
        probe += 1;
    }
    if probe >= inner.len() {
        return Err(quick_xml::Error::InvalidAttr(AttrError::ExpectedValue(
            probe,
        )));
    }
    if bytes[probe] != b'"' && bytes[probe] != b'\'' {
        // XML requires an attribute value to be quoted: a tag without quotes is not
        // well-formed, and this rewrite must not read it as if it were.
        return Err(quick_xml::Error::InvalidAttr(AttrError::UnquotedValue(
            probe,
        )));
    }
    let quote = bytes[probe];
    let value_start = probe + 1;
    let Some(found) = inner[value_start..].bytes().position(|byte| byte == quote) else {
        return Err(quick_xml::Error::InvalidAttr(AttrError::ExpectedQuote(
            inner.len(),
            quote,
        )));
    };
    let value = (&inner[value_start..value_start + found], value_start - *at);
    let value_end = value_start + found + 1;
    let tail_start = *at;
    *at = value_end;
    Ok(Some(Attribute {
        gap,
        name: attribute,
        tail: &inner[tail_start..value_end],
        value,
    }))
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
            Rewrite::Malformed(reason) => panic!("the part is not well-formed: {reason}"),
        }
    }

    /// The reason a part cannot be rewritten.
    fn unsafe_reason(part: &str) -> String {
        match canonicalise(part) {
            Rewrite::Unsafe(reason) => reason,
            Rewrite::Conventional => panic!("the part is conventional"),
            Rewrite::Rewritten(text) => panic!("the part is rewritten: {text}"),
            Rewrite::Malformed(reason) => panic!("the part is not well-formed: {reason}"),
        }
    }

    #[test]
    fn a_declaration_written_with_a_character_reference_is_rewritten_like_one_written_plainly() {
        // A walker unescapes a declaration's value, so it resolves `d:` as the Word namespace and
        // rewrites the names it binds. The rewrite must unescape it too: carrying the declaration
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
    fn qname_values_follow_renamed_prefixes_written_with_character_references_and_a_default() {
        const MC: &str = "http://schemas.openxmlformats.org/markup-compatibility/2006";
        let char_ref = format!(
            r#"<q:document xmlns:q="{WORD}" xmlns:m="{MC}" m:Ignorable="&#113;" m:ProcessContent="&#113;:p"><q:body/></q:document>"#
        );
        let out = rewritten(&char_ref);
        assert!(out.contains(r#"mc:Ignorable="w""#), "{out}");
        assert!(out.contains(r#"mc:ProcessContent="w:p""#), "{out}");
        let default = format!(
            r#"<document xmlns="{WORD}" xmlns:m="{MC}" m:ProcessContent="p"><body/></document>"#
        );
        let out = rewritten(&default);
        assert!(out.contains(r#"mc:ProcessContent="w:p""#), "{out}");
    }

    #[test]
    fn every_attribute_value_that_names_a_prefix_follows_the_renamed_declaration() {
        const MC: &str = "http://schemas.openxmlformats.org/markup-compatibility/2006";
        const A14: &str = "http://schemas.microsoft.com/office/drawing/2010/main";
        let xsi = vocabulary().namespaces.uri("xsi", 0);
        let part = format!(
            r#"<q:document xmlns:q="{WORD}" xmlns:s="{A14}" xmlns:m="{MC}" xmlns:x="{xsi}" m:ProcessContent="q:p s:*" m:PreserveElements="q:p" m:PreserveAttributes="q:a" m:MustUnderstand="s" x:type="q:p"><m:Choice Requires="s"/></q:document>"#
        );
        let out = rewritten(&part);
        for expected in [
            r#"mc:ProcessContent="w:p a14:*""#,
            r#"mc:PreserveElements="w:p""#,
            r#"mc:PreserveAttributes="w:a""#,
            r#"mc:MustUnderstand="a14""#,
            r#"xsi:type="w:p""#,
            r#"Requires="a14""#,
        ] {
            assert!(out.contains(expected), "{expected} in {out}");
        }
        // A QName whose namespace the engine does not know keeps its prefix and local name.
        let foreign =
            format!(r#"<q:document xmlns:q="{WORD}" xmlns:m="{MC}" m:ProcessContent="z:p"/>"#);
        assert!(
            rewritten(&foreign).contains(r#"mc:ProcessContent="z:p""#),
            "an unknown prefix is carried: {}",
            rewritten(&foreign)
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
    fn a_malformed_comment_or_bang_markup_is_refused_with_the_readers_fault() {
        for (part, expected) in [
            ("<!-->", "comment not closed"),
            ("<!--->", "comment not closed"),
            ("<!-- a -- b -->", "forbidden string `--`"),
            ("<!-- a --->", "forbidden string `--`"),
            ("<!x>", "unknown or missed symbol in markup"),
            ("<![CDATA[x", "CDATA not closed"),
            ("<?pi x", "processing instruction not closed"),
            ("<!DOCTYPE", "DOCTYPE not closed"),
            ("<!DOCTYPE>", "does not contain a name"),
        ] {
            match canonicalise(part) {
                Rewrite::Malformed(reason) => {
                    assert!(reason.contains(expected), "{part}: {reason}");
                }
                _ => panic!("{part} is malformed XML"),
            }
        }
    }

    /// The fault `inner`'s attributes state, if they are malformed.
    fn malformed_tag(inner: &str) -> Result<(), quick_xml::Error> {
        let (_, mut at) = tag_name(inner)?;
        while next_attribute(inner, &mut at)?.is_some() {}
        Ok(())
    }

    #[test]
    fn a_malformed_attribute_names_the_fault_it_states() {
        for (inner, expected) in [
            ("p a", "attribute key must be directly followed by `=`"),
            ("p a=", "must be followed by an attribute value"),
            ("p a=b", "attribute value must be enclosed"),
            (r#"p a="b"#, "missing closing quote"),
        ] {
            let error = malformed_tag(inner).expect_err("the tag is malformed");
            let reason = fault_text(error);
            assert!(reason.contains(expected), "{inner}: {reason}");
        }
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
        // as a declaration would bind a prefix the part never really stated.
        assert!(matches!(
            canonicalise(&format!(r"<p xmlns={WORD}/>")),
            Rewrite::Malformed(_)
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
        // The foreign `w` declaration and the renamed Word declaration both claim `w`: the part
        // cannot say both, so it is refused with the prefix and the foreign namespace.
        let part = format!(r#"<root xmlns:w="urn:other" xmlns:q="{WORD}"><q:r/></root>"#);
        let reason = unsafe_reason(&part);
        assert!(
            reason.contains('w') && reason.contains("urn:other"),
            "the reason names the prefix and the namespace: {reason}"
        );
    }

    #[test]
    fn a_used_conventional_prefix_bound_to_another_namespace_is_refused_with_the_reason() {
        let part = r#"<w:p xmlns:w="urn:other"><w:r/></w:p>"#;
        let reason = unsafe_reason(part);
        assert!(
            reason.contains('w') && reason.contains("urn:other"),
            "the reason names the prefix and the namespace: {reason}"
        );
    }

    #[test]
    fn an_unused_conventional_prefix_bound_to_another_namespace_is_carried_as_stated() {
        const SHEET: &str = "http://schemas.openxmlformats.org/spreadsheetml/2006/main";
        const XM: &str = "http://schemas.microsoft.com/office/excel/2006/main";
        let part = format!(
            r#"<q:worksheet xmlns:q="{SHEET}" xmlns:xm="urn:other"><q:sheetData><q:row r="1"/></q:sheetData><q:extLst><q:ext uri="a" xmlns:xm="{XM}"><xm:something/></q:ext></q:extLst></q:worksheet>"#
        );
        let out = rewritten(&part);
        assert!(
            out.starts_with(&format!(r#"<worksheet xmlns="{SHEET}""#)),
            "the worksheet is rewritten: {out}"
        );
        assert!(
            out.contains(r#"xmlns:xm="urn:other""#),
            "the unused declaration is carried as stated: {out}"
        );
        assert!(out.contains(&format!(r#"xmlns:xm="{XM}""#)), "{out}");
        assert!(out.contains("<xm:something/>"), "{out}");
        assert!(
            xml_well_formed(out.as_bytes()).is_ok(),
            "the rewritten part is well-formed: {out}"
        );
        assert!(matches!(canonicalise(&out), Rewrite::Conventional));
    }

    #[test]
    fn a_foreign_binding_shadowing_a_rewritten_prefix_is_refused_with_the_reason() {
        let part = format!(
            r#"<q:document xmlns:q="{WORD}"><q:body><wrapper xmlns:w="urn:other"><q:r/></wrapper></q:body></q:document>"#
        );
        let reason = unsafe_reason(&part);
        assert!(
            reason.contains('w') && reason.contains("urn:other"),
            "the reason names the shadowing prefix and namespace: {reason}"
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
    fn an_end_tag_with_no_start_is_malformed() {
        // A stray `</x>` is not well-formed XML: the rewrite cannot follow it. It must not pop the
        // document's own frame and answer a later element with a reason about a default that is not
        // there.
        const SHEET: &str = "http://schemas.openxmlformats.org/spreadsheetml/2006/main";
        let part = format!(r#"<x:worksheet xmlns:x="{SHEET}"></x><x:sheetData/></x:worksheet>"#);
        assert!(matches!(canonicalise(&part), Rewrite::Malformed(_)));
    }

    #[test]
    fn only_a_declaration_whose_value_cannot_be_unescaped_is_a_fault() {
        // Every other attribute is read by the walk itself, which reads a value it cannot unescape
        // as empty: naming the part malformed for one would refuse a document the reading still
        // shows.
        let value = quick_xml::events::BytesStart::from_content(r#"w:p w:val="&undefined;""#, 3);
        assert_eq!(
            Scopes::new().advance(&quick_xml::events::Event::Start(value)),
            Ok(())
        );
        let declaration =
            quick_xml::events::BytesStart::from_content(r#"w:p xmlns:x="&undefined;""#, 3);
        assert!(matches!(
            Scopes::new().advance(&quick_xml::events::Event::Start(declaration)),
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
            scopes.advance(&event).expect("a part within the bound");
            if matches!(
                event,
                quick_xml::events::Event::Start(_) | quick_xml::events::Event::Empty(_)
            ) {
                seen.push(scopes.uri("w").unwrap_or_default().to_owned());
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
        let start = quick_xml::events::BytesStart::from_content("w:p", 3);
        let start = quick_xml::events::Event::Start(start);
        let end = quick_xml::events::Event::End(quick_xml::events::BytesEnd::new("w:p"));
        while scopes.advance(&start).is_ok() {}
        assert_eq!(scopes.frames.len(), max_depth() + 1);
        scopes.advance(&end).expect("the refused element's end");
        scopes.advance(&end).expect("the next element's end");
        assert_eq!(
            scopes.frames.len(),
            max_depth() + 1,
            "the refused element had no frame to close"
        );
        while scopes.frames.len() > 1 {
            scopes.advance(&end).expect("an end");
        }
    }

    #[test]
    fn consuming_an_element_whose_open_was_refused_leaves_the_enclosing_scope() {
        let mut scopes = Scopes::new();
        let root_text = format!(r#"w:p xmlns:w="{WORD}""#);
        let root = quick_xml::events::BytesStart::from_content(&root_text, 3);
        scopes
            .advance(&quick_xml::events::Event::Start(root))
            .expect("the root opens within the bound");
        let start = quick_xml::events::BytesStart::from_content("w:p", 3);
        let start = quick_xml::events::Event::Start(start);
        while scopes.advance(&start).is_ok() {}
        assert_eq!(scopes.frames.len(), max_depth() + 1);
        scopes.consumed();
        assert_eq!(
            scopes.frames.len(),
            max_depth() + 1,
            "the refused element had no frame to close"
        );
        assert_eq!(scopes.carried_element("w:p").as_ref(), "w:p");
    }

    #[test]
    fn an_end_tag_after_an_empty_child_resolves_in_the_parent_scope() {
        // An empty child's declarations stay in scope for its own name and close before the next
        // event: the parent's end tag must not be resolved through them.
        let part = format!(
            r#"<q:document xmlns:q="{WORD}"><q:body><q:r xmlns:q="urn:other"/></q:body></q:document>"#
        );
        assert_eq!(
            rewritten(&part),
            format!(
                r#"<w:document xmlns:w="{WORD}"><w:body><q:r xmlns:q="urn:other"/></w:body></w:document>"#
            )
        );
    }

    #[test]
    fn a_retained_prefix_is_declared_where_the_value_names_it() {
        const MC: &str = "http://schemas.openxmlformats.org/markup-compatibility/2006";
        const SHEET: &str = "http://schemas.openxmlformats.org/spreadsheetml/2006/main";
        let same_tag = format!(
            r#"<q:document xmlns:q="{WORD}" xmlns:s="{SHEET}" xmlns:mc="{MC}" mc:Ignorable="s"><q:body/></q:document>"#
        );
        let out = rewritten(&same_tag);
        assert!(out.contains(r#"mc:Ignorable="s""#), "{out}");
        assert!(out.contains(&format!(r#"xmlns:s="{SHEET}""#)), "{out}");
        let descendant = format!(
            r#"<q:document xmlns:q="{WORD}" xmlns:s="{SHEET}" xmlns:mc="{MC}"><q:body mc:Ignorable="s"/></q:document>"#
        );
        let out = rewritten(&descendant);
        assert!(out.contains(r#"mc:Ignorable="s""#), "{out}");
        assert!(out.contains(&format!(r#"xmlns:s="{SHEET}""#)), "{out}");
        let value_rewritten = format!(
            r#"<q:document xmlns:q="{WORD}" xmlns:s="{SHEET}" xmlns:mc="{MC}" mc:Ignorable="s" xmlns:d="http://schemas.microsoft.com/office/word/2010/wordml" mc:ProcessContent="d:body"><q:body/></q:document>"#
        );
        let out = rewritten(&value_rewritten);
        assert!(out.contains(r#"mc:ProcessContent="w14:body""#), "{out}");
        assert!(out.contains(&format!(r#"xmlns:s="{SHEET}""#)), "{out}");
        assert!(xml_well_formed(out.as_bytes()).is_ok(), "{out}");
    }

    #[test]
    fn a_text_fault_the_scan_cannot_follow_is_malformed() {
        for part in [
            format!(
                r#"<w:document xmlns:w="{WORD}"><w:body><w:t>a & b</w:t></w:body></w:document>"#
            ),
            format!(
                r#"<w:document xmlns:w="{WORD}"><w:body><w:t>&amp b</w:t></w:body></w:document>"#
            ),
            format!(
                r#"<w:document xmlns:w="{WORD}"><w:body><w:p w:val=unquoted/></w:body></w:document>"#
            ),
        ] {
            assert!(
                matches!(canonicalise(&part), Rewrite::Malformed(_)),
                "the part is malformed: {part}"
            );
        }
    }

    #[test]
    fn consuming_a_subtree_closes_its_scope_at_once() {
        let mut scopes = Scopes::new();
        let start = quick_xml::events::BytesStart::from_content("w:p", 3);
        scopes
            .advance(&quick_xml::events::Event::Start(start))
            .expect("an open within the bound");
        assert!(scopes.still_open());
        scopes.consumed();
        assert!(!scopes.still_open());
    }
}
