//! The deck's own layouts, as the writer sees them.
//!
//! A new slide is built on a layout the presentation already carries: the layout names the
//! placeholders the slide may fill, and the master behind it may state the frame the layout leaves
//! out. [`Layouts::of`] reads the deck through [`crate::deck::layouts`], the one traversal the
//! reading and the renderer use too, so the writer's position and name for a layout are the
//! reading's own.
//!
//! A layout's placeholders are the `p:sp` children of `p:sldLayout/p:cSld/p:spTree` that carry a
//! `p:ph`. The model keeps the `p:ph` element the schema states, self-closed and with its values
//! escaped, so a slide built here copies the layout's own placeholder rather than inventing one and
//! cannot inherit markup from it, and it records whether the layout or its master states a frame and
//! whether either states any typography for a title: a placeholder nothing frames is placed by the
//! engine, and a title nothing styles is given the engine's own typography.
//!
//! What the model does not do: it reads no shape a layout draws beyond its placeholders and it does
//! not resolve the typography or colour a layout and its master inherit from one another — it only
//! records whether either states any.

use std::borrow::Cow;
use std::collections::HashMap;
use std::fmt::Write as _;

use serde_json::Value;

use super::super::{code_units, interpolated, quoted_name, stringified};
use super::Editor;
use super::draw::{BODY_PLACEHOLDER, BODY_SHAPE, TITLE_PLACEHOLDER, TITLE_SHAPE};
use crate::deck::{self, Listed};
use crate::operation::Failure;
use crate::support::{counted, one_line};
use crate::vocabulary::vocabulary;
use crate::writing::xml;

/// The format's own word for a `p:ph` that states no type: the object placeholder, which the
/// schema defaults to `obj` and a producer may write as a bare `<p:ph/>`.
const OBJECT_PLACEHOLDER: &str = "object";

/// The attributes the schema states on a `p:ph`, in the order a produced part writes them.
const PLACEHOLDER_ATTRIBUTES: &[&str] = &["type", "orient", "sz", "idx", "hasCustomPrompt"];

/// Every layout the deck carries, in the order the reading lists them, with the position it gives
/// each. A deck that carries none is read as the engine's own layout, so a new slide still has the
/// title and body the engine places itself.
pub(super) struct Layouts {
    entries: Vec<Layout>,
}

/// One layout the deck lists: its own entry, or the engine's fallback when the deck carries none,
/// with the placeholders a new slide may fill.
pub(super) struct Layout {
    listed: Option<Listed>,
    /// The placeholders a new slide may fill. A layout that states none is read as the engine's own
    /// title and body, which take the frame and typography a same-family master placeholder states
    /// and are otherwise placed and styled by the engine: a blank layout is a canvas, not a refusal —
    /// every deck this engine creates has one.
    placeholders: Vec<Placeholder>,
}

/// One placeholder a layout states: its `p:ph` element, its type and idx, the shape's own name, and
/// whether a frame and the title's typography are stated for it by the layout or its master. The
/// element and the name are held as a produced part spells them, so neither can carry markup into a
/// slide.
pub(super) struct Placeholder {
    element: String,
    kind: Option<String>,
    idx: Option<String>,
    name: Option<String>,
    framed: bool,
    title_styled: bool,
}

/// The placeholders a blank layout is read as: the title and body this engine offers when a layout
/// states none. A placeholder takes the frame a same-family master placeholder states and, for the
/// title, the typography the master's placeholder or its `p:titleStyle` states; otherwise the engine
/// places and styles it. A deck this engine creates states no master placeholder, but its
/// `p:titleStyle` states 44 pt, so a slide added to one is drawn at the deck's own title size.
fn engine_placeholders(master: &[Placeholder], master_title_style: bool) -> Vec<Placeholder> {
    [
        (TITLE_PLACEHOLDER, Some("title"), None, TITLE_SHAPE),
        (BODY_PLACEHOLDER, Some("body"), Some("1"), BODY_SHAPE),
    ]
    .into_iter()
    .map(|(element, kind, idx, name)| {
        Placeholder {
            element: element.to_string(),
            kind: kind.map(str::to_string),
            idx: idx.map(str::to_string),
            name: Some(name.to_string()),
            framed: false,
            title_styled: false,
        }
        .inheriting(master, master_title_style)
    })
    .collect()
}

/// A layout chosen for a new slide, whether the caller named it or took the deck's default, and how
/// many layouts the deck carries under the name the caller gave when more than one does.
pub(super) struct Chosen<'a> {
    pub(super) layout: &'a Layout,
    pub(super) defaulted: bool,
    pub(super) duplicated: Option<usize>,
}

