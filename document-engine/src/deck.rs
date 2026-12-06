//! The deck's own facts, read the same way by the reading, the renderer and the writing half.
//!
//! [`layouts`] is the one traversal of the deck's master and layout lists: the presentation's
//! `p:sldMasterIdLst`, each master's `p:sldLayoutIdLst`, and each layout part those relationships
//! resolve to, with the package's own layout parts in part-number order when the presentation names
//! no master. It also resolves the master behind each layout — the one the layout's own
//! relationships name when the package holds it, else the master whose list names the layout — so
//! the reading lists a deck's layouts, the writer builds a new slide on one and the renderer
//! resolves a slide's master, all three naming a layout by the same position and reading the same
//! master behind it.
//!
//! A placeholder belongs to a family — a title, one of the three exact footer kinds, or the body
//! family — and a master placeholder answers a layout placeholder of the same family. The writer
//! asks whether the master frames or styles a placeholder, and the renderer asks which master
//! placeholder a slide's own inherits from; both read the family here, so the two cannot disagree
//! about which master placeholder serves a slide's.
//!
//! The engine's own placement for a placeholder no part frames is stated here once as well: the
//! title's frame on the reference deck, in inches, and the fractions of a page that frame and the
//! content area are. The create arm lays a deck out in those inches, a slide edit writes them as
//! EMU, and the renderer places an unframed placeholder in the same fractions, so the file and the
//! picture agree about where the engine puts a shape.

use std::borrow::Cow;
use std::collections::{HashMap, HashSet};

use crate::support::{
    attr, mark, numbered_parts, one_line, part_directory, rel_id, rels_part_for, resolve_part,
    scan_names,
};

/// The part that lists the deck's masters.
pub(crate) const PRESENTATION: &str = "ppt/presentation.xml";
/// The base every presentation relationship target resolves against.
pub(crate) const PPT_BASE: &str = "ppt/";
/// The prefix a layout part's own name numbers it by, when no master lists it.
const LAYOUT_BASE: &str = "ppt/slideLayouts/slideLayout";

/// The title's frame on the reference deck, in inches: the create arm states it to its library and a
/// slide edit writes it as EMU.
pub(crate) const TITLE_INCHES: (f64, f64, f64, f64) = (0.4, 0.3, 9.2, 0.8);

/// The width of the flow a created deck's blocks take: the title's own, so the flow and the title
/// stay aligned.
pub(crate) const BODY_WIDTH_INCHES: f64 = TITLE_INCHES.2;

/// The reference deck's size in inches, which [`TITLE_INCHES`] is stated on. A deck of any other
/// size scales the frame with its own.
const REFERENCE_INCHES: (f64, f64) = (10.0, 5.625);

/// The title's place when no part frames it, as fractions of the page: [`TITLE_INCHES`] over
/// [`REFERENCE_INCHES`].
pub(crate) const TITLE_PLACE: (f64, f64, f64, f64) = {
    let (x, y, width, height) = TITLE_INCHES;
    let (page_width, page_height) = REFERENCE_INCHES;
    (
        x / page_width,
        y / page_height,
        width / page_width,
        height / page_height,
    )
};

/// The content area a placeholder takes when no part frames it, as fractions of the page.
pub(crate) const CONTENT_PLACE: (f64, f64, f64, f64) = (0.1, 0.25, 0.8, 0.6);

/// A package a deck's layout list is read from: the text of a part by name, and every name it
/// holds. Each half adapts its own package to this, so the traversal below is the one home of the
/// deck's master and layout order.
///
/// [`part`](Parts::part) answers a part's text as the package holds it, so a reading that reads one
/// part at a time holds one part's text at a time: it lists a deck of any size without keeping the
/// parts it read.
pub(crate) trait Parts {
    /// The text of the part `name`, when the package holds it. Borrowed where the package already
    /// holds the text, so a caller reads a part without copying it, and a reading that reads one
    /// part at a time holds one part's text at a time.
    fn part(&mut self, name: &str) -> Option<Cow<'_, str>>;
    /// Whether the package holds a part by that name, without reading it.
    fn holds(&mut self, name: &str) -> bool;
    /// Every part name the package holds.
    fn names(&mut self) -> Vec<String>;
}

