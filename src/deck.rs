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
//! title's frame on the 16:9 deck, in inches, and the fractions of a page that frame and the
//! content area are. The create arm lays a deck out in those inches, a slide edit writes them as
//! EMU, and the renderer places an unframed placeholder in the same fractions, so the file and the
//! picture agree about where the engine puts a shape.

use std::borrow::Cow;
use std::collections::{HashMap, HashSet};

use crate::names::Scopes;
use crate::support::{
    attr, mark, numbered_parts, one_line, part_directory, rel_id, rels_part_for, resolve_part,
};
use quick_xml::events::BytesStart;

/// The part that lists the deck's masters.
pub(crate) const PRESENTATION: &str = "ppt/presentation.xml";
/// The base every presentation relationship target resolves against.
pub(crate) const PPT_BASE: &str = "ppt/";
/// The prefix a layout part's own name numbers it by, when no master lists it.
const LAYOUT_BASE: &str = "ppt/slideLayouts/slideLayout";

/// The title's frame on the 16:9 deck, in inches: the create arm lays a title out at it and a slide
/// edit writes it as EMU.
pub(crate) const TITLE_INCHES: (f64, f64, f64, f64) = (0.4, 0.3, 9.2, 0.8);

/// The width of the flow a created deck's blocks take: the title's own, so the flow and the title
/// stay aligned.
pub(crate) const BODY_WIDTH_INCHES: f64 = TITLE_INCHES.2;

/// The 16:9 deck's size in inches, which [`TITLE_INCHES`] is stated on. A deck of any other size
/// scales the frame with its own.
const DECK_INCHES: (f64, f64) = (10.0, 5.625);

/// The title's place when no part frames it, as fractions of the page: [`TITLE_INCHES`] over
/// [`DECK_INCHES`].
pub(crate) const TITLE_PLACE: (f64, f64, f64, f64) = {
    let (x, y, width, height) = TITLE_INCHES;
    let (page_width, page_height) = DECK_INCHES;
    (
        x / page_width,
        y / page_height,
        width / page_width,
        height / page_height,
    )
};

/// The content area a placeholder takes when no part frames it, as fractions of the page.
pub(crate) const CONTENT_PLACE: (f64, f64, f64, f64) = (0.1, 0.25, 0.8, 0.6);