/// The writer's package as the shared layout traversal reads it. Each part is peeked, the way the
/// presentation arms read the parts they address, and its bytes kept, so the layout and
/// master parts the traversal names are read once. The bytes read are charged to the call's
/// edit-work budget by [`Layouts::of`], and the traversal stops reading once they would exceed it, so
/// a crafted deck with a huge master or theme is bounded where it matters.
struct Source<'a> {
    editor: &'a Editor,
    units: usize,
    over: bool,
    /// Each part the traversal read, as the package holds it: the traversal scans a part's bytes, so
    /// a hole in one is seen rather than replaced, and [`Layouts::of`] reads the facts it needs as
    /// text.
    parts: HashMap<String, Option<Vec<u8>>>,
}

impl<'a> Source<'a> {
    fn new(editor: &'a Editor) -> Self {
        Self {
            editor,
            units: 0,
            over: false,
            parts: HashMap::new(),
        }
    }
}

impl deck::Parts for Source<'_> {
    fn part(&mut self, name: &str) -> Option<Cow<'_, [u8]>> {
        if self.over {
            return None;
        }
        if !self.parts.contains_key(name) {
            let bytes = self.editor.peek_bytes(name).map(<[u8]>::to_vec);
            if let Some(bytes) = &bytes {
                self.units = self
                    .units
                    .saturating_add(code_units(&String::from_utf8_lossy(bytes)));
                self.over = self
                    .editor
                    .work()
                    .saturating_add(u64::try_from(self.units).unwrap_or(u64::MAX))
                    > vocabulary().limits.edit_work_max_code_units;
            }
            self.parts.insert(name.to_string(), bytes);
        }
        self.parts
            .get(name)
            .and_then(Option::as_deref)
            .map(Cow::Borrowed)
    }

    fn holds(&mut self, name: &str) -> bool {
        self.editor.holds(name)
    }

    fn names(&mut self) -> Vec<String> {
        self.editor.part_names()
    }
}

/// The facts a layout inherits from its master, read once per master part: the placeholders the
/// master states and whether its `p:txStyles` styles the title.
struct Master {
    placeholders: Vec<Placeholder>,
    title_styled: bool,
}

impl Master {
    fn of(xml_text: &str) -> Self {
        Self {
            placeholders: placeholders(xml_text),
            title_styled: xml::first_element(xml_text, "p:txStyles")
                .is_some_and(|styles| states_title_style(&styles.text)),
        }
    }
}

impl Layouts {
    /// The deck's layouts, or the engine's own when it carries none.
    ///
    /// # Errors
    ///
    /// The work of reading the presentation, its masters and the layout parts takes the call past
    /// its edit-work budget.
    pub(super) fn of(editor: &mut Editor) -> Result<Self, Failure> {
        use crate::deck::Parts as _;
        let mut source = Source::new(editor);
        let listed = deck::layouts(&mut source);
        // A layout's master is resolved by asking whether the package holds it, so the traversal
        // reads no master's bytes; read each one here, through the same charged source, so the facts
        // below are read once per master part.
        for part in listed.iter().filter_map(|item| item.master.as_deref()) {
            let _ = source.part(part);
        }
        let Source { units, parts, .. } = source;
        editor.charge(units)?;
        // Every part the traversal listed is one it read, and the budget was charged above, so each
        // listed part's bytes are here. A state that contradicts that is a defect in the engine, not
        // in the request: answering one keeps a crafted deck a refusal rather than a shifted layout.
        // The facts below are read as text, which is the conversion this half makes where it needs
        // one: the traversal scans the package's bytes, and the tree reader takes a part's text.
        let mut masters: HashMap<String, Master> = HashMap::new();
        for item in &listed {
            let Some(part) = &item.master else {
                continue;
            };
            if masters.contains_key(part) {
                continue;
            }
            let Some(bytes) = parts.get(part).and_then(Option::as_deref) else {
                return Err(Failure::engine());
            };
            masters.insert(part.clone(), Master::of(&String::from_utf8_lossy(bytes)));
        }
        let mut entries: Vec<Layout> = Vec::with_capacity(listed.len());
        for item in listed {
            let Some(bytes) = parts.get(&item.part).and_then(Option::as_deref) else {
                return Err(Failure::engine());
            };
            let layout_xml = String::from_utf8_lossy(bytes);
            let facts = item.master.as_ref().and_then(|part| masters.get(part));
            let master = facts.map_or(&[][..], |facts| facts.placeholders.as_slice());
            let master_title_style = facts.is_some_and(|facts| facts.title_styled);
            let mut placeholders: Vec<Placeholder> = placeholders(&layout_xml)
                .into_iter()
                .map(|placeholder| placeholder.inheriting(master, master_title_style))
                .collect();
            if placeholders.is_empty() {
                placeholders = engine_placeholders(master, master_title_style);
            }
            entries.push(Layout {
                listed: Some(item),
                placeholders,
            });
        }
        if entries.is_empty() {
            entries.push(Layout {
                listed: None,
                placeholders: engine_placeholders(&[], false),
            });
        }
        Ok(Self { entries })
    }

