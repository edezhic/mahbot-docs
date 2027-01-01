//! One package part as its element tree, read under the vocabulary's nesting bound.
//!
//! The Word and PowerPoint arms read their parts through this tree: an element's name, its
//! attributes, its children and the text it holds. The workbook arm streams its own parts instead —
//! a worksheet may hold a million rows, and a tree of them is a tree nobody needs — so it shares this
//! module's character-reference resolution and nothing else. The tree is built iteratively, so
//! reading a part cannot exhaust the stack; a part that nests past
//! [`xml_element_depth_max`](crate::vocabulary::Limits::xml_element_depth_max) — the same bound the
//! reading applies to a package — is read down to the bound and the subtrees below it are left out,
//! and a part that holds more elements than
//! [`part_elements_max`](crate::vocabulary::RenderBounds::part_elements_max) is refused, because a
//! node is far larger than the element that states it and a part of empty elements would otherwise
//! allocate its way past what the package bound already allowed. A part the package cut short answers
//! the elements it reached, and the arm names the cut with the part ([`crate::support::xml_cut_short`]
//! states why a reader answers a cut part that way and a writer refuses it); a part holding a chunk
//! that is not valid UTF-8 answers what it states around the hole, which the arm names with the part
//! too ([`crate::support::step`]).
//!
//! A name is stored in the spelling [`crate::names`] answers for it, so a name the engine does not
//! recognise is carried and can never equal a conventional one.

use quick_xml::Reader;
use quick_xml::events::{BytesStart, Event};

use crate::names::{Fault, Scopes};
use crate::support::{Step, step};
use crate::vocabulary::vocabulary;

/// One element of a part: its name, its attributes and its children, with the text it holds.
///
/// Its name and its attributes' names are the ones [`crate::names`] answers for them.
#[derive(Default, Clone, PartialEq)]
pub(crate) struct Node {
    pub(crate) name: String,
    attributes: Vec<(String, String)>,
    pub(crate) children: Vec<Node>,
    pub(crate) text: String,
}

impl Node {
    /// An attribute's value, by the name [`crate::names`] answers for it.
    pub(crate) fn attribute(&self, name: &str) -> Option<&str> {
        self.attributes
            .iter()
            .find(|(attribute, _)| attribute == name)
            .map(|(_, value)| value.as_str())
    }

    /// Every attribute, by the name [`crate::names`] gives it.
    pub(crate) fn attributes(&self) -> impl Iterator<Item = (&str, &str)> {
        self.attributes
            .iter()
            .map(|(name, value)| (name.as_str(), value.as_str()))
    }

    /// The first child of this name.
    pub(crate) fn child(&self, name: &str) -> Option<&Node> {
        self.children.iter().find(|child| child.name == name)
    }

    /// A copy of this node with `children` in place of its own.
    pub(crate) fn with_children(&self, children: Vec<Node>) -> Node {
        Node {
            name: self.name.clone(),
            attributes: self.attributes.clone(),
            children,
            text: self.text.clone(),
        }
    }

    /// Every child of this name, in order.
    pub(crate) fn children_named<'a>(
        &'a self,
        name: &'a str,
    ) -> impl Iterator<Item = &'a Node> + 'a {
        self.children.iter().filter(move |child| child.name == name)
    }

    /// Whether an element of this name stands anywhere below this one.
    pub(crate) fn holds(&self, name: &str) -> bool {
        self.children
            .iter()
            .any(|child| child.name == name || child.holds(name))
    }

    /// The first element of this name anywhere below this one.
    pub(crate) fn find(&self, name: &str) -> Option<&Node> {
        self.find_with_skip(None, name)
    }

    /// The first element of this name anywhere below this one, skipping an element named `skip`
    /// and its content: what a shape holds is its own, never its text box's content.
    pub(crate) fn find_skipping(&self, skip: &str, name: &str) -> Option<&Node> {
        self.find_with_skip(Some(skip), name)
    }

    fn find_with_skip(&self, skip: Option<&str>, name: &str) -> Option<&Node> {
        for child in &self.children {
            if skip == Some(child.name.as_str()) {
                continue;
            }
            if child.name == name {
                return Some(child);
            }
            if let Some(found) = child.find_with_skip(skip, name) {
                return Some(found);
            }
        }
        None
    }
}

impl crate::writing::docx::layout::read::Geometry for Node {
    fn attribute(&self, name: &str) -> Option<&str> {
        Node::attribute(self, name)
    }

    fn child(&self, name: &str) -> Option<&Self> {
        Node::child(self, name)
    }
}