/// One layout the deck lists: its part, the master behind it, its 1-based position among the deck's
/// layouts, and the name `p:sldLayout/p:cSld/@name` gives it.
///
/// [`Listed::entry`] is the one sentence about a layout both halves print, and lives here with the
/// type; the writer's own sentences about one — the refusal for a layout the deck does not have, the
/// notes a chosen layout records — live in its `writing::pptx::layout`.
pub(crate) struct Listed {
    pub(crate) part: String,
    /// The master the layout inherits from: the one its own relationships name when the package
    /// holds it, else the master whose list names the layout. The writer frames and styles a new
    /// slide from it and the renderer draws the slide's placeholders from it, so both read the same
    /// one.
    pub(crate) master: Option<String>,
    pub(crate) position: usize,
    pub(crate) name: Option<String>,
}

impl Listed {
    /// The name the answer quotes: its own, or the vocabulary's `(no name)`.
    pub(crate) fn display_name(&self) -> &str {
        self.name
            .as_deref()
            .unwrap_or_else(|| mark("pptx_layout_unnamed"))
    }

    /// The layout as a list entry: its position and name, in the spelling the reading prints and a
    /// `layout` value takes.
    pub(crate) fn entry(&self) -> String {
        crate::vocabulary::vocabulary().marks.format(
            "pptx_layout_entry",
            &[
                ("position", &self.position.to_string()),
                ("name", self.display_name()),
            ],
        )
    }
}

/// The deck's layouts in the order the reading lists them: the presentation's `p:sldMasterIdLst`
/// entries, each master's `p:sldLayoutIdLst` entries, and each layout part those resolve to. A deck
/// that lists no master still carries its layout parts, and those are listed in part-number order.
///
/// A master or layout part the package does not hold contributes nothing: a slide naming it then
/// prints no layout line rather than one invented from a relationship alone. A layout part with no
/// `p:cSld/@name` is still listed, with no name.
pub(crate) fn layouts(parts: &mut impl Parts) -> Vec<Listed> {
    let mut listed = Vec::new();
    // The parts listed so far: a deck may list a layout from several masters, and a layout part is
    // listed once, so the first master that names it decides which master stands behind it. The set
    // keeps that lookup constant, so a deck listing many layouts costs what it lists.
    let mut seen: HashSet<String> = HashSet::new();
    let presentation = parts
        .part(PRESENTATION)
        .map(|text| ids(&text, b"sldMasterId"))
        .unwrap_or_default();
    if !presentation.is_empty() {
        let presentation_targets =
            relationships(parts.part(&rels_part_for(PRESENTATION)).as_deref());
        for master_id in presentation {
            let Some(target) = presentation_targets.get(&master_id) else {
                continue;
            };
            let master = resolve_part(PPT_BASE, target);
            let layout_ids = parts
                .part(&master)
                .map(|text| ids(&text, b"sldLayoutId"))
                .unwrap_or_default();
            let master_targets = relationships(parts.part(&rels_part_for(&master)).as_deref());
            for layout_id in layout_ids {
                let Some(target) = master_targets.get(&layout_id) else {
                    continue;
                };
                let part = resolve_part(part_directory(&master), target);
                if !seen.insert(part.clone()) {
                    continue;
                }
                let Some(name) = parts.part(&part).map(|text| layout_name(&text)) else {
                    continue;
                };
                let resolved = layout_master(parts, &part).or_else(|| Some(master.clone()));
                listed.push(Listed {
                    position: listed.len() + 1,
                    name,
                    part,
                    master: resolved,
                });
            }
        }
    }
    if listed.is_empty() {
        // `p:sldMasterIdLst` is optional, so a legal deck may name no master while the package
        // still carries its layout parts. They are taken in part-number order.
        let names = parts.names();
        let mut numbered = numbered_parts(&names, LAYOUT_BASE);
        numbered.sort_by(|(left_number, left_name), (right_number, right_name)| {
            left_number
                .cmp(right_number)
                .then_with(|| left_name.cmp(right_name))
        });
        for (_, part) in numbered {
            let Some(name) = parts.part(&part).map(|text| layout_name(&text)) else {
                continue;
            };
            let master = layout_master(parts, &part);
            listed.push(Listed {
                position: listed.len() + 1,
                name,
                part,
                master,
            });
        }
    }
    listed
}