    /// The layout a call names, or the deck's default when it names none.
    ///
    /// # Errors
    ///
    /// The deck carries no layout and the call names one, or it lists none under the requested
    /// name or position.
    pub(super) fn resolve(&self, value: Option<&Value>) -> Result<Chosen<'_>, Failure> {
        // `of` states at least the engine's own layout, so a resolved list is never empty.
        let Some(first) = self.entries.first() else {
            return Err(Failure::engine());
        };
        if first.is_engine() {
            if value.is_some_and(|value| !value.is_null()) {
                return Err(Failure::usage(
                    vocabulary().marks.get("edit_pptx_no_layout").to_string(),
                ));
            }
            return Ok(Chosen {
                layout: first,
                defaulted: true,
                duplicated: None,
            });
        }
        match value {
            Some(Value::String(name)) => self.by_name(name),
            Some(Value::Number(_)) => self.by_position(value),
            Some(other) if !other.is_null() => Err(Failure::usage(vocabulary().marks.format(
                "edit_pptx_layout_type",
                &[("value", &stringified(Some(other)))],
            ))),
            _ => Ok(Chosen {
                layout: first,
                defaulted: true,
                duplicated: None,
            }),
        }
    }

    /// The layout whose `p:cSld/@name` is `name`. A name the deck gives two layouts resolves to the
    /// first, and the answer says how many carry it, since the name alone cannot pick between them.
    fn by_name(&self, name: &str) -> Result<Chosen<'_>, Failure> {
        let mut matching = self
            .entries
            .iter()
            .filter(|layout| layout.name() == Some(name));
        let Some(layout) = matching.next() else {
            let layouts = self
                .entries
                .iter()
                .filter_map(Layout::listed)
                .map(Listed::entry)
                .collect::<Vec<_>>()
                .join(", ");
            return Err(Failure::usage(vocabulary().marks.format(
                "edit_pptx_no_layout_named",
                &[("name", &quoted_name(name)), ("layouts", &layouts)],
            )));
        };
        let count = 1 + matching.count();
        Ok(Chosen {
            layout,
            defaulted: false,
            duplicated: (count > 1).then_some(count),
        })
    }

    /// The layout at the requested 1-based position.
    fn by_position(&self, value: Option<&Value>) -> Result<Chosen<'_>, Failure> {
        let position = super::positive_index(value);
        if let Some(layout) = position.and_then(|position| self.entries.get(position - 1)) {
            return Ok(Chosen {
                layout,
                defaulted: false,
                duplicated: None,
            });
        }
        Err(Failure::usage(vocabulary().marks.format(
            "edit_pptx_no_layout_position",
            &[
                ("position", &interpolated(value)),
                ("count", &self.entries.len().to_string()),
            ],
        )))
    }
}

impl Layout {
    /// Whether this is the engine's own fallback, for a deck that carries no layout.
    pub(super) fn is_engine(&self) -> bool {
        self.listed.is_none()
    }

    /// The layout's part, or `None` for the engine's own fallback.
    pub(super) fn part(&self) -> Option<&str> {
        self.listed.as_ref().map(|listed| listed.part.as_str())
    }

    /// The layout's title placeholder: the one whose `p:ph/@type` is `title` or `ctrTitle`.
    pub(super) fn title(&self) -> Option<&Placeholder> {
        self.placeholders
            .iter()
            .find(|placeholder| placeholder.is_title())
    }

    /// The layout's content placeholders, in the order the layout states them: the ones bullets may
    /// go in, whose `p:ph/@type` is `body`, `obj`, `subTitle`, or states no type at all.
    pub(super) fn content(&self) -> Vec<&Placeholder> {
        self.placeholders
            .iter()
            .filter(|placeholder| placeholder.is_content())
            .collect()
    }

    /// The deck's entry for this layout, or `None` for the engine's own fallback layout, which the
    /// deck does not list: every sentence that states a layout's position or name is reached only for
    /// a layout the deck carries.
    pub(super) fn listed(&self) -> Option<&Listed> {
        self.listed.as_ref()
    }

    /// The name `p:cSld/@name` gives the layout, when it states one.
    fn name(&self) -> Option<&str> {
        self.listed
            .as_ref()
            .and_then(|listed| listed.name.as_deref())
    }

    /// The refusal a title meets on a layout that states no title placeholder.
    pub(super) fn no_title(&self) -> Failure {
        self.missing("edit_pptx_layout_no_title")
    }