/// Why a part was not read: its bytes are not readable XML, or it holds more elements than the
/// element bound — two different answers, so the arm that asked can name the one it got.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum TreeError {
    /// The bytes are not XML this reader can follow, with the fault the reader found — the sentence
    /// the arm prints names the part and what is wrong with it.
    Unreadable(String),
    /// The part holds more elements than
    /// [`part_elements_max`](crate::vocabulary::RenderBounds::part_elements_max).
    TooMany,
}

/// What a part's tree left out, so the arm that asked can name it: a part that nests past the depth
/// bound is read down to it, a part cut short answers the elements it reached, and one holding a
/// chunk that is not valid UTF-8 answers what it states around the hole. None is a part this reader
/// could not follow, so none decides whether the package is a document at all.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) struct Clipped {
    /// The part nests past
    /// [`xml_element_depth_max`](crate::vocabulary::Limits::xml_element_depth_max), so the content
    /// below the bound is left out.
    pub(crate) depth: bool,
    /// The part stops before the end of its bytes, so the content after that point is left out.
    pub(crate) cut: bool,
    /// A chunk of the part is not valid UTF-8, so the content it stated is left out and the content
    /// around it is read.
    pub(crate) lost_chunk: bool,
}

/// Read a part into its element tree, and what the tree left out: a part that nests past the depth
/// bound is read down to it and the subtrees below it are left out, because a part that nests past
/// the bound is still a part whose shallow content a page can show — and the arm names the
/// bound rather than passing the document off as one it cannot read. A part the package cut short
/// answers the elements it does carry, and the arm names the cut with the part; one holding a chunk
/// that is not valid UTF-8 answers the elements around it, and the arm names the hole with the part.
///
/// # Errors
///
/// Its bytes are not readable XML, or it holds more elements than the element bound.
pub(crate) fn tree(bytes: &[u8]) -> Result<(Node, Clipped), TreeError> {
    tree_within(bytes, vocabulary().render.part_elements_max)
}

/// [`tree`] with its element bound stated by the caller, so a test proves it without allocating what
/// it exists to prevent. The depth bound is [`Scopes`]' own — the same one the reading applies — so
/// there is one statement of it for every part either half walks.
#[expect(
    clippy::too_many_lines,
    reason = "one walk of a part, with a line for each bound it can reach and the reason it refuses \
              the part with"
)]
fn tree_within(bytes: &[u8], elements_max: usize) -> Result<(Node, Clipped), TreeError> {
    let mut reader = Reader::from_reader(bytes);
    reader.config_mut().trim_text(false);
    let mut buffer = Vec::new();
    let mut stack: Vec<Node> = vec![Node::default()];
    let mut scopes = Scopes::new();
    // Every element costs a node whether it is empty or not, and a node is far larger than the tag
    // that states it: the count is bounded so a part of empty elements cannot allocate its way past
    // what the package bound already allowed.
    let mut elements = 0_usize;
    // How deep the reader is inside a subtree left out for nesting past the bound: its elements are
    // walked over rather than built, so what they would have cost is never allocated.
    let mut skipped = 0_usize;
    let mut clipped = Clipped::default();
    loop {
        match step(&mut reader, &mut buffer) {
            Step::Event(event) => {
                let fault = scopes.advance(&event);
                match &event {
                    Event::Start(start) => {
                        if skipped > 0 {
                            skipped += 1;
                        } else {
                            match fault {
                                Ok(()) => {
                                    elements += 1;
                                    if elements > elements_max {
                                        return Err(TreeError::TooMany);
                                    }
                                    stack.push(element(&scopes, start));
                                }
                                // A part that nests past the bound is still a part whose shallow
                                // content a page can show: what stands below the bound is walked
                                // over rather than built, and the arm names the bound rather than
                                // passing the document off as one it cannot read.
                                Err(Fault::TooDeep) => {
                                    clipped.depth = true;
                                    skipped = 1;
                                }
                                Err(Fault::Malformed(reason)) => {
                                    return Err(TreeError::Unreadable(reason));
                                }
                            }
                        }
                    }
                    Event::Empty(start) => {
                        if skipped == 0 {
                            match fault {
                                Ok(()) => {
                                    elements += 1;
                                    if elements > elements_max {
                                        return Err(TreeError::TooMany);
                                    }
                                    let node = element(&scopes, start);
                                    if let Some(parent) = stack.last_mut() {
                                        parent.children.push(node);
                                    }
                                }
                                Err(Fault::TooDeep) => {
                                    clipped.depth = true;
                                }
                                Err(Fault::Malformed(reason)) => {
                                    return Err(TreeError::Unreadable(reason));
                                }
                            }
                        }
                    }
                    Event::End(_) => {
                        if skipped > 0 {
                            skipped -= 1;
                        } else if stack.len() > 1 {
                            let node = stack.pop().expect("a node to close");
                            if let Some(parent) = stack.last_mut() {
                                parent.children.push(node);
                            }
                        }
                    }
                    Event::Text(text) => {
                        if skipped == 0
                            && let Some(node) = stack.last_mut()
                        {
                            node.text.push_str(&text.xml11_content());
                        }
                    }
                    Event::CData(data) => {
                        if skipped == 0
                            && let Some(node) = stack.last_mut()
                        {
                            node.text.push_str(data.as_ref());
                        }
                    }
                    Event::GeneralRef(reference) => {
                        if skipped == 0
                            && let Some(node) = stack.last_mut()
                            && let Some(character) = entity(reference)
                        {
                            node.text.push(character);
                        }
                    }
                    Event::Eof => break,
                    _ => {}
                }
            }
            Step::LostChunk => clipped.lost_chunk = true,
            // A part cut short — inside a tag, or at an element boundary — answers the elements it
            // does carry, as the reading of the same bytes does; only a fault that is no cut is a
            // part this reader cannot follow.
            Step::Cut => {
                clipped.cut = true;
                break;
            }
            Step::Malformed(reason) => return Err(TreeError::Unreadable(reason)),
        }
        buffer.clear();
    }
    // A part cut short leaves its elements open, each the child of the one before it: they are folded
    // into the tree, and the first child of the document's own node is the root — so the arm reads
    // what the part does state rather than being handed an inner element and answering that the
    // document has no page. A part that ends with an element open is a part cut at an element
    // boundary, which the reader reports as a document that simply ends: the fold is what tells the
    // two apart, as the reading's own count of open elements does. A lost chunk may have taken the
    // end tag with it, so the shared rule decides whether the open element is a cut.
    clipped.cut = crate::support::cut_short(clipped.cut, &scopes, clipped.lost_chunk);
    while stack.len() > 1 {
        let child = stack.pop().expect("an open element");
        if let Some(parent) = stack.last_mut() {
            parent.children.push(child);
        }
    }
    let root = stack
        .pop()
        .and_then(|mut document| document.children.drain(..).next())
        .unwrap_or_default();
    Ok((root, clipped))
}