/// The master a layout part's own relationships name, when the package holds it. A layout that
/// names none, or names a part the package lacks, belongs to the master whose list names it.
fn layout_master(parts: &mut impl Parts, layout: &str) -> Option<String> {
    let target = {
        let rels = parts.part(&rels_part_for(layout))?;
        scan_names(rels.as_bytes(), &[b"Relationship"], |event| {
            let kind = attr(event, b"Type")?;
            if !kind.ends_with("/slideMaster") {
                return None;
            }
            attr(event, b"Target")
        })
        .unwrap_or_default()
        .into_iter()
        .next()?
    };
    let master = resolve_part(part_directory(layout), &target);
    parts.holds(&master).then_some(master)
}

/// The family a placeholder belongs to for a master lookup.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum Family<'a> {
    /// A title, which the format spells `title` or `ctrTitle`.
    Title,
    /// A date, footer or slide number, each matched by its own exact type.
    Exact(&'a str),
    /// Every other placeholder, and a `p:ph` that states no type at all.
    Content,
}

/// The family `kind` names.
pub(crate) fn family(kind: Option<&str>) -> Family<'_> {
    match kind {
        Some("title" | "ctrTitle") => Family::Title,
        Some(kind @ ("dt" | "ftr" | "sldNum")) => Family::Exact(kind),
        _ => Family::Content,
    }
}

/// Whether `kind` names a title: the format spells it `title` or `ctrTitle`.
pub(crate) fn is_title(kind: Option<&str>) -> bool {
    matches!(family(kind), Family::Title)
}

impl Family<'_> {
    /// Whether two families name the same placeholder: titles match titles, the exact kinds match
    /// their own type, and every content kind matches every other.
    pub(crate) fn matches(self, other: Self) -> bool {
        match (self, other) {
            (Self::Title, Self::Title) | (Self::Content, Self::Content) => true,
            (Self::Exact(left), Self::Exact(right)) => left == right,
            _ => false,
        }
    }
}

/// Every relationship id an element of `element`'s name states, in the order the part lists them.
fn ids(xml: &str, element: &[u8]) -> Vec<String> {
    scan_names(xml.as_bytes(), &[element], rel_id).unwrap_or_default()
}

/// Each relationship a `.rels` part states, by its id.
fn relationships(rels: Option<&str>) -> HashMap<String, String> {
    let Some(rels) = rels else {
        return HashMap::new();
    };
    scan_names(rels.as_bytes(), &[b"Relationship"], |event| {
        Some((attr(event, b"Id")?, attr(event, b"Target")?))
    })
    .unwrap_or_default()
    .into_iter()
    .collect()
}