    /// The refusal bullets meet on a layout that states no content placeholder.
    pub(super) fn no_body(&self) -> Failure {
        self.missing("edit_pptx_layout_no_body")
    }

    /// The refusal a layout that states placeholders but not the kind the content needs answers. The
    /// engine's own layout always offers a title and a body, so a layout that lacks one is one the
    /// deck lists: reaching the other case is a defect in the engine, not in the request.
    fn missing(&self, key: &str) -> Failure {
        let Some(listed) = self.listed.as_ref() else {
            return Failure::engine();
        };
        listed.missing(key, &self.placeholders_spelling())
    }

    /// The note a slide records about the layout it was built on: the deck's default it took, or
    /// that the deck carries no layout and the engine placed the slide itself.
    pub(super) fn used_note(&self) -> String {
        let Some(listed) = self.listed.as_ref() else {
            return vocabulary().marks.get("edit_pptx_layout_none").to_string();
        };
        vocabulary().marks.format(
            "edit_pptx_layout_used",
            &[
                ("position", &listed.position.to_string()),
                ("name", &listed.quoted_name()),
            ],
        )
    }

    /// Every placeholder the layout states, by its `p:ph`: the type when stated, then the idx when
    /// stated, separated by a space.
    fn placeholders_spelling(&self) -> String {
        self.placeholders
            .iter()
            .map(Placeholder::spelling)
            .collect::<Vec<_>>()
            .join(", ")
    }
}

/// The sentences the writer's own answers print about a layout, which only a layout the deck lists
/// can answer: the engine's own fallback layout states no position and no name, and no sentence that
/// states either is reached for it. The list entry both halves print is [`Listed::entry`], which
/// lives with the type.
impl Listed {
    /// The name as the answer quotes it in prose: the deck's own, quoted, or the vocabulary's
    /// `(no name)` as it stands.
    fn quoted_name(&self) -> String {
        self.name.as_deref().map_or_else(
            || self.display_name().to_string(),
            super::super::quoted_name,
        )
    }

    /// The refusal a layout that states placeholders but not the kind the content needs answers.
    fn missing(&self, key: &str, placeholders: &str) -> Failure {
        Failure::usage(vocabulary().marks.format(
            key,
            &[
                ("layout", &self.quoted_name()),
                ("placeholders", placeholders),
            ],
        ))
    }

    /// The note a placeholder that neither the layout nor its master frames records.
    pub(super) fn frame_note(&self, placeholder: &Placeholder) -> String {
        vocabulary().marks.format(
            "edit_pptx_layout_frame",
            &[
                ("layout", &self.quoted_name()),
                ("placeholder", placeholder.stated_kind()),
            ],
        )
    }

    /// The note a layout name the deck gives more than one layout records.
    pub(super) fn duplicate_note(&self, count: usize) -> String {
        vocabulary().marks.format(
            "edit_pptx_layout_duplicate",
            &[
                ("name", &self.quoted_name()),
                ("count", &count.to_string()),
                ("position", &self.position.to_string()),
            ],
        )
    }

    /// The note a layout with more content placeholders than the first records.
    pub(super) fn spare_note(&self, count: usize) -> String {
        let rest = count.saturating_sub(1);
        vocabulary().marks.format(
            "edit_pptx_layout_spare",
            &[
                ("layout", &self.quoted_name()),
                ("count", &count.to_string()),
                ("rest", &counted(rest, "placeholder")),
            ],
        )
    }
}

impl Placeholder {
    /// The `p:ph` element as the layout writes it.
    pub(super) fn element(&self) -> &str {
        &self.element
    }

    /// The shape's own `p:cNvPr/@name`, when it states one, as a produced part spells it.
    pub(super) fn name(&self) -> Option<&str> {
        self.name.as_deref()
    }

    /// Whether the layout or its master states a frame for this placeholder.
    pub(super) fn framed(&self) -> bool {
        self.framed
    }

    /// Whether the deck states the title's typography for this placeholder. Only a title answers
    /// true: a content placeholder the deck states nothing for takes the deck's own default, while a
    /// title takes the engine's own typography rather than the presentation default.
    pub(super) fn title_styled(&self) -> bool {
        self.title_styled
    }

    /// Whether this placeholder is a title, the one kind the engine states its own typography for
    /// when the deck states none.
    fn is_title(&self) -> bool {
        crate::deck::is_title(self.kind.as_deref())
    }

    /// This placeholder with what its master states folded in: the master placeholder of the same
    /// family frames it, and the title's typography is stated by that placeholder, by this one's own
    /// style, or by the master's `p:titleStyle` — which is the title's alone.
    fn inheriting(self, master: &[Self], master_title_style: bool) -> Self {
        let found = master.iter().find(|master| master.same_placeholder(&self));
        Self {
            framed: self.framed || found.is_some_and(|master| master.framed),
            title_styled: self.title_styled
                || found.is_some_and(|master| master.title_styled)
                || (self.is_title() && master_title_style),
            ..self
        }
    }