/// The character a general reference stands for: a character reference, or one of the five
/// predefined entities the XML specification states, resolved by the XML reader's own table so a
/// part is decoded the same way here and in the workbook reader.
pub(crate) fn entity(reference: &quick_xml::events::BytesRef<'_>) -> Option<char> {
    if let Ok(Some(character)) = reference.resolve_char_ref() {
        return Some(character);
    }
    let resolved = quick_xml::escape::resolve_predefined_entity(reference.as_ref())?;
    resolved.chars().next()
}

/// One element, from its start tag: its name and its attributes in the vocabulary's conventional
/// spelling, with the character references an attribute states — the bullet character the writer
/// writes as `&#x2022;` — decoded. A namespace declaration is not an attribute of the element and is
/// not kept: [`Scopes`] has already read it. The writer's own tree reader builds its nodes the same
/// way in `writing::docx::layout::read`; the two node types are separate, so the short walk is
/// stated once beside each rather than shared.
pub(crate) fn element(scopes: &Scopes, start: &BytesStart<'_>) -> Node {
    let mut node = Node {
        name: scopes.element(start.name().as_ref()),
        ..Node::default()
    };
    for attribute in start.attributes().with_checks(false).flatten() {
        let key = attribute.key.as_ref();
        if crate::names::is_declaration(key) {
            continue;
        }
        node.attributes.push((
            scopes.attribute(key),
            crate::support::value(&attribute).unwrap_or_default(),
        ));
    }
    node
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_part_nested_past_the_bound_is_clipped_and_says_so() {
        let bound = vocabulary().limits.xml_element_depth_max;
        let mut deep = String::from("<a>");
        for _ in 0..bound {
            deep.push_str("<a>");
        }
        deep.push_str("<b>deep</b>");
        for _ in 0..=bound {
            deep.push_str("</a>");
        }
        let (node, clipped) = tree(deep.as_bytes()).expect("a part");
        assert!(
            clipped.depth,
            "the bound is applied, and the clip is stated"
        );
        assert!(
            node.find("{}b").is_none(),
            "what stands below the bound is left out"
        );
        let mut shallow = String::new();
        for _ in 0..bound - 2 {
            shallow.push_str("<a>");
        }
        shallow.push_str("<b>deep</b>");
        for _ in 0..bound - 2 {
            shallow.push_str("</a>");
        }
        let (node, clipped) = tree(shallow.as_bytes()).expect("a part");
        assert!(!clipped.depth, "just inside it reads whole");
        assert!(
            node.find("{}b").is_some(),
            "and everything below it is kept"
        );
        // An empty element at the bound is kept; one past it is left out like a subtree is: it
        // pushes no frame of its own, so a tree that kept it would resolve its name against its
        // parent's declarations.
        let mut empty_at_the_bound = String::new();
        for _ in 0..bound - 1 {
            empty_at_the_bound.push_str("<a>");
        }
        empty_at_the_bound.push_str("<b/>");
        for _ in 0..bound - 1 {
            empty_at_the_bound.push_str("</a>");
        }
        let (node, clipped) = tree(empty_at_the_bound.as_bytes()).expect("a part");
        assert!(!clipped.depth, "an empty element at the bound is read");
        assert!(node.find("{}b").is_some(), "and it is kept");
        let mut empty_past_the_bound = String::new();
        for _ in 0..bound {
            empty_past_the_bound.push_str("<a>");
        }
        empty_past_the_bound.push_str("<b/>");
        for _ in 0..bound {
            empty_past_the_bound.push_str("</a>");
        }
        let (node, clipped) = tree(empty_past_the_bound.as_bytes()).expect("a part");
        assert!(
            clipped.depth,
            "the bound is applied to an empty element too"
        );
        assert!(node.find("{}b").is_none(), "and it is left out");
    }

    #[test]
    fn a_name_is_matched_by_its_namespace_and_local_name() {
        const WORD: &str = "http://schemas.openxmlformats.org/wordprocessingml/2006/main";
        // The same part spelled with another prefix builds the same tree, and the conventional
        // prefix is the name it is asked for by.
        let conventional = format!(r#"<w:p xmlns:w="{WORD}"><w:r w:val="x"/></w:p>"#);
        let renamed = format!(r#"<q:p xmlns:q="{WORD}"><q:r q:val="x"/></q:p>"#);
        for part in [conventional.as_bytes(), renamed.as_bytes()] {
            let (node, _) = tree(part).expect("a part");
            assert_eq!(node.name, "w:p");
            assert_eq!(
                node.child("w:r").and_then(|run| run.attribute("w:val")),
                Some("x")
            );
        }
        // An element with no prefix is in the default namespace in scope.
        let (node, _) = tree(format!(r#"<p xmlns="{WORD}"><r/></p>"#).as_bytes()).expect("a part");
        assert_eq!(node.name, "w:p");
        assert!(node.child("w:r").is_some());
        // An attribute with no prefix is in no namespace, whatever the default declaration states.
        let (node, _) = tree(format!(r#"<p xmlns="{WORD}" val="x"/>"#).as_bytes()).expect("a part");
        assert_eq!(node.attribute("val"), Some("x"));
        assert_eq!(node.attribute("w:val"), None);
        // A namespace the vocabulary does not state is never matched as a conventional one: it is
        // carried in Clark notation, and so is a conventional prefix bound to another namespace.
        for part in [
            r#"<q:p xmlns:q="urn:other"/>"#,
            r#"<w:p xmlns:w="urn:other"/>"#,
        ] {
            let (node, _) = tree(part.as_bytes()).expect("a part");
            assert_eq!(node.name, "{urn:other}p");
            assert!(
                node.child("w:p").is_none(),
                "another namespace is not this one"
            );
        }
        // An element whose prefix the part never binds is in no namespace at all: it is carried as
        // `{}` and the spelling the part gives it, so an undeclared `w:` prefix is not the Word
        // namespace either, and neither is an attribute the part spells that way.
        let (node, _) = tree(br#"<w:p xmlns:x="urn:other" w:val="x"/>"#).expect("a part");
        assert_eq!(node.name, "{}w:p");
        assert_eq!(node.attribute("{}w:val"), Some("x"));
        assert_eq!(
            node.attribute("w:val"),
            None,
            "an unbound prefix is not Word's"
        );
        assert!(node.child("w:p").is_none());
    }

    #[test]
    fn a_part_cut_short_answers_its_outermost_element_and_states_the_cut() {
        // A part that stops with its elements open still states the element it began with, and the
        // tree says it was cut: handing the arm an inner element would make it answer that the
        // document has no page, and answering the shortened tree as everything would leave the
        // content past the cut unnamed.
        let (node, clipped) = tree(concat!(
            r#"<w:document xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main">"#,
            "<w:body><w:p/>",
        )
        .as_bytes())
        .expect("a part");
        assert_eq!(node.name, "w:document");
        assert!(node.child("w:body").is_some());
        assert!(clipped.cut, "the cut is stated with the tree it shortened");
    }

    #[test]
    fn a_part_holding_more_elements_than_the_bound_is_refused() {
        // The bound is passed small: a test that built the million nodes the real bound allows would
        // allocate exactly what the bound exists to prevent.
        assert_eq!(
            tree_within(br"<a/><a/><a/><a/>", 3).err(),
            Some(TreeError::TooMany),
            "the element bound is applied, and named as the bound"
        );
        assert!(tree_within(br"<a/><a/><a/>", 3).is_ok(), "inside it reads");
    }
}