/// The name `p:sldLayout/p:cSld/@name` gives a layout, or `None` when it states none or a blank one.
/// A name a document states is flattened to one line, so it cannot forge a reading line of its own.
fn layout_name(xml: &str) -> Option<String> {
    scan_names(xml.as_bytes(), &[b"cSld"], |event| attr(event, b"name"))
        .and_then(|names| names.into_iter().next())
        .map(one_line)
        .filter(|name| !name.trim().is_empty())
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeMap;

    use super::*;

    /// A package the traversal reads: each part's text by name.
    struct Package(BTreeMap<String, String>);

    impl Package {
        fn new(parts: Vec<(&str, String)>) -> Self {
            Self(
                parts
                    .into_iter()
                    .map(|(name, text)| (name.to_string(), text))
                    .collect(),
            )
        }
    }

    impl Parts for Package {
        fn part(&mut self, name: &str) -> Option<Cow<'_, str>> {
            self.0.get(name).map(|text| Cow::Borrowed(text.as_str()))
        }

        fn holds(&mut self, name: &str) -> bool {
            self.0.contains_key(name)
        }

        fn names(&mut self) -> Vec<String> {
            self.0.keys().cloned().collect()
        }
    }

    const PRESENTATION_TWO_MASTERS: &str = concat!(
        r#"<p:presentation><p:sldMasterIdLst>"#,
        r#"<p:sldMasterId id="1" r:id="rId1"/><p:sldMasterId id="2" r:id="rId2"/>"#,
        r#"</p:sldMasterIdLst></p:presentation>"#,
    );

    const PRESENTATION_TWO_MASTERS_RELS: &str = concat!(
        r#"<Relationships>"#,
        r#"<Relationship Id="rId1" Type="…/slideMaster" Target="slideMasters/slideMaster1.xml"/>"#,
        r#"<Relationship Id="rId2" Type="…/slideMaster" Target="slideMasters/slideMaster2.xml"/>"#,
        r#"</Relationships>"#,
    );

    const MASTER_LISTING_ONE_LAYOUT: &str = concat!(
        r#"<p:sldMaster><p:sldLayoutIdLst>"#,
        r#"<p:sldLayoutId id="1" r:id="rId1"/></p:sldLayoutIdLst></p:sldMaster>"#,
    );

    const MASTER_LISTING_ONE_LAYOUT_RELS: &str = concat!(
        r#"<Relationships><Relationship Id="rId1" Type="…/slideLayout" "#,
        r#"Target="../slideLayouts/slideLayout1.xml"/></Relationships>"#,
    );

    const ONE_LAYOUT: &str = r#"<p:sldLayout><p:cSld name="Title and Content"/></p:sldLayout>"#;

    /// The deck's parts, with the layout's own relationships stating `master`.
    fn two_masters(master: Option<&str>) -> Package {
        let mut parts: Vec<(&str, String)> = [
            (PRESENTATION, PRESENTATION_TWO_MASTERS),
            (
                "ppt/_rels/presentation.xml.rels",
                PRESENTATION_TWO_MASTERS_RELS,
            ),
            (
                "ppt/slideMasters/slideMaster1.xml",
                MASTER_LISTING_ONE_LAYOUT,
            ),
            (
                "ppt/slideMasters/_rels/slideMaster1.xml.rels",
                MASTER_LISTING_ONE_LAYOUT_RELS,
            ),
            (
                "ppt/slideMasters/slideMaster2.xml",
                MASTER_LISTING_ONE_LAYOUT,
            ),
            (
                "ppt/slideMasters/_rels/slideMaster2.xml.rels",
                MASTER_LISTING_ONE_LAYOUT_RELS,
            ),
            ("ppt/slideLayouts/slideLayout1.xml", ONE_LAYOUT),
        ]
        .into_iter()
        .map(|(name, text)| (name, text.to_string()))
        .collect();
        if let Some(master) = master {
            parts.push((
                "ppt/slideLayouts/_rels/slideLayout1.xml.rels",
                format!(
                    r#"<Relationships><Relationship Id="rId1" Type="…/slideMaster" Target="{master}"/></Relationships>"#
                ),
            ));
        }
        Package::new(parts)
    }

    #[test]
    fn a_layout_two_masters_list_is_read_from_the_first_master() {
        let listed = layouts(&mut two_masters(None));
        assert_eq!(listed.len(), 1, "the layout part is listed once");
        assert_eq!(
            listed[0].master.as_deref(),
            Some("ppt/slideMasters/slideMaster1.xml"),
            "the first master that names the layout stands behind it"
        );
    }

    #[test]
    fn a_layouts_own_relationships_decide_its_master_when_the_package_holds_it() {
        let listed = layouts(&mut two_masters(Some("../slideMasters/slideMaster2.xml")));
        assert_eq!(
            listed[0].master.as_deref(),
            Some("ppt/slideMasters/slideMaster2.xml"),
            "the master the layout itself names"
        );
    }

    #[test]
    fn a_master_the_package_lacks_falls_back_to_the_one_that_lists_the_layout() {
        let listed = layouts(&mut two_masters(Some("../slideMasters/slideMaster9.xml")));
        assert_eq!(
            listed[0].master.as_deref(),
            Some("ppt/slideMasters/slideMaster1.xml"),
            "the listing master, since the named one is not in the package"
        );
    }

    #[test]
    #[expect(
        clippy::cast_precision_loss,
        reason = "a default deck's EMU side is far below 2^53"
    )]
    fn the_reference_inches_are_the_default_deck_s_own_size() {
        let size = crate::vocabulary::pptx_default_size();
        let inches = (
            size.width_emu as f64 / 914_400.0,
            size.height_emu as f64 / 914_400.0,
        );
        assert_eq!(
            inches, REFERENCE_INCHES,
            "the reference deck's size in inches"
        );
    }

    #[test]
    fn a_master_placeholder_answers_the_layout_placeholder_of_its_own_family() {
        assert!(family(Some("title")).matches(family(Some("ctrTitle"))));
        assert!(family(None).matches(family(Some("subTitle"))));
        assert!(family(Some("body")).matches(family(Some("obj"))));
        assert!(family(Some("dt")).matches(family(Some("dt"))));
        assert!(!family(Some("dt")).matches(family(Some("ftr"))));
        assert!(!family(Some("title")).matches(family(Some("body"))));
        assert!(!family(Some("sldNum")).matches(family(None)));
    }
}