    /// Whether bullets may go in this placeholder.
    fn is_content(&self) -> bool {
        matches!(
            self.kind.as_deref(),
            None | Some("body" | "obj" | "subTitle")
        )
    }

    /// Whether `master` states the same placeholder this one is: title family by title family,
    /// `dt`/`ftr`/`sldNum` by exact type, and everything else by body/content family.
    fn same_placeholder(&self, master: &Self) -> bool {
        crate::deck::family(self.kind.as_deref())
            .matches(crate::deck::family(master.kind.as_deref()))
    }

    /// The placeholder's own kind as the file states it, for a note about it: its `p:ph/@type`, or
    /// the format's object placeholder when it states none.
    pub(super) fn stated_kind(&self) -> &str {
        self.kind.as_deref().unwrap_or(OBJECT_PLACEHOLDER)
    }

    /// The placeholder as a refusal spells it: its type, then its idx when it states one. A `p:ph`
    /// that states neither is the format's object placeholder, which is spelled by that word rather
    /// than left as an empty entry.
    fn spelling(&self) -> String {
        match self.idx.as_deref() {
            Some(idx) => format!("{} {idx}", self.stated_kind()),
            None => self.stated_kind().to_string(),
        }
    }
}

/// The placeholders a layout or master part states, in the order its `p:spTree` presents them.
fn placeholders(xml_text: &str) -> Vec<Placeholder> {
    let Some(tree) = xml::first_element(xml_text, "p:spTree") else {
        return Vec::new();
    };
    xml::element_pattern("p:sp")
        .find_iter(&tree.text)
        .filter_map(|shape| placeholder(shape.as_str()))
        .collect()
}

/// One shape as a placeholder, or `None` when it carries no `p:ph`.
fn placeholder(shape: &str) -> Option<Placeholder> {
    let ph = xml::first_element(shape, "p:ph")?;
    let name = xml::first_element(shape, "p:cNvPr")
        .and_then(|shape| xml::attribute_value(&shape.text, "name").map(xml::escaped_text));
    let framed = xml::first_element(shape, "p:spPr")
        .and_then(|properties| xml::first_element(&properties.text, "a:xfrm"))
        .is_some();
    // A type and an idx are read however the deck spells them and flattened to one line: a refusal or
    // a note prints them, so a line break inside one must not forge a line of the answer.
    let kind = placeholder_attribute(&ph.text, "type");
    let idx = placeholder_attribute(&ph.text, "idx");
    let element = placeholder_element(&ph.text);
    // Only a title's typography is read, so only a title asks whether the deck states any.
    let title_styled = crate::deck::is_title(kind.as_deref())
        && xml::first_element(shape, "p:txBody")
            .and_then(|body| xml::first_element(&body.text, "a:lstStyle"))
            .is_some_and(|style| states_run_properties(&style.text));
    Some(Placeholder {
        element,
        kind,
        idx,
        name,
        framed,
        title_styled,
    })
}

/// One `p:ph` attribute as the text the deck states: read however it spells the attribute — either
/// quote, whitespace around the `=` — with its entities resolved and flattened to one line, so a
/// sentence that prints it stays one line.
fn placeholder_attribute(ph: &str, name: &str) -> Option<String> {
    xml::attribute_value(ph, name).map(|value| one_line(xml::xml_unescape(value)))
}

/// The `p:ph` element a produced slide states: the schema's own attributes, their values escaped, and
/// nothing else. A layout may spell its attributes with either quote or with whitespace around the
/// `=` and a reader accepts a body and attributes the schema does not state; the slide gets the
/// element the schema states, so neither a body nor a raw `<` or `&` can reach it as markup.
fn placeholder_element(ph: &str) -> String {
    let mut element = String::from("<p:ph");
    for name in PLACEHOLDER_ATTRIBUTES {
        if let Some(value) = xml::attribute_value(ph, name) {
            let _ = write!(element, " {name}=\"{}\"", xml::escaped_text(value));
        }
    }
    element.push_str("/>");
    element
}

/// Whether a master's `p:txStyles` states any typography for the title: a `p:titleStyle` holding a
/// run property, rather than the empty `<a:defRPr/>` a producer writes to say nothing. Only the
/// title consults it, because the title is the one placeholder the engine states its own typography
/// for when the deck states none.
fn states_title_style(tx_styles: &str) -> bool {
    xml::first_element(tx_styles, "p:titleStyle")
        .is_some_and(|style| states_run_properties(&style.text))
}