/// A package a deck's layout list is read from: the bytes of a part by name, and every name it
/// holds. Each half adapts its own package to this, so the traversal below is the one home of the
/// deck's master and layout order.
///
/// [`part`](Parts::part) answers a part's bytes as the package holds them, so the traversal scans
/// what the part states: a chunk that is not valid UTF-8 is a hole it names with the part rather than
/// a character it reads, and a reading that reads one part at a time holds one part at a time.
pub(crate) trait Parts {
    /// The bytes of the part `name`, when the package holds it. Borrowed where the package already
    /// holds them, so a caller reads a part without copying it, and a reading that reads one part at
    /// a time holds one part at a time.
    fn part(&mut self, name: &str) -> Option<Cow<'_, [u8]>>;
    /// Whether the package holds a part by that name, without reading it.
    fn holds(&mut self, name: &str) -> bool;
    /// Every part name the package holds.
    fn names(&mut self) -> Vec<String>;
    /// Note a part the package holds that cannot be read whole, with the line naming it: the reading
    /// names it, as the page view names the same part. The writer answers the default —
    /// [`crate::support::xml_cut_short`] states why the halves differ.
    fn unreadable(&mut self, _line: String) {}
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

/// The conventionally numbered slide parts among `names`, in numeric order: `ppt/slides/slide<N>.xml`
/// is the order a deck's slides are numbered in when the presentation's own list names none, and the
/// same part-number order [`layouts`] lists a deck's layouts in.
pub(crate) fn numbered_slides(names: &[impl AsRef<str>]) -> Vec<String> {
    let mut numbered = numbered_parts(names, "ppt/slides/slide");
    numbered.sort();
    numbered.into_iter().map(|(_, name)| name).collect()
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
    let presentation = ids(parts, PRESENTATION, "sldMasterId");
    if !presentation.is_empty() {
        let presentation_targets = relationships(parts, &rels_part_for(PRESENTATION));
        for master_id in presentation {
            let Some(target) = presentation_targets.get(&master_id) else {
                continue;
            };
            let master = resolve_part(PPT_BASE, target);
            let layout_ids = ids(parts, &master, "sldLayoutId");
            let master_targets = relationships(parts, &rels_part_for(&master));
            for layout_id in layout_ids {
                let Some(target) = master_targets.get(&layout_id) else {
                    continue;
                };
                let part = resolve_part(part_directory(&master), target);
                if !seen.insert(part.clone()) {
                    continue;
                }
                if !parts.holds(&part) {
                    continue;
                }
                let name = layout_name(parts, &part);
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
        numbered.sort();
        for (_, part) in numbered {
            let name = layout_name(parts, &part);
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

/// What one scan of `part` reached, with the part named in the report when it is not read whole:
/// `None` when the package holds no such part, or when it cannot be read at all.
fn scanned<T>(
    parts: &mut impl Parts,
    part: &str,
    namespaces: &[&str],
    local: &str,
    collect: impl FnMut(&Scopes, &BytesStart<'_>) -> Option<T>,
) -> Option<Vec<T>> {
    let bytes = parts.part(part)?;
    match crate::support::scan_names_in_checked(&bytes, part, namespaces, local, collect) {
        Ok((found, lines)) => {
            for line in lines {
                parts.unreadable(line);
            }
            Some(found)
        }
        Err(line) => {
            parts.unreadable(line);
            None
        }
    }
}

/// The master a layout part's own relationships name, when the package holds it. A layout that
/// names none, or names a part the package lacks, belongs to the master whose list names it.
fn layout_master(parts: &mut impl Parts, layout: &str) -> Option<String> {
    let rels = rels_part_for(layout);
    let entries = relationship_entries(parts, &rels)?;
    let master = crate::package::rels::target_where(&entries, part_directory(layout), |kind| {
        kind.ends_with(crate::package::family::REL_SLIDE_MASTER)
    })?;
    parts.holds(&master).then_some(master)
}

/// The relationships `rels` states, naming the part on any fault or loss.
fn relationship_entries(
    parts: &mut impl Parts,
    rels: &str,
) -> Option<Vec<crate::package::rels::Relationship>> {
    let bytes = parts.part(rels)?;
    match crate::package::rels::parse(&bytes) {
        Ok(declared) => {
            let mut lines = Vec::new();
            crate::support::note_ending(&mut lines, rels, declared.cut, declared.lost_chunk);
            for line in lines {
                parts.unreadable(line);
            }
            Some(declared.entries.unwrap_or_default())
        }
        Err(fault) => {
            parts.unreadable(crate::support::part_note(rels, &fault));
            None
        }
    }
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

/// Every relationship id a `p:` element of `element`'s local name states, in the order the part
/// lists them: the deck's own master and layout lists are the presentation namespace's, whatever
/// prefix a part spells it with.
fn ids(parts: &mut impl Parts, part: &str, element: &str) -> Vec<String> {
    scanned(parts, part, &["p"], element, rel_id).unwrap_or_default()
}

/// Each relationship a `.rels` part states, by its id: the elements are the package-relationships
/// namespace's, which the vocabulary spells with the default declaration.
fn relationships(parts: &mut impl Parts, rels: &str) -> HashMap<String, String> {
    relationship_entries(parts, rels)
        .map(|entries| crate::package::rels::targets(&entries))
        .unwrap_or_default()
}

/// The name `p:sldLayout/p:cSld/@name` gives a layout, or `None` when it states none or a blank one.
/// A name a document states is flattened to one line, so it cannot forge a reading line of its own.
fn layout_name(parts: &mut impl Parts, part: &str) -> Option<String> {
    scanned(parts, part, &["p"], "cSld", |scopes, event| {
        attr(scopes, event, "name")
    })?
    .into_iter()
    .next()
    .map(one_line)
    .filter(|name| !name.trim().is_empty())
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeMap;

    use super::*;

    /// A deck's slides are numbered by number, then by name: two names that parse to one number keep
    /// a stated order rather than the archive's, the order a deck's layouts are listed in too.
    #[test]
    fn a_decks_slides_are_numbered_by_number_then_name() {
        assert_eq!(
            numbered_slides(&["ppt/slides/slide1.xml", "ppt/slides/slide01.xml"]),
            ["ppt/slides/slide01.xml", "ppt/slides/slide1.xml"]
        );
    }

    /// A package the traversal reads: each part's text by name, and the parts it named as
    /// unreadable.
    struct Package(BTreeMap<String, String>, Vec<String>);

    impl Package {
        fn new(parts: Vec<(&str, String)>) -> Self {
            Self(
                parts
                    .into_iter()
                    .map(|(name, text)| (name.to_string(), text))
                    .collect(),
                Vec::new(),
            )
        }
    }

    impl Parts for Package {
        fn part(&mut self, name: &str) -> Option<Cow<'_, [u8]>> {
            self.0.get(name).map(|text| Cow::Borrowed(text.as_bytes()))
        }

        fn holds(&mut self, name: &str) -> bool {
            self.0.contains_key(name)
        }

        fn names(&mut self) -> Vec<String> {
            self.0.keys().cloned().collect()
        }

        fn unreadable(&mut self, line: String) {
            self.1.push(line);
        }
    }

    /// The package-relationships namespace every `.rels` part is written in.
    const PACKAGE_REL_NS: &str = "http://schemas.openxmlformats.org/package/2006/relationships";

    const PRESENTATION_TWO_MASTERS: &str = concat!(
        r#"<p:presentation xmlns:p="http://schemas.openxmlformats.org/presentationml/2006/main" "#,
        r#"xmlns:r="http://schemas.openxmlformats.org/officeDocument/2006/relationships">"#,
        r#"<p:sldMasterIdLst>"#,
        r#"<p:sldMasterId id="1" r:id="rId1"/><p:sldMasterId id="2" r:id="rId2"/>"#,
        r#"</p:sldMasterIdLst></p:presentation>"#,
    );

    const PRESENTATION_TWO_MASTERS_RELS: &str = concat!(
        r#"<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships">"#,
        r#"<Relationship Id="rId1" Type="…/slideMaster" Target="slideMasters/slideMaster1.xml"/>"#,
        r#"<Relationship Id="rId2" Type="…/slideMaster" Target="slideMasters/slideMaster2.xml"/>"#,
        r#"</Relationships>"#,
    );

    const MASTER_LISTING_ONE_LAYOUT: &str = concat!(
        r#"<p:sldMaster xmlns:p="http://schemas.openxmlformats.org/presentationml/2006/main" "#,
        r#"xmlns:r="http://schemas.openxmlformats.org/officeDocument/2006/relationships">"#,
        r#"<p:sldLayoutIdLst>"#,
        r#"<p:sldLayoutId id="1" r:id="rId1"/></p:sldLayoutIdLst></p:sldMaster>"#,
    );

    const MASTER_LISTING_ONE_LAYOUT_RELS: &str = concat!(
        r#"<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships">"#,
        r#"<Relationship Id="rId1" Type="…/slideLayout" "#,
        r#"Target="../slideLayouts/slideLayout1.xml"/></Relationships>"#,
    );

    const ONE_LAYOUT: &str = concat!(
        r#"<p:sldLayout xmlns:p="http://schemas.openxmlformats.org/presentationml/2006/main">"#,
        r#"<p:cSld name="Title and Content"/></p:sldLayout>"#,
    );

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
                    r#"<Relationships xmlns="{PACKAGE_REL_NS}"><Relationship Id="rId1" Type="…/slideMaster" Target="{master}"/></Relationships>"#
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
    fn a_malformed_layout_part_is_named_rather_than_listed_without_a_name() {
        // The page view names a layout part it cannot read, so the reading does too: the traversal
        // reports the part and the fault instead of passing the layout off as one that states no
        // name.
        let mut parts = two_masters(None);
        parts.0.insert(
            "ppt/slideLayouts/slideLayout1.xml".to_owned(),
            "<p:sldLayout></p:cSld>".to_owned(),
        );
        let listed = layouts(&mut parts);
        assert_eq!(parts.1.len(), 1, "the layout part is named once");
        assert!(
            parts.1[0].contains("ppt/slideLayouts/slideLayout1.xml"),
            "the layout part is named with its own name: {:?}",
            parts.1[0]
        );
        assert!(
            parts.1[0].contains("not readable XML"),
            "and with the fault the reader found: {:?}",
            parts.1[0]
        );
        assert_eq!(listed.len(), 1, "the layout is still listed");
        assert_eq!(listed[0].name, None, "and it states no name it could give");
    }

    #[test]
    fn a_master_list_in_a_foreign_namespace_is_not_the_deck_s() {
        // The same list under a prefix bound to a namespace the deck's vocabulary does not state:
        // a `sldMasterId` there is not the presentation's, whatever its local name. The deck then
        // names no master, so its layout parts are taken in part-number order and the master behind
        // one is only the master its own relationships name.
        let presentation = concat!(
            r#"<x:presentation xmlns:x="urn:foreign">"#,
            r#"<x:sldMasterIdLst><x:sldMasterId id="1"/></x:sldMasterIdLst>"#,
            r#"</x:presentation>"#,
        );
        let listed = layouts(&mut Package::new(vec![
            (PRESENTATION, presentation.to_string()),
            (
                "ppt/_rels/presentation.xml.rels",
                PRESENTATION_TWO_MASTERS_RELS.to_string(),
            ),
            (
                "ppt/slideMasters/slideMaster1.xml",
                MASTER_LISTING_ONE_LAYOUT.to_string(),
            ),
            ("ppt/slideLayouts/slideLayout1.xml", ONE_LAYOUT.to_string()),
        ]));
        assert_eq!(listed.len(), 1, "the layout part is still listed");
        assert_eq!(
            listed[0].master, None,
            "the foreign list names no master, and the layout's own relationships name none"
        );
        // The same elements in the presentation namespace are the deck's own structure.
        assert_eq!(
            layouts(&mut two_masters(None))[0].master.as_deref(),
            Some("ppt/slideMasters/slideMaster1.xml"),
            "the list the presentation namespace states is read"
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
    fn a_cut_layout_relationship_states_its_master_and_is_named_with_the_cut() {
        // The layout's own relationships name master 2 and stop inside their closing tag: what they
        // state decides the master, and the cut is named with the part rather than read as a fault
        // or passed off as a part that states nothing.
        let mut parts = two_masters(Some("../slideMasters/slideMaster2.xml"));
        let rels = parts
            .0
            .get_mut("ppt/slideLayouts/_rels/slideLayout1.xml.rels")
            .expect("the layout's own relationships");
        *rels = rels.replace("</Relationships>", "</Relations");
        let listed = layouts(&mut parts);
        assert_eq!(
            listed[0].master.as_deref(),
            Some("ppt/slideMasters/slideMaster2.xml"),
            "the master the cut part states before the cut"
        );
        assert_eq!(parts.1.len(), 1, "the cut is named once");
        assert!(
            parts.1[0].contains("ppt/slideLayouts/_rels/slideLayout1.xml.rels"),
            "with the part: {:?}",
            parts.1[0]
        );
        assert!(
            parts.1[0].contains("cut short"),
            "and with the cut, not a fault: {:?}",
            parts.1[0]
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
    fn the_deck_inches_are_the_default_deck_s_own_size() {
        let size = crate::vocabulary::pptx_default_size();
        let inches = (
            size.width_emu as f64 / 914_400.0,
            size.height_emu as f64 / 914_400.0,
        );
        assert_eq!(inches, DECK_INCHES, "the 16:9 deck's size in inches");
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