/// Whether a style element states any run typography for the title: the `a:defRPr` of its own first
/// outline level, whose children state a fill or a face, or whose attributes state a size, weight,
/// style, decoration, spacing or case. A deeper level states a sub-bullet's typography, not the
/// title's, and a `lang` or a bookkeeping flag (`dirty`, `noProof`, `err`) states none of them — so a
/// producer that writes only those leaves the engine's typography standing. An attribute is read
/// however the deck spells it: a part may state `sz='4400'` as legally as `sz="4400"`.
fn states_run_properties(style: &str) -> bool {
    const ELEMENT: &str = "a:defRPr";
    const TYPOGRAPHY: &[&str] = &["sz", "b", "i", "u", "strike", "cap", "spc", "baseline"];
    let Some(level) = xml::first_element(style, "a:lvl1pPr") else {
        return false;
    };
    xml::element_pattern(ELEMENT)
        .find_iter(&level.text)
        .filter_map(|found| xml::element_parts(found.as_str(), ELEMENT))
        .any(|parts| {
            !parts.body.trim().is_empty()
                || TYPOGRAPHY
                    .iter()
                    .any(|name| xml::attribute_value(&parts.open, name).is_some())
        })
}

#[cfg(test)]
mod tests {
    use super::*;

    use crate::test_support::documents::{LAYOUT_DECK_PPTX, PPTX_UNLISTED_MASTER};
    use crate::testing::{fixture, scratch};
    use crate::vocabulary::Family;

    #[test]
    fn a_layout_placeholder_matches_its_masters_placeholder_by_family() {
        let shape = |ph: &str, frame: bool| {
            let properties = if frame {
                r#"<p:spPr><a:xfrm><a:off x="0" y="0"/><a:ext cx="1" cy="1"/></a:xfrm></p:spPr>"#
            } else {
                "<p:spPr/>"
            };
            format!(
                concat!(
                    r#"<p:spTree><p:sp><p:nvSpPr><p:cNvPr id="2" name="Shape"/>"#,
                    r#"<p:cNvSpPr/><p:nvPr>{ph}</p:nvPr></p:nvSpPr>{properties}</p:sp></p:spTree>"#,
                ),
                ph = ph,
                properties = properties,
            )
        };
        let title = placeholders(&shape(r#"<p:ph type="title"/>"#, false));
        let centre_title = placeholders(&shape(r#"<p:ph type="ctrTitle"/>"#, true));
        assert!(!title[0].framed());
        assert!(title[0].same_placeholder(&centre_title[0]));

        let content = placeholders(&shape(r#"<p:ph idx="1"/>"#, false));
        let body = placeholders(&shape(r#"<p:ph type="body"/>"#, true));
        assert!(content[0].same_placeholder(&body[0]));

        let footer = placeholders(&shape(r#"<p:ph type="ftr"/>"#, false));
        let date = placeholders(&shape(r#"<p:ph type="dt"/>"#, true));
        assert!(!footer[0].same_placeholder(&date[0]));
    }

    #[test]
    fn a_placeholder_is_rebuilt_from_the_schema_s_own_attributes() {
        // A `p:ph` is copied into the slide this writer produces, so the slide gets the element the
        // schema states and nothing else: the schema's own attributes, however the deck spells them
        // (either quote, whitespace around the `=`), their values escaped so a raw `<` or `&` cannot
        // reach the part, an entity the layout already spells round-tripping rather than being
        // escaped twice. A body and an attribute the schema does not state are dropped — the schema
        // states an empty element, though a reader accepts either.
        let shape = concat!(
            r#"<p:spTree><p:sp><p:nvSpPr><p:cNvPr id="2" name='a<b'/>"#,
            r#"<p:nvPr><p:ph type = 'a<b' idx='1&amp;2' bogus="x">junk</p:ph></p:nvPr>"#,
            r#"</p:nvSpPr></p:sp></p:spTree>"#,
        );
        let placeholder = &placeholders(shape)[0];
        assert_eq!(placeholder.name(), Some("a&lt;b"));
        assert_eq!(
            placeholder.element(),
            r#"<p:ph type="a&lt;b" idx="1&amp;2"/>"#
        );
        // The kind a sentence prints is the text the deck states, with a line break flattened so it
        // cannot forge a line of the answer.
        assert_eq!(placeholder.stated_kind(), "a<b");
        let shape = concat!(
            r#"<p:spTree><p:sp><p:nvSpPr><p:cNvPr id="2" name="Title"/>"#,
            r#"<p:nvPr><p:ph type="a&#10;b"/></p:nvPr></p:nvSpPr></p:sp></p:spTree>"#,
        );
        assert_eq!(placeholders(shape)[0].stated_kind(), r"a\nb");
    }

    #[test]
    fn a_blank_layout_offers_the_engine_s_own_placeholders() {
        // Every deck this engine creates states a layout with no placeholders at all, and a real
        // deck's blank layout does the same: a new slide on one is placed by the engine, not
        // refused, so the layout offers the title and body the engine frames itself.
        let layout = Layout {
            listed: Some(Listed {
                part: "ppt/slideLayouts/slideLayout1.xml".to_string(),
                master: None,
                position: 1,
                name: Some("Blank".to_string()),
            }),
            placeholders: engine_placeholders(&[], false),
        };
        let title = layout.title().expect("a blank layout offers a title");
        assert_eq!(title.element(), r#"<p:ph type="title"/>"#);
        assert!(!title.framed());
        let content = layout.content();
        assert_eq!(content.len(), 1);
        assert_eq!(content[0].element(), r#"<p:ph type="body" idx="1"/>"#);
        assert!(!content[0].framed());
    }

    #[test]
    fn a_deck_that_lists_no_master_still_offers_its_layouts_in_part_number_order() {
        // `p:sldMasterIdLst` is optional: the presentation names no master, yet the package holds
        // the master and its five layout parts, which are taken in part-number order.
        let directory = scratch();
        let input = fixture(
            directory.path(),
            PPTX_UNLISTED_MASTER.name,
            (PPTX_UNLISTED_MASTER.build)(),
        );
        let mut editor = Editor::open(&input, Family::Pptx).expect("the deck opens");
        let layouts = Layouts::of(&mut editor).expect("the deck reads");
        let names = layouts.entries.iter().map(Layout::name).collect::<Vec<_>>();
        assert_eq!(
            names,
            [
                Some("Title and Content"),
                Some("Title Only"),
                Some("Two Content"),
                None,
                Some("Unframed Title"),
            ]
        );
        assert!(
            layouts.entries[0]
                .title()
                .expect("the first layout states a title")
                .framed(),
            "the layout itself frames its title"
        );
    }

    #[test]
    fn reading_the_deck_s_layouts_is_charged_to_the_call() {
        // The presentation, its masters and every layout part are read through the charged path, so
        // a crafted deck cannot make the resolution work outside the call's own bound.
        let directory = scratch();
        let input = fixture(
            directory.path(),
            LAYOUT_DECK_PPTX.name,
            (LAYOUT_DECK_PPTX.build)(),
        );
        let mut editor = Editor::open(&input, Family::Pptx).expect("the deck opens");
        assert_eq!(editor.work(), 0, "opening the package reads no part");
        let _ = Layouts::of(&mut editor).expect("the deck reads");
        assert!(
            editor.work() > 0,
            "the layouts and the masters behind them are charged"
        );
    }

    #[test]
    fn a_master_style_states_typography_only_when_it_carries_a_run_property() {
        // A producer writes `<a:defRPr/>` to say nothing; a title drawn at the master's style would
        // then be drawn at the presentation default, so the writer must state its own.
        assert!(!states_title_style(
            "<p:txStyles><p:titleStyle><a:lvl1pPr><a:defRPr/></a:lvl1pPr></p:titleStyle></p:txStyles>"
        ));
        assert!(!states_title_style(
            "<p:txStyles><p:titleStyle><a:lvl1pPr><a:defRPr /></a:lvl1pPr></p:titleStyle></p:txStyles>"
        ));
        assert!(!states_title_style(
            "<p:txStyles><p:titleStyle/></p:txStyles>"
        ));
        assert!(states_title_style(
            r#"<p:txStyles><p:titleStyle><a:lvl1pPr><a:defRPr sz="4400"/></a:lvl1pPr></p:titleStyle></p:txStyles>"#
        ));
        assert!(states_title_style(
            "<p:txStyles><p:titleStyle><a:lvl1pPr><a:defRPr><a:solidFill/></a:defRPr></a:lvl1pPr></p:titleStyle></p:txStyles>"
        ));
        // A part may spell an attribute with either quote and with whitespace around the `=`: a
        // layout stating `sz='4400'` states its typography as much as one stating `sz="4400"`, and
        // read as stating none the writer would bake its own size over the deck's.
        assert!(states_title_style(
            "<p:txStyles><p:titleStyle><a:lvl1pPr><a:defRPr sz = '4400'/></a:lvl1pPr></p:titleStyle></p:txStyles>"
        ));
        // A deeper level states a sub-bullet's typography, not the title's: read as the title's it
        // would suppress the engine's own title size and leave the title at the presentation default.
        assert!(!states_title_style(
            r#"<p:txStyles><p:titleStyle><a:lvl2pPr><a:defRPr sz="2400"/></a:lvl2pPr></p:titleStyle></p:txStyles>"#
        ));
    }

    #[test]
    fn an_untyped_placeholder_is_spelled_as_the_format_s_object_placeholder() {
        // A bare `<p:ph/>` is legal and states neither a type nor an idx. Left as an empty entry it
        // would read "its placeholders are , title".
        let shape = |ph: &str| {
            format!(
                concat!(
                    r#"<p:spTree><p:sp><p:nvSpPr><p:cNvPr id="2" name="Shape"/>"#,
                    r#"<p:cNvSpPr/><p:nvPr>{ph}</p:nvPr></p:nvSpPr></p:sp></p:spTree>"#,
                ),
                ph = ph,
            )
        };
        let bare = placeholders(&shape("<p:ph/>"));
        assert_eq!(bare[0].spelling(), "object");
        assert_eq!(bare[0].stated_kind(), "object");
        let numbered = placeholders(&shape(r#"<p:ph idx="1"/>"#));
        assert_eq!(numbered[0].spelling(), "object 1");
        let subtitle = placeholders(&shape(r#"<p:ph type="subTitle"/>"#));
        assert_eq!(subtitle[0].stated_kind(), "subTitle");
    }

    #[test]
    fn a_title_on_a_layout_with_no_title_placeholder_is_refused_with_what_it_has() {
        let shape = |ph: &str| {
            format!(
                concat!(
                    r#"<p:spTree><p:sp><p:nvSpPr><p:cNvPr id="2" name="Shape"/>"#,
                    r#"<p:cNvSpPr/><p:nvPr>{ph}</p:nvPr></p:nvSpPr></p:sp></p:spTree>"#,
                ),
                ph = ph,
            )
        };
        let layout = Layout {
            listed: Some(Listed {
                part: "ppt/slideLayouts/slideLayout1.xml".to_string(),
                master: None,
                position: 1,
                name: Some("Body Only".to_string()),
            }),
            placeholders: placeholders(&shape("<p:ph/>")),
        };
        assert!(layout.title().is_none());
        assert_eq!(
            layout.no_title().reason,
            "layout \"Body Only\" has no title placeholder, so a title cannot be placed on it: its placeholders are object"
        );
    }

    #[test]
    fn a_title_the_layout_frames_but_does_not_style_keeps_the_layout_s_anchor() {
        // The layout frames the title and states no typography: the engine states its own size,
        // while the shape inherits the layout's frame and body properties, so the layout's own
        // anchor stands rather than the engine overwriting it with its centred one.
        let placeholder = Placeholder {
            element: r#"<p:ph type="title"/>"#.to_string(),
            kind: Some("title".to_string()),
            idx: None,
            name: Some("Title".to_string()),
            framed: true,
            title_styled: false,
        };
        let slide = super::super::draw::new_slide_xml(
            Some((&placeholder, "Inserted")),
            &[],
            (9_144_000.0, 5_143_500.0),
            &[],
            super::super::super::Dialect::Transitional,
        );
        assert_eq!(
            slide.matches("<a:ext cx=").count(),
            1,
            "the frame is inherited, so the group's is the slide's only one: {slide}"
        );
        assert!(
            slide.contains(r#"sz="2800""#),
            "the engine states its own size: {slide}"
        );
        assert!(
            slide.contains("<a:bodyPr/>"),
            "the layout's anchor is inherited: {slide}"
        );
        assert!(!slide.contains(r#"anchor="ctr""#), "{slide}");
        // The shape states no geometry, fill, outline or paragraph alignment of its own: the layout
        // states them.
        assert!(!slide.contains("<a:prstGeom"), "{slide}");
        assert!(!slide.contains("<a:noFill/>"), "{slide}");
        assert!(!slide.contains(r#"algn="l""#), "{slide}");
    }

    #[test]
    fn a_name_two_layouts_carry_resolves_to_the_first_and_says_how_many_do() {
        let layout = |position, name: &str| Layout {
            listed: Some(Listed {
                part: format!("ppt/slideLayouts/slideLayout{position}.xml"),
                master: None,
                position,
                name: Some(name.to_string()),
            }),
            placeholders: Vec::new(),
        };
        let layouts = Layouts {
            entries: vec![
                layout(1, "Title Only"),
                layout(2, "Two Content"),
                layout(3, "Two Content"),
            ],
        };
        let chosen = layouts
            .by_name("Two Content")
            .expect("the name is one the deck gives");
        let listed = chosen
            .layout
            .listed()
            .expect("a layout the deck lists names itself");
        assert_eq!(listed.position, 2);
        assert_eq!(
            listed.duplicate_note(2),
            "the name \"Two Content\" names 2 layouts; the first, 2, is used"
        );
        let unique = layouts
            .by_name("Title Only")
            .expect("the name is one the deck gives");
        assert_eq!(unique.duplicated, None);
    }
}
