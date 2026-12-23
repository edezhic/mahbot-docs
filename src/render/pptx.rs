//! The pptx arm of the page renderer.
//!
//! A presentation is laid out from the package's own parts: `ppt/presentation.xml` states the slide
//! size and the slide list, `ppt/_rels/presentation.xml.rels` names each slide's part, and the
//! slide, its layout and its master each state their own `p:cSld/p:spTree`. Each slide is one page,
//! in the order the slide list states; a slide the deck marks hidden is not drawn, and the report
//! names it.
//!
//! # What it lays out
//!
//! The slide size (`p:sldSz`, EMU ÷ 12700 points), an axis the presentation does not state drawn at
//! the format's assumed 720 by 540 points and named, and a presentation stating no size drawn there
//! and named too; the nearest stated background — the slide's, its layout's, its master's, else the
//! theme's — as the page's first item, never stacked; a shape's text
//! body — its paragraphs, runs, sizes, weights, italics, colours, faces, alignment, margins, bullets
//! and vertical anchor, wrapped at the shape's own inner width; an equation's own construct, laid
//! out as its markup states it; a picture at its frame, embedded from the media part its `r:embed`
//! names; a table's style, grid, rows, cells, text, margins, fills, merges, anchors and stated
//! borders; and a group's children under the group's own scale and offset.
//!
//! A run is measured and drawn in the faces the set holds, which is the caller's set plus the faces
//! the deck embeds, and the theme a slide's own master names — the deck's own `ppt/theme/theme1.xml`
//! when no master names one — is what a run's `+mn-lt`-style reference resolves through: the theme's
//! own face for the slot, and its `<a:font script="…">` entry for the run's script, which is where a
//! real deck names its Chinese, Japanese or Arabic face. So a run's placement, its line's breaking
//! and its line's height all come from the glyphs that are drawn.
//!
//! A placeholder's text is stated once and inherited by the slides that name it. A shape that names
//! a `p:ph` is drawn with the size, weight, slant, colour, face, alignment, margins, indent, marker
//! and body anchor its deck states, resolved property by property down the chain a deck is written
//! in: the run's own `a:rPr`, the paragraph mark's `a:endParaRPr`, the paragraph's `a:pPr` and its
//! `a:defRPr`, the shape's own `a:lstStyle` at the paragraph's level, the slide's layout placeholder
//! and its master's, the master's `p:txStyles` for the placeholder's kind — its title, its body or
//! its other style — and the presentation's `p:defaultTextStyle`. A stated value wins wherever it
//! stands, so a run that states its own size keeps it, and `a:buNone` is a statement like any other.
//! A shape that names no placeholder takes the master's other style and the presentation's own
//! default.
//!
//! The master's shapes are drawn first, then the layout's, then the slide's own, each with its own
//! relationships. A slide or layout stating `showMasterSp="0"` hides the shapes behind it, a
//! placeholder the slide fills is drawn once from the slide, and a footer, slide-number or date
//! placeholder inherited from the layout or master draws only when the master's `p:hf` enables its
//! flag. A `slidenum` field prints the slide's position in the list, a date or time field prints the
//! caller's moment or nothing when none was given, and every other field prints its cached text.
//!
//! A colour is read the same way: a run's `a:schemeClr` names a logical slot (`tx1`, `bg1`,
//! `accent1`…) that the master's `p:clrMap` — overridden by the layout's and then the slide's
//! `p:clrMapOvr` — resolves to a slot of the theme's colour scheme, and the modifiers the run states
//! (`a:lumMod`, `a:lumOff`, `a:tint`, `a:shade`) are applied in the order it states them. A shape's
//! own fill and its outline are read through the same resolver, so a scheme-coloured shape draws.
//!
//! A run that states no face of its own is named the deck's own default, which a deck states once: at
//! the paragraph's outline level in the chain above, and last the theme's minor set. So a deck that
//! names its face once is drawn in that face, and the answer says which face the deck names rather
//! than that it names none.
//!
//! A chart, a SmartArt diagram, an embedded object, a three-dimensional model, an ink drawing and a
//! media frame are drawn on the page that holds them — the chart by `chart`, the diagram from its
//! cached drawing by `diagram`, the object from its preview and the rest from their still pictures —
//! and what cannot be drawn is named there. The branch an `mc:AlternateContent` takes is the first
//! this arm understands, never both; the frame rule is [`crate::render`]'s one rule.
//!
//! A shape that states no frame of its own inherits it from the placeholder it names, through the
//! slide's layout and then its master; a placeholder no part gives a frame is drawn in its kind's
//! default area, which the answer's notes state rather than either report. A shape that names no
//! placeholder and states no frame has nothing to place it by and is counted as one not drawn.
//!
//! # Where it deliberately differs
//!
//! * A shape's fill, outline, geometry, effects and transform are drawn through the shared shape
//!   paint layer, which names each property it cannot draw rather than silently replacing it. A
//!   three-dimensional shape is drawn flat and its property named; a pattern fill is named. A shape
//!   that draws no text and names no placeholder is counted only when it had no paint to draw: an
//!   empty placeholder — one holding the single empty paragraph an edit gives it — draws nothing and
//!   is no loss.
//! * A paragraph the deck states right-to-left with `a:pPr@rtl`, or one whose first strong character
//!   is, is drawn from the shape's right edge: each run's place is mirrored across the column and the
//!   run's own characters are ordered by the face that shaped them. A paragraph the deck states
//!   left-to-right with `rtl="0"` is drawn left to right however its characters read, because that is
//!   what the deck states. A word that does not fit is
//!   broken at its own opportunities, and a script whose words need a dictionary this engine has not
//!   is drawn as it stands and named on the page.
//! * A table resolves its style from the package's `ppt/tableStyles.xml` — its look flags and
//!   conditional regions — applying the package's default table style where it names none; a style
//!   the package does not carry is named and the table draws its own direct formatting. A row's
//!   stated height is a floor rather than the row's height: a row is drawn at its content's height
//!   when that is taller, a merged cell contributes its content to the rows it spans, and a cell's
//!   text is anchored where its `a:tcPr` states. A border resolves per shared edge by weight with a
//!   left-over-above tie and keeps its dash and compound form.
//! * A group's scale moves and resizes its children's boxes and their text, and the y factor is the
//!   one its text is scaled by; a non-uniform group therefore scales its text one way.
//! * Speaker notes, transitions, animations and handouts are not pages: they are not drawn, and they
//!   are not counted as gaps, exactly as the page-layout comparison reports them as not shown.
//! * A slide the deck marks hidden is not a page either, exactly as the page-layout comparison
//!   draws none: the deck is one page shorter and the report names the slide it left out. A slide
//!   the package holds no readable part for is the same: no page, and the slide is named. A page
//!   states which slide it is ([`super::RenderedPage::source`]), so the pages after a hidden one
//!   keep their slides' numbers.
//!
//! The bounds it enforces are the vocabulary's: the slides one call may draw and the largest page a
//! document may state. A document that states more, or a larger page, is refused rather than drawn.

use std::cell::Cell;
use std::collections::{BTreeMap, BTreeSet};
use std::rc::Rc;

use crate::font::order::{self, Direction};
use crate::font::set::{Embedded, Faces, Named, Run as Asked};
use crate::font::unicode::Slot;
use crate::operation::Failure;
use crate::package::family::{
    PPT_BASE, PPTX_SLIDES_PREFIX as SLIDES_PREFIX, PPTX_TABLE_STYLES_PART,
    PPTX_THEME_PART as THEME_PART, PRESENTATION,
};
use crate::support::local_name;
use crate::unshown::UnshownKind;
use crate::vocabulary::vocabulary;
use crate::writing::docx::layout::read::on;

use super::frame::{Content as FrameContent, Holds, Media, Stated};
use super::graphic;
use super::package::Package;
use super::page::{self, Colour, Frame, Size, Transform};
use super::shape::{Fill, Issue, Orientation, Placement, ShapePaint, apply_placement, paint};
use super::symbol;
use super::table::{self as shared_table, BorderForm, Edge, FallbackForm};
use super::text::{self, Case, Rendered};
use super::theme::{self, Palette, Set, Theme};
use super::xml::Node;
use super::{Item, Laid, Page, Rule, Text, parsed};

// ── the numbers this arm states ────────────────────────────────────────────────────────────────
//
// Every number below is the format's own, not a bound the vocabulary names: the fraction of a point
// a run's size is stated in, the insets a text body states when it states none, the size a run that
// states none is drawn at, the format's default leading, and how far a word may overrun a line and
// still count as fitting.

/// The fraction of a point one unit of a run's `sz` attribute is: DrawingML states hundredths.
const SIZE_UNIT_PT: f64 = 1e-2;

/// The inset a text body states at each side when it states none, in points: 91 440 EMU.
const DEFAULT_SIDE_INSET_PT: f64 = 91_440.0 / page::EMU_PER_POINT;

/// The inset it states above and below when it states none, in points: 45 720 EMU.
const DEFAULT_END_INSET_PT: f64 = 45_720.0 / page::EMU_PER_POINT;

/// The size a run that states none is drawn at, in points: a deck's own default, not a cell's.
const DECK_SIZE_PT: f64 = 18.0;

/// The fraction of a colour one unit of a colour modifier's `val` is: DrawingML states
/// hundred-thousandths of a whole.
const MODIFIER_UNIT: f64 = 1e-5;

/// The logical slots a master's `p:clrMap` maps onto the theme's colour scheme: the names a shape
/// states a colour by, each standing for one slot of `a:clrScheme`.
const CLR_MAP_SLOTS: [&str; 12] = [
    "bg1", "tx1", "bg2", "tx2", "accent1", "accent2", "accent3", "accent4", "accent5", "accent6",
    "hlink", "folHlink",
];

/// The multiple of a run's size a line of its text takes, as the format's default leading.
const LINE_HEIGHT: f64 = 1.2;

/// The unit a stored autofit scale, a line spacing reduction and a baseline shift state their values
/// in: thousandths of a percent, so 100 000 is the whole.
const THOUSANDTH_PERCENT: f64 = 1e-5;

/// Lay a pptx document out as its pages.
///
/// # Errors
///
/// The package holds no readable `ppt/presentation.xml`, or the presentation states more slides than
/// a render may produce. Both are the caller's to fix and are refused with the vocabulary's own
/// sentence; a page past the size bound is refused by the finishing pass every family shares.
#[expect(
    clippy::too_many_lines,
    reason = "one deck's pages: its size, faces, slides, comments and losses laid out together"
)]
pub(crate) fn render(
    parts: &[(String, Vec<u8>)],
    _file_name: &str,
    faces: &Faces,
    formula: &crate::FormulaInput,
) -> Result<Laid, Failure> {
    let package = Package::new(parts);
    // A presentation part that reached one of its bounds is named as that bound, not as a file that
    // could not be read; one the package does not hold is unreadable.
    let Some(presentation) = package.tree(PRESENTATION) else {
        return Err(match package.refused() {
            Some((part, bound)) => bound.failure(&part),
            None => super::refusal("render_unreadable"),
        });
    };
    let (size, stated_size) = slide_size(&presentation);
    let (width, height) = (size.width, size.height);
    // The faces the deck embeds outrank everything the caller's set holds, and the theme names the
    // face a run's reference resolves to. The pages' glyphs and face ids are recorded against this
    // set, so it is the one the drawing half is handed.
    let faces = faces.with_document(embedded(&package, &presentation));
    let faces = &faces;
    let relationships = package.targets(PRESENTATION);
    let slides = slide_parts(&package, &presentation, &relationships);
    if slides.len() > vocabulary().render.pages_max {
        let max = vocabulary().render.pages_max;
        return Err(Failure::usage(vocabulary().marks.format(
            "render_pages_max",
            &[
                ("count", &slides.len().to_string()),
                ("max", &max.to_string()),
            ],
        )));
    }
    let mut laid = Laid {
        faces: Some(faces.clone()),
        ..Laid::default()
    };
    laid.notes.extend(stated_size);
    let mut cache = Cache::default();
    // The master behind each layout part, resolved once through the one traversal the reading and
    // the writer use: a layout's own relationships decide it when the package holds the master they
    // name, and the master whose list names the layout otherwise, exactly as the writer reads it.
    let (listing, mut reported) = layout_masters(&package);
    // A part the traversal could not read whole is named here as the reading names it: the pages are
    // drawn from what the part stated, and the loss is said.
    laid.unshown.append(&mut reported);
    // The media parts an embedded object's preview image names: where the census counts the object's
    // own part, the object is the loss, not its preview. Found from the package's own statement for
    // every part that embeds an object, so a hidden slide and one the deck's list does not name are
    // counted as a drawn slide is, and no preview is decoded on the way. A `p:oleObj` is the
    // document's statement that the `a:blip` it holds is an object's preview.
    let previews = super::package::object_previews(&package, PPT_BASE, &OBJECTS);
    let mut hidden_comments = 0_usize;
    for (index, part) in slides.iter().enumerate() {
        let number = index + 1;
        // A slide the deck names no part for, or one whose part the package does not hold, has no
        // page to draw: the deck is one page shorter, and the slide is named so a reader knows
        // which. A part that reached one of its own bounds is named as that bound.
        let Some(name) = part.as_deref() else {
            laid.unshown.push(missing_slide(number));
            continue;
        };
        let Some(slide) = package.tree(name) else {
            match package.refused_for(name) {
                Some(bound) => laid.unshown.push(bound.line(name)),
                None => laid.unshown.push(missing_slide(number)),
            }
            hidden_comments += slide_comments(&package, name);
            continue;
        };
        // A slide the deck marks hidden is not drawn: the deck is one page shorter and the report
        // names the slide it left out.
        if hidden(&slide) {
            laid.unshown.push(
                vocabulary()
                    .marks
                    .format("render_slide_hidden", &[("n", &number.to_string())]),
            );
            hidden_comments += slide_comments(&package, name);
            continue;
        }
        let rels = package.targets(name);
        let (placeholders, scheme) =
            Placeholders::of(&package, &presentation, &listing, name, &mut cache);
        let deck = scheme.deck(&placeholders, &slide, number, formula.moment);
        let mut page = Page::new(width, height);
        // What the picture is a picture of: a deck's pages are its slides, and a slide the deck
        // hides or does not resolve leaves the pages after it numbered as their own slides.
        page.identity.source = Some(
            vocabulary()
                .marks
                .format("render_slide_source", &[("n", &number.to_string())]),
        );
        draw_slide(
            &package,
            &mut page,
            &slide,
            &rels,
            &placeholders,
            faces,
            &deck,
        );
        let comments = slide_comments(&package, name);
        if comments > 0 {
            page.note(super::comment_note(comments));
        }
        laid.pages.push(page);
    }
    laid.notes.extend(super::unanchored_comment_note(
        deck_comments(&package, &slides) + hidden_comments,
    ));
    // A slide part the package holds and the deck's own list does not name is not drawn — the list is
    // the deck's statement of its slides — and it is named rather than dropped in silence.
    let listed: BTreeSet<&str> = slides.iter().flatten().map(String::as_str).collect();
    for name in package.names() {
        if name.starts_with(SLIDES_PREFIX) && crate::support::is_xml(name) && !listed.contains(name)
        {
            // The part is named rather than numbered: a slide the deck's list does not name has no
            // place in that list, and numbering it by its file would give two slides one number.
            laid.unshown.push(vocabulary().marks.format(
                "render_slide_unlisted",
                &[("part", &crate::support::sentence_value(name.to_string()))],
            ));
        }
    }
    // An auxiliary part refused for reaching one of its bounds is named, not passed off as absent —
    // each one, as the reading half names each. A slide the loop above named where it stood is
    // already stated, so it is not named a second time here.
    let named: BTreeSet<String> = laid.unshown.iter().cloned().collect();
    laid.unshown.extend(
        package
            .refused_lines()
            .into_iter()
            .filter(|line| !named.contains(line)),
    );
    // The media, diagram, chart and embedded-object parts the package holds and no page draws are
    // counted from the parts themselves, as a reading of the same package counts them; an object's
    // preview image is the object, not a drawing of its own, where the census counts the object's
    // own part.
    for line in super::package::unopened(&package, PPT_BASE, &previews).drawn() {
        laid.unshown.push(line);
    }
    Ok(laid)
}

/// What a slide package states an embedded object by: the `p:oleObj` element, the `r:id` on it that
/// names the object's own part, and the `a:blip` inside it that names the preview.
const OBJECTS: super::package::Objects<'_> = super::package::Objects {
    owners: &[("p", "oleObj")],
    object: ("p", "oleObj", "r:id"),
    preview: &[("a", "blip", "r:embed")],
};

/// The line a slide no page is drawn for is named with.
fn missing_slide(number: usize) -> String {
    vocabulary()
        .marks
        .format("render_slide_missing", &[("n", &number.to_string())])
}

/// How many elements named `local` `node` holds, at any depth.
fn count_named(node: &Node, local: &str) -> usize {
    node.children
        .iter()
        .map(|child| usize::from(local_name(&child.name) == local) + count_named(child, local))
        .sum()
}

/// The comment parts `owner`'s relationships name.
fn comment_parts(package: &Package<'_>, owner: &str) -> Vec<String> {
    package
        .relationships(owner)
        .values()
        .filter(|relationship| relationship.kind.ends_with("/comments"))
        .map(|relationship| relationship.target.clone())
        .collect()
}

/// The comments and replies one comment part holds.
fn part_comments(package: &Package<'_>, part: &str) -> usize {
    package.tree(part).map_or(0, |root| {
        count_named(&root, "cm") + count_named(&root, "reply")
    })
}

/// The comments and replies a slide's comment parts hold.
fn slide_comments(package: &Package<'_>, slide: &str) -> usize {
    comment_parts(package, slide)
        .iter()
        .map(|part| part_comments(package, part))
        .sum()
}

/// The comments and replies a deck's comment parts hold that no slide relates to.
fn deck_comments(package: &Package<'_>, slides: &[Option<String>]) -> usize {
    let related: BTreeSet<String> = slides
        .iter()
        .flatten()
        .flat_map(|slide| comment_parts(package, slide))
        .collect();
    package
        .names()
        .filter(|name| name.starts_with("ppt/comments/") && crate::support::is_xml(name))
        .filter(|name| !related.contains(*name))
        .map(|name| part_comments(package, name))
        .sum()
}

/// The faces a deck embeds: `p:embeddedFontLst` names each typeface and, beside it, the relationship
/// of each member the package carries under `ppt/fonts/`.
///
/// A member is a `.fntdata` container: a deck's own face is an EOT container around the program, and
/// a package that states a key beside the typeface scrambles the whole member with it rather than a
/// Word member's first thirty-two bytes. The bytes as the package holds them are tried first and the
/// deobfuscated ones second, because a deck that states a key it did not use must still draw; a
/// member that is neither is held as an unreadable face, which the answer names.
fn embedded(package: &Package<'_>, presentation: &Node) -> Vec<Embedded> {
    const MEMBERS: [(&str, bool, bool); 4] = [
        ("p:regular", false, false),
        ("p:bold", true, false),
        ("p:italic", false, true),
        ("p:boldItalic", true, true),
    ];
    let Some(list) = presentation.child("p:embeddedFontLst") else {
        return Vec::new();
    };
    let relationships = package.targets(PRESENTATION);
    let mut faces = Vec::new();
    for font in list.children_named("p:embeddedFont") {
        let Some(family) = font
            .child("p:font")
            .and_then(|face| face.attribute("typeface"))
            .filter(|name| !name.is_empty())
        else {
            continue;
        };
        let key = font
            .child("p:font")
            .and_then(|face| face.attribute("fontKey"))
            .and_then(super::package::guid);
        for (element, bold, italic) in MEMBERS {
            let Some(member) = font.child(element) else {
                continue;
            };
            let Some(bytes) = member
                .attribute("r:id")
                .and_then(|id| relationships.get(id))
                .and_then(|part| package.part(part))
            else {
                continue;
            };
            let bytes = super::package::face_bytes(
                bytes,
                key,
                crate::font::FaceFile::deobfuscate_fntdata,
                true,
            );
            faces.push(Embedded {
                family: family.to_owned(),
                bold,
                italic,
                bytes,
            });
        }
    }
    faces
}

/// The page a deck stating no slide size is drawn at: the format's assumed 720 by 540 points.
fn default_slide_size() -> Size {
    Size {
        width: vocabulary().page.slide_width_pt,
        height: vocabulary().page.slide_height_pt,
    }
}

/// The note naming the size a deck stating no slide size is drawn at.
fn absent_slide_size(size: Size) -> String {
    vocabulary().marks.format(
        "render_slide_size_absent",
        &[
            ("width", &super::mark_value(size.width)),
            ("height", &super::mark_value(size.height)),
        ],
    )
}

/// The page the presentation states, in points, and the lines naming an axis it leaves out, states
/// as no positive number of points, or leaves out entirely. A stated, positive axis is drawn as
/// stated; only the other axis is the format's assumed default, and the answer's notes name the axis
/// and the default. A presentation stating no size at all, or one stating neither axis, is drawn at
/// the assumed default and named too.
fn slide_size(presentation: &Node) -> (Size, Vec<String>) {
    let default = default_slide_size();
    let Some(stated) = presentation.child("p:sldSz") else {
        return (default, vec![absent_slide_size(default)]);
    };
    let (across, down) = (Axis::of(stated, "cx"), Axis::of(stated, "cy"));
    if matches!((&across, &down), (Axis::Absent, Axis::Absent)) {
        return (default, vec![absent_slide_size(default)]);
    }
    let mut lines = Vec::new();
    let width = across.points(default.width, "width", &mut lines);
    let height = down.points(default.height, "height", &mut lines);
    // One axis stated and the other left out: the stated one is honoured, the absent one is the
    // default page's, and the answer's notes name the axis the deck did not state. An invalid axis
    // is named by `points`, and an absent partner is named by its own mark.
    match (&across, &down) {
        (Axis::Stated(width), Axis::Absent) => lines.push(vocabulary().marks.format(
            "render_slide_size_partial",
            &[
                ("stated", "width"),
                ("absent", "height"),
                ("stated_pt", &super::mark_value(*width)),
                ("default_pt", &super::mark_value(default.height)),
            ],
        )),
        (Axis::Absent, Axis::Stated(height)) => lines.push(vocabulary().marks.format(
            "render_slide_size_partial",
            &[
                ("stated", "height"),
                ("absent", "width"),
                ("stated_pt", &super::mark_value(*height)),
                ("default_pt", &super::mark_value(default.width)),
            ],
        )),
        (Axis::Absent, _) => lines.push(vocabulary().marks.format(
            "render_slide_size_axis_absent",
            &[
                ("axis", "width"),
                ("default_pt", &super::mark_value(default.width)),
            ],
        )),
        (_, Axis::Absent) => lines.push(vocabulary().marks.format(
            "render_slide_size_axis_absent",
            &[
                ("axis", "height"),
                ("default_pt", &super::mark_value(default.height)),
            ],
        )),
        _ => {}
    }
    (Size { width, height }, lines)
}

/// One axis of the slide size the presentation states: absent, a positive number of points, or a
/// value that is no positive number.
enum Axis {
    Absent,
    Stated(f64),
    Invalid,
}

impl Axis {
    /// The axis `p:sldSz` states under `name`.
    fn of(stated: &Node, name: &str) -> Self {
        match stated.attribute(name) {
            None => Self::Absent,
            Some(value) => match emu_pt(value) {
                Some(points) if points > 0.0 => Self::Stated(points),
                _ => Self::Invalid,
            },
        }
    }

    /// The points this axis is drawn at: the stated number or the default, and a stated value that is
    /// no positive number of points is named because it is not silently replaced by the default.
    fn points(&self, default: f64, name: &str, lines: &mut Vec<String>) -> f64 {
        match *self {
            Self::Stated(points) => points,
            Self::Absent => default,
            Self::Invalid => {
                lines.push(vocabulary().marks.format(
                    "render_slide_size_ignored",
                    &[("axis", name), ("default_pt", &super::mark_value(default))],
                ));
                default
            }
        }
    }
}

/// The slide parts the presentation's own list names, in its order; a slide whose relationship
/// cannot be resolved keeps its slot as `None`. A list that resolves no slide at all — the deck's
/// relationship part is absent, or cut before it states an entry — leaves the conventionally
/// numbered slide parts as the order, which is the order the reading answers the same bytes with.
fn slide_parts(
    package: &Package<'_>,
    presentation: &Node,
    relationships: &BTreeMap<String, String>,
) -> Vec<Option<String>> {
    let listed: Vec<Option<String>> = presentation.child("p:sldIdLst").map_or_default(|list| {
        list.children_named("p:sldId")
            .map(|slide| {
                slide
                    .attribute("r:id")
                    .and_then(|id| relationships.get(id).cloned())
            })
            .collect()
    });
    if listed.iter().any(Option::is_some) {
        return listed;
    }
    crate::deck::numbered_slides(&package.names().collect::<Vec<_>>())
        .into_iter()
        .map(Some)
        .collect()
}

/// Whether the slide states that the deck hides it: `<p:sld ... show="0">`.
fn hidden(slide: &Node) -> bool {
    slide.attribute("show").is_some_and(is_false)
}

/// One slide's page: the nearest background, then the master's shapes, the layout's, and the
/// slide's own, in that order.
fn draw_slide(
    package: &Package<'_>,
    page: &mut Page,
    slide: &Node,
    rels: &BTreeMap<String, String>,
    placeholders: &Placeholders,
    faces: &Faces,
    deck: &Deck<'_>,
) {
    background(package, page, slide, rels, placeholders, deck);
    let tree = slide
        .child("p:cSld")
        .and_then(|common| common.child("p:spTree"));
    let slide_placeholders: Vec<&Node> = tree.map_or_else(Vec::new, |tree| {
        tree.children.iter().filter_map(placeholder).collect()
    });
    let (overridden_layout, overridden_master) =
        overridden_placeholders(placeholders, &slide_placeholders);
    let slide_shows_master = shows_master(slide);
    let layout_shows_master = placeholders
        .layout_tree
        .as_ref()
        .is_none_or(|layout| shows_master(layout));
    if slide_shows_master
        && layout_shows_master
        && let Some(master) = &placeholders.master_tree
    {
        draw_inherited_shapes(
            package,
            page,
            master,
            &placeholders.master_rels,
            placeholders,
            faces,
            deck,
            &overridden_master,
        );
    }
    if slide_shows_master && let Some(layout) = &placeholders.layout_tree {
        draw_inherited_shapes(
            package,
            page,
            layout,
            &placeholders.layout_rels,
            placeholders,
            faces,
            deck,
            &overridden_layout,
        );
    }
    if let Some(tree) = tree {
        draw_shapes(
            package,
            page,
            tree,
            rels,
            Placement::identity(),
            placeholders,
            faces,
            deck,
            None,
            None,
            0,
            &[],
        );
    }
    if deck.missing_moment.get() {
        page.state(
            vocabulary()
                .marks
                .format("render_print_moment_missing", &[]),
        );
    }
}

/// Whether a part states that the shapes behind it are shown: `showMasterSp` absent or true.
fn shows_master(part: &Node) -> bool {
    part.attribute("showMasterSp")
        .is_none_or(|value| !is_false(value))
}

/// Whether an XML boolean attribute value is false.
fn is_false(value: &str) -> bool {
    value == "0" || value.eq_ignore_ascii_case("false")
}

/// Which layout and master placeholders the slide fills or the layout overrides, aligned with each
/// part's placeholder list.
fn overridden_placeholders(
    placeholders: &Placeholders,
    slide_placeholders: &[&Node],
) -> (Vec<bool>, Vec<bool>) {
    let mut layout = vec![false; placeholders.layout.len()];
    let mut master = vec![false; placeholders.master.len()];
    for ph in slide_placeholders {
        let (layout_index, master_index) = placeholders.match_indices(ph);
        if let Some(index) = layout_index {
            layout[index] = true;
        }
        if let Some(index) = master_index {
            master[index] = true;
        }
    }
    for placeholder in &placeholders.layout {
        if let Some(index) = placeholders
            .master
            .iter()
            .position(|candidate| candidate.serves(placeholder.kind.as_deref()))
        {
            master[index] = true;
        }
    }
    (layout, master)
}

/// Whether the master's `p:hf` enables an inherited placeholder of `kind`: a footer, slide number
/// or date placeholder is hidden only when its flag is stated false.
fn hf_shows(master: Option<&Node>, kind: Option<&str>) -> bool {
    let Some(flag) = kind.filter(|kind| matches!(*kind, "ftr" | "sldNum" | "dt")) else {
        return true;
    };
    master
        .and_then(|master| master.child("p:hf"))
        .and_then(|hf| hf.attribute(flag))
        .is_none_or(|value| !is_false(value))
}

/// Draw one inherited part's tree — the layout's or the master's — skipping overridden and hidden
/// placeholders.
#[expect(
    clippy::too_many_arguments,
    reason = "one part's tree: the package, the page, the part, its relationships, the placeholders \
              it inherits, the faces it draws with, what the slide is drawn with and which \
              placeholders the slide or layout overrides"
)]
fn draw_inherited_shapes(
    package: &Package<'_>,
    page: &mut Page,
    root: &Node,
    rels: &BTreeMap<String, String>,
    placeholders: &Placeholders,
    faces: &Faces,
    deck: &Deck<'_>,
    overridden: &[bool],
) {
    let Some(tree) = root
        .child("p:cSld")
        .and_then(|common| common.child("p:spTree"))
    else {
        return;
    };
    let master = placeholders.master_tree.as_deref();
    let mut index = 0;
    for shape in &tree.children {
        if let Some(ph) = placeholder(shape) {
            let skip = overridden.get(index).copied().unwrap_or(false)
                || !hf_shows(master, ph.attribute("type"));
            index += 1;
            if skip {
                continue;
            }
        }
        draw_shape(
            package,
            page,
            shape,
            rels,
            Placement::identity(),
            placeholders,
            faces,
            deck,
            None,
            None,
            0,
            &[],
        );
    }
}

/// What a slide's layout and master state for the placeholders it names, by the `p:ph` each shape
/// carries. The engine's own decks state every frame and every style; a deck that leaves one to its
/// layout — which is how a real template places and draws its text — is drawn where the layout puts
/// it, in the styles the layout and its master state.
#[derive(Default)]
struct Placeholders {
    /// The layout's placeholder shapes.
    layout: Vec<Placeholder>,
    /// The layout's own master's placeholder shapes.
    master: Vec<Placeholder>,
    /// The styles the layout's own master states for each placeholder kind, which answer a
    /// placeholder the layout and the master's own placeholders state nothing about.
    styles: Option<Styles>,
    /// The colour map the master states, with the layout's own override applied.
    map: ColourMap,
    /// The layout's own part tree, when the slide names one the package holds.
    layout_tree: Option<Rc<Node>>,
    /// The relationships the layout's own part states.
    layout_rels: BTreeMap<String, String>,
    /// The master's own part tree, when the layout resolves one the package holds.
    master_tree: Option<Rc<Node>>,
    /// The relationships the master's own part states.
    master_rels: BTreeMap<String, String>,
}

/// What the master behind a slide states for every run and every page: the theme it names, the
/// colours that theme's scheme states, and the presentation's own default text style.
#[derive(Default)]
struct Scheme {
    /// The theme the master names: the faces a run's theme reference resolves to, and the
    /// script-keyed faces its text is drawn in.
    theme: Theme,
    /// The colours that theme's scheme states, which each slide resolves its own logical slots
    /// through: a slide's `p:clrMapOvr` may mean a different scheme slot by the same name than its
    /// layout does. Shared rather than copied: every slide of the master takes the same scheme.
    palette: Rc<Palette>,
    /// The theme's format scheme: the fill, line and effect style lists its shapes refer to.
    formats: paint::ThemeScheme,
    /// What the presentation states once for its pages: its default text style, its first master's
    /// styles and the theme's minor set.
    defaults: Defaults,
}

/// One placeholder a layout or a master states: what it is matched by, the frame it stands at, the
/// styles its text inherits and the text body properties it states.
#[derive(Clone, Default)]
struct Placeholder {
    /// Its `p:ph/@idx`, which a slide's own placeholder names it by.
    idx: Option<String>,
    /// Its `p:ph/@type`: the kind of placeholder, or `None` for the object placeholder the format
    /// writes without one.
    kind: Option<String>,
    /// The frame its `a:xfrm` states.
    frame: Option<Frame>,
    /// Its `a:lstStyle`, per outline level.
    levels: Levels,
    /// Its `a:bodyPr`: the anchor, insets and wrap a slide's own placeholder inherits.
    boxed: Boxed,
}

impl Placeholder {
    /// Whether this is the layout placeholder a slide's `p:ph` names: by `idx` when the slide states
    /// one, else by title family, else by type.
    fn named_by(&self, ph: &Node) -> bool {
        if let Some(idx) = ph.attribute("idx") {
            return self.idx.as_deref() == Some(idx);
        }
        let kind = ph.attribute("type");
        if crate::deck::is_title(kind) {
            return crate::deck::is_title(self.kind.as_deref());
        }
        if self.kind.is_none() || kind.is_none() {
            return crate::deck::family(kind).matches(crate::deck::family(self.kind.as_deref()));
        }
        self.kind.as_deref() == kind
    }

    /// Whether this is the master placeholder a layout placeholder of `kind` inherits from: a title
    /// from the title family, a date, footer or slide number from its own exact type, and every other
    /// placeholder from the body family — the one rule the writer reads a master placeholder by, so
    /// the two halves cannot disagree about which master placeholder serves a slide's.
    fn serves(&self, kind: Option<&str>) -> bool {
        crate::deck::family(kind).matches(crate::deck::family(self.kind.as_deref()))
    }
}

/// The master behind each layout part, resolved once through the one traversal the reading and the
/// writer use, and the lines naming the parts that traversal could not read whole: a layout's own
/// relationships decide its master when the package holds the master they name, and the master whose
/// list names the layout otherwise.
fn layout_masters(package: &Package<'_>) -> (BTreeMap<String, String>, Vec<String>) {
    let mut source = PackageSource {
        package,
        parts: BTreeMap::new(),
        reported: Vec::new(),
    };
    let listing = crate::deck::layouts(&mut source)
        .into_iter()
        .filter_map(|listed| listed.master.map(|master| (listed.part, master)))
        .collect();
    (listing, source.reported)
}

/// The renderer's view of a package for [`crate::deck::layouts`]: the part's bytes, borrowed from the
/// package and kept for the traversal's later lookups.
struct PackageSource<'a, 'b> {
    package: &'a Package<'b>,
    parts: BTreeMap<String, &'b [u8]>,
    /// The lines naming the parts the traversal could not read whole.
    reported: Vec<String>,
}

impl crate::deck::Parts for PackageSource<'_, '_> {
    fn part(&mut self, name: &str) -> Option<std::borrow::Cow<'_, [u8]>> {
        if let Some(bytes) = self.parts.get(name) {
            return Some(std::borrow::Cow::Borrowed(bytes));
        }
        let bytes = self.package.part(name)?;
        self.parts.insert(name.to_string(), bytes);
        Some(std::borrow::Cow::Borrowed(bytes))
    }

    fn holds(&mut self, name: &str) -> bool {
        self.package.part(name).is_some()
    }

    fn names(&mut self) -> Vec<String> {
        self.package.names().map(str::to_string).collect()
    }

    fn unreadable(&mut self, line: String) {
        self.reported.push(line);
    }
}

/// What one render reads and keeps for the slides that come after: each layout's placeholders, and
/// the scheme each master's theme part states.
#[derive(Default)]
struct Cache {
    /// Each layout's placeholders, with the scheme its master's theme states. Both are read together,
    /// so a slide on a layout another slide already used takes both facts from one entry.
    layouts: BTreeMap<String, (Rc<Placeholders>, Rc<Scheme>)>,
    /// Each theme part's scheme, shared by every layout whose master names that theme: a deck's
    /// slides share a handful of themes, and a deck with several masters names one theme per master.
    schemes: BTreeMap<String, Rc<Scheme>>,
}

impl Placeholders {
    /// What the slide's own layout and master state for the placeholders it names, and the scheme
    /// the master's theme states for every run.
    ///
    /// A deck's slides share a handful of layouts, so each layout's own placeholders, its master's,
    /// the styles and colour map that master states are read once and kept in `cache` for the slides
    /// that come after, and each slide takes the entry its layout was given rather than a copy of it.
    /// The frames, the styles and the theme all come from the master the layout resolves to, so a deck
    /// with several masters takes every one of them from the same one.
    fn of(
        package: &Package<'_>,
        presentation: &Node,
        listing: &BTreeMap<String, String>,
        slide: &str,
        cache: &mut Cache,
    ) -> (Rc<Self>, Rc<Scheme>) {
        let rels = package.relationships(slide);
        let layout = rels
            .values()
            .find(|relationship| {
                relationship
                    .kind
                    .ends_with(crate::package::family::REL_SLIDE_LAYOUT)
            })
            .map(|relationship| relationship.target.clone());
        if let Some((placeholders, scheme)) =
            layout.as_ref().and_then(|layout| cache.layouts.get(layout))
        {
            return (Rc::clone(placeholders), Rc::clone(scheme));
        }
        let mut placeholders = Self::default();
        let layout_tree = layout.as_deref().and_then(|layout| package.tree(layout));
        if let Some(tree) = &layout_tree {
            placeholders.layout = placeholder_shapes(tree);
        }
        placeholders.layout_rels = layout
            .as_deref()
            .map(|layout| (*package.targets(layout)).clone())
            .unwrap_or_default();
        // The master behind the layout, resolved by the shared traversal: a layout's own
        // relationships decide it when the package holds the master they name, and the master whose
        // list names the layout otherwise — the same master the writer frames and styles from. A
        // layout the deck does not list is read from its own relationship alone.
        let master = layout.as_deref().and_then(|layout| {
            listing.get(layout).cloned().or_else(|| {
                package
                    .relationships(layout)
                    .values()
                    .find(|relationship| {
                        relationship
                            .kind
                            .ends_with(crate::package::family::REL_SLIDE_MASTER)
                    })
                    .map(|relationship| relationship.target.clone())
            })
        });
        let master_tree = master.as_deref().and_then(|master| package.tree(master));
        if let Some(tree) = &master_tree {
            placeholders.master = placeholder_shapes(tree);
            placeholders.styles = Some(Styles::read(Some(tree.as_ref())));
        }
        placeholders.map = ColourMap::read(
            master_tree
                .as_ref()
                .and_then(|master| master.child("p:clrMap")),
        );
        if let Some(layout) = &layout_tree {
            placeholders.map.override_with(layout.child("p:clrMapOvr"));
        }
        placeholders.master_rels = master
            .as_deref()
            .map(|master| (*package.targets(master)).clone())
            .unwrap_or_default();
        placeholders.layout_tree = layout_tree;
        placeholders.master_tree = master_tree;
        // The theme the master names, and the deck's own `theme1.xml` when no master names one: a deck
        // with several masters draws each slide in its own master's scheme, and a slide whose master
        // states no theme of its own still draws in the deck's.
        let theme_part = master
            .as_deref()
            .and_then(|master| {
                package
                    .relationships(master)
                    .values()
                    .find(|relationship| {
                        relationship
                            .kind
                            .ends_with(crate::package::family::REL_THEME)
                    })
                    .map(|relationship| relationship.target.clone())
            })
            .unwrap_or_else(|| THEME_PART.to_string());
        let scheme = Rc::clone(
            cache
                .schemes
                .entry(theme_part.clone())
                .or_insert_with(|| Rc::new(Scheme::read(package, presentation, &theme_part))),
        );
        let placeholders = Rc::new(placeholders);
        if let Some(layout) = layout {
            cache
                .layouts
                .insert(layout, (Rc::clone(&placeholders), Rc::clone(&scheme)));
        }
        (placeholders, scheme)
    }

    /// The layout placeholder `shape` names and the master placeholder that one inherits from.
    fn matched<'a>(&'a self, shape: &Node) -> (Option<&'a Placeholder>, Option<&'a Placeholder>) {
        let Some(ph) = placeholder(shape) else {
            return (None, None);
        };
        let (layout, master) = self.match_indices(ph);
        (
            layout.map(|index| &self.layout[index]),
            master.map(|index| &self.master[index]),
        )
    }

    /// The indices of the layout and master placeholders a `p:ph` names.
    fn match_indices(&self, ph: &Node) -> (Option<usize>, Option<usize>) {
        let layout = self
            .layout
            .iter()
            .position(|candidate| candidate.named_by(ph));
        // A layout that states no placeholder of its own still inherits from the master one of the
        // same kind, so the master is matched from what the layout states when it states anything.
        let kind = layout.map_or_else(
            || ph.attribute("type"),
            |index| self.layout[index].kind.as_deref(),
        );
        let master = self
            .master
            .iter()
            .position(|candidate| candidate.serves(kind));
        (layout, master)
    }

    /// The frame the shape's placeholder inherits: the layout's own first, then its master's.
    fn frame(&self, shape: &Node) -> Option<Frame> {
        let (layout, master) = self.matched(shape);
        layout
            .and_then(|placeholder| placeholder.frame)
            .or_else(|| master.and_then(|placeholder| placeholder.frame))
    }
}

impl Scheme {
    /// The theme, palette and defaults a master's theme part states.
    fn read(package: &Package<'_>, presentation: &Node, theme_part: &str) -> Self {
        let (theme, palette, formats) = match package.tree(theme_part) {
            Some(root) => {
                let formats = paint::ThemeScheme::read(&root);
                let palette = std::rc::Rc::clone(&formats.colours);
                (Theme::from_root(&root), palette, formats)
            }
            None => (
                Theme::default(),
                Rc::new(Palette::default()),
                paint::ThemeScheme::default(),
            ),
        };
        let defaults = Defaults::read(package, presentation, &theme);
        Self {
            theme,
            palette,
            formats,
            defaults,
        }
    }

    /// What the slide's shapes are drawn with: the theme its master names, the deck's default style
    /// and the colours its own colour map resolves.
    fn deck<'a>(
        &'a self,
        placeholders: &Placeholders,
        slide: &Node,
        number: usize,
        moment: Option<crate::Moment>,
    ) -> Deck<'a> {
        let mut map = placeholders.map.clone();
        map.override_with(slide.child("p:clrMapOvr"));
        Deck {
            theme: &self.theme,
            formats: &self.formats,
            defaults: &self.defaults,
            colours: Colours {
                palette: Rc::clone(&self.palette),
                map,
            },
            number,
            moment: moment.map(super::moment_date_time),
            missing_moment: Cell::new(false),
        }
    }
}

/// What one slide's shapes are drawn with: the theme its master names, the deck's default style,
/// the colours its own colour map resolves and the fields its text prints.
struct Deck<'a> {
    /// The theme the slide's master names, which answers every theme reference a run makes.
    theme: &'a Theme,
    /// The theme's format scheme, which answers every shape style reference.
    formats: &'a paint::ThemeScheme,
    /// The presentation's own default text style and its first master's styles.
    defaults: &'a Defaults,
    /// The colours the slide resolves its logical slots through.
    colours: Colours,
    /// The slide's one-based position in the presentation, which a slide-number field prints.
    number: usize,
    /// The date and time a date or time field prints, or `None` when the caller gave no moment.
    moment: Option<(String, String)>,
    /// Whether a date or time field found no moment to print.
    missing_moment: Cell<bool>,
}

/// The placeholder shapes one layout or master states, with what each says about its own text.
fn placeholder_shapes(root: &Node) -> Vec<Placeholder> {
    let Some(tree) = root
        .child("p:cSld")
        .and_then(|common| common.child("p:spTree"))
    else {
        return Vec::new();
    };
    tree.children
        .iter()
        .filter_map(|shape| {
            let ph = placeholder(shape)?;
            let text = shape.child("p:txBody");
            Some(Placeholder {
                idx: ph.attribute("idx").map(str::to_string),
                kind: ph.attribute("type").map(str::to_string),
                frame: shape
                    .child("p:spPr")
                    .and_then(|properties| properties.child("a:xfrm"))
                    .or_else(|| shape.child("p:xfrm"))
                    .and_then(|xfrm| super::shape::shape_frame(xfrm).ok().flatten()),
                levels: Levels::read(text.and_then(|text| text.child("a:lstStyle"))),
                boxed: Boxed::read(text.and_then(|text| text.child("a:bodyPr"))),
            })
        })
        .collect()
}

/// The `p:ph` element a shape states, when it names a placeholder: any shape's own non-visual
/// properties hold it, so a picture or a graphic frame can fill a placeholder as a text shape can.
fn placeholder(shape: &Node) -> Option<&Node> {
    shape
        .children
        .iter()
        .find(|child| {
            child.name.starts_with("p:nv") && child.name.ends_with("Pr") && child.name != "p:nvPr"
        })
        .and_then(|properties| properties.child("p:nvPr"))
        .and_then(|properties| properties.child("p:ph"))
}

/// The area a placeholder of a kind takes when neither the slide, its layout nor its master states
/// a frame: a title across the top of the page, everything else in the content area below it. The
/// fractions are the engine's own, stated once in [`crate::deck`] so that a placeholder the renderer
/// has to place stands where the writer writes one. The kind is the placeholder's own, read the way
/// the writer reads it, so a placeholder stating both an `idx` and a title type is placed in the
/// title's band by both halves.
fn default_frame(page: &Page, kind: Kind) -> Frame {
    let (x, y, width, height) = match kind {
        Kind::Title => crate::deck::TITLE_PLACE,
        Kind::Body | Kind::Other => crate::deck::CONTENT_PLACE,
    };
    Frame {
        x: page.geometry.width_pt * x,
        y: page.geometry.height_pt * y,
        width: page.geometry.width_pt * width,
        height: page.geometry.height_pt * height,
    }
}

/// The `p:bg` a part states, when it states one.
fn background_of(part: &Node) -> Option<&Node> {
    part.child("p:cSld").and_then(|common| common.child("p:bg"))
}

/// The nearest stated background — the slide's, else its layout's, else its master's, else the
/// theme's — drawn as the page's first item, never stacked.
fn background(
    package: &Package<'_>,
    page: &mut Page,
    slide: &Node,
    rels: &BTreeMap<String, String>,
    placeholders: &Placeholders,
    deck: &Deck<'_>,
) {
    let empty = BTreeMap::new();
    let (background, rels) = if let Some(background) = background_of(slide) {
        (Some(background), rels)
    } else if let Some(background) = placeholders.layout_tree.as_deref().and_then(background_of) {
        (Some(background), &placeholders.layout_rels)
    } else if let Some(background) = placeholders.master_tree.as_deref().and_then(background_of) {
        (Some(background), &placeholders.master_rels)
    } else {
        (None, &empty)
    };
    let map = deck.colours.map();
    let context = paint::Context::with_rels(deck.formats, &map, rels);
    let mut issues = Vec::new();
    let read = match background {
        Some(background) => background_fill(background, deck, &context, &mut issues),
        None => theme_background(deck, &context, &mut issues),
    };
    if issues.iter().any(|issue| matches!(issue, Issue::Fill)) {
        page.add_unshown(UnshownKind::Background, 1);
    }
    let frame = Frame {
        x: 0.0,
        y: 0.0,
        width: page.geometry.width_pt,
        height: page.geometry.height_pt,
    };
    let paint = ShapePaint {
        geometry: super::shape::geometry::rectangle_geometry(frame),
        fill: read.fill,
        stroke: None,
        effects: Vec::new(),
        transform: Transform::default(),
    };
    let item = if let Some(picture) = read.picture {
        super::picture::place(page, package, &picture, None, paint, Vec::new(), |paint| {
            paint::to_item(&paint, frame)
        })
        .0
    } else {
        super::shape::non_empty(paint::to_item(&paint, frame).0)
    };
    if let Some(item) = item {
        page.push(item);
    }
}

/// Read a `p:bg` element's fill: `p:bgPr`'s own fill child, or `p:bgRef`'s theme style entry with
/// the reference's colour as `phClr`.
fn background_fill(
    background: &Node,
    deck: &Deck<'_>,
    context: &paint::Context<'_>,
    issues: &mut Vec<Issue>,
) -> paint::ReadFill {
    if let Some(properties) = background.child("p:bgPr") {
        let Some(fill) = super::shape::fill_child(properties) else {
            return no_fill();
        };
        return paint::fill_element_with(fill, context, None, issues);
    }
    let Some(reference) = background.child("p:bgRef") else {
        return no_fill();
    };
    let Some(index) = reference
        .attribute("idx")
        .and_then(|value| value.trim().parse::<usize>().ok())
    else {
        issues.push(Issue::Fill);
        return no_fill();
    };
    if index == 0 {
        return no_fill();
    }
    let Some(style) = deck.formats.background_style(index) else {
        issues.push(Issue::Fill);
        return no_fill();
    };
    let placeholder = reference.children.iter().find_map(|child| {
        super::colour::read(child, deck.formats.colours.scheme(), context.map, None)
    });
    paint::fill_element_with(style, context, placeholder, issues)
}

/// The theme's own background: the first `a:bgFillStyleLst` entry with the mapped `bg1` colour as
/// `phClr`.
fn theme_background(
    deck: &Deck<'_>,
    context: &paint::Context<'_>,
    issues: &mut Vec<Issue>,
) -> paint::ReadFill {
    let Some(style) = deck.formats.background_style(1001) else {
        return no_fill();
    };
    let placeholder = deck.colours.scheme("bg1").map(page::Ink::opaque);
    paint::fill_element_with(style, context, placeholder, issues)
}

/// A background that states no fill.
fn no_fill() -> paint::ReadFill {
    paint::ReadFill {
        fill: Fill::None,
        picture: None,
    }
}

/// A length in EMU as points, or `None` when the slide states a number that is not one. Named apart
/// from the writer's own `points`, which turns a twips attribute into points.
fn emu_pt(value: &str) -> Option<f64> {
    Some(parsed(value)? / page::EMU_PER_POINT)
}

/// A length attribute, in points.
fn length(node: &Node, name: &str) -> Option<f64> {
    node.attribute(name).and_then(emu_pt)
}

// ── frames and groups ──────────────────────────────────────────────────────────────────────────

// ── colours: the scheme, the map, and the fill a shape states ───────────────────────────────────

/// A colour as a part states it, before the theme and the slide's own colour map decide what it
/// means: an RGB triple, or a scheme slot, with the modifiers the part applies in the order it
/// states them.
#[derive(Clone)]
struct Paint {
    /// Where the colour starts.
    base: Base,
    /// What the part does to it, in the order it states it.
    modifiers: Vec<Modifier>,
}

/// The colour a [`Paint`] starts from.
#[derive(Clone)]
enum Base {
    /// `a:srgbClr`: the colour itself.
    Rgb(Colour),
    /// `a:schemeClr`: the slot the part names.
    Scheme(String),
}

/// One modifier a colour states: a share of its luminance, or a blend toward white or black.
#[derive(Clone, Copy)]
enum Modifier {
    /// `a:lumMod`: the share of the luminance that stays.
    Luminance(f64),
    /// `a:lumOff`: the luminance added, as a fraction of the whole.
    Offset(f64),
    /// `a:tint`: the share of the colour that stays, the rest of it white.
    Tint(f64),
    /// `a:shade`: the share of the colour that stays, the rest of it black.
    Shade(f64),
}

impl Paint {
    /// The colour `element` states — an `a:srgbClr` or an `a:schemeClr` — with the modifiers its own
    /// children state. `None` for an element that states no colour, or one this arm cannot read.
    fn read(element: &Node) -> Option<Self> {
        let base = match element.name.as_str() {
            "a:srgbClr" => Base::Rgb(page::colour(element.attribute("val"))?),
            "a:schemeClr" => Base::Scheme(element.attribute("val")?.to_string()),
            _ => return None,
        };
        Some(Self {
            base,
            modifiers: element.children.iter().filter_map(Modifier::of).collect(),
        })
    }

    /// The colour this states, as `colours` resolves it: the scheme's own colour for a slot, then
    /// every modifier the part states, in order. `None` when the deck states no colour for the slot,
    /// which the caller draws as it draws a colour the document does not state.
    fn resolve(&self, colours: &Colours) -> Option<Colour> {
        let mut colour = match &self.base {
            Base::Rgb(colour) => *colour,
            Base::Scheme(slot) => colours.scheme(slot)?,
        };
        for modifier in &self.modifiers {
            colour = modifier.apply(colour);
        }
        Some(colour)
    }
}

impl Modifier {
    /// The modifier `node` states, if it is one this arm applies.
    fn of(node: &Node) -> Option<Self> {
        let share = node.attribute("val").and_then(parsed)? * MODIFIER_UNIT;
        Some(match node.name.as_str() {
            "a:lumMod" => Self::Luminance(share),
            "a:lumOff" => Self::Offset(share),
            "a:tint" => Self::Tint(share),
            "a:shade" => Self::Shade(share),
            _ => return None,
        })
    }

    /// `colour` with this modifier applied.
    fn apply(self, colour: Colour) -> Colour {
        match self {
            // Luminance is the colour's own lightness, so the two modifiers that state it are applied
            // in the hue-saturation-lightness space the format means them in.
            Self::Luminance(share) => with_luminance(colour, |luminance| luminance * share),
            Self::Offset(share) => with_luminance(colour, |luminance| luminance + share),
            // A tint keeps `share` of the colour and fills the rest with white; a shade keeps
            // `share` of it and fills the rest with black.
            Self::Tint(share) => blend(colour, share, 1.0),
            Self::Shade(share) => blend(colour, share, 0.0),
        }
    }
}

/// `colour` with `change` applied to its luminance, which the format states as a colour's lightness.
fn with_luminance(colour: Colour, change: impl Fn(f64) -> f64) -> Colour {
    let (sector, saturation, luminance) = hsl(colour);
    rgb(sector, saturation, change(luminance).clamp(0.0, 1.0))
}

/// `colour` with `share` of it kept and the rest filled with `rest`: a tint fills the rest with
/// white and a shade with black.
fn blend(colour: Colour, share: f64, rest: f64) -> Colour {
    let keep = share.clamp(0.0, 1.0);
    colour.map(|channel| channel * keep + rest * (1.0 - keep))
}

/// The hue, saturation and luminance of a colour: the saturation and luminance in `0.0..=1.0`, and
/// the hue as the sector of the colour wheel it stands in, `0.0..6.0`, red at zero.
fn hsl([red, green, blue]: Colour) -> (f64, f64, f64) {
    let most = red.max(green).max(blue);
    let least = red.min(green).min(blue);
    let luminance = f64::midpoint(most, least);
    if most - least <= f64::EPSILON {
        return (0.0, 0.0, luminance);
    }
    let span = most - least;
    let saturation = span / (1.0 - (2.0 * luminance - 1.0).abs());
    let sector = if red >= green && red >= blue {
        ((green - blue) / span).rem_euclid(6.0)
    } else if green >= blue {
        (blue - red) / span + 2.0
    } else {
        (red - green) / span + 4.0
    };
    (sector, saturation, luminance)
}

/// The colour a hue sector, a saturation and a luminance state.
fn rgb(sector: f64, saturation: f64, luminance: f64) -> Colour {
    let chroma = saturation * (1.0 - (2.0 * luminance - 1.0).abs());
    let second = chroma * (1.0 - ((sector % 2.0) - 1.0).abs());
    let base = luminance - chroma / 2.0;
    let (red, green, blue) = if sector < 1.0 {
        (chroma, second, 0.0)
    } else if sector < 2.0 {
        (second, chroma, 0.0)
    } else if sector < 3.0 {
        (0.0, chroma, second)
    } else if sector < 4.0 {
        (0.0, second, chroma)
    } else if sector < 5.0 {
        (second, 0.0, chroma)
    } else {
        (chroma, 0.0, second)
    };
    [red + base, green + base, blue + base]
}

/// The map a master's `p:clrMap` states, from each logical slot a shape names a colour by to the slot
/// of the theme's colour scheme it draws from, with each `p:clrMapOvr` on the way applied over it.
#[derive(Clone, Default)]
struct ColourMap(BTreeMap<String, String>);

impl ColourMap {
    /// The map `p:clrMap` states, or the default map when the deck states none.
    fn read(node: Option<&Node>) -> Self {
        let Some(node) = node else {
            return Self(paint::default_map());
        };
        let mut map = BTreeMap::new();
        for slot in CLR_MAP_SLOTS {
            if let Some(scheme) = node.attribute(slot) {
                map.insert(slot.to_string(), scheme.to_string());
            }
        }
        Self(map)
    }

    /// Apply a `p:clrMapOvr`: `a:masterClrMapping` keeps the map as it stands, and
    /// `a:overrideClrMapping` states the whole map again.
    fn override_with(&mut self, ovr: Option<&Node>) {
        if let Some(stated) = ovr.and_then(|ovr| ovr.child("a:overrideClrMapping")) {
            *self = Self::read(Some(stated));
        }
    }

    /// The map's pairs.
    fn pairs(&self) -> BTreeMap<String, String> {
        self.0.clone()
    }
}

/// The colours a slide's shapes resolve through: the deck's own scheme and the map each logical name
/// takes, as the master states it and the layout and the slide override it.
struct Colours {
    /// The colours the theme's scheme states, by slot.
    palette: Rc<Palette>,
    /// The map from each logical slot a shape names to the scheme slot it draws from.
    map: ColourMap,
}

impl Colours {
    /// The colour `value` names in the theme's scheme: a logical slot through the map first, and a
    /// scheme slot second. `None` for a name the deck states no colour for.
    fn scheme(&self, value: &str) -> Option<Colour> {
        self.palette
            .get(self.map.0.get(value).map_or(value, String::as_str))
    }

    /// The colour a fill states, when it is one this arm can draw.
    fn solid(&self, fill: &Node) -> Option<Colour> {
        fill.children.iter().find_map(Paint::read)?.resolve(self)
    }

    /// The slide's colour map, as the shape paint layer reads it.
    fn map(&self) -> BTreeMap<String, String> {
        self.map.pairs()
    }
}

// ── text: what a run states, and how a paragraph wraps ──────────────────────────────────────────

/// How a run's `a:rPr@cap` states its letters' case.
#[derive(Clone, Copy, Default, PartialEq, Eq)]
enum Caps {
    /// Drawn as written.
    #[default]
    None,
    /// Drawn in capitals.
    All,
    /// Lowercase letters drawn as smaller capitals.
    Small,
}

/// How a run's `a:rPr@u` states its underline.
#[derive(Clone, Default, PartialEq, Eq)]
enum Underline {
    /// No underline.
    #[default]
    None,
    /// One stroke.
    Single,
    /// Two strokes.
    Double,
    /// A heavier stroke.
    Thick,
    /// A dotted stroke.
    Dotted,
    /// A dashed stroke.
    Dashed,
    /// A style this arm cannot draw; it is drawn as a single underline and named.
    Unsupported(String),
}

impl Underline {
    /// The underline a stated `u` value draws.
    fn of(value: &str) -> Self {
        match value {
            "none" => Self::None,
            "sng" | "single" | "words" => Self::Single,
            "dbl" => Self::Double,
            "thick" | "heavy" => Self::Thick,
            "dotted" => Self::Dotted,
            "dash" => Self::Dashed,
            _ => Self::Unsupported(value.to_string()),
        }
    }

    /// What the page draws for this underline.
    fn drawing(&self) -> page::UnderlineStyle {
        match self {
            Self::None => page::UnderlineStyle::None,
            Self::Single | Self::Unsupported(_) => page::UnderlineStyle::Single,
            Self::Double => page::UnderlineStyle::Double,
            Self::Thick => page::UnderlineStyle::Thick,
            Self::Dotted => page::UnderlineStyle::Dotted,
            Self::Dashed => page::UnderlineStyle::Dashed,
        }
    }
}

/// How a text body's `a:bodyPr@vert` states its writing mode.
#[derive(Clone, Copy, Default, PartialEq, Eq)]
enum Vertical {
    /// Horizontal text.
    #[default]
    Horizontal,
    /// Text rotated 90 degrees clockwise.
    Vert,
    /// Text rotated 270 degrees clockwise.
    Vert270,
    /// A stacked writing mode this arm draws horizontally and names.
    Stacked,
}

/// How a text body's autofit element states that its text should fit.
#[derive(Clone, Copy, PartialEq)]
enum Autofit {
    /// `a:noAutofit`.
    None,
    /// `a:spAutoFit`: the shape resizes rather than the text shrinking.
    Shape,
    /// `a:normAutofit`: the stored scale and line spacing reduction, when present.
    Norm {
        /// `fontScale`, in thousandths of a percent, when stored.
        font_scale: Option<f64>,
        /// `lnSpcReduction`, in thousandths of a percent, when stored.
        line_reduction: Option<f64>,
    },
}

/// What one step of the inheritance chain states about a paragraph's text and its marker.
///
/// Every field is a statement the step makes or nothing at all: a field left `None` inherits from
/// the step below it, and a field the step states — `b="0"`, `a:buNone`, `algn="l"` — is a statement
/// like any other and wins over what the step below says.
#[derive(Clone, Default)]
struct Declared {
    /// The size a run of it takes, in points.
    size: Option<f64>,
    /// Whether it is drawn bold, and whether it is drawn italic.
    bold: Option<bool>,
    italic: Option<bool>,
    /// Its fill, as the deck states it: a scheme colour still needs the theme and the slide's map.
    colour: Option<Paint>,
    /// The faces it names by slot, as it spells them.
    named: Named,
    /// How its lines sit across its column.
    align: Option<Align>,
    /// The left edge of its column from the body's left edge, in points.
    margin: Option<f64>,
    /// Where its marker stands from that column, in points.
    indent: Option<f64>,
    /// The marker it draws, which `a:buNone` states as none.
    bullet: Option<Marker>,
    /// The face `<a:buFont>` names for its marker, when it names one.
    bullet_face: Option<String>,
    /// The underline it states.
    underline: Option<Underline>,
    /// The strikethrough it states.
    strike: Option<page::StrikeStyle>,
    /// The case it states.
    caps: Option<Caps>,
    /// The letter spacing it states, in points.
    character_spacing: Option<f64>,
    /// Its highlight fill, as the deck states it.
    highlight: Option<Paint>,
    /// Its baseline shift as a fraction of its stated size: positive raises it.
    baseline: Option<f64>,
}

/// The marker a paragraph's properties state: a character, a number, or the format's `a:buNone`,
/// which states that the paragraph draws no marker at all — a statement, not an absent one.
#[derive(Clone)]
enum Marker {
    /// `a:buNone`.
    None,
    /// `a:buChar`.
    Char(String),
    /// `a:buAutoNum`.
    Number(u32),
}

impl Declared {
    /// What the paragraph properties `node` states: the run properties its `a:defRPr` holds, and the
    /// alignment, margins and marker it states itself. A paragraph's own `a:pPr` and a list style's
    /// `a:lvl…pPr` state the same properties, so one reader answers both.
    fn read(node: &Node) -> Self {
        let mut stated = node.child("a:defRPr").map_or_else(Self::default, Self::run);
        stated.align = node.attribute("algn").map(align_of);
        stated.margin = node.attribute("marL").and_then(emu_pt);
        stated.indent = node.attribute("indent").and_then(emu_pt);
        stated.bullet = marker(node);
        stated.bullet_face = face(Some(node), "a:buFont");
        stated
    }

    /// The run properties `node` states itself: what an `a:defRPr` holds and what a paragraph's own
    /// `a:endParaRPr` — the paragraph mark — holds. The mark is where a deck states the size, weight,
    /// slant, colour and faces of an empty paragraph and of a line whose run states none, so it is
    /// read as the run properties it is.
    fn run(node: &Node) -> Self {
        Self {
            size: size_of(node),
            bold: node.attribute("b").and_then(|value| on(Some(value))),
            italic: node.attribute("i").and_then(|value| on(Some(value))),
            colour: node
                .child("a:solidFill")
                .and_then(|fill| fill.children.iter().find_map(Paint::read)),
            named: Named {
                latin: face(Some(node), "a:latin"),
                east_asian: face(Some(node), "a:ea"),
                complex: face(Some(node), "a:cs"),
                ..Named::default()
            },
            underline: node.attribute("u").map(Underline::of),
            strike: strike_of(node),
            caps: caps_of(node),
            character_spacing: spacing_of(node),
            highlight: highlight_paint(Some(node)),
            baseline: node
                .attribute("baseline")
                .and_then(parsed)
                .map(|value| value * THOUSANDTH_PERCENT),
            ..Self::default()
        }
    }

    /// Fill each property this statement states none of from `lower`, the next step of the chain.
    fn inherit(&mut self, lower: &Self) {
        self.size = self.size.or(lower.size);
        self.bold = self.bold.or(lower.bold);
        self.italic = self.italic.or(lower.italic);
        self.colour = self.colour.clone().or_else(|| lower.colour.clone());
        fill(&mut self.named, &lower.named);
        self.align = self.align.or(lower.align);
        self.margin = self.margin.or(lower.margin);
        self.indent = self.indent.or(lower.indent);
        if self.bullet.is_none() {
            self.bullet.clone_from(&lower.bullet);
        }
        if self.bullet_face.is_none() {
            self.bullet_face.clone_from(&lower.bullet_face);
        }
        self.underline = self.underline.take().or_else(|| lower.underline.clone());
        self.strike = self.strike.or(lower.strike);
        self.caps = self.caps.or(lower.caps);
        self.character_spacing = self.character_spacing.or(lower.character_spacing);
        self.highlight = self.highlight.clone().or_else(|| lower.highlight.clone());
        self.baseline = self.baseline.or(lower.baseline);
    }
}

/// The `a:rPr@strike` or `dstrike` statement a run makes, if any.
fn strike_of(node: &Node) -> Option<page::StrikeStyle> {
    if let Some(value) = node.attribute("dstrike")
        && on(Some(value)).unwrap_or(false)
    {
        return Some(page::StrikeStyle::Double);
    }
    node.attribute("strike").map(|value| match value {
        "noStrike" | "none" | "0" | "false" => page::StrikeStyle::None,
        "dblStrike" | "dbl" => page::StrikeStyle::Double,
        _ => page::StrikeStyle::Single,
    })
}

/// The case a run's `cap` attribute states, if it states one.
fn caps_of(node: &Node) -> Option<Caps> {
    node.attribute("cap").map(|value| match value {
        "all" => Caps::All,
        "small" => Caps::Small,
        _ => Caps::None,
    })
}

/// The letter spacing a run states in points, if it states any.
fn spacing_of(node: &Node) -> Option<f64> {
    node.attribute("spc")
        .and_then(parsed)
        .map(|spc| spc * SIZE_UNIT_PT)
}

/// The highlight fill a run's properties state, as a paint.
fn highlight_paint(properties: Option<&Node>) -> Option<Paint> {
    let highlight = properties?.child("a:highlight")?;
    highlight.children.iter().find_map(Paint::read).or_else(|| {
        highlight
            .child("a:solidFill")
            .and_then(|fill| fill.children.iter().find_map(Paint::read))
    })
}

/// The autofit a `a:bodyPr` states, if it states one.
fn autofit_of(properties: &Node) -> Option<Autofit> {
    if let Some(norm) = properties.child("a:normAutofit") {
        return Some(Autofit::Norm {
            font_scale: norm.attribute("fontScale").and_then(parsed),
            line_reduction: norm.attribute("lnSpcReduction").and_then(parsed),
        });
    }
    if properties.child("a:spAutoFit").is_some() {
        return Some(Autofit::Shape);
    }
    properties
        .child("a:noAutofit")
        .is_some()
        .then_some(Autofit::None)
}

/// The writing mode a `a:bodyPr@vert` states, if it states one.
fn vertical_of(value: &str) -> Vertical {
    match value {
        "vert" | "wordArtVert" | "wordArtVertRtl" => Vertical::Vert,
        "vert270" => Vertical::Vert270,
        "eaVert" | "mongolianVert" => Vertical::Stacked,
        _ => Vertical::Horizontal,
    }
}

/// How a paragraph's `algn` states that its lines sit.
fn align_of(value: &str) -> Align {
    match value {
        "ctr" => Align::Centre,
        "r" => Align::Right,
        "just" => Align::Justify,
        "justLow" | "dist" | "th" => Align::Distributed,
        _ => Align::Left,
    }
}

/// The marker a paragraph's properties state, if they state one: `a:buNone` states that the
/// paragraph draws none, which the step below it cannot override.
fn marker(properties: &Node) -> Option<Marker> {
    if properties.child("a:buNone").is_some() {
        return Some(Marker::None);
    }
    if let Some(character) = properties.child("a:buChar") {
        return Some(Marker::Char(
            character.attribute("char").unwrap_or_default().to_string(),
        ));
    }
    properties.child("a:buAutoNum").map(|number| {
        Marker::Number(
            number
                .attribute("startAt")
                .and_then(|start| start.trim().parse::<u32>().ok())
                .unwrap_or(1),
        )
    })
}

/// What a text body's box states: its insets, where its lines sit and whether they wrap.
#[derive(Clone, Copy, Default)]
struct Boxed {
    /// Its insets, in points.
    left: Option<f64>,
    top: Option<f64>,
    right: Option<f64>,
    bottom: Option<f64>,
    /// Where its lines sit vertically.
    anchor: Option<Anchor>,
    /// Whether its lines wrap at its own width.
    wrap: Option<bool>,
    /// How its text is fitted, when it states that.
    autofit: Option<Autofit>,
    /// Its writing mode, when it states that.
    vertical: Option<Vertical>,
}

impl Boxed {
    /// The properties `a:bodyPr` states, if the body states one.
    fn read(properties: Option<&Node>) -> Self {
        let Some(properties) = properties else {
            return Self::default();
        };
        Self {
            left: length(properties, "lIns"),
            top: length(properties, "tIns"),
            right: length(properties, "rIns"),
            bottom: length(properties, "bIns"),
            anchor: properties.attribute("anchor").map(anchor_of),
            wrap: properties.attribute("wrap").map(|value| !no_wrap(value)),
            autofit: autofit_of(properties),
            vertical: properties.attribute("vert").map(vertical_of),
        }
    }

    /// Fill each property this box states none of from `lower`, the placeholder it inherits from.
    fn inherit(&mut self, lower: &Self) {
        self.left = self.left.or(lower.left);
        self.top = self.top.or(lower.top);
        self.right = self.right.or(lower.right);
        self.bottom = self.bottom.or(lower.bottom);
        self.anchor = self.anchor.or(lower.anchor);
        self.wrap = self.wrap.or(lower.wrap);
        self.autofit = self.autofit.or(lower.autofit);
        self.vertical = self.vertical.or(lower.vertical);
    }
}

/// The master's `p:txStyles`: the style each placeholder kind takes when its own placeholder states
/// nothing.
#[derive(Default, Clone)]
struct Styles {
    /// `p:titleStyle`.
    title: Levels,
    /// `p:bodyStyle`.
    body: Levels,
    /// `p:otherStyle`.
    other: Levels,
}

impl Styles {
    /// The styles the master `master` states.
    fn read(master: Option<&Node>) -> Self {
        let Some(styles) = master.and_then(|master| master.child("p:txStyles")) else {
            return Self::default();
        };
        Self {
            title: Levels::read(styles.child("p:titleStyle")),
            body: Levels::read(styles.child("p:bodyStyle")),
            other: Levels::read(styles.child("p:otherStyle")),
        }
    }

    /// The style the master states for `kind`.
    fn of(&self, kind: Kind) -> &Levels {
        match kind {
            Kind::Title => &self.title,
            Kind::Body => &self.body,
            Kind::Other => &self.other,
        }
    }
}

/// The properties one style states per outline level: `a:lvl1pPr`…`a:lvl9pPr`, each holding the
/// `a:defRPr` its runs take and the margins and marker its paragraphs take.
#[derive(Default, Clone)]
struct Levels(Vec<Declared>);

/// The style a placeholder's text takes from its master: the one its kind states.
#[derive(Clone, Copy)]
enum Kind {
    /// A title, whose text the master's `p:titleStyle` states.
    Title,
    /// A body or an object placeholder, whose text `p:bodyStyle` states.
    Body,
    /// Any other placeholder — a subtitle, a date, footer or slide number — and a shape that names
    /// none, whose text `p:otherStyle` states.
    Other,
}

impl Kind {
    /// The kind of the placeholder `shape` names, by the type its `p:ph` states.
    ///
    /// This is not the family rule the master-placeholder lookup asks ([`crate::deck::family`]): that
    /// answers which master placeholder serves a slide's, while this answers which of the master's
    /// three text styles the placeholder's text takes. The format states a body or object placeholder
    /// through `p:bodyStyle`, a title through `p:titleStyle`, and every other placeholder, a subtitle
    /// among them, through `p:otherStyle`.
    fn of(shape: &Node) -> Self {
        let Some(placeholder) = placeholder(shape) else {
            return Self::Other;
        };
        match placeholder.attribute("type") {
            Some("title" | "ctrTitle") => Self::Title,
            // A `p:ph` that states no type is an object placeholder, which the format writes as `obj`.
            Some("body" | "obj") | None => Self::Body,
            _ => Self::Other,
        }
    }
}

impl Levels {
    /// The levels `node` states, by the level each `a:lvl…pPr` names, with each face as written: a
    /// `+mn-lt` reference is left for the theme to resolve, so a run that leaves the slot to the deck
    /// is drawn in the face the theme's script entry names rather than in the set's empty slot.
    ///
    /// A level deeper than the vocabulary allows is read as the deepest, so a part stating
    /// `a:lvl999999999pPr` fills no more of the vector than a deck may name levels.
    fn read(node: Option<&Node>) -> Self {
        let Some(node) = node else {
            return Self::default();
        };
        let deepest = deepest_level();
        let mut levels: Vec<Declared> = Vec::new();
        for child in &node.children {
            let Some(level) = child
                .name
                .strip_prefix("a:lvl")
                .and_then(|rest| rest.strip_suffix("pPr"))
                .and_then(|level| level.parse::<usize>().ok())
                .and_then(|level| level.checked_sub(1))
            else {
                continue;
            };
            let level = level.min(deepest);
            if levels.len() <= level {
                levels.resize(level + 1, Declared::default());
            }
            levels[level] = Declared::read(child);
        }
        Self(levels)
    }

    /// The properties the style states for `level`, counted from one.
    fn at(&self, level: usize) -> Option<&Declared> {
        self.0.get(level.saturating_sub(1))
    }
}

/// The deepest outline level a paragraph may state, as the zero-based index an `a:pPr/@lvl` and an
/// `a:lvl…pPr` name: the vocabulary's own bound, which the writer applies to the same levels.
fn deepest_level() -> usize {
    usize::try_from(*crate::vocabulary::paragraph_level_max()).unwrap_or(usize::MAX)
}

/// What the presentation states once for its pages: its own default text style, the styles its first
/// master states, and the theme's minor set.
#[derive(Clone, Default)]
struct Defaults {
    /// The styles the presentation's own first master states.
    styles: Styles,
    /// The presentation's `p:defaultTextStyle`.
    default: Levels,
    /// The theme's minor set, which answers a slot no style states.
    minor: Named,
}

impl Defaults {
    /// The presentation's own styles, read from the first master it names, its default text style and
    /// the theme's minor set. A slide's own layout names the master its text comes from, and
    /// [`Placeholders`] prefers that one; this is what answers a deck whose layout names none.
    fn read(package: &Package<'_>, presentation: &Node, theme: &Theme) -> Self {
        let master = package
            .relationships(PRESENTATION)
            .values()
            .find(|relationship| {
                relationship
                    .kind
                    .ends_with(crate::package::family::REL_SLIDE_MASTER)
            })
            .map(|relationship| relationship.target.clone())
            .and_then(|master| package.tree(&master));
        Self {
            styles: Styles::read(master.as_deref()),
            default: Levels::read(presentation.child("p:defaultTextStyle")),
            minor: theme.minor(),
        }
    }
}

/// What a shape's paragraphs inherit, in the order the chain reads it: the layout placeholder the
/// shape names, that placeholder's own master, the master's style for the placeholder's kind, the
/// presentation's default text style and the theme's minor set.
struct Inherited<'a> {
    /// The layout's placeholder for the shape, when the layout states one.
    layout: Option<&'a Placeholder>,
    /// The master's placeholder for the shape, when the master states one.
    master: Option<&'a Placeholder>,
    /// The master's style for the placeholder's kind.
    style: &'a Levels,
    /// The presentation's `p:defaultTextStyle`.
    default: &'a Levels,
    /// The theme's minor set, which answers a slot no style states.
    minor: &'a Named,
    /// A table style's text formatting, above the deck's own defaults and below the cell's own.
    table: Option<Declared>,
}

impl<'a> Inherited<'a> {
    /// What the deck states for the `kind` of placeholder `shape` names, read from the master the
    /// shape's own layout names when that master is known.
    fn of(
        placeholders: &'a Placeholders,
        defaults: &'a Defaults,
        shape: &Node,
        kind: Kind,
    ) -> Self {
        let (layout, master) = placeholders.matched(shape);
        let style = placeholders
            .styles
            .as_ref()
            .map_or_else(|| defaults.styles.of(kind), |styles| styles.of(kind));
        Self {
            layout,
            master,
            style,
            default: &defaults.default,
            minor: &defaults.minor,
            table: None,
        }
    }

    /// What a cell's text inherits: the master's other style and the presentation's default style,
    /// with no placeholder of its own.
    fn plain(defaults: &'a Defaults) -> Self {
        Self {
            layout: None,
            master: None,
            style: defaults.styles.of(Kind::Other),
            default: &defaults.default,
            minor: &defaults.minor,
            table: None,
        }
    }

    /// What the chain states for a paragraph at `level`, counted from one, with the shape's own list
    /// style read as its first step.
    fn at(&self, own: &Levels, level: usize) -> Declared {
        let mut stated = Declared::default();
        let steps = [
            own.at(level),
            self.layout
                .and_then(|placeholder| placeholder.levels.at(level)),
            self.master
                .and_then(|placeholder| placeholder.levels.at(level)),
            self.table.as_ref(),
            self.style.at(level),
            self.default.at(level),
        ];
        for step in steps.into_iter().flatten() {
            stated.inherit(step);
        }
        fill(&mut stated.named, self.minor);
        stated
    }

    /// The box the shape's text body inherits: its layout placeholder's `a:bodyPr`, then its master's.
    fn boxed(&self) -> Boxed {
        let mut boxed = Boxed::default();
        for placeholder in [self.layout, self.master].into_iter().flatten() {
            boxed.inherit(&placeholder.boxed);
        }
        boxed
    }
}

/// Fill each slot `named` states none for from `fallback`: a run keeps what it states, and a slot it
/// leaves to the deck takes the deck's statement as written.
fn fill(named: &mut Named, fallback: &Named) {
    named.latin = named.latin.take().or_else(|| fallback.latin.clone());
    named.east_asian = named
        .east_asian
        .take()
        .or_else(|| fallback.east_asian.clone());
    named.complex = named.complex.take().or_else(|| fallback.complex.clone());
}

/// What a run states about how its text is drawn.
#[derive(Clone, PartialEq)]
struct Style {
    /// Its size, in points.
    size: f64,
    bold: bool,
    italic: bool,
    /// Its fill, each channel in `0.0..=1.0`.
    colour: Colour,
    /// The faces the run names by slot, as it spells them: a `+mn-lt`-style theme reference is kept
    /// as written and resolved through the deck's theme when the run's own text is known, because
    /// the theme's face for a script is a property of the text and not of the run.
    named: Named,
    /// The legacy symbol face the run or paragraph names, when it names one.
    symbol: Option<String>,
    /// The smallest size it kerns at, in points: `a:rPr@kern` states that minimum in hundredths of
    /// a point, so a run smaller than it is not kerned however the attribute is set, and `kern="0"`
    /// states no kerning at all. A deck states no ligature setting, so a presentation's runs never
    /// state one.
    kerning: Option<f64>,
    ligatures: bool,
    /// The letter spacing it states, in points: `a:rPr@spc` is in hundredths of a point.
    character_spacing: f64,
    /// The underline it states.
    underline: Underline,
    /// The strikethrough it states.
    strike: page::StrikeStyle,
    /// The case it states.
    caps: Caps,
    /// Its baseline shift as a fraction of its stated size: positive raises it.
    baseline: f64,
    /// Its highlight fill, when it states one.
    highlight: Option<Colour>,
}

impl Style {
    /// The style `properties` states, with `fallback` standing in for every property it states none
    /// of: what the paragraph and the deck say for its outline level.
    fn of(properties: Option<&Node>, fallback: &Declared, colours: &Colours) -> Self {
        let mut named = Named {
            latin: face(properties, "a:latin"),
            east_asian: face(properties, "a:ea"),
            complex: face(properties, "a:cs"),
            ..Named::default()
        };
        fill(&mut named, &fallback.named);
        Self {
            size: properties
                .and_then(size_of)
                .or(fallback.size)
                .unwrap_or(DECK_SIZE_PT),
            bold: properties
                .and_then(|properties| properties.attribute("b"))
                .and_then(|value| on(Some(value)))
                .or(fallback.bold)
                .unwrap_or(false),
            italic: properties
                .and_then(|properties| properties.attribute("i"))
                .and_then(|value| on(Some(value)))
                .or(fallback.italic)
                .unwrap_or(false),
            colour: properties
                .and_then(|properties| properties.child("a:solidFill"))
                .and_then(|fill| colours.solid(fill))
                .or_else(|| {
                    fallback
                        .colour
                        .as_ref()
                        .and_then(|paint| paint.resolve(colours))
                })
                .unwrap_or(page::BLACK),
            named,
            symbol: sym_face(properties),
            kerning: properties
                .and_then(|properties| properties.attribute("kern"))
                .and_then(parsed)
                .filter(|kern| *kern != 0.0)
                // The attribute states hundredths of a point, as `sz` does.
                .map(|kern| kern * SIZE_UNIT_PT),
            ligatures: false,
            character_spacing: properties
                .and_then(spacing_of)
                .or(fallback.character_spacing)
                .unwrap_or(0.0),
            underline: properties
                .and_then(|properties| properties.attribute("u"))
                .map(Underline::of)
                .or_else(|| fallback.underline.clone())
                .unwrap_or(Underline::None),
            strike: properties
                .and_then(strike_of)
                .or(fallback.strike)
                .unwrap_or(page::StrikeStyle::None),
            caps: properties
                .and_then(caps_of)
                .or(fallback.caps)
                .unwrap_or(Caps::None),
            baseline: properties
                .and_then(|properties| properties.attribute("baseline"))
                .and_then(parsed)
                .map(|value| value * THOUSANDTH_PERCENT)
                .or(fallback.baseline)
                .unwrap_or(0.0),
            highlight: properties
                .and_then(|properties| highlight_paint(Some(properties)))
                .and_then(|paint| paint.resolve(colours))
                .or_else(|| {
                    fallback
                        .highlight
                        .as_ref()
                        .and_then(|paint| paint.resolve(colours))
                }),
        }
    }

    /// The size factor a superscript or subscript run draws at.
    fn baseline_factor(&self) -> f64 {
        if self.baseline == 0.0 {
            1.0
        } else {
            text::SUPERSCRIPT_SCALE
        }
    }

    /// How far this style raises its baseline at `scale`, positive upwards in the page's own
    /// coordinates: negative for a subscript.
    fn rise_pt(&self, scale: f64) -> f64 {
        self.baseline * scaled(self.size, scale)
    }

    /// The size a paragraph mark of this style draws at.
    fn mark_size(&self) -> f64 {
        self.size * self.baseline_factor()
    }

    /// The size the tallest piece of `text` in this style draws at, before any enclosing scale.
    fn drawn_size(&self, text: &str) -> f64 {
        if self.symbol.is_some() {
            return self.size * self.baseline_factor();
        }
        let factor = self
            .rendered(text)
            .views()
            .map(|piece| self.piece_factor(piece.scale))
            .fold(self.baseline_factor(), f64::max);
        self.size * factor
    }

    /// The size factor a piece whose own factor is `factor` draws at.
    fn piece_factor(&self, factor: f64) -> f64 {
        factor * self.baseline_factor()
    }

    /// `text` split into the pieces this style draws: its caps, each piece's size factor and the
    /// source it reports.
    fn rendered<'a>(&self, text: &'a str) -> Rendered<'a> {
        let case = match self.caps {
            Caps::None => Case::None,
            Caps::All => Case::All,
            Caps::Small => Case::Small,
        };
        case.render(text)
    }

    /// The pieces `text` is drawn as in this style: a symbol run resolves its codes through the
    /// table and the set, and any other run keeps its case mapping.
    fn pieces(&self, faces: &Faces, theme: &Theme, text: &str) -> Vec<symbol::DrawPiece> {
        if let Some(symbol_face) = &self.symbol {
            let fallback = self.named(theme, text);
            return symbol::resolve(
                faces,
                symbol_face,
                &fallback,
                text,
                symbol::Code::Text,
                self.bold,
                self.italic,
            );
        }
        self.rendered(text)
            .views()
            .map(|piece| symbol::DrawPiece {
                draw: piece.text.to_owned(),
                reported: piece.reported.map(str::to_owned),
                scale: piece.scale,
                named: None,
                unresolved: Vec::new(),
                quiet: false,
                missing: false,
                events: Vec::new(),
            })
            .collect()
    }

    /// The named face one resolved piece draws in: its own override for a symbol piece, else the
    /// style's theme-resolved name for its drawn text.
    fn piece_named(
        &self,
        theme: &Theme,
        piece: &symbol::DrawPiece,
        fallback: Option<&Named>,
    ) -> Named {
        if self.symbol.is_some() {
            piece
                .named
                .clone()
                .unwrap_or_else(|| fallback.cloned().unwrap_or_default())
        } else {
            self.named(theme, &piece.draw)
        }
    }

    /// The width `text` is drawn at in `named`, in points, at the size `scale` gives it.
    #[expect(
        clippy::too_many_arguments,
        reason = "one piece of a run: its page, faces, named face, text, direction, scale and factor"
    )]
    fn measure_named(
        &self,
        page: &Page,
        faces: &Faces,
        named: &Named,
        text: &str,
        direction: Direction,
        scale: f64,
        factor: f64,
        missing: bool,
    ) -> f64 {
        page.measure(
            faces,
            &self.asked(named, text, direction, scale, factor, missing),
            scaled(self.size * factor, scale),
        )
    }

    /// The advance of each prefix of `text` in `named`, in points, at the size `scale` gives it.
    #[expect(
        clippy::too_many_arguments,
        reason = "one piece of a run: its page, faces, named face, text, direction, scale and factor"
    )]
    fn measure_named_prefixes(
        &self,
        page: &Page,
        faces: &Faces,
        named: &Named,
        text: &str,
        direction: Direction,
        scale: f64,
        factor: f64,
        missing: bool,
    ) -> Vec<f64> {
        page.measure_prefixes(
            faces,
            &self.asked(named, text, direction, scale, factor, missing),
            scaled(self.size * factor, scale),
        )
    }

    /// The width `text` is drawn at in this style, in points, at the size `scale` gives it.
    #[expect(
        clippy::too_many_arguments,
        reason = "one piece of a run: its page, faces, theme, text, direction, scale and size factor"
    )]
    fn measure_piece(
        &self,
        page: &Page,
        faces: &Faces,
        theme: &Theme,
        text: &str,
        direction: Direction,
        scale: f64,
        factor: f64,
    ) -> f64 {
        let named = self.named(theme, text);
        self.measure_named(page, faces, &named, text, direction, scale, factor, false)
    }

    /// The faces a run of `text` in this style asks for, by slot: the names it states, with each
    /// theme reference resolved through `theme` and the theme's own face for the run's script taking
    /// the slot that script draws from.
    ///
    /// A deck names its script faces in the theme — `<a:font script="Hans" typeface="Microsoft
    /// YaHei"/>` — and its runs refer to them only through `+mn-ea`, whose own typeface is often
    /// empty. Reading the script entry is what makes a real deck's Chinese text draw in the face the
    /// deck says it should.
    fn named(&self, theme: &Theme, text: &str) -> Named {
        let mut named = Named {
            latin: resolve(theme, self.named.latin.as_deref()),
            east_asian: resolve(theme, self.named.east_asian.as_deref()),
            complex: resolve(theme, self.named.complex.as_deref()),
            ..Named::default()
        };
        // The theme's script entry fills a slot the run left to the theme: a run that names a family
        // of its own keeps it, and one that names a theme reference takes the script's own face. The
        // The set the run names is the one the script's face is read from: a `+mj-ea` run takes the
        // major set's Chinese face, not the minor set's.
        let set = |slot| {
            let stated = slot_of_name(&self.named, slot);
            if stated.is_some_and(|name| !name.starts_with('+')) {
                return None;
            }
            Some(stated.map_or(Set::Minor, Set::of))
        };
        if let Some((slot, face)) = theme::scripted(theme, text, set) {
            theme::set_slot(&mut named, slot, face);
        }
        symbol::clear_symbol_faces(&mut named);
        named
    }

    /// The width one resolved symbol piece is drawn at in this style.
    #[expect(
        clippy::too_many_arguments,
        reason = "one piece: its page, faces, theme, fallback face, direction and scale"
    )]
    fn measure_symbol_piece(
        &self,
        page: &Page,
        faces: &Faces,
        theme: &Theme,
        piece: &symbol::DrawPiece,
        fallback: &Named,
        direction: Direction,
        scale: f64,
    ) -> f64 {
        let named = self.piece_named(theme, piece, Some(fallback));
        let factor = self.piece_factor(piece.scale);
        self.measure_named(
            page,
            faces,
            &named,
            &piece.draw,
            direction,
            scale,
            factor,
            piece.missing,
        )
    }

    /// The width `text` is drawn at as a symbol run in this style.
    fn measure_symbol(
        &self,
        page: &Page,
        faces: &Faces,
        theme: &Theme,
        text: &str,
        direction: Direction,
        scale: f64,
    ) -> f64 {
        let fallback = self.named(theme, text);
        self.pieces(faces, theme, text)
            .iter()
            .map(|piece| {
                self.measure_symbol_piece(page, faces, theme, piece, &fallback, direction, scale)
            })
            .sum()
    }

    /// The width `text` is drawn at in this style, in points, at the size `scale` gives it.
    fn measure(
        &self,
        page: &Page,
        faces: &Faces,
        theme: &Theme,
        text: &str,
        direction: Direction,
        scale: f64,
    ) -> f64 {
        if self.symbol.is_some() {
            return self.measure_symbol(page, faces, theme, text, direction, scale);
        }
        self.rendered(text)
            .views()
            .map(|piece| {
                self.measure_piece(
                    page,
                    faces,
                    theme,
                    piece.text,
                    direction,
                    scale,
                    self.piece_factor(piece.scale),
                )
            })
            .sum()
    }

    /// The advance of each prefix of `text` in this style at `scale`, in points.
    fn measure_prefixes(
        &self,
        page: &Page,
        faces: &Faces,
        theme: &Theme,
        text: &str,
        direction: Direction,
        scale: f64,
    ) -> Vec<f64> {
        if self.symbol.is_some() {
            let fallback = self.named(theme, text);
            let pieces = self.pieces(faces, theme, text);
            return symbol::prefix_widths_of(&pieces, |piece| {
                let named = self.piece_named(theme, piece, Some(&fallback));
                let factor = self.piece_factor(piece.scale);
                self.measure_named_prefixes(
                    page,
                    faces,
                    &named,
                    &piece.draw,
                    direction,
                    scale,
                    factor,
                    piece.missing,
                )
            });
        }
        let pieces = self.rendered(text).into_pieces();
        text::piece_prefixes(text, &pieces, |piece| {
            let factor = self.piece_factor(piece.scale);
            let named = self.named(theme, &piece.text);
            page.measure_prefixes(
                faces,
                &self.asked(&named, &piece.text, direction, scale, factor, false),
                scaled(self.size * factor, scale),
            )
        })
    }

    /// What a run of `text` in this style, drawn at the size `scale` gives it, asks the set for.
    fn asked<'a>(
        &self,
        named: &'a Named,
        text: &'a str,
        direction: Direction,
        scale: f64,
        factor: f64,
        missing: bool,
    ) -> Asked<'a> {
        let size = scaled(self.size * factor, scale);
        Asked {
            text,
            named,
            bold: self.bold,
            italic: self.italic,
            direction,
            kerning: self.kerns(size),
            ligatures: self.ligatures,
            letter_spacing_pt: self.character_spacing * scale,
            missing,
        }
    }

    /// Whether a run drawn at `size` is kerned: the deck states the smallest size it kerns at, and a
    /// run below that size is drawn unkerned.
    fn kerns(&self, size: f64) -> bool {
        self.kerning.is_some_and(|smallest| size >= smallest)
    }
}

/// The face a run's own statement of a slot resolves to, or `None` when it states none or the theme
/// it refers to states no face for that slot.
fn resolve(theme: &Theme, name: Option<&str>) -> Option<String> {
    name.and_then(|name| theme.resolve(name))
}

/// The name a run states for one slot, as it spells it.
fn slot_of_name(named: &Named, slot: Slot) -> Option<&str> {
    match slot {
        Slot::Latin => named.latin.as_deref(),
        Slot::EastAsian => named.east_asian.as_deref(),
        Slot::Complex => named.complex.as_deref(),
    }
}

/// The face a run's properties state for one slot, as the deck spells it.
fn face(properties: Option<&Node>, element: &str) -> Option<String> {
    properties
        .and_then(|properties| properties.child(element))
        .and_then(|face| face.attribute("typeface"))
        .filter(|name| !name.is_empty())
        .map(str::to_string)
}

/// The legacy symbol face a run's own `a:rPr` names, even when the element states no typeface.
fn sym_face(properties: Option<&Node>) -> Option<String> {
    properties
        .and_then(|properties| properties.child("a:sym"))
        .map(|sym| sym.attribute("typeface").unwrap_or_default().to_string())
}

/// The size a run's properties state, in points, held to the largest page the vocabulary allows so
/// no size reaches the content stream that a page cannot hold.
fn size_of(properties: &Node) -> Option<f64> {
    properties
        .attribute("sz")
        .and_then(parsed)
        .map(|size| (size * SIZE_UNIT_PT).clamp(0.0, vocabulary().render.page_pt_max))
}

/// One run of a paragraph's text.
#[derive(Clone)]
struct Run {
    /// Its characters, with a line break as `\n`.
    text: String,
    /// What it is drawn in.
    style: Style,
}

/// One thing a paragraph holds: a run of text, or an equation as its markup states it.
enum Content {
    Text(Run),
    Math(crate::math::Element),
    /// An `mc:AlternateContent` whose branches state nothing this arm draws and whose last branch
    /// names no content either: the page names it as a shape rather than leaving it blank.
    Unshown,
}

/// How a paragraph's lines are aligned across its column.
#[derive(Clone, Copy, PartialEq)]
enum Align {
    Left,
    Centre,
    Right,
    /// Justified: inter-word spaces stretch on every line but the last.
    Justify,
    /// Distributed: inter-word spaces stretch on every line, including the last.
    Distributed,
}

/// Where a display paragraph puts its equations: the justification its own markup states.
impl From<crate::math::Justification> for Align {
    fn from(justification: crate::math::Justification) -> Self {
        match justification {
            crate::math::Justification::Left => Self::Left,
            crate::math::Justification::Centre => Self::Centre,
            crate::math::Justification::Right => Self::Right,
        }
    }
}

/// The marker a paragraph draws before its first line.
#[derive(Clone)]
enum Bullet {
    /// A character the paragraph states, with the face `<a:buFont>` names when it names one.
    Char(String, Option<String>),
    /// A number, counting from the number the paragraph states, with the face `<a:buFont>` names
    /// when it names one.
    Number(u32, Option<String>),
}

/// One paragraph of a text body.
struct Paragraph {
    /// What the paragraph holds, in order: its runs of text and its equations.
    contents: Vec<Content>,
    align: Align,
    /// Whether the paragraph itself stated the alignment rather than inheriting it: a right-to-left
    /// paragraph that states none of its own stands at its start edge.
    align_stated: bool,
    /// The left edge of its column from the body's left edge, in points.
    margin: f64,
    /// Where its marker stands from that column, in points: negative pulls the marker into the
    /// margin, so the text starts at the column's own edge.
    indent: f64,
    /// The marker it draws before its first line.
    bullet: Option<Bullet>,
    /// What it states for a run of it that states nothing: the size a line of it takes, its fill and
    /// its faces, as its own properties and the deck's say.
    style: Style,
    /// What the deck states about the paragraph's direction: `a:pPr@rtl` is `Some(true)` for a
    /// paragraph it states right-to-left and `Some(false)` for one it states left-to-right, which
    /// `rtl="0"` is. A paragraph that states nothing is `None` and runs the way its first strong
    /// character does — the two are different statements, so an explicit left-to-right paragraph
    /// over Hebrew text is drawn left to right.
    rtl: Option<bool>,
}

impl Paragraph {
    /// The direction the paragraph runs in: what its properties state, else the direction of its
    /// first strong character.
    fn direction(&self) -> Direction {
        if let Some(stated) = self.rtl {
            return if stated {
                Direction::Rtl
            } else {
                Direction::Ltr
            };
        }
        let characters: Vec<char> = self
            .contents
            .iter()
            .filter_map(|content| match content {
                Content::Text(run) => Some(run.text.chars()),
                Content::Math(_) | Content::Unshown => None,
            })
            .flatten()
            .collect();
        order::base(&characters, None)
    }

    /// Whether any of its runs holds text. A paragraph with none keeps its line height and draws no
    /// marker, because that is what the faithful `<a:p/>` is: the layout states the bullet, and the
    /// paragraph states that there is nothing for it to stand before.
    fn written(&self) -> bool {
        self.contents.iter().any(|content| match content {
            Content::Text(run) => !run.text.is_empty(),
            Content::Math(_) => true,
            Content::Unshown => false,
        })
    }
}

/// Where a text body's lines sit in its box.
#[derive(Clone, Copy)]
enum Anchor {
    Top,
    Middle,
    Bottom,
    /// Spreads the lines from the top of the box to its bottom.
    Distributed,
}

/// The vertical anchor an anchor attribute names, top when unrecognised.
fn anchor_of(value: &str) -> Anchor {
    match value {
        "ctr" => Anchor::Middle,
        "b" => Anchor::Bottom,
        "just" | "dist" => Anchor::Distributed,
        _ => Anchor::Top,
    }
}

/// One text body as the slide states it: its box, where its lines sit, and its paragraphs.
struct Body {
    /// Its insets, in points.
    left: f64,
    top: f64,
    right: f64,
    bottom: f64,
    /// Where its lines sit vertically.
    anchor: Anchor,
    /// Whether its lines wrap at its own width.
    wrap: bool,
    /// Its paragraphs, in order.
    paragraphs: Vec<Paragraph>,
    /// The factor a stored `lnSpcReduction` leaves of line spacing.
    line_spacing: f64,
    /// Its writing mode.
    vertical: Vertical,
    /// Whether it asks to shrink on overflow without a stored scale.
    unscaled_autofit: bool,
}

/// Read a `p:txBody` or `a:txBody`, with what the shape inherits from the placeholders it names.
fn body(node: &Node, inherited: &Inherited<'_>, deck: &Deck<'_>) -> Body {
    let mut boxed = Boxed::read(node.child("a:bodyPr"));
    boxed.inherit(&inherited.boxed());
    let own = Levels::read(node.child("a:lstStyle"));
    let (font_scale, line_spacing, unscaled_autofit) = match boxed.autofit {
        Some(Autofit::Norm {
            font_scale,
            line_reduction,
        }) => (
            font_scale.map_or(1.0, |value| (value * THOUSANDTH_PERCENT).max(0.01)),
            line_reduction.map_or(1.0, |value| (1.0 - value * THOUSANDTH_PERCENT).max(0.01)),
            font_scale.is_none(),
        ),
        _ => (1.0, 1.0, false),
    };
    let mut paragraphs: Vec<Paragraph> = node
        .children_named("a:p")
        .map(|node| paragraph(node, &own, inherited, deck))
        .collect();
    if (font_scale - 1.0).abs() > 1e-9 {
        for paragraph in &mut paragraphs {
            paragraph.style.size *= font_scale;
            for content in &mut paragraph.contents {
                if let Content::Text(run) = content {
                    run.style.size *= font_scale;
                }
            }
        }
    }
    Body {
        left: boxed.left.unwrap_or(DEFAULT_SIDE_INSET_PT),
        top: boxed.top.unwrap_or(DEFAULT_END_INSET_PT),
        right: boxed.right.unwrap_or(DEFAULT_SIDE_INSET_PT),
        bottom: boxed.bottom.unwrap_or(DEFAULT_END_INSET_PT),
        anchor: boxed.anchor.unwrap_or(Anchor::Top),
        wrap: boxed.wrap.unwrap_or(true),
        paragraphs,
        line_spacing,
        vertical: boxed.vertical.unwrap_or(Vertical::Horizontal),
        unscaled_autofit,
    }
}

/// What one child of a paragraph holds: a run of text, an equation, or the branch of an
/// `mc:AlternateContent` this arm reads. The newer markup is preferred, so an equation and the
/// picture a producer wrote for an older reader are never drawn twice; the first choice that
/// states something this arm renders wins, and the fallback is read when no choice does.
fn content(node: &Node, stated: &Declared, deck: &Deck<'_>) -> Vec<Content> {
    match node.name.as_str() {
        "a:r" => vec![Content::Text(Run {
            text: node
                .child("a:t")
                .map_or_else(String::new, |text| text.text.clone()),
            style: Style::of(node.child("a:rPr"), stated, &deck.colours),
        })],
        "a:br" => vec![Content::Text(Run {
            text: "\n".to_string(),
            style: Style::of(node.child("a:rPr"), stated, &deck.colours),
        })],
        "a:fld" => {
            let text = field_text(node, deck);
            if text.is_empty() {
                Vec::new()
            } else {
                vec![Content::Text(Run {
                    text,
                    style: Style::of(node.child("a:rPr"), stated, &deck.colours),
                })]
            }
        }
        // An equation is wrapped in `a14:m` (the 2010 drawing markup's own element), and the
        // `m:oMath` it holds is what is laid out. The wrapper is matched by its conventional name —
        // namespace and local name together — so an element merely called `m` in another namespace
        // is not an equation, and a wrapper from a namespace this arm does not know is math only
        // when it really holds one. An element that states no construct and no character is drawn
        // as nothing, as the Word arm draws it.
        "a14:m" => node
            .find("m:oMathPara")
            .or_else(|| node.find("m:oMath"))
            .map(super::math::element)
            .filter(|element| !element.states_nothing())
            .map_or_else(Vec::new, |element| vec![Content::Math(element)]),
        "mc:AlternateContent" => {
            let branch = |branch: &Node| {
                branch
                    .children
                    .iter()
                    .flat_map(|child| content(child, stated, deck))
                    .collect::<Vec<Content>>()
            };
            // The first choice that states something this arm renders wins; the fallback is what a
            // reader that does not understand any choice would draw.
            let choices: Vec<&Node> = node.children_named("mc:Choice").collect();
            for choice in &choices {
                let contents = branch(choice);
                if !contents.is_empty() {
                    return contents;
                }
            }
            if let Some(fallback) = node.child("mc:Fallback") {
                return branch(fallback);
            }
            match choices.last() {
                Some(last) => {
                    let contents = branch(last);
                    if contents.is_empty() {
                        vec![Content::Unshown]
                    } else {
                        contents
                    }
                }
                None => Vec::new(),
            }
        }
        _ => Vec::new(),
    }
}

/// The text a field draws: a slide number from the slide's position, a date or time from the
/// caller's moment, and every other field's cached `a:t`.
fn field_text(node: &Node, deck: &Deck<'_>) -> String {
    match node.attribute("type").unwrap_or("") {
        "slidenum" => deck.number.to_string(),
        kind if is_datetime_field(kind) => {
            if let Some((date, time)) = &deck.moment {
                format!("{date} {time}")
            } else {
                deck.missing_moment.set(true);
                String::new()
            }
        }
        _ => node
            .child("a:t")
            .map_or_else(String::new, |text| text.text.clone()),
    }
}

/// Whether a field's `type` prints a date or time.
fn is_datetime_field(kind: &str) -> bool {
    matches!(
        kind,
        "datetime"
            | "datetime1"
            | "datetime2"
            | "datetime3"
            | "datetime4"
            | "datetime5"
            | "datetime6"
            | "datetime7"
            | "datetime8"
            | "datetime9"
            | "datetime10"
            | "datetime11"
            | "datetime12"
            | "datetime13"
    )
}

/// What a paragraph takes from its own markup and the deck's styles for its outline level, with
/// whether its own `a:pPr` stated the alignment.
fn paragraph_stated(node: &Node, own: &Levels, inherited: &Inherited<'_>) -> (Declared, bool) {
    let properties = node.child("a:pPr");
    // `a:pPr/@lvl` is zero-based: a paragraph that states no level takes `a:lvl1pPr`, and one that
    // states `lvl="1"` takes `a:lvl2pPr`.
    let level = properties
        .and_then(|properties| properties.attribute("lvl"))
        .and_then(|level| level.trim().parse::<usize>().ok())
        .unwrap_or(0)
        .min(deepest_level());
    let mut stated = properties.map_or_else(Declared::default, Declared::read);
    // The paragraph mark's own run properties sit above the paragraph's `a:defRPr` and below a run's
    // own `a:rPr`: an empty paragraph, and a line whose run states no size, take the size the mark
    // states, which is what the deck says the paragraph is drawn at.
    if let Some(mark) = node.child("a:endParaRPr") {
        let mut mark = Declared::run(mark);
        mark.inherit(&stated);
        stated = mark;
    }
    let align_stated = stated.align.is_some();
    stated.inherit(&inherited.at(own, level + 1));
    (stated, align_stated)
}

/// The bullet a paragraph's resolved properties state, when it draws one.
fn bullet_of(stated: &mut Declared) -> Option<Bullet> {
    let bullet_face = stated.bullet_face.take();
    match stated.bullet.take() {
        Some(Marker::Char(character)) => Some(Bullet::Char(character, bullet_face)),
        Some(Marker::Number(start)) => Some(Bullet::Number(start, bullet_face)),
        _ => None,
    }
}

/// One paragraph of a text body: its runs, its alignment, its margins and its marker, with what the
/// paragraph states itself standing over what the deck states for its outline level.
fn paragraph(node: &Node, own: &Levels, inherited: &Inherited<'_>, deck: &Deck<'_>) -> Paragraph {
    let properties = node.child("a:pPr");
    let (mut stated, align_stated) = paragraph_stated(node, own, inherited);
    let bullet = bullet_of(&mut stated);
    let contents: Vec<Content> = node
        .children
        .iter()
        .flat_map(|child| content(child, &stated, deck))
        .collect();
    Paragraph {
        contents,
        align: stated.align.unwrap_or(Align::Left),
        align_stated,
        margin: stated.margin.unwrap_or(0.0),
        indent: stated.indent.unwrap_or(0.0),
        bullet,
        style: Style::of(None, &stated, &deck.colours),
        rtl: properties
            .and_then(|properties| properties.attribute("rtl"))
            .map(|value| on(Some(value)).unwrap_or(false)),
    }
}

/// The letters of the one `wrap` value that states a body's text does not wrap. They are spelled
/// one by one because the word is also a vocabulary mark's own text, and the mark check would read
/// a literal here as a second statement of it.
const NO_WRAP: &[char] = &['n', 'o', 'n', 'e'];

/// Whether a `wrap` attribute states that a body's text does not wrap.
fn no_wrap(value: &str) -> bool {
    value.chars().eq(NO_WRAP.iter().copied())
}

/// One piece of a run's text as wrapping reads it.
enum Token<'a> {
    /// A run of characters with no space in it.
    Word(&'a str),
    /// The space before the next word.
    Space,
    /// A line break.
    Break,
}

/// `text` as the pieces wrapping places: its words, the spaces between them, and its breaks.
fn tokens(text: &str) -> Vec<Token<'_>> {
    let mut tokens = Vec::new();
    let mut word: Option<usize> = None;
    let mut characters = text.char_indices().peekable();
    while let Some((index, character)) = characters.next() {
        match character {
            '\n' => {
                flush_word(text, &mut word, index, &mut tokens);
                tokens.push(Token::Break);
            }
            '\r' => {
                // A carriage return before a line feed is the same break, as the writer writes one.
                if characters.peek().is_some_and(|(_, next)| *next == '\n') {
                    characters.next();
                }
                flush_word(text, &mut word, index, &mut tokens);
                tokens.push(Token::Break);
            }
            ' ' | '\t' => {
                flush_word(text, &mut word, index, &mut tokens);
                tokens.push(Token::Space);
            }
            _ => {
                if word.is_none() {
                    word = Some(index);
                }
            }
        }
    }
    flush_word(text, &mut word, text.len(), &mut tokens);
    tokens
}

/// Push the word that ends at `end`, if one is open.
fn flush_word<'a>(
    text: &'a str,
    word: &mut Option<usize>,
    end: usize,
    tokens: &mut Vec<Token<'a>>,
) {
    if let Some(start) = word.take() {
        tokens.push(Token::Word(&text[start..end]));
    }
}

/// One stretch of a line drawn in one style.
struct Segment {
    /// Its left edge from the paragraph's column, in points.
    x: f64,
    /// How far it reaches from the paragraph's column, in points.
    end: f64,
    text: String,
    style: Style,
    /// The paragraph column's x range this segment's ink is clipped to, when a word is too wide.
    clip: Option<(f64, f64)>,
}

/// One line of a paragraph: the stretches of text on it, left to right.
struct Line {
    segments: Vec<Segment>,
    /// Where a line of its own is placed, when the paragraph's alignment is not what places it: a
    /// display equation states its own justification.
    align: Option<Align>,
    /// How much of the line's height stands above what it holds: the gap a display equation keeps
    /// between itself and the equation before it.
    space_before: f64,
    /// How far the line reaches from the paragraph's column, in points.
    width: f64,
    /// The largest size on it, in points.
    size: f64,
    /// The tallest run's own line height, in points, at its stated size.
    height: f64,
    /// The tallest run's descent, in points, at its stated size.
    descent: f64,
    /// The line height and descent of the paragraph's own mark, in points: what a line no run stands
    /// on — a display equation of its own — is measured by, as the Word arm measures an empty line.
    mark: (f64, f64),
    /// The family of the face that set [`Line::height`], when the tallest run named a face the set
    /// holds and that face did not set it.
    unnamed: Option<String>,
    /// The equations standing on it, each at its own left edge.
    maths: Vec<(f64, super::math::MathBox)>,
    /// The tallest equation's reach above the baseline, and below it, in points.
    math_ascent: f64,
    math_descent: f64,
}

impl Line {
    /// A line drawn at `size` with nothing on it yet.
    fn new(size: f64, mark: (f64, f64)) -> Self {
        Self {
            segments: Vec::new(),
            align: None,
            space_before: 0.0,
            width: 0.0,
            size,
            height: 0.0,
            descent: 0.0,
            mark,
            unnamed: None,
            maths: Vec::new(),
            math_ascent: 0.0,
            math_descent: 0.0,
        }
    }

    /// Place one equation at `x`: it stands on the line's baseline, and its own reach sets the
    /// line's height where it is taller than the text beside it.
    fn math(&mut self, x: f64, boxed: super::math::MathBox) {
        self.math_ascent = self.math_ascent.max(boxed.ascent);
        self.math_descent = self.math_descent.max(boxed.descent);
        self.width = self.width.max(x + boxed.width);
        self.maths.push((x, boxed));
    }

    /// Whether nothing stands on the line yet: no text and no equation.
    fn empty(&self) -> bool {
        self.segments.is_empty() && self.maths.is_empty()
    }

    /// Place one stretch of text at `x`, `advance` points wide, joining it to the stretch before it
    /// when that one is drawn in the same style and reaches this one: a line is one run per style, not
    /// one per word, so the comparison reads the words it was drawn with. The line breaker measured
    /// the stretch to decide where the line breaks, and it is measured no second time to place it.
    #[expect(
        clippy::too_many_arguments,
        reason = "one stretch of a line: its place, advance, text, style and clipping"
    )]
    fn push(
        &mut self,
        x: f64,
        advance: f64,
        text: String,
        style: Style,
        clip: Option<(f64, f64)>,
        faces: &Faces,
        theme: &Theme,
    ) {
        let drawn_size = style.drawn_size(&text);
        let dominates = drawn_size > self.size || self.height == 0.0;
        if dominates || style.symbol.is_some() {
            let (metrics, unnamed) = if style.symbol.is_some() {
                let fallback = style.named(theme, &text);
                let pieces = style.pieces(faces, theme, &text);
                let metrics = symbol::tallest_metrics(
                    faces,
                    &pieces,
                    &fallback,
                    &text,
                    style.bold,
                    style.italic,
                    drawn_size,
                );
                (metrics, None)
            } else {
                let named = style.named(theme, &text);
                let (metrics, unnamed) =
                    faces.metrics_face(&named, &text, style.bold, style.italic, drawn_size);
                (metrics, unnamed.map(str::to_owned))
            };
            if dominates || metrics.text_height_pt > self.height {
                self.height = metrics.text_height_pt;
                self.descent = metrics.descent_pt;
                self.unnamed = unnamed;
            }
            self.size = self.size.max(drawn_size);
        }
        match self.segments.last_mut() {
            Some(last)
                if last.style == style
                    && last.clip == clip
                    && (last.end - x).abs() <= page::FIT =>
            {
                last.text.push_str(&text);
                last.end = x + advance;
            }
            _ => self.segments.push(Segment {
                x,
                end: x + advance,
                text,
                style,
                clip,
            }),
        }
        self.width = self.width.max(x + advance);
    }
}

/// What an equation of `paragraph` is drawn in: the paragraph's size, weight and colour, in the math
/// italic that tells a variable from a word.
fn math_style(paragraph: &Paragraph) -> super::math::Style {
    super::math::Style::of(
        paragraph.style.mark_size(),
        paragraph.style.colour,
        paragraph.style.bold,
    )
}

/// Close the line being filled and start the next one, which is measured by the same paragraph mark.
fn next_line(lines: &mut Vec<Line>, line: &mut Line, size: f64) {
    let mark = line.mark;
    lines.push(std::mem::replace(line, Line::new(size, mark)));
}

/// Place one inline equation on the line being wrapped: it is one unbreakable thing, so it goes where
/// it fits and moves to the next line whole. `space` is the width of the space that stands before it,
/// and `None` when the text states none.
fn wrap_math(
    boxed: super::math::MathBox,
    paragraph: &Paragraph,
    width: f64,
    space: Option<f64>,
    lines: &mut Vec<Line>,
    line: &mut Line,
) {
    // Whether a space stands before it: none at the start of a line, and none once the equation has
    // been moved to a line of its own.
    let mut spaced = !line.empty();
    let gap = if spaced { space.unwrap_or(0.0) } else { 0.0 };
    if spaced && line.width + gap + boxed.width > width + page::FIT {
        next_line(lines, line, paragraph.style.mark_size());
        spaced = false;
    }
    let at = line.width + if spaced { gap } else { 0.0 };
    line.math(at, boxed);
}

/// Lay one display paragraph out: each equation it states stands on a line of its own, placed where
/// its own justification says rather than where the paragraph's does, with the markup's gap above
/// each one that does not stand at the top of the body. An equation that draws nothing takes no line
/// and is counted in `undrawn`, and one that states nothing is no equation at all: both are decided
/// by [`super::math::drawn`], as the Word arm reads them.
fn wrap_display(
    element: &crate::math::Element,
    paragraph: &Paragraph,
    faces: &Faces,
    at_top: bool,
    lines: &mut Vec<Line>,
    line: &mut Line,
    undrawn: &mut usize,
) {
    let align = Align::from(element.justification());
    let mark = line.mark;
    let mut first = at_top;
    let (boxes, nothing) = super::math::drawn(element, math_style(paragraph), faces);
    *undrawn += nothing;
    for boxed in boxes {
        if !line.empty() {
            next_line(lines, line, paragraph.style.mark_size());
        }
        let mut display = Line::new(paragraph.style.mark_size(), mark);
        display.align = Some(align);
        display.space_before = if first {
            0.0
        } else {
            super::math::DISPLAY_GAP * paragraph.style.mark_size()
        };
        first = false;
        display.math(0.0, boxed);
        lines.push(display);
    }
}

/// One paragraph being wrapped: the width it wraps at, and what it has laid down so far.
struct Wrapping<'a> {
    paragraph: &'a Paragraph,
    width: f64,
    faces: &'a Faces,
    theme: &'a Theme,
    /// The page the text will be drawn on, whose face-choice bound the wrapping spends as the
    /// drawing does.
    page: &'a Page,
    direction: Direction,
    /// Whether it is the body's first paragraph, whose first display equation stands at the body's
    /// top and keeps no gap above itself.
    first_paragraph: bool,
    /// The lines laid down so far, and the line being filled.
    lines: Vec<Line>,
    line: Line,
    /// Whether the text before the next word stated a space the line has not drawn yet.
    space: bool,
    /// Whether the last thing the paragraph stated was a display equation: it is the paragraph's own
    /// last line, and no empty line stands after it.
    display_last: bool,
    /// The width of the space a text run states before an equation, measured the first time one
    /// follows text.
    space_width: Option<f64>,
    /// The scripts whose words this engine could not find the boundaries of, in the order met.
    unsegmented: Vec<&'static str>,
    /// How many of the paragraph's equations drew nothing at all: the one kind a page counts as an
    /// equation it did not draw.
    undrawn: usize,
}

/// The text `rest` is drawn as, with the space the word follows when it is spaced.
fn with_space(spaced: bool, rest: &str) -> String {
    if spaced {
        format!(" {rest}")
    } else {
        rest.to_owned()
    }
}

/// One word being placed in a paragraph's line, under the shared word-breaking driver.
struct WordWrap<'a, 'b> {
    wrapping: &'a mut Wrapping<'b>,
    style: &'a Style,
    spaced: bool,
}

impl text::WordBreak for WordWrap<'_, '_> {
    fn displayed(&self, rest: &str, has_soft: bool) -> String {
        if has_soft {
            rest.chars()
                .filter(|character| *character != '\u{AD}')
                .collect()
        } else {
            rest.to_owned()
        }
    }

    fn measured(&mut self, _rest: &str, displayed: &str, _has_soft: bool) -> text::Measured {
        let text = with_space(self.spaced, displayed);
        let whole = self.wrapping.measure(self.style, &text);
        text::Measured {
            base: self.wrapping.line.width,
            whole,
            widths: None,
            leading: usize::from(self.spaced),
        }
    }

    fn prefix_widths(&mut self, _rest: &str, displayed: &str, _has_soft: bool) -> Vec<f64> {
        let text = with_space(self.spaced, displayed);
        self.wrapping.measure_prefixes(self.style, &text)
    }

    fn column(&self) -> text::Column {
        text::Column {
            left: 0.0,
            right: self.wrapping.width,
        }
    }

    fn ideographs(&self) -> bool {
        true
    }

    fn hyphen(&self, has_soft: bool) -> f64 {
        if has_soft {
            self.wrapping.measure(self.style, "-")
        } else {
            0.0
        }
    }

    fn place(
        &mut self,
        x: f64,
        width: f64,
        text: &str,
        clip: Option<(f64, f64)>,
        _soft_break: bool,
    ) {
        let text = with_space(self.spaced, text);
        self.wrapping.line.push(
            x,
            width,
            text,
            self.style.clone(),
            clip,
            self.wrapping.faces,
            self.wrapping.theme,
        );
    }

    fn line_empty(&self) -> bool {
        self.wrapping.line.empty()
    }

    fn next_line(&mut self) {
        self.wrapping.next_line();
        self.spaced = false;
    }

    fn unsegmented(&mut self, characters: &[char]) {
        if let Some(script) = crate::font::r#break::unsegmented(characters)
            && !self.wrapping.unsegmented.contains(&script)
        {
            self.wrapping.unsegmented.push(script);
        }
    }

    fn cut(&self, prefix: &str) -> String {
        prefix.to_owned()
    }
}

impl<'a> Wrapping<'a> {
    /// A paragraph wrapped at `width`, with nothing laid down yet.
    fn new(
        page: &'a Page,
        paragraph: &'a Paragraph,
        width: f64,
        faces: &'a Faces,
        theme: &'a Theme,
        direction: Direction,
        first_paragraph: bool,
    ) -> Self {
        let (metrics, _) = faces.metrics_face(
            &paragraph.style.named(theme, ""),
            "",
            paragraph.style.bold,
            paragraph.style.italic,
            paragraph.style.mark_size(),
        );
        Self {
            paragraph,
            width,
            faces,
            theme,
            page,
            direction,
            first_paragraph,
            lines: Vec::new(),
            line: Line::new(
                paragraph.style.mark_size(),
                (metrics.text_height_pt, metrics.descent_pt),
            ),
            space: false,
            display_last: false,
            space_width: None,
            unsegmented: Vec::new(),
            undrawn: 0,
        }
    }

    /// Place one of the paragraph's contents: an equation of its own, an inline equation, or a run
    /// of text.
    fn content(&mut self, content: &Content) {
        let run = match content {
            Content::Text(run) => run,
            Content::Unshown => return,
            Content::Math(element) => {
                if crate::math::display(element) {
                    // The first equation of the body's first paragraph stands at the body's top and
                    // keeps no gap above itself; every other display equation does.
                    let at_top = self.first_paragraph && self.lines.is_empty() && self.line.empty();
                    wrap_display(
                        element,
                        self.paragraph,
                        self.faces,
                        at_top,
                        &mut self.lines,
                        &mut self.line,
                        &mut self.undrawn,
                    );
                    self.display_last = true;
                    self.space = false;
                    return;
                }
                // An equation that states nothing is no equation and one that draws no piece is the
                // one kind a page counts as undrawn: `drawn` decides both, and the one that draws
                // nothing takes no line and no space. An inline equation is one box, taken as the
                // Word arm takes it.
                let (boxes, undrawn) =
                    super::math::drawn(element, math_style(self.paragraph), self.faces);
                self.undrawn += undrawn;
                let Some(one) = boxes.into_iter().next() else {
                    return;
                };
                let gap = if self.space {
                    if self.space_width.is_none() {
                        self.space_width = Some(self.measure(&self.paragraph.style, " "));
                    }
                    self.space_width
                } else {
                    None
                };
                wrap_math(
                    one,
                    self.paragraph,
                    self.width,
                    gap,
                    &mut self.lines,
                    &mut self.line,
                );
                self.display_last = false;
                self.space = false;
                return;
            }
        };
        self.display_last = false;
        self.text(run);
    }

    /// Place one run of text: its words, the spaces between them, and its breaks.
    fn text(&mut self, run: &Run) {
        for token in tokens(&run.text) {
            match token {
                Token::Break => {
                    self.next_line();
                    self.space = false;
                }
                Token::Space => self.space = true,
                Token::Word(word) => self.word(run, word),
            }
        }
    }

    /// The width `text` is drawn at in `style`, in points, measured on the page the text will be
    /// drawn on.
    fn measure(&self, style: &Style, text: &str) -> f64 {
        style.measure(self.page, self.faces, self.theme, text, self.direction, 1.0)
    }

    /// The advance of each prefix of `text` in `style`, in points.
    fn measure_prefixes(&self, style: &Style, text: &str) -> Vec<f64> {
        style.measure_prefixes(self.page, self.faces, self.theme, text, self.direction, 1.0)
    }

    /// Place one word of `run`, broken where [`wrap`] states when the line cannot hold it.
    fn word(&mut self, run: &Run, word: &str) {
        let spaced = self.space && !self.line.empty();
        {
            let mut wrapping = WordWrap {
                wrapping: self,
                style: &run.style,
                spaced,
            };
            text::break_word(&mut wrapping, word);
        }
        self.space = false;
    }
    fn next_line(&mut self) {
        next_line(
            &mut self.lines,
            &mut self.line,
            self.paragraph.style.mark_size(),
        );
    }

    /// The paragraph's lines, the scripts whose words it could not segment, and how many of its
    /// equations drew nothing.
    ///
    /// A paragraph that ends with a display equation takes no line after it, and one whose equations
    /// all drew nothing takes no line at all — the Word arm's answer, so a paragraph that states
    /// nothing the page draws takes no space in either family.
    fn finish(mut self) -> Wrapped {
        if !self.line.empty() || !self.display_last {
            self.lines.push(self.line);
        }
        Wrapped {
            lines: self.lines,
            unsegmented: self.unsegmented,
            undrawn: self.undrawn,
        }
    }
}

/// One paragraph wrapped: the lines it draws, the scripts whose words this engine could not find the
/// boundaries of, and how many of its equations drew nothing at all.
struct Wrapped {
    lines: Vec<Line>,
    unsegmented: Vec<&'static str>,
    undrawn: usize,
}

/// A paragraph's lines after wrapping at `width` points: one line per break, and one at least — but
/// none for a paragraph whose display equations all drew nothing, which states nothing the page draws.
///
/// A word that does not fit on the line it stands on is broken at the last of its own opportunities
/// that fits ([`crate::font::break`]) — and the rest of it is carried to the next line: a deck whose
/// text has no spaces in it is laid out
/// rather than left running past the shape. A word whose script needs a dictionary this engine has
/// not, and which does not fit even alone on its line, is drawn as it stands and the page says so.
fn wrap(
    page: &Page,
    paragraph: &Paragraph,
    width: f64,
    faces: &Faces,
    theme: &Theme,
    direction: Direction,
    first_paragraph: bool,
) -> Wrapped {
    let mut wrapping = Wrapping::new(
        page,
        paragraph,
        width,
        faces,
        theme,
        direction,
        first_paragraph,
    );
    for content in &paragraph.contents {
        wrapping.content(content);
    }
    wrapping.finish()
}

/// A length scaled by an enclosing group, held to the largest page a render draws.
fn scaled(value: f64, scale: f64) -> f64 {
    super::shape::held(value * scale)
}

/// How far a line reaches above its baseline and below it, in points: as far above as its text or its
/// tallest equation does, as far below as the deeper of the two, with the surplus of the line's
/// stated height falling below the baseline, and the gap a display equation keeps above itself added
/// to the top.
///
/// A line's height is the greater of the deck's 1.2 × the size and the face's own height. A line no
/// run stands on — a display equation of its own — is measured by the paragraph's mark, as the Word
/// arm measures an empty line, and the deck's own floor of 1.2 × the size holds for it as it does for
/// a line of text, so an equation sits where the same paragraph would sit.
fn extent_of(line: &Line, scale: f64, spacing: f64) -> (f64, f64) {
    let floor = line.size * LINE_HEIGHT;
    let (height, descent) = match line.height {
        0.0 => (floor.max(line.mark.0), line.mark.1),
        height => (floor.max(height), line.descent),
    };
    let (height, descent) = (height * spacing, descent * spacing);
    let (ascent, descent) = super::math::reach(
        scaled(height, scale),
        (scaled(height - descent, scale), scaled(descent, scale)),
        (
            scaled(line.math_ascent, scale),
            scaled(line.math_descent, scale),
        ),
    );
    (ascent + scaled(line.space_before, scale), descent)
}

/// Note the face each line stands on, when it is not one its run names: the page is taller than the
/// run's own face would make it, and the face that set the height is named rather than left as an
/// unexplained gap. Stated once per page, however many lines stand on it.
fn note_line_faces(page: &mut Page, lines: &[Line]) {
    for face in lines.iter().filter_map(|line| line.unnamed.as_deref()) {
        page.note(vocabulary().marks.format(
            "render_line_face",
            &[("face", &crate::support::sentence_value(face.to_string()))],
        ));
    }
}

/// Draw one text body in `frame`, its text scaled by `scale`.
///
/// `separate` states that the body stands beside another — a table's cell — so the report puts a
/// space before its first run however narrow the gap between the two is. A body inside a shape states
/// no space: its runs are joined exactly as the document joins them.
fn draw_body(
    page: &mut Page,
    frame: Frame,
    body: &Body,
    scale: f64,
    separate: bool,
    faces: &Faces,
    theme: &Theme,
) {
    if body.unscaled_autofit {
        page.note(vocabulary().marks.format("render_autofit_unscaled", &[]));
    }
    if body.vertical == Vertical::Stacked {
        page.note(vocabulary().marks.format("render_vertical_stacked", &[]));
    }
    let (layout, insets) = match body.vertical {
        Vertical::Vert | Vertical::Vert270 => (
            Frame {
                x: frame.x + (frame.width - frame.height) / 2.0,
                y: frame.y + (frame.height - frame.width) / 2.0,
                width: frame.height,
                height: frame.width,
            },
            if body.vertical == Vertical::Vert {
                (body.top, body.right, body.bottom, body.left)
            } else {
                (body.bottom, body.left, body.top, body.right)
            },
        ),
        _ => (frame, (body.left, body.top, body.right, body.bottom)),
    };
    let vertical = vertical_transform(body.vertical, frame);
    let first = page.items.len();
    let left = layout.x + scaled(insets.0, scale);
    let top = layout.y + scaled(insets.1, scale);
    let across = (layout.width - scaled(insets.0 + insets.2, scale)).max(page::FIT);
    let down = (layout.height - scaled(insets.1 + insets.3, scale)).max(0.0);
    let width = if body.wrap { across } else { f64::INFINITY };
    let laid: Vec<(&Paragraph, Direction, Vec<Line>)> = body
        .paragraphs
        .iter()
        .enumerate()
        .map(|(at, paragraph)| {
            let direction = paragraph.direction();
            let unshown = paragraph
                .contents
                .iter()
                .filter(|content| matches!(content, Content::Unshown))
                .count();
            page.add_unshown(UnshownKind::Shape, unshown);
            let wrapped = wrap(&*page, paragraph, width, faces, theme, direction, at == 0);
            for script in wrapped.unsegmented {
                // Stated once per page: the page broke the words where the document allows and says
                // it could not find their boundaries.
                page.state(
                    vocabulary()
                        .marks
                        .format("render_script_unsegmented", &[("script", script)]),
                );
            }
            // An equation that drew nothing at all is the one kind counted as undrawn, as the Word
            // arm counts one.
            page.add_unshown(UnshownKind::Equation, wrapped.undrawn);
            (paragraph, direction, wrapped.lines)
        })
        .collect();
    let total: f64 = laid
        .iter()
        .flat_map(|(_, _, lines)| lines.iter())
        .map(|line| {
            let (ascent, descent) = extent_of(line, scale, body.line_spacing);
            ascent + descent
        })
        .sum();
    let line_count: usize = laid.iter().map(|(_, _, lines)| lines.len()).sum();
    let line_gap = if matches!(body.anchor, Anchor::Distributed) && line_count > 1 {
        ((down - total) / f64::from(u32::try_from(line_count - 1).unwrap_or(u32::MAX))).max(0.0)
    } else {
        0.0
    };
    let mut drawing = Drawing {
        page: &mut *page,
        faces,
        theme,
        scale,
        line_spacing: body.line_spacing,
        left,
        across,
        y: match body.anchor {
            Anchor::Top | Anchor::Distributed => top,
            Anchor::Middle => top + (down - total) / 2.0,
            Anchor::Bottom => top + down - total,
        },
        line_gap,
        lines_left: line_count,
        counted: 0,
    };
    for (paragraph, direction, lines) in laid {
        drawing.paragraph(paragraph, direction, &lines);
    }
    if separate {
        for item in &mut page.items[first..] {
            if let Item::Text(text) = item {
                text.style.spaced = true;
                break;
            }
        }
    }
    if let Some(transform) = vertical {
        page::transform_items(&mut page.items[first..], Some(transform));
    }
}

/// The transform a vertical writing mode turns a rotated layout by about `frame`'s centre.
fn vertical_transform(vertical: Vertical, frame: Frame) -> Option<Transform> {
    let rotation_deg = match vertical {
        Vertical::Vert => 90.0,
        Vertical::Vert270 => 270.0,
        _ => return None,
    };
    Some(Transform {
        rotation_deg,
        flip_h: false,
        flip_v: false,
        centre_x: frame.x + frame.width / 2.0,
        centre_y: frame.y + frame.height / 2.0,
        offset_x_pt: 0.0,
        offset_y_pt: 0.0,
    })
}

/// One text body being drawn: the column its lines stand in, and the line it has reached.
struct Drawing<'a> {
    page: &'a mut Page,
    faces: &'a Faces,
    theme: &'a Theme,
    /// The scale the body's text is drawn at.
    scale: f64,
    /// The factor line spacing is reduced by.
    line_spacing: f64,
    /// The left edge of the body's column, and how far across it reaches.
    left: f64,
    across: f64,
    /// The top of the next line, from the body's top edge.
    y: f64,
    /// The extra gap between lines when the body distributes them vertically.
    line_gap: f64,
    /// How many lines the body still has to draw, including the current one.
    lines_left: usize,
    /// How many numbered paragraphs the body has drawn before the one being drawn.
    counted: u32,
}

impl Drawing<'_> {
    /// Draw one paragraph's lines from the body's next line down, stating the faces they were set
    /// in.
    fn paragraph(&mut self, paragraph: &Paragraph, direction: Direction, lines: &[Line]) {
        note_line_faces(self.page, lines);
        for (index, line) in lines.iter().enumerate() {
            let (ascent, descent) = extent_of(line, self.scale, self.line_spacing);
            self.place(
                paragraph,
                direction,
                line,
                index,
                ascent,
                index + 1 == lines.len(),
            );
            self.y += ascent + descent;
            if self.lines_left > 1 {
                self.y += self.line_gap;
            }
            self.lines_left = self.lines_left.saturating_sub(1);
        }
        if matches!(paragraph.bullet, Some(Bullet::Number(..))) {
            self.counted += 1;
        }
    }

    /// Place one line of `paragraph`: its runs, its equations and, on its first line, its marker.
    #[expect(
        clippy::too_many_lines,
        reason = "one line: its alignment, its segments, its equations and its marker"
    )]
    fn place(
        &mut self,
        paragraph: &Paragraph,
        direction: Direction,
        line: &Line,
        index: usize,
        ascent: f64,
        last: bool,
    ) {
        let baseline = self.y + ascent;
        let right_to_left = direction == Direction::Rtl;
        let align = line
            .align
            .unwrap_or(if right_to_left && !paragraph.align_stated {
                Align::Right
            } else {
                paragraph.align
            });
        // A right-to-left paragraph mirrors its runs across the column, but its alignment still
        // names the frame's physical edge, as the reference does: unlike Word's, right is the
        // start edge in a right-to-left paragraph.
        let column = (self.across - paragraph.margin).max(0.0);
        let place = match align {
            Align::Centre => text::Place::Middle,
            Align::Left if right_to_left => text::Place::End,
            Align::Right if right_to_left => text::Place::Start,
            Align::Right => text::Place::End,
            Align::Left | Align::Justify | Align::Distributed => text::Place::Start,
        };
        let slack = if right_to_left {
            column - line.width
        } else {
            self.across - line.width
        };
        let shift = text::alignment_offset(place, slack, right_to_left);
        let justify = match align {
            Align::Justify => !last,
            Align::Distributed => true,
            _ => false,
        };
        let spaces: usize = line
            .segments
            .iter()
            .map(|segment| {
                segment
                    .text
                    .chars()
                    .filter(|character| matches!(character, ' ' | '\t'))
                    .count()
            })
            .sum();
        let extra = if justify && spaces > 0 {
            let spaces = f64::from(u32::try_from(spaces).unwrap_or(u32::MAX));
            (column - line.width).max(0.0) / spaces
        } else {
            0.0
        };
        let mut spaces_before = 0usize;
        let mut after_space = false;
        for segment in &line.segments {
            let spaces_here = segment
                .text
                .chars()
                .filter(|character| matches!(character, ' ' | '\t'))
                .count();
            if extra > 0.0 {
                let mut offset = segment.x;
                let mut spaces_in_segment = 0usize;
                for (chunk, spaces) in justified_chunks(&segment.text) {
                    let width = segment.style.measure(
                        &*self.page,
                        self.faces,
                        self.theme,
                        &chunk,
                        direction,
                        1.0,
                    );
                    if spaces > 0 {
                        let before = f64::from(
                            u32::try_from(spaces_before + spaces_in_segment).unwrap_or(u32::MAX),
                        );
                        let gap_start = offset + before * extra;
                        let gap_width =
                            width + f64::from(u32::try_from(spaces).unwrap_or(u32::MAX)) * extra;
                        let gap_x = if right_to_left {
                            column - (gap_start + gap_width)
                        } else {
                            gap_start
                        };
                        let clip = segment.clip.map(|(from, to)| {
                            (
                                self.left + scaled(paragraph.margin + shift + from, self.scale),
                                self.left + scaled(paragraph.margin + shift + to, self.scale),
                            )
                        });
                        draw_decoration(
                            self.page,
                            self.left + scaled(paragraph.margin + shift + gap_x, self.scale),
                            baseline,
                            scaled(gap_width, self.scale),
                            &segment.style,
                            self.scale,
                            clip,
                        );
                        offset += width;
                        spaces_in_segment += spaces;
                        after_space = true;
                        continue;
                    }
                    let before_spaces = spaces_before + spaces_in_segment;
                    let logical = offset
                        + f64::from(u32::try_from(before_spaces).unwrap_or(u32::MAX)) * extra;
                    let x = if right_to_left {
                        column - (logical + width)
                    } else {
                        logical
                    };
                    let first = self.page.items.len();
                    draw_text(
                        self.page,
                        self.faces,
                        self.theme,
                        self.left + scaled(paragraph.margin + shift + x, self.scale),
                        baseline,
                        &chunk,
                        &segment.style,
                        self.scale,
                        direction,
                        segment.clip.map(|(from, to)| {
                            (
                                self.left + scaled(paragraph.margin + shift + from, self.scale),
                                self.left + scaled(paragraph.margin + shift + to, self.scale),
                            )
                        }),
                    );
                    if after_space {
                        for item in &mut self.page.items[first..] {
                            if let Item::Text(text) = item {
                                text.style.spaced = true;
                                break;
                            }
                        }
                    }
                    after_space = false;
                    offset += width;
                }
                spaces_before += spaces_in_segment;
            } else {
                let x = if right_to_left {
                    column - segment.end
                } else {
                    segment.x
                };
                draw_text(
                    self.page,
                    self.faces,
                    self.theme,
                    self.left + scaled(paragraph.margin + shift + x, self.scale),
                    baseline,
                    &segment.text,
                    &segment.style,
                    self.scale,
                    direction,
                    segment.clip.map(|(from, to)| {
                        (
                            self.left + scaled(paragraph.margin + shift + from, self.scale),
                            self.left + scaled(paragraph.margin + shift + to, self.scale),
                        )
                    }),
                );
                spaces_before += spaces_here;
            }
        }
        for (x, math) in &line.maths {
            let x = if right_to_left {
                column - x - math.width
            } else {
                *x
            };
            math.place(
                self.page,
                self.faces,
                self.left + scaled(paragraph.margin + shift + x, self.scale),
                baseline,
                self.scale,
            );
        }
        // An empty paragraph keeps its line height and draws no marker, as `<a:p/>` draws none.
        if index == 0
            && let Some(marker) = paragraph.bullet.as_ref().filter(|_| paragraph.written())
        {
            draw_marker(
                self.page,
                self.faces,
                self.theme,
                paragraph,
                marker,
                self.counted,
                self.left + shift + scaled(paragraph.margin + paragraph.indent, self.scale),
                baseline,
                self.scale,
                direction,
            );
        }
    }
}

/// Split `text` into its whitespace and word runs, each with the number of spaces it holds, so a
/// justified line can move each word after the spaces before it without drawing the spaces.
fn justified_chunks(text: &str) -> Vec<(String, usize)> {
    let mut chunks: Vec<(String, usize)> = Vec::new();
    for character in text.chars() {
        let spaces = usize::from(matches!(character, ' ' | '\t'));
        let whitespace = spaces > 0;
        match chunks.last_mut() {
            Some((chunk, count)) if (*count > 0) == whitespace && !chunk.is_empty() => {
                chunk.push(character);
                *count += spaces;
            }
            _ => chunks.push((character.to_string(), spaces)),
        }
    }
    chunks
}

/// Draw the decorations a run states across the stretched space between two of its words, so an
/// underline, highlight or strike spans a justified line rather than stopping at each word.
fn draw_decoration(
    page: &mut Page,
    x: f64,
    baseline: f64,
    width: f64,
    style: &Style,
    scale: f64,
    clip: Option<(f64, f64)>,
) {
    if width <= page::FIT {
        return;
    }
    let baseline = baseline - style.rise_pt(scale);
    let size = scaled(style.size * style.piece_factor(1.0), scale);
    if let Some(colour) = style.highlight {
        page::highlight(page, x, width, baseline, size, colour, clip, false);
    }
    if style.underline != Underline::None {
        if let Underline::Unsupported(stated) = &style.underline {
            let stated = crate::support::sentence_value(stated.clone());
            page.note(
                vocabulary()
                    .marks
                    .format("render_underline_style", &[("style", &stated)]),
            );
        }
        page::underline(
            page,
            x,
            width,
            baseline,
            size,
            style.colour,
            style.underline.drawing(),
            clip,
            false,
        );
    }
    if style.strike != page::StrikeStyle::None {
        page::strikethrough(
            page,
            x,
            width,
            baseline,
            size,
            style.colour,
            style.strike,
            clip,
            false,
        );
    }
}

/// Draw a paragraph's marker — its bullet or its number — before its first line.
#[expect(
    clippy::too_many_arguments,
    reason = "one marker: the page it is drawn on, the paragraph it belongs to and the place it stands"
)]
fn draw_marker(
    page: &mut Page,
    faces: &Faces,
    theme: &Theme,
    paragraph: &Paragraph,
    marker: &Bullet,
    counted: u32,
    x: f64,
    baseline: f64,
    scale: f64,
    direction: Direction,
) {
    let (text, face) = match marker {
        Bullet::Char(character, face) => (character.clone(), face),
        Bullet::Number(start, face) => (format!("{}.", start + counted), face),
    };
    let mut style = paragraph
        .contents
        .iter()
        .find_map(|content| match content {
            Content::Text(run) => Some(run.style.clone()),
            Content::Math(_) | Content::Unshown => None,
        })
        .unwrap_or_else(|| paragraph.style.clone());
    style.symbol = None;
    if let Some(face) = face
        && crate::symbols::symbols().is_face(face)
    {
        style.symbol = Some(face.clone());
    }
    draw_text(
        page, faces, theme, x, baseline, &text, &style, scale, direction, None,
    );
}

/// How tall a body's text takes in a box `width` points across.
fn body_height(
    page: &Page,
    body: &Body,
    width: f64,
    scale: f64,
    faces: &Faces,
    theme: &Theme,
) -> f64 {
    let width = if body.wrap { width } else { f64::INFINITY };
    body.paragraphs
        .iter()
        .enumerate()
        .flat_map(|(at, paragraph)| {
            let direction = paragraph.direction();
            wrap(page, paragraph, width, faces, theme, direction, at == 0).lines
        })
        .map(|line| {
            let (ascent, descent) = extent_of(&line, scale, body.line_spacing);
            ascent + descent
        })
        .sum()
}

/// Draw one run of text at its baseline.
#[expect(
    clippy::too_many_arguments,
    reason = "one run: its page, faces, theme, place, text, style, scale, direction and clipping"
)]
fn draw_text(
    page: &mut Page,
    faces: &Faces,
    theme: &Theme,
    x: f64,
    baseline: f64,
    text: &str,
    style: &Style,
    scale: f64,
    direction: Direction,
    clip: Option<(f64, f64)>,
) {
    if text.is_empty() {
        return;
    }
    if let Underline::Unsupported(stated) = &style.underline {
        let stated = crate::support::sentence_value(stated.clone());
        page.note(
            vocabulary()
                .marks
                .format("render_underline_style", &[("style", &stated)]),
        );
    }
    let baseline = baseline - style.rise_pt(scale);
    let mut cursor = x;
    let fallback = style.symbol.is_some().then(|| style.named(theme, text));
    let pieces = style.pieces(faces, theme, text);
    for piece in &pieces {
        if piece.draw.is_empty() {
            continue;
        }
        let factor = style.piece_factor(piece.scale);
        let size = scaled(style.size * factor, scale);
        let named = style.piece_named(theme, piece, fallback.as_ref());
        if let Some(colour) = style.highlight {
            let width = style.measure_named(
                &*page,
                faces,
                &named,
                &piece.draw,
                direction,
                scale,
                factor,
                piece.missing,
            );
            page::highlight(page, cursor, width, baseline, size, colour, clip, false);
        }
        let before = page.items.len();
        page.push_text(
            faces,
            Text {
                text: piece.draw.clone(),
                geometry: page::TextGeometry {
                    x_pt: cursor,
                    baseline_pt: baseline,
                    size_pt: size,
                    transform: None,
                },
                style: page::TextStyle {
                    bold: style.bold,
                    italic: style.italic,
                    colour: style.colour,
                    spaced: false,
                    named,
                    direction,
                    kerning: style.kerns(size),
                    ligatures: style.ligatures,
                    letter_spacing_pt: style.character_spacing * scale,
                },
                shape: None,
                reported: piece.reported.clone(),
                clip_x: clip,
                word: None,
                symbols: piece.unresolved.clone(),
                quiet: piece.quiet,
                missing: piece.missing,
                events: piece.events.clone(),
            },
        );
        let Some(Item::Text(drawn)) = page.items.get(before) else {
            return;
        };
        let width = drawn.width();
        if style.underline != Underline::None {
            page::underline(
                page,
                cursor,
                width,
                baseline,
                size,
                style.colour,
                style.underline.drawing(),
                clip,
                false,
            );
        }
        if style.strike != page::StrikeStyle::None {
            page::strikethrough(
                page,
                cursor,
                width,
                baseline,
                size,
                style.colour,
                style.strike,
                clip,
                false,
            );
        }
        cursor += width;
    }
}

// ── the shape tree ─────────────────────────────────────────────────────────────────────────────

/// Every shape a tree — or a group — holds, in drawing order.
#[expect(
    clippy::too_many_arguments,
    reason = "one tree: the package, the page, the element, its relationships, where it stands, the \
              placeholders it inherits, the faces it draws with, what the slide is drawn with, the \
              fill its group hands down, how many groups enclose it and the still its \
              alternate-content branch prefers"
)]
fn draw_shapes(
    package: &Package<'_>,
    page: &mut Page,
    parent: &Node,
    rels: &BTreeMap<String, String>,
    placement: Placement,
    placeholders: &Placeholders,
    faces: &Faces,
    deck: &Deck<'_>,
    group_fill: Option<&Fill>,
    group_picture: Option<&paint::PictureFill>,
    depth: usize,
    fallback_still: &[String],
) {
    for shape in &parent.children {
        draw_shape(
            package,
            page,
            shape,
            rels,
            placement,
            placeholders,
            faces,
            deck,
            group_fill,
            group_picture,
            depth,
            fallback_still,
        );
    }
}

/// One shape of a tree, drawn as the kind it is or counted as one not drawn.
#[expect(
    clippy::too_many_arguments,
    clippy::too_many_lines,
    reason = "one shape of a tree: the package it is read from, the page, the shape, its \
              relationships, where it stands, the placeholders it inherits, the faces it draws \
              with, what the slide is drawn with, the fill its group hands down, how many groups \
              enclose it and the still its alternate-content branch prefers"
)]
fn draw_shape(
    package: &Package<'_>,
    page: &mut Page,
    node: &Node,
    rels: &BTreeMap<String, String>,
    placement: Placement,
    placeholders: &Placeholders,
    faces: &Faces,
    deck: &Deck<'_>,
    group_fill: Option<&Fill>,
    group_picture: Option<&paint::PictureFill>,
    depth: usize,
    fallback_still: &[String],
) {
    match node.name.as_str() {
        "p:sp" | "p:cxnSp" => shape(
            package,
            page,
            node,
            rels,
            placement,
            placeholders,
            faces,
            deck,
            group_fill,
            group_picture,
        ),
        "p:pic" => picture(
            package,
            page,
            node,
            rels,
            placement,
            placeholders,
            deck,
            group_fill,
            group_picture,
            fallback_still,
        ),
        "p:graphicFrame" => {
            graphic_frame(
                package,
                page,
                node,
                rels,
                placement,
                placeholders,
                faces,
                deck,
                group_fill,
                group_picture,
                fallback_still,
            );
        }
        "p:grpSp" => group(
            package,
            page,
            node,
            rels,
            placement,
            placeholders,
            faces,
            deck,
            group_fill,
            group_picture,
            depth,
            fallback_still,
        ),
        // The tree's own properties and the group's are not shapes.
        "p:nvGrpSpPr" | "p:grpSpPr" => {}
        "mc:AlternateContent" => {
            let fallback_still_parts = alternate_fallback_still(node, rels);
            let fallback_node = node.child("mc:Fallback");
            let map = deck.colours.map();
            let context = paint::Context {
                theme: deck.formats,
                map: &map,
                rels: Some(rels),
                group_fill,
                group_picture,
            };
            let Some(branch) = super::frame::chosen_branch(node, package, |choice| {
                branch_understood(
                    choice,
                    package,
                    rels,
                    &context,
                    faces,
                    page,
                    placement,
                    placeholders,
                    depth,
                    depth,
                    &fallback_still_parts,
                    fallback_node,
                    deck,
                )
            }) else {
                return;
            };
            let is_choice = branch.name == "mc:Choice";
            let branch_still = still_kind(branch);
            let fallback_still =
                if is_choice && (branch_still.is_some() || branch.holds("p:oleObj")) {
                    fallback_still_parts
                } else {
                    Vec::new()
                };
            let direct_still = branch
                .children
                .iter()
                .any(|child| super::frame::still_markup_kind(&child.name).is_some());
            let fallback_drawn = if is_choice && direct_still {
                for part in &fallback_still {
                    package.mark_placed(part);
                }
                let decodable = fallback_still
                    .iter()
                    .any(|part| package.picture_drawable(part));
                let fallback_pic = node
                    .child("mc:Fallback")
                    .and_then(|fallback| fallback.find("p:pic"));
                let draws = decodable
                    && fallback_pic.is_some_and(|pic| {
                        resolved_picture_frame(
                            pic,
                            package,
                            rels,
                            &context,
                            page,
                            placement,
                            placeholders,
                        )
                        .is_some_and(Frame::draws)
                    });
                if draws && let Some(pic) = fallback_pic {
                    picture(
                        package,
                        page,
                        pic,
                        rels,
                        placement,
                        placeholders,
                        deck,
                        group_fill,
                        group_picture,
                        &[],
                    );
                    true
                } else {
                    false
                }
            } else {
                false
            };
            for child in &branch.children {
                if let Some(kind) = super::frame::still_markup_kind(&child.name) {
                    if fallback_drawn {
                        if let Some(part) = still_content_part(child, rels, kind) {
                            page.add_part_unshown(kind, &part);
                        } else {
                            page.add_unshown(kind, 1);
                        }
                        mark_still_parts(package, child, rels, kind);
                    } else {
                        draw_shape(
                            package,
                            page,
                            child,
                            rels,
                            placement,
                            placeholders,
                            faces,
                            deck,
                            group_fill,
                            group_picture,
                            depth,
                            &[],
                        );
                    }
                    continue;
                }
                draw_shape(
                    package,
                    page,
                    child,
                    rels,
                    placement,
                    placeholders,
                    faces,
                    deck,
                    group_fill,
                    group_picture,
                    depth,
                    &fallback_still,
                );
            }
        }
        name if super::frame::still_markup_kind(name).is_some() => {
            let kind = super::frame::still_markup_kind(name)
                .expect("a still markup element names a still kind");
            let xfrm = node
                .child("p:spPr")
                .and_then(|properties| properties.child("a:xfrm"))
                .or_else(|| node.child("a:xfrm"))
                .or_else(|| node.child("p:xfrm"));
            let own = placed_frame(placement, xfrm);
            let (frame, defaulted) = match own {
                Some(frame) => (frame, false),
                None => (default_frame(page, Kind::of(node)), true),
            };
            let part = still_candidates(node, rels, kind, fallback_still, None, None)
                .into_iter()
                .find(|part| package.picture(part).is_some());
            let map = deck.colours.map();
            let context = paint::Context {
                theme: deck.formats,
                map: &map,
                rels: Some(rels),
                group_fill,
                group_picture,
            };
            let drawn = page.items.len();
            still_frame(
                package,
                page,
                node,
                frame,
                part.as_deref(),
                kind,
                rels,
                placement,
                &context,
            );
            if defaulted && page.items.len() > drawn {
                page.default_placeholder();
            }
        }
        // An element this arm does not know that holds shapes is a container, not a shape: the shapes
        // inside it are drawn, so a part a producer wrapped twice loses nothing.
        _ => {
            if ["p:sp", "p:pic", "p:graphicFrame", "p:grpSp"]
                .iter()
                .any(|name| node.holds(name))
            {
                for child in &node.children {
                    draw_shape(
                        package,
                        page,
                        child,
                        rels,
                        placement,
                        placeholders,
                        faces,
                        deck,
                        group_fill,
                        group_picture,
                        depth,
                        fallback_still,
                    );
                }
            } else {
                page.add_unshown(UnshownKind::Shape, 1);
            }
        }
    }
}

/// The still kind a branch holds, whether the markup is its own child or inside a frame.
fn still_kind(node: &Node) -> Option<UnshownKind> {
    if let Some(kind) = super::frame::still_markup_kind(&node.name) {
        return Some(kind);
    }
    if node.holds(super::frame::MODEL_ELEMENT) {
        Some(UnshownKind::Model)
    } else if super::frame::ink_element(node).is_some() {
        Some(UnshownKind::Ink)
    } else if node.holds(super::frame::MEDIA_ELEMENT) {
        Some(UnshownKind::MediaFrame)
    } else {
        None
    }
}

/// Whether a branch holds markup this arm can draw: a shape, a frame holding a table, a drawable
/// chart or diagram, an object, or the model, ink and media markup whose still is drawable.
#[expect(
    clippy::too_many_arguments,
    clippy::too_many_lines,
    reason = "one branch, its context, the frame it draws in, its group depths and its sibling \
              fallback"
)]
fn branch_understood(
    branch: &Node,
    package: &Package<'_>,
    rels: &BTreeMap<String, String>,
    context: &paint::Context<'_>,
    faces: &Faces,
    page: &Page,
    placement: Placement,
    placeholders: &Placeholders,
    depth: usize,
    fallback_depth: usize,
    fallback_still: &[String],
    fallback: Option<&Node>,
    deck: &Deck<'_>,
) -> bool {
    branch
        .children
        .iter()
        .any(|child| match child.name.as_str() {
            "mc:AlternateContent" => alternate_understood(
                child,
                package,
                rels,
                context,
                faces,
                page,
                placement,
                placeholders,
                depth,
                deck,
            ),
            "c:chart" | "cx:chart" => super::chart::drawable(
                package,
                graphic::resolved(rels, child.attribute("r:id")),
                context,
                None,
                faces,
            ),
            "dgm:relIds" => super::diagram::drawable(
                package,
                graphic::resolved(rels, child.attribute("r:dm")),
                context,
                None,
                faces,
            ),
            "p:pic" => picture_understood(
                child,
                package,
                rels,
                context,
                faces,
                page,
                placement,
                placeholders,
                fallback_depth,
                fallback_still,
                fallback,
                deck,
            ),
            "p:sp" | "p:cxnSp" => {
                shape_understood(child, package, context, page, placement, placeholders, deck)
            }
            "p:grpSp" => {
                if depth >= vocabulary().render.shape_group_depth_max {
                    false
                } else {
                    let raw_properties = child.child("p:grpSpPr");
                    let resolved_properties = raw_properties
                        .and_then(|properties| resolve_grp_sp_pr(properties, package, context));
                    let properties = resolved_properties.as_ref().or(raw_properties);
                    let xfrm = properties.and_then(|properties| properties.child("a:xfrm"));
                    let (group_placement, _) =
                        super::shape::compose_group_placement(placement, xfrm, None);
                    let mut own_picture = None;
                    let fill = properties
                        .and_then(super::shape::fill_child)
                        .map(|element| {
                            let mut issues = Vec::new();
                            let read = paint::fill_element(element, context, &mut issues);
                            own_picture = read.picture;
                            read.fill
                        });
                    let picture = if fill.is_some() {
                        own_picture.as_ref()
                    } else {
                        context.group_picture
                    };
                    let context = paint::Context {
                        theme: context.theme,
                        map: context.map,
                        rels: context.rels,
                        group_fill: fill.as_ref().or(context.group_fill),
                        group_picture: picture,
                    };
                    branch_understood(
                        child,
                        package,
                        rels,
                        &context,
                        faces,
                        page,
                        group_placement,
                        placeholders,
                        depth + 1,
                        fallback_depth,
                        fallback_still,
                        fallback,
                        deck,
                    )
                }
            }
            "p:graphicFrame" => graphic_frame_understood(
                child,
                package,
                rels,
                context,
                faces,
                page,
                placement,
                placeholders,
                fallback_depth,
                fallback_still,
                fallback,
                deck,
            ),
            _ => match super::frame::still_markup_kind(&child.name) {
                Some(kind) => still_markup_understood(
                    child,
                    package,
                    rels,
                    context,
                    faces,
                    page,
                    placement,
                    placeholders,
                    fallback_depth,
                    kind,
                    fallback_still,
                    fallback,
                    deck,
                ),
                None => branch_understood(
                    child,
                    package,
                    rels,
                    context,
                    faces,
                    page,
                    placement,
                    placeholders,
                    depth,
                    fallback_depth,
                    fallback_still,
                    fallback,
                    deck,
                ),
            },
        })
}

/// Whether a nested `mc:AlternateContent` chooses a branch this arm can draw.
#[expect(
    clippy::too_many_arguments,
    reason = "one nested alternate, its context, the frame it draws in, the placeholders it \
              inherits and its group depth"
)]
fn alternate_understood(
    node: &Node,
    package: &Package<'_>,
    rels: &BTreeMap<String, String>,
    context: &paint::Context<'_>,
    faces: &Faces,
    page: &Page,
    placement: Placement,
    placeholders: &Placeholders,
    depth: usize,
    deck: &Deck<'_>,
) -> bool {
    let fallback_still = alternate_fallback_still(node, rels);
    let fallback = node.child("mc:Fallback");
    for choice in node.children_named("mc:Choice") {
        let mark = package.refused_mark();
        if branch_understood(
            choice,
            package,
            rels,
            context,
            faces,
            page,
            placement,
            placeholders,
            depth,
            depth,
            &fallback_still,
            fallback,
            deck,
        ) {
            return true;
        }
        package.refused_restore(mark);
    }
    fallback.is_some_and(|fallback| {
        let mark = package.refused_mark();
        let draws = branch_understood(
            fallback,
            package,
            rels,
            context,
            faces,
            page,
            placement,
            placeholders,
            depth,
            depth,
            &[],
            None,
            deck,
        );
        if !draws {
            package.refused_restore(mark);
        }
        draws
    })
}

/// Whether a shape resolves a positive frame the page draws it in and has paint, text or a picture.
fn shape_understood(
    shape: &Node,
    package: &Package<'_>,
    context: &paint::Context<'_>,
    page: &Page,
    placement: Placement,
    placeholders: &Placeholders,
    deck: &Deck<'_>,
) -> bool {
    let raw_properties = shape.child("p:spPr");
    let provisional = provisional_frame(shape, raw_properties, page, placement, placeholders);
    let resolved_properties = raw_properties
        .and_then(|properties| resolve_sp_pr(properties, package, context, provisional));
    let properties = resolved_properties.as_ref().or(raw_properties);
    let raw_style = shape.child("p:style");
    let resolved_style =
        raw_style.and_then(|style| resolve_style(style, package, context, provisional));
    let style = resolved_style.as_ref().or(raw_style);
    let own = placed_frame(
        placement,
        properties.and_then(|properties| properties.child("a:xfrm")),
    );
    let frame = if let Some(frame) = own {
        frame
    } else if placeholder(shape).is_none() {
        return false;
    } else {
        match placeholders.frame(shape) {
            Some(frame) => placement.frame(frame),
            None => default_frame(page, Kind::of(shape)),
        }
    };
    if !frame.draws() {
        return false;
    }
    let painted = paint::read(properties, style, frame, context);
    if painted.paint.draws_path() {
        return true;
    }
    if painted
        .picture
        .as_ref()
        .is_some_and(|picture| picture_fill_drawable(package, picture))
    {
        return true;
    }
    shape
        .child("p:txBody")
        .is_some_and(|body| shape_text_draws(shape, body, placeholders, deck))
}

/// What one paragraph child contributes to the page.
#[derive(Clone, Copy, Default)]
struct ContentProbe {
    /// Some of its content is non-empty text or math, so a paragraph marker is drawn.
    written: bool,
    /// Some of its content draws a word, an equation or an unshown marker.
    draws: bool,
}

impl ContentProbe {
    /// The combined statement of `probes`, or `None` when none states content.
    fn combine(probes: impl IntoIterator<Item = Self>) -> Option<Self> {
        let mut combined = Self::default();
        let mut any = false;
        for probe in probes {
            any = true;
            combined.written |= probe.written;
            combined.draws |= probe.draws;
        }
        any.then_some(combined)
    }
}

/// Whether a text body holds a word, a bullet, an equation or an alternate the page draws.
fn shape_text_draws(
    shape: &Node,
    body: &Node,
    placeholders: &Placeholders,
    deck: &Deck<'_>,
) -> bool {
    let own = Levels::read(body.child("a:lstStyle"));
    let inherited = Inherited::of(placeholders, deck.defaults, shape, Kind::of(shape));
    let moment = deck.moment.is_some();
    body.children_named("a:p").any(|paragraph| {
        let (mut stated, _) = paragraph_stated(paragraph, &own, &inherited);
        let bullet = bullet_of(&mut stated);
        let contents: Vec<ContentProbe> = paragraph
            .children
            .iter()
            .filter_map(|child| content_probe(child, moment))
            .collect();
        let draws = contents.iter().any(|probe| probe.draws);
        let written = contents.iter().any(|probe| probe.written);
        draws || (written && bullet_draws(bullet.as_ref()))
    })
}

/// Whether a paragraph marker draws a visible character.
fn bullet_draws(bullet: Option<&Bullet>) -> bool {
    match bullet {
        Some(Bullet::Char(character, _)) => !character.is_empty(),
        Some(Bullet::Number(..)) => true,
        None => false,
    }
}

/// Whether one paragraph child produces content the page draws: `None` when it produces no
/// content. Mirrors [`content`] and [`field_text`] without setting `deck.missing_moment`, because
/// it also probes rejected branches.
fn content_probe(node: &Node, moment: bool) -> Option<ContentProbe> {
    match node.name.as_str() {
        "a:r" => {
            let text = node.child("a:t").map_or("", |text| text.text.as_str());
            Some(ContentProbe {
                written: !text.is_empty(),
                draws: text_draws(text),
            })
        }
        "a:br" => Some(ContentProbe {
            written: true,
            draws: false,
        }),
        "a:fld" => match node.attribute("type").unwrap_or("") {
            "slidenum" => Some(ContentProbe {
                written: true,
                draws: true,
            }),
            kind if is_datetime_field(kind) => moment.then_some(ContentProbe {
                written: true,
                draws: true,
            }),
            _ => node.child("a:t").and_then(|text| {
                if text.text.is_empty() {
                    None
                } else {
                    Some(ContentProbe {
                        written: true,
                        draws: text_draws(&text.text),
                    })
                }
            }),
        },
        "a14:m" => {
            let math = node
                .find("m:oMathPara")
                .or_else(|| node.find("m:oMath"))
                .map(super::math::element);
            match math {
                Some(element) if !element.states_nothing() => Some(ContentProbe {
                    written: true,
                    draws: true,
                }),
                _ => None,
            }
        }
        "mc:AlternateContent" => {
            let branch = |branch: &Node| {
                ContentProbe::combine(
                    branch
                        .children
                        .iter()
                        .filter_map(|child| content_probe(child, moment)),
                )
            };
            let choices: Vec<&Node> = node.children_named("mc:Choice").collect();
            for choice in &choices {
                if let Some(probe) = branch(choice) {
                    return Some(probe);
                }
            }
            if let Some(fallback) = node.child("mc:Fallback") {
                return branch(fallback);
            }
            choices.last().map(|last| {
                branch(last).unwrap_or(ContentProbe {
                    written: false,
                    draws: true,
                })
            })
        }
        _ => None,
    }
}

/// Whether text states a character a page draws, not only whitespace.
fn text_draws(text: &str) -> bool {
    text.chars()
        .any(|character| !matches!(character, '\n' | '\r' | ' ' | '\t'))
}

/// Whether the sibling fallback branch draws something, so a branch that draws nothing should fall
/// through to it.
#[expect(
    clippy::too_many_arguments,
    reason = "one fallback branch, its context, the frame it draws in, the placeholders it \
              inherits and the enclosing alternate's depth"
)]
fn fallback_draws(
    fallback: Option<&Node>,
    package: &Package<'_>,
    rels: &BTreeMap<String, String>,
    context: &paint::Context<'_>,
    faces: &Faces,
    page: &Page,
    placement: Placement,
    placeholders: &Placeholders,
    depth: usize,
    deck: &Deck<'_>,
) -> bool {
    let mark = package.refused_mark();
    let draws = fallback.is_some_and(|fallback| {
        branch_understood(
            fallback,
            package,
            rels,
            context,
            faces,
            page,
            placement,
            placeholders,
            depth,
            depth,
            &[],
            None,
            deck,
        )
    });
    package.refused_restore(mark);
    draws
}

/// Whether a `p:graphicFrame` holds content this arm can draw.
#[expect(
    clippy::too_many_arguments,
    reason = "one graphic frame, its context, the frame it draws in, the placeholders it inherits, \
              its sibling fallback and the enclosing alternate's depth"
)]
fn graphic_frame_understood(
    frame: &Node,
    package: &Package<'_>,
    rels: &BTreeMap<String, String>,
    context: &paint::Context<'_>,
    faces: &Faces,
    page: &Page,
    placement: Placement,
    placeholders: &Placeholders,
    fallback_depth: usize,
    fallback_still: &[String],
    fallback: Option<&Node>,
    deck: &Deck<'_>,
) -> bool {
    let Some(frame_box) = graphic_frame_frame(frame, page, placement, placeholders) else {
        return false;
    };
    if frame.holds("p:oleObj") {
        let Some((held, preview_frame)) =
            resolved_object_held(frame, package, rels, context, frame_box, placement)
        else {
            return false;
        };
        return preview_frame.draws()
            && object_preview(&held, package, rels, fallback_still).is_some();
    }
    if !frame_box.draws() {
        return false;
    }
    if frame.holds("a:tbl") {
        return true;
    }
    let still = |kind: UnshownKind| {
        still_drawable(frame, rels, kind, fallback_still, None, None, package)
            || !fallback_draws(
                fallback,
                package,
                rels,
                context,
                faces,
                page,
                placement,
                placeholders,
                fallback_depth,
                deck,
            )
    };
    match super::frame::content_of(frame) {
        FrameContent::Chart(id) => super::chart::drawable(
            package,
            graphic::resolved(rels, id),
            context,
            Some(frame_box),
            faces,
        ),
        FrameContent::Diagram(id) => super::diagram::drawable(
            package,
            graphic::resolved(rels, id),
            context,
            Some(frame_box),
            faces,
        ),
        FrameContent::Model => still(UnshownKind::Model),
        FrameContent::Ink => still(UnshownKind::Ink),
        FrameContent::MediaFrame => still(UnshownKind::MediaFrame),
        FrameContent::Other => false,
        FrameContent::Linked(_) => true,
    }
}

/// The frame a `p:graphicFrame` draws in: its own transform, else its placeholder's, else the
/// placeholder's default; `None` when it states neither a transform nor a placeholder.
fn graphic_frame_frame(
    frame: &Node,
    page: &Page,
    placement: Placement,
    placeholders: &Placeholders,
) -> Option<Frame> {
    if let Some(frame) = placed_frame(placement, frame.child("p:xfrm")) {
        return Some(frame);
    }
    placeholder(frame)?;
    match placeholders.frame(frame) {
        Some(frame) => Some(placement.frame(frame)),
        None => Some(default_frame(page, Kind::of(frame))),
    }
}

/// The preview picture node a `p:graphicFrame` holding an embedded object carries.
fn object_held(node: &Node) -> Option<&Node> {
    node.find_skipping(super::frame::TEXT_BOX_CONTENT, "p:oleObj")
        .and_then(|object| object.find_skipping(super::frame::TEXT_BOX_CONTENT, "p:pic"))
}

/// The frame a held preview picture draws at: its own transform when it states one, else the
/// graphic frame's frame.
fn held_preview_frame(held: &Node, placement: Placement, frame: Frame) -> Frame {
    let Some(xfrm) = held
        .child("p:spPr")
        .and_then(|properties| properties.child("a:xfrm"))
    else {
        return frame;
    };
    match super::shape::shape_frame(xfrm) {
        Ok(Some(frame)) => placement.frame(frame),
        Ok(None) => frame,
        Err(()) => Frame::default(),
    }
}

/// The object's held preview picture, with its nested alternates resolved, and the frame it draws
/// at.
fn resolved_object_held(
    node: &Node,
    package: &Package<'_>,
    rels: &BTreeMap<String, String>,
    context: &paint::Context<'_>,
    frame: Frame,
    placement: Placement,
) -> Option<(Node, Frame)> {
    let held = object_held(node)?;
    let provisional = held_preview_frame(held, placement, frame);
    let resolved = resolve_picture(held, package, rels, context, provisional);
    let effective = resolved.as_ref().map_or_else(
        || held_preview_frame(held, placement, frame),
        |resolved| held_preview_frame(resolved, placement, frame),
    );
    let held = resolved.unwrap_or_else(|| held.clone());
    Some((held, effective))
}

fn object_preview_parts(pic: &Node, rels: &BTreeMap<String, String>) -> Vec<String> {
    [pic_fill_part(pic, rels), pic_svg_part(pic, rels)]
        .into_iter()
        .flatten()
        .collect()
}

fn object_preview(
    held: &Node,
    package: &Package<'_>,
    rels: &BTreeMap<String, String>,
    fallback_still: &[String],
) -> Option<String> {
    object_preview_parts(held, rels)
        .into_iter()
        .chain(fallback_still.iter().cloned())
        .find(|part| package.picture_drawable(part))
}

/// The picture part a `p:pic` fill names.
fn pic_fill_part(pic: &Node, rels: &BTreeMap<String, String>) -> Option<String> {
    pic.child("p:blipFill")
        .and_then(|fill| fill.child("a:blip"))
        .and_then(|blip| blip.attribute("r:embed"))
        .and_then(|id| rels.get(id))
        .cloned()
}

/// The SVG part a `p:pic` fill's `svgBlip` names.
fn pic_svg_part(pic: &Node, rels: &BTreeMap<String, String>) -> Option<String> {
    pic.child("p:blipFill")
        .and_then(|fill| fill.child("a:blip"))
        .and_then(|blip| paint::svg_part_of(blip, rels))
}

/// The still picture parts a model, ink or media frame can draw, in the order the drawer prefers.
fn still_candidates(
    node: &Node,
    rels: &BTreeMap<String, String>,
    kind: UnshownKind,
    fallback_still: &[String],
    fill_part: Option<&str>,
    svg_part: Option<&str>,
) -> Vec<String> {
    let mut parts = Vec::new();
    match kind {
        UnshownKind::Model | UnshownKind::Ink => {
            parts.extend(fallback_still.iter().cloned());
            if let Some(part) = fill_part {
                parts.push(part.to_string());
            }
            if let Some(part) = svg_part {
                parts.push(part.to_string());
            }
            let own = if kind == UnshownKind::Model {
                model_poster_parts(node, rels)
            } else {
                ink_still_parts(node, rels)
            };
            parts.extend(own);
        }
        UnshownKind::MediaFrame => {
            if let Some(part) = fill_part {
                parts.push(part.to_string());
            }
            if let Some(part) = svg_part {
                parts.push(part.to_string());
            }
            if node.name != "p:pic" {
                parts.extend(frame_picture_parts(node, rels));
            }
            parts.extend(fallback_still.iter().cloned());
        }
        _ => {}
    }
    parts
}

/// Whether any still part the frame can draw decodes.
fn still_drawable(
    node: &Node,
    rels: &BTreeMap<String, String>,
    kind: UnshownKind,
    fallback_still: &[String],
    fill_part: Option<&str>,
    svg_part: Option<&str>,
    package: &Package<'_>,
) -> bool {
    still_candidates(node, rels, kind, fallback_still, fill_part, svg_part)
        .iter()
        .any(|part| package.picture_drawable(part))
}

/// Whether a direct model, ink or media markup element carries a decodable still, or nothing
/// drawable falls back.
#[expect(
    clippy::too_many_arguments,
    reason = "one still markup element, its context, the frame it draws in, the placeholders it \
              inherits, its sibling fallback and the enclosing alternate's depth"
)]
fn still_markup_understood(
    node: &Node,
    package: &Package<'_>,
    rels: &BTreeMap<String, String>,
    context: &paint::Context<'_>,
    faces: &Faces,
    page: &Page,
    placement: Placement,
    placeholders: &Placeholders,
    fallback_depth: usize,
    kind: UnshownKind,
    fallback_still: &[String],
    fallback: Option<&Node>,
    deck: &Deck<'_>,
) -> bool {
    let xfrm = node
        .child("p:spPr")
        .and_then(|properties| properties.child("a:xfrm"))
        .or_else(|| node.child("a:xfrm"))
        .or_else(|| node.child("p:xfrm"));
    let frame =
        placed_frame(placement, xfrm).unwrap_or_else(|| default_frame(page, Kind::of(node)));
    if !frame.draws() {
        return false;
    }
    still_drawable(node, rels, kind, fallback_still, None, None, package)
        || !fallback_draws(
            fallback,
            package,
            rels,
            context,
            faces,
            page,
            placement,
            placeholders,
            fallback_depth,
            deck,
        )
}

/// Whether a `p:pic` holds a decodable picture with a stated frame or placeholder.
#[expect(
    clippy::too_many_arguments,
    reason = "one picture, its context, the frame it draws in, the placeholders it inherits, its \
              sibling fallback and the enclosing alternate's depth"
)]
fn picture_understood(
    pic: &Node,
    package: &Package<'_>,
    rels: &BTreeMap<String, String>,
    context: &paint::Context<'_>,
    faces: &Faces,
    page: &Page,
    placement: Placement,
    placeholders: &Placeholders,
    fallback_depth: usize,
    fallback_still: &[String],
    fallback: Option<&Node>,
    deck: &Deck<'_>,
) -> bool {
    let raw_properties = pic.child("p:spPr");
    let provisional = provisional_frame(pic, raw_properties, page, placement, placeholders);
    let resolved = resolve_picture(pic, package, rels, context, provisional);
    let pic = resolved.as_ref().unwrap_or(pic);
    let own = placed_frame(
        placement,
        pic.child("p:spPr").and_then(|p| p.child("a:xfrm")),
    );
    let frame = if let Some(frame) = own {
        frame
    } else if placeholder(pic).is_none() {
        return false;
    } else {
        match placeholders.frame(pic) {
            Some(frame) => placement.frame(frame),
            None => default_frame(page, Kind::of(pic)),
        }
    };
    if !frame.draws() {
        return false;
    }
    let fill = pic_fill_part(pic, rels);
    let svg = pic_svg_part(pic, rels);
    let kind = still_kind(pic);
    let drawable = |part: Option<&str>| part.is_some_and(|part| package.picture_drawable(part));
    let drawable = match kind {
        Some(kind) => still_drawable(
            pic,
            rels,
            kind,
            fallback_still,
            fill.as_deref(),
            svg.as_deref(),
            package,
        ),
        None => drawable(fill.as_deref()) || drawable(svg.as_deref()),
    };
    if kind.is_some() && !drawable {
        if fallback_draws(
            fallback,
            package,
            rels,
            context,
            faces,
            page,
            placement,
            placeholders,
            fallback_depth,
            deck,
        ) {
            return false;
        }
    } else if !drawable {
        return false;
    }
    true
}

/// The parts the fallback sibling of an `mc:AlternateContent` names as its picture.
fn alternate_fallback_still(node: &Node, rels: &BTreeMap<String, String>) -> Vec<String> {
    node.child("mc:Fallback")
        .and_then(|fallback| fallback.find("a:blip"))
        .map_or_else(Vec::new, |blip| blip_parts(blip, rels))
}

/// A `p:sp`: its paint and the text its body holds, at the frame it states or the one its
/// placeholder inherits.
#[expect(
    clippy::too_many_arguments,
    reason = "one shape: the package it is read from, the page, the shape, its relationships, where \
              it stands, the placeholders it inherits, the faces it draws with, what the slide is \
              drawn with and the fill its group hands down"
)]
fn shape(
    package: &Package<'_>,
    page: &mut Page,
    node: &Node,
    rels: &BTreeMap<String, String>,
    placement: Placement,
    placeholders: &Placeholders,
    faces: &Faces,
    deck: &Deck<'_>,
    group_fill: Option<&Fill>,
    group_picture: Option<&paint::PictureFill>,
) {
    let raw_properties = node.child("p:spPr");
    let kind = Kind::of(node);
    let provisional = provisional_frame(node, raw_properties, page, placement, placeholders);
    let map = deck.colours.map();
    let context = paint::Context {
        theme: deck.formats,
        map: &map,
        rels: Some(rels),
        group_fill,
        group_picture,
    };
    let resolved_properties = raw_properties
        .and_then(|properties| resolve_sp_pr(properties, package, &context, provisional));
    let properties = resolved_properties.as_ref().or(raw_properties);
    let raw_style = node.child("p:style");
    let resolved_style =
        raw_style.and_then(|style| resolve_style(style, package, &context, provisional));
    let style = resolved_style.as_ref().or(raw_style);
    let own = placed_frame(
        placement,
        properties.and_then(|properties| properties.child("a:xfrm")),
    );
    let (frame, defaulted) = if let Some(frame) = own {
        (frame, false)
    } else if placeholder(node).is_none() {
        page.add_unshown(UnshownKind::Shape, 1);
        return;
    } else {
        match placeholders.frame(node) {
            Some(frame) => (placement.frame(frame), false),
            None => (default_frame(page, kind), true),
        }
    };
    if !frame.draws() {
        page.add_unshown(UnshownKind::Shape, 1);
        return;
    }
    // A placeholder drawn where its kind puts it is a note, but only once something of it is on the
    // page. An empty placeholder draws nothing and is no loss either: `add_slide` instantiates the
    // deck's spare content placeholders with one empty `<a:p/>`, which is what the deck states. A
    // shape naming no placeholder that draws nothing is a loss.
    let drawn = page.items.len();
    let inherited = Inherited::of(placeholders, deck.defaults, node, kind);
    let text = node
        .child("p:txBody")
        .map(|text| body(text, &inherited, deck))
        .filter(has_text);
    let mut painted = paint::read(properties, style, frame, &context);
    let mut named = !painted.issues.is_empty();
    let paints = painted.paint.paints();
    let alt = node
        .child("p:nvSpPr")
        .and_then(|nv| nv.child("p:cNvPr"))
        .and_then(|pr| pr.attribute("descr"));
    let (item, text_rect, transform) = if let Some(fill) = painted.picture.take() {
        named = true;
        apply_placement(&mut painted.paint, placement);
        super::picture::place(
            page,
            package,
            &fill,
            alt,
            painted.paint,
            painted.issues,
            |paint| paint::to_item(&paint, frame),
        )
    } else {
        super::shape::note_issues(page, painted.issues);
        apply_placement(&mut painted.paint, placement);
        let (item, text_rect, transform) = paint::to_item(&painted.paint, frame);
        (super::shape::non_empty(item), text_rect, transform)
    };
    let mut handled = false;
    if let Some(item) = item {
        page.push(item);
        handled = true;
    }
    if text.is_none() && !handled {
        if placeholder(node).is_none() && !named && paints {
            page.add_unshown(UnshownKind::Shape, 1);
        }
        return;
    }
    if let Some(text) = &text {
        let first = page.items.len();
        draw_body(
            page,
            text_rect.unwrap_or(frame),
            text,
            placement.vertical_scale(),
            false,
            faces,
            deck.theme,
        );
        page::transform_items(&mut page.items[first..], transform);
    }
    if defaulted && page.items.len() > drawn {
        page.default_placeholder();
    }
}

/// Whether a text body has anything to draw: a word, or a bullet its paragraph writes before text.
/// A body holding only spaces, or a bullet with no written paragraph, states nothing a page draws.
fn has_text(body: &Body) -> bool {
    body.paragraphs.iter().any(|paragraph| {
        paragraph.contents.iter().any(|content| match content {
            Content::Text(run) => text_draws(&run.text),
            Content::Math(_) | Content::Unshown => true,
        }) || (paragraph.written() && bullet_draws(paragraph.bullet.as_ref()))
    })
}

/// A `p:grpSp`: its children under its own scale and offset, with the fill it states for them.
#[expect(
    clippy::too_many_arguments,
    reason = "one group: the package, the page, the element, its relationships, where it stands, the \
              placeholders it inherits, the faces it draws with, what the slide is drawn with, the \
              fill its parent hands down and how many groups enclose it"
)]
fn group(
    package: &Package<'_>,
    page: &mut Page,
    node: &Node,
    rels: &BTreeMap<String, String>,
    placement: Placement,
    placeholders: &Placeholders,
    faces: &Faces,
    deck: &Deck<'_>,
    group_fill: Option<&Fill>,
    group_picture: Option<&paint::PictureFill>,
    depth: usize,
    fallback_still: &[String],
) {
    if depth >= vocabulary().render.shape_group_depth_max {
        page.add_unshown(UnshownKind::Shape, 1);
        return;
    }
    let map = deck.colours.map();
    let context = paint::Context {
        theme: deck.formats,
        map: &map,
        rels: Some(rels),
        group_fill,
        group_picture,
    };
    let raw_properties = node.child("p:grpSpPr");
    let resolved_properties =
        raw_properties.and_then(|properties| resolve_grp_sp_pr(properties, package, &context));
    let properties = resolved_properties.as_ref().or(raw_properties);
    let xfrm = properties.and_then(|properties| properties.child("a:xfrm"));
    let (placement, lost) = super::shape::compose_group_placement(placement, xfrm, None);
    if lost {
        page.add_unshown(UnshownKind::ShapeProperty, 1);
    }
    let mut own_picture = None;
    let fill = properties
        .and_then(super::shape::fill_child)
        .map(|element| {
            let mut issues = Vec::new();
            let read = paint::fill_element(element, &context, &mut issues);
            super::shape::note_issues(page, issues);
            own_picture = read.picture;
            read.fill
        });
    let picture = if fill.is_some() {
        own_picture.as_ref()
    } else {
        group_picture
    };
    draw_shapes(
        package,
        page,
        node,
        rels,
        placement,
        placeholders,
        faces,
        deck,
        fill.as_ref().or(group_fill),
        picture,
        depth + 1,
        fallback_still,
    );
}

/// A `p:pic`: the media part its `r:embed` names, drawn as a shape whose fill is the picture. A
/// picture stating no frame of its own takes the frame of the placeholder it names, or is named as
/// the picture it holds when it names none. A picture holding a model, an ink drawing or a media
/// frame draws its still and names the content once.
#[expect(
    clippy::too_many_arguments,
    clippy::too_many_lines,
    reason = "one picture: the package, the page, the picture, its relationships, where it stands, \
              the placeholders it inherits, what the slide is drawn with, the group fill and \
              picture it inherits and the fallback it prefers"
)]
fn picture(
    package: &Package<'_>,
    page: &mut Page,
    node: &Node,
    rels: &BTreeMap<String, String>,
    placement: Placement,
    placeholders: &Placeholders,
    deck: &Deck<'_>,
    group_fill: Option<&Fill>,
    group_picture: Option<&paint::PictureFill>,
    fallback_still: &[String],
) {
    let raw_properties = node.child("p:spPr");
    let provisional = provisional_frame(node, raw_properties, page, placement, placeholders);
    let map = deck.colours.map();
    let context = paint::Context {
        theme: deck.formats,
        map: &map,
        rels: Some(rels),
        group_fill,
        group_picture,
    };
    let resolved = resolve_picture(node, package, rels, &context, provisional);
    let node = resolved.as_ref().unwrap_or(node);
    let properties = node.child("p:spPr");
    let xfrm = properties.and_then(|properties| properties.child("a:xfrm"));
    let own = placed_frame(placement, xfrm);
    let declared = super::frame::content_of(node);
    let kind = match &declared {
        FrameContent::Model => Some(UnshownKind::Model),
        FrameContent::Ink => Some(UnshownKind::Ink),
        FrameContent::MediaFrame => Some(UnshownKind::MediaFrame),
        _ => None,
    };
    let (frame, defaulted) = if let Some(frame) = own {
        (frame, false)
    } else if placeholder(node).is_none() {
        if let Some(kind) = kind {
            if let Some(content) = still_content_part(node, rels, kind) {
                page.add_part_unshown(kind, &content);
            } else {
                page.add_unshown(kind, 1);
            }
            mark_still_parts(package, node, rels, kind);
        } else {
            page.add_unshown(UnshownKind::Picture, 1);
        }
        return;
    } else {
        match placeholders.frame(node) {
            Some(frame) => (placement.frame(frame), false),
            None => (default_frame(page, Kind::of(node)), true),
        }
    };
    if !frame.draws() {
        let picture_parts = node
            .find("a:blip")
            .map_or_else(Vec::new, |blip| blip_parts(blip, rels));
        if let Some(kind) = kind {
            mark_still_parts(package, node, rels, kind);
            for part in fallback_still.iter().cloned().chain(picture_parts) {
                package.mark_placed(&part);
            }
            if let Some(content) = still_content_part(node, rels, kind) {
                page.add_part_unshown(kind, &content);
            } else {
                page.add_unshown(kind, 1);
            }
        } else {
            for part in picture_parts {
                package.mark_placed(&part);
            }
            page.add_unshown(UnshownKind::Picture, 1);
        }
        return;
    }
    let drawn = page.items.len();
    let part = node
        .find("a:blip")
        .and_then(|blip| blip.attribute("r:embed"))
        .and_then(|id| rels.get(id));
    let stated = Stated {
        content: declared,
        media: match part {
            Some(part) => Media::Part(part),
            None if node.find("a:blip").is_some() => Media::Unresolved,
            None => Media::None,
        },
        object: None,
    };
    match stated.holds(package, PPT_BASE, rels) {
        // A video or an audio link is not played, so the page names it; the still picture the same
        // frame carries is a part of its own, drawn as the picture it is.
        Holds::Link => page.add_unshown(UnshownKind::Link, 1),
        Holds::Unshown(kind) => {
            page.add_unshown(kind, 1);
            return;
        }
        Holds::Picture | Holds::Model | Holds::Ink | Holds::MediaFrame => {}
        // A picture states no embedded object of its own — that frame is the graphic frame's, decided
        // before this is called — so every other answer is a part the document's report counts.
        _ => return,
    }
    let mut issues = Vec::new();
    let painted = paint::picture_shape(properties, frame, &context);
    let fill = node
        .child("p:blipFill")
        .map(|blip_fill| paint::picture_fill_data(blip_fill, &context, &mut issues));
    let alt = node
        .child("p:nvPicPr")
        .and_then(|nv| nv.child("p:cNvPr"))
        .and_then(|pr| pr.attribute("descr"));
    if let Some(kind) = kind {
        let still = still_candidates(
            node,
            rels,
            kind,
            fallback_still,
            fill.as_ref().and_then(|fill| fill.part.as_deref()),
            fill.as_ref().and_then(|fill| fill.svg_part.as_deref()),
        )
        .into_iter()
        .find(|part| package.picture(part).is_some());
        if let Some(part) = still.as_deref() {
            let data = match fill {
                Some(mut data) => {
                    data.part = Some(part.to_string());
                    data
                }
                None => paint::PictureFill {
                    part: Some(part.to_string()),
                    ..Default::default()
                },
            };
            place_picture(package, page, &data, alt, painted, issues, placement, frame);
        }
        if let Some(content) = still_content_part(node, rels, kind) {
            page.add_part_unshown(kind, &content);
        } else {
            page.add_unshown(kind, 1);
        }
        mark_still_parts(package, node, rels, kind);
        if defaulted && page.items.len() > drawn {
            page.default_placeholder();
        }
        return;
    }
    let Some(fill) = fill else {
        page.add_unshown(UnshownKind::Picture, 1);
        return;
    };
    place_picture(package, page, &fill, alt, painted, issues, placement, frame);
    if defaulted && page.items.len() > drawn {
        page.default_placeholder();
    }
}

/// Place one picture fill on `page` as a shape in `frame`, applying `placement` to its paint.
#[expect(
    clippy::too_many_arguments,
    reason = "one picture fill: the package it decodes from, the page, the fill, its description, \
              the shape it paints, its issues, where it stands and the frame it occupies"
)]
fn place_picture(
    package: &Package<'_>,
    page: &mut Page,
    fill: &paint::PictureFill,
    alt: Option<&str>,
    painted: paint::Painted,
    issues: Vec<Issue>,
    placement: Placement,
    frame: Frame,
) {
    let mut all_issues = painted.issues;
    all_issues.extend(issues);
    let (item, ..) = super::picture::place(
        page,
        package,
        fill,
        alt,
        painted.paint,
        all_issues,
        |mut paint| {
            apply_placement(&mut paint, placement);
            paint::to_item(&paint, frame)
        },
    );
    if let Some(item) = item {
        page.push(item);
    }
}

/// The parts a blip names: its raster part and its SVG part.
fn blip_parts(blip: &Node, rels: &BTreeMap<String, String>) -> Vec<String> {
    let mut parts = Vec::new();
    if let Some(part) = blip.attribute("r:embed").and_then(|id| rels.get(id)) {
        parts.push(part.clone());
    }
    if let Some(svg) = paint::svg_part_of(blip, rels) {
        parts.push(svg);
    }
    parts
}

/// The parts a model's own poster names: `am3d:model3d/am3d:raster/am3d:blip`.
fn model_poster_parts(node: &Node, rels: &BTreeMap<String, String>) -> Vec<String> {
    let model = if node.name == super::frame::MODEL_ELEMENT {
        Some(node)
    } else {
        node.find(super::frame::MODEL_ELEMENT)
    };
    model
        .and_then(|model| model.child("am3d:raster"))
        .and_then(|raster| raster.child("am3d:blip"))
        .map_or_else(Vec::new, |blip| blip_parts(blip, rels))
}

/// The parts an ink drawing's own picture names.
fn ink_still_parts(node: &Node, rels: &BTreeMap<String, String>) -> Vec<String> {
    node.find("a:blip")
        .or_else(|| node.find("aink:blip"))
        .map_or_else(Vec::new, |blip| blip_parts(blip, rels))
}

/// The parts a media frame's `p:pic` blip names.
fn frame_picture_parts(node: &Node, rels: &BTreeMap<String, String>) -> Vec<String> {
    node.find("p:pic")
        .and_then(|pic| pic.find("a:blip"))
        .or_else(|| node.find("a:blip"))
        .map_or_else(Vec::new, |blip| blip_parts(blip, rels))
}

/// The part a model's `am3d:model3d@r:embed` names.
fn model_part(node: &Node, rels: &BTreeMap<String, String>) -> Option<String> {
    let model = if node.name == super::frame::MODEL_ELEMENT {
        Some(node)
    } else {
        node.find(super::frame::MODEL_ELEMENT)
    };
    model
        .and_then(|model| model.attribute("r:embed"))
        .and_then(|id| rels.get(id))
        .cloned()
}

/// The part a media frame's `p14:media@r:embed` names.
fn media_part(node: &Node, rels: &BTreeMap<String, String>) -> Option<String> {
    let media = if node.name == "p14:media" {
        Some(node)
    } else {
        node.find("p14:media")
    };
    media
        .and_then(|media| media.attribute("r:embed"))
        .and_then(|id| rels.get(id))
        .cloned()
}

/// The content part a model, an ink drawing or a media frame names.
fn still_content_part(
    node: &Node,
    rels: &BTreeMap<String, String>,
    kind: UnshownKind,
) -> Option<String> {
    match kind {
        UnshownKind::Model => model_part(node, rels),
        UnshownKind::Ink => graphic::ink_part(node, rels),
        UnshownKind::MediaFrame => media_part(node, rels),
        _ => None,
    }
}

/// Mark the part a model, an ink drawing or a media frame names as placed, so the document census
/// does not name it a second time.
fn mark_still_parts(
    package: &Package<'_>,
    node: &Node,
    rels: &BTreeMap<String, String>,
    kind: UnshownKind,
) {
    if let Some(part) = still_content_part(node, rels, kind) {
        package.mark_placed(&part);
    }
}

/// The frame an `a:xfrm` states, placed where the shape stands.
fn placed_frame(placement: Placement, xfrm: Option<&Node>) -> Option<Frame> {
    xfrm.and_then(|xfrm| super::shape::shape_frame(xfrm).ok().flatten())
        .map(|frame| placement.frame(frame))
}

/// The frame a shape or picture uses while resolving an alternate inside its properties: its own
/// transform when it states one, else its placeholder's or default frame.
fn provisional_frame(
    node: &Node,
    properties: Option<&Node>,
    page: &Page,
    placement: Placement,
    placeholders: &Placeholders,
) -> Frame {
    placed_frame(
        placement,
        properties.and_then(|properties| properties.child("a:xfrm")),
    )
    .or_else(|| {
        placeholder(node).and_then(|_| placeholders.frame(node).map(|frame| placement.frame(frame)))
    })
    .unwrap_or_else(|| default_frame(page, Kind::of(node)))
}

/// Whether a resolved picture fill names a part this renderer can draw.
fn picture_fill_drawable(package: &Package<'_>, picture: &paint::PictureFill) -> bool {
    let drawable = |part: Option<&str>| part.is_some_and(|part| package.picture_drawable(part));
    drawable(picture.part.as_deref()) || drawable(picture.svg_part.as_deref())
}

/// Replace every `mc:AlternateContent` child with the children of the branch `branch_draws` accepts,
/// resolving each branch once before it is tested.
fn resolve_alternates<F: Fn(&Node) -> bool>(
    node: &Node,
    package: &Package<'_>,
    branch_draws: &F,
) -> Node {
    if !node.holds("mc:AlternateContent") {
        return node.clone();
    }
    let mut children = Vec::new();
    for child in &node.children {
        if child.name == "mc:AlternateContent" {
            if let Some(resolved) = chosen_branch(child, package, branch_draws) {
                children.extend(resolved.children);
            }
        } else {
            children.push(resolve_alternates(child, package, branch_draws));
        }
    }
    node.with_children(children)
}

/// The resolved branch of one `mc:AlternateContent`: the first choice `branch_draws` accepts, else
/// the fallback, else the last choice.
fn chosen_branch<F: Fn(&Node) -> bool>(
    node: &Node,
    package: &Package<'_>,
    branch_draws: &F,
) -> Option<Node> {
    let mut last = None;
    for choice in node.children_named("mc:Choice") {
        let mark = package.refused_mark();
        let resolved = resolve_alternates(choice, package, branch_draws);
        if branch_draws(&resolved) {
            return Some(resolved);
        }
        package.refused_restore(mark);
        last = Some(resolved);
    }
    if let Some(fallback) = node.child("mc:Fallback") {
        return Some(resolve_alternates(fallback, package, branch_draws));
    }
    last
}

/// Whether a node names a drawable raster or SVG blip part.
fn blip_draws(node: &Node, package: &Package<'_>, rels: &BTreeMap<String, String>) -> bool {
    node.find("a:blip").is_some_and(|blip| {
        blip_parts(blip, rels)
            .iter()
            .any(|part| package.picture_drawable(part))
    }) || paint::svg_part_of(node, rels).is_some_and(|part| package.picture_drawable(&part))
}

/// Resolve nested alternates inside a `p:blipFill`, when it holds any.
fn resolve_blip_fill(
    node: &Node,
    package: &Package<'_>,
    rels: &BTreeMap<String, String>,
) -> Option<Node> {
    if !node.holds("mc:AlternateContent") {
        return None;
    }
    let draws = |branch: &Node| blip_draws(branch, package, rels);
    Some(resolve_alternates(node, package, &draws))
}

/// Whether a `p:spPr` branch draws a fill, picture, transform or geometry.
fn sp_pr_draws(
    properties: &Node,
    package: &Package<'_>,
    context: &paint::Context<'_>,
    frame: Frame,
) -> bool {
    let painted = paint::read(Some(properties), None, frame, context);
    if painted.paint.draws_path() {
        return true;
    }
    if painted
        .picture
        .as_ref()
        .is_some_and(|picture| picture_fill_drawable(package, picture))
    {
        return true;
    }
    if let Some(rels) = context.rels
        && blip_draws(properties, package, rels)
    {
        return true;
    }
    properties
        .child("a:xfrm")
        .and_then(|xfrm| super::shape::shape_frame(xfrm).ok().flatten())
        .is_some_and(Frame::draws)
        || properties.child("a:prstGeom").is_some()
        || properties.child("a:custGeom").is_some()
}

/// Resolve nested alternates inside a `p:spPr`, when it holds any.
fn resolve_sp_pr(
    node: &Node,
    package: &Package<'_>,
    context: &paint::Context<'_>,
    frame: Frame,
) -> Option<Node> {
    if !node.holds("mc:AlternateContent") {
        return None;
    }
    let draws = |branch: &Node| sp_pr_draws(branch, package, context, frame);
    Some(resolve_alternates(node, package, &draws))
}

/// Whether a `p:style` branch draws a fill, outline, effect or font reference.
fn style_draws(
    style: &Node,
    package: &Package<'_>,
    context: &paint::Context<'_>,
    frame: Frame,
) -> bool {
    let painted = paint::read(None, Some(style), frame, context);
    if painted.paint.draws_path() {
        return true;
    }
    if painted
        .picture
        .as_ref()
        .is_some_and(|picture| picture_fill_drawable(package, picture))
    {
        return true;
    }
    ["a:fillRef", "a:lnRef", "a:effectRef", "a:fontRef"]
        .iter()
        .any(|name| {
            style.child(name).is_some_and(|reference| {
                reference
                    .attribute("idx")
                    .is_some_and(|value| value.trim() != "0")
            })
        })
}

/// Resolve nested alternates inside a `p:style`, when it holds any.
fn resolve_style(
    node: &Node,
    package: &Package<'_>,
    context: &paint::Context<'_>,
    frame: Frame,
) -> Option<Node> {
    if !node.holds("mc:AlternateContent") {
        return None;
    }
    let draws = |branch: &Node| style_draws(branch, package, context, frame);
    Some(resolve_alternates(node, package, &draws))
}

/// Whether a `p:grpSpPr` branch draws a fill or transform.
fn grp_sp_pr_draws(properties: &Node, package: &Package<'_>, context: &paint::Context<'_>) -> bool {
    if let Some(element) = super::shape::fill_child(properties) {
        let mut issues = Vec::new();
        let read = paint::fill_element(element, context, &mut issues);
        if !matches!(read.fill, Fill::None) {
            return true;
        }
        if read
            .picture
            .as_ref()
            .is_some_and(|picture| picture_fill_drawable(package, picture))
        {
            return true;
        }
    }
    if let Some(rels) = context.rels
        && blip_draws(properties, package, rels)
    {
        return true;
    }
    properties
        .child("a:xfrm")
        .and_then(|xfrm| super::shape::shape_frame(xfrm).ok().flatten())
        .is_some()
}

/// Resolve nested alternates inside a `p:grpSpPr`, when it holds any.
fn resolve_grp_sp_pr(
    node: &Node,
    package: &Package<'_>,
    context: &paint::Context<'_>,
) -> Option<Node> {
    if !node.holds("mc:AlternateContent") {
        return None;
    }
    let draws = |branch: &Node| grp_sp_pr_draws(branch, package, context);
    Some(resolve_alternates(node, package, &draws))
}

/// A `p:pic`'s frame with its nested alternates resolved, when it states one.
fn resolved_picture_frame(
    pic: &Node,
    package: &Package<'_>,
    rels: &BTreeMap<String, String>,
    context: &paint::Context<'_>,
    page: &Page,
    placement: Placement,
    placeholders: &Placeholders,
) -> Option<Frame> {
    let raw = pic.child("p:spPr");
    let provisional = provisional_frame(pic, raw, page, placement, placeholders);
    let resolved = resolve_picture(pic, package, rels, context, provisional);
    let pic = resolved.as_ref().unwrap_or(pic);
    let own = placed_frame(
        placement,
        pic.child("p:spPr")
            .and_then(|properties| properties.child("a:xfrm")),
    );
    if let Some(frame) = own {
        return Some(frame);
    }
    placeholder(pic)?;
    Some(match placeholders.frame(pic) {
        Some(frame) => placement.frame(frame),
        None => default_frame(page, Kind::of(pic)),
    })
}

/// Resolve nested alternates inside a `p:pic`'s `p:spPr` and `p:blipFill`, when either holds any.
fn resolve_picture(
    pic: &Node,
    package: &Package<'_>,
    rels: &BTreeMap<String, String>,
    context: &paint::Context<'_>,
    provisional: Frame,
) -> Option<Node> {
    let properties = pic
        .child("p:spPr")
        .and_then(|properties| resolve_sp_pr(properties, package, context, provisional));
    let blip_fill = pic
        .child("p:blipFill")
        .and_then(|fill| resolve_blip_fill(fill, package, rels));
    if properties.is_none() && blip_fill.is_none() {
        return None;
    }
    Some(
        pic.with_children(
            pic.children
                .iter()
                .map(|child| match child.name.as_str() {
                    "p:spPr" => properties.clone().unwrap_or_else(|| child.clone()),
                    "p:blipFill" => blip_fill.clone().unwrap_or_else(|| child.clone()),
                    _ => child.clone(),
                })
                .collect(),
        ),
    )
}

/// Draw an embedded object's preview picture, at the picture's own frame when it states one and at
/// the graphic frame's otherwise.
fn place_held_preview(
    package: &Package<'_>,
    page: &mut Page,
    held: &Node,
    placement: Placement,
    frame: Frame,
    preview: &str,
    context: &paint::Context<'_>,
) {
    let frame = held_preview_frame(held, placement, frame);
    if !frame.draws() {
        return;
    }
    let mut issues = Vec::new();
    let painted = paint::picture_shape(held.child("p:spPr"), frame, context);
    let mut fill = held
        .child("p:blipFill")
        .map_or_else(paint::PictureFill::default, |blip_fill| {
            paint::picture_fill_data(blip_fill, context, &mut issues)
        });
    let own_preview =
        fill.part.as_deref() == Some(preview) || fill.svg_part.as_deref() == Some(preview);
    fill.part = Some(preview.to_string());
    if !own_preview {
        fill.svg_part = None;
    }
    let alt = held
        .child("p:nvPicPr")
        .and_then(|nv| nv.child("p:cNvPr"))
        .and_then(|pr| pr.attribute("descr"));
    place_picture(package, page, &fill, alt, painted, issues, placement, frame);
}

/// Draw a model, ink or media frame's still picture at `frame`, name the kind once and mark the
/// part it names as placed.
#[expect(
    clippy::too_many_arguments,
    reason = "one still: the package, the page, the node, the frame, the still it draws, its kind, \
              its relationships, where it stands and the slide's context"
)]
fn still_frame(
    package: &Package<'_>,
    page: &mut Page,
    node: &Node,
    frame: Frame,
    part: Option<&str>,
    kind: UnshownKind,
    rels: &BTreeMap<String, String>,
    placement: Placement,
    context: &paint::Context<'_>,
) {
    if let Some(part) = part {
        package.mark_placed(part);
    }
    if frame.draws() {
        draw_still(package, page, node, frame, part, placement, context);
    }
    if let Some(content) = still_content_part(node, rels, kind) {
        page.add_part_unshown(kind, &content);
    } else {
        page.add_unshown(kind, 1);
    }
    mark_still_parts(package, node, rels, kind);
}

/// Draw a still picture part at `frame` through the picture machinery.
fn draw_still(
    package: &Package<'_>,
    page: &mut Page,
    node: &Node,
    frame: Frame,
    part: Option<&str>,
    placement: Placement,
    context: &paint::Context<'_>,
) {
    let Some(part) = part else {
        return;
    };
    if package.picture(part).is_none() {
        return;
    }
    let pic = node.find("p:pic");
    let properties = pic.and_then(|pic| pic.child("p:spPr"));
    let mut issues = Vec::new();
    let mut fill = pic
        .and_then(|pic| pic.child("p:blipFill"))
        .map_or_else(paint::PictureFill::default, |blip_fill| {
            paint::picture_fill_data(blip_fill, context, &mut issues)
        });
    fill.part = Some(part.to_string());
    let painted = paint::picture_shape(properties, frame, context);
    let alt = node.find("p:cNvPr").and_then(|pr| pr.attribute("descr"));
    place_picture(package, page, &fill, alt, painted, issues, placement, frame);
}

// ── graphic frames: a table, and what this arm does not draw ───────────────────────────────────

/// A `p:graphicFrame`: a table is drawn, a picture it holds is drawn as the picture it is, and any
/// other frame holds what [`Stated`] says — a chart, a diagram or an object the document's report
/// counts from its part, or a frame the page names with the kind [`Stated::holds`] answers.
#[expect(
    clippy::too_many_arguments,
    clippy::too_many_lines,
    reason = "one frame: the package it is read from, the page, the frame, its relationships, where \
              it stands, the placeholders it inherits, the faces it draws with, what the slide \
              is drawn with, the group fill and picture it inherits and the still its \
              alternate-content branch prefers"
)]
fn graphic_frame(
    package: &Package<'_>,
    page: &mut Page,
    node: &Node,
    rels: &BTreeMap<String, String>,
    placement: Placement,
    placeholders: &Placeholders,
    faces: &Faces,
    deck: &Deck<'_>,
    group_fill: Option<&Fill>,
    group_picture: Option<&paint::PictureFill>,
    fallback_still: &[String],
) {
    let data = node.find("a:graphicData");
    if let Some(table) = data.and_then(|data| data.child("a:tbl")) {
        let xfrm = node.child("p:xfrm");
        let own = xfrm
            .and_then(|xfrm| super::shape::shape_frame(xfrm).ok().flatten())
            .map(|frame| placement.frame(frame));
        let (frame, defaulted) = if let Some(frame) = own {
            (frame, false)
        } else if placeholder(node).is_none() {
            page.add_unshown(UnshownKind::ShapeProperty, 1);
            return;
        } else {
            match placeholders.frame(node) {
                Some(frame) => (placement.frame(frame), false),
                None => (default_frame(page, Kind::of(node)), true),
            }
        };
        let drawn = page.items.len();
        let mut issues = Vec::new();
        let orientation = placement
            .orientation()
            .then(Orientation::checked(xfrm, &mut issues));
        if !orientation.is_identity() && !issues.contains(&super::shape::Issue::Property) {
            issues.push(super::shape::Issue::Property);
        }
        super::shape::note_issues(page, issues);
        draw_table(
            package,
            page,
            frame,
            table,
            rels,
            placement.vertical_scale(),
            faces,
            deck,
        );
        if defaulted && page.items.len() > drawn {
            page.default_placeholder();
        }
        return;
    }
    let xfrm = node.child("p:xfrm");
    let own = placed_frame(placement, xfrm);
    let (frame, defaulted) = if let Some(frame) = own {
        (frame, false)
    } else if placeholder(node).is_none() {
        page.add_unshown(UnshownKind::MissingPart, 1);
        return;
    } else {
        match placeholders.frame(node) {
            Some(frame) => (placement.frame(frame), false),
            None => (default_frame(page, Kind::of(node)), true),
        }
    };
    let drawn = page.items.len();
    let stated = Stated {
        content: super::frame::content_of(node),
        media: Media::None,
        object: node
            .find("p:oleObj")
            .and_then(|object| object.attribute("r:id"))
            .map(|id| rels.get(id).map_or(id, String::as_str)),
    };
    let holds = stated.holds(package, PPT_BASE, rels);
    let map = deck.colours.map();
    let context = paint::Context {
        theme: deck.formats,
        map: &map,
        rels: Some(rels),
        group_fill,
        group_picture,
    };
    let still = |page: &mut Page, part: Option<&str>, kind: UnshownKind| {
        still_frame(
            package, page, node, frame, part, kind, rels, placement, &context,
        );
    };
    let held_picture = |page: &mut Page, held: &Node| {
        picture(
            package,
            page,
            held,
            rels,
            placement,
            placeholders,
            deck,
            group_fill,
            group_picture,
            &[],
        );
    };
    match holds {
        Holds::Chart => {
            let part = match &stated.content {
                FrameContent::Chart(id) => graphic::resolved(rels, *id),
                _ => None,
            };
            super::chart::draw(package, page, faces, frame, part, &context);
        }
        Holds::Diagram => {
            let part = match &stated.content {
                FrameContent::Diagram(id) => graphic::resolved(rels, *id),
                _ => None,
            };
            super::diagram::draw(package, page, faces, frame, part, &context);
        }
        Holds::Object => {
            let object = node
                .find("p:oleObj")
                .and_then(|object| object.attribute("r:id"))
                .and_then(|id| rels.get(id))
                .map(String::as_str);
            let resolved = resolved_object_held(node, package, rels, &context, frame, placement);
            let (held, preview_frame) = match resolved {
                Some((held, preview_frame)) => (Some(held), Some(preview_frame)),
                None => (None, None),
            };
            let preview_parts = held
                .as_ref()
                .map_or_else(Vec::new, |held| object_preview_parts(held, rels));
            let preview = held
                .as_ref()
                .and_then(|held| object_preview(held, package, rels, fallback_still));
            let kind = super::frame::object_kind(node);
            if let Some(held) = held.as_ref()
                && let Some(preview) = preview.as_deref()
                && preview_frame.is_some_and(Frame::draws)
            {
                if let Some(object) = object {
                    package.mark_placed(object);
                }
                let own_preview = preview_parts.iter().any(|part| part == preview);
                for part in &preview_parts {
                    package.mark_placed(part);
                }
                if !own_preview {
                    for part in fallback_still {
                        package.mark_placed(part);
                    }
                }
                place_held_preview(package, page, held, placement, frame, preview, &context);
            } else {
                graphic::name_object(
                    page,
                    object,
                    kind.as_deref(),
                    preview.is_none() && (!preview_parts.is_empty() || !fallback_still.is_empty()),
                );
                if let Some(object) = object {
                    package.mark_placed(object);
                }
                for part in preview_parts.iter().chain(fallback_still) {
                    package.mark_placed(part);
                }
            }
            return;
        }
        Holds::Model => {
            let part = still_candidates(node, rels, UnshownKind::Model, fallback_still, None, None)
                .into_iter()
                .find(|part| package.picture(part).is_some());
            still(page, part.as_deref(), UnshownKind::Model);
        }
        Holds::Ink => {
            let part = still_candidates(node, rels, UnshownKind::Ink, fallback_still, None, None)
                .into_iter()
                .find(|part| package.picture(part).is_some());
            still(page, part.as_deref(), UnshownKind::Ink);
        }
        Holds::MediaFrame => {
            let part = still_candidates(
                node,
                rels,
                UnshownKind::MediaFrame,
                fallback_still,
                None,
                None,
            )
            .into_iter()
            .find(|part| package.picture(part).is_some());
            still(page, part.as_deref(), UnshownKind::MediaFrame);
        }
        // A frame holding a picture is a picture, drawn or named as one.
        Holds::Picture | Holds::Link | Holds::Counted => {
            if let Some(held) = data.and_then(|data| data.find("p:pic")) {
                held_picture(page, held);
                return;
            }
        }
        Holds::Unshown(kind) => {
            if let Some(held) = data.and_then(|data| data.find("p:pic")) {
                held_picture(page, held);
                return;
            }
            page.add_unshown(kind, 1);
            return;
        }
    }
    if defaulted && page.items.len() > drawn {
        page.default_placeholder();
    }
}

/// The default width of a table line that states none, in points: DrawingML's own.
const DEFAULT_TABLE_LINE_PT: f64 = 0.75;

/// The four sides and diagonals of a cell's box as the table resolved them.
#[derive(Clone, Default)]
struct Edges {
    left: Edge,
    right: Edge,
    top: Edge,
    bottom: Edge,
    tl2br: Edge,
    tr2bl: Edge,
}

/// A rectangle of the table grid, as half-open row and column ranges.
#[derive(Clone, Copy)]
struct GridBounds {
    top: usize,
    bottom: usize,
    left: usize,
    right: usize,
}

/// The cell's physical borders after its table style regions resolve.
#[derive(Clone, Default)]
struct StyleBorders {
    left: Option<Edge>,
    right: Option<Edge>,
    top: Option<Edge>,
    bottom: Option<Edge>,
    tl2br: Option<Edge>,
    tr2bl: Option<Edge>,
}

/// A table fill as the table resolved it, before a picture fill's part is looked up.
#[derive(Clone)]
enum TableFill {
    None,
    Drawn(Fill),
    Picture(Box<paint::PictureFill>),
    Undrawn(&'static str),
}

/// What a table style resolves to for one cell.
#[derive(Clone, Default)]
struct ResolvedStyle {
    fill: Option<TableFill>,
    borders: StyleBorders,
    bold: Option<bool>,
    italic: Option<bool>,
    colour: Option<Colour>,
}

/// Which look flags a table's `a:tblPr` states.
#[derive(Clone, Copy, Default)]
#[expect(
    clippy::struct_excessive_bools,
    reason = "each look flag is an independent DrawingML table property"
)]
struct Look {
    first_row: bool,
    last_row: bool,
    first_col: bool,
    last_col: bool,
    band_row: bool,
    band_col: bool,
}

impl Look {
    /// The look flags `properties` states; an absent flag is false.
    fn read(properties: Option<&Node>) -> Self {
        let flag = |name: &str| {
            properties
                .and_then(|properties| properties.attribute(name))
                .and_then(|value| on(Some(value)))
                .unwrap_or(false)
        };
        Self {
            first_row: flag("firstRow"),
            last_row: flag("lastRow"),
            first_col: flag("firstCol"),
            last_col: flag("lastCol"),
            band_row: flag("bandRow"),
            band_col: flag("bandCol"),
        }
    }
}

/// One cell's place in the table grid before its style and text are read.
struct CellSeed<'a> {
    node: &'a Node,
    row: usize,
    col: usize,
    row_span: usize,
    col_span: usize,
}

/// One cell once its grid box, style, text, fill and borders are resolved.
struct CellBox {
    row: usize,
    col: usize,
    row_span: usize,
    col_span: usize,
    body: Body,
    margins: Margins,
    fill: TableFill,
    edges: Edges,
}

/// The margins a cell states around its text, in points.
#[derive(Clone, Copy)]
struct Margins {
    left: f64,
    top: f64,
    right: f64,
    bottom: f64,
}

/// A table's grid, rows, cells, style, text, fills and borders.
#[expect(
    clippy::too_many_arguments,
    clippy::too_many_lines,
    reason = "one table: its page, frame, parts, relationships, scale, faces and deck"
)]
fn draw_table(
    package: &Package<'_>,
    page: &mut Page,
    frame: Frame,
    table: &Node,
    rels: &BTreeMap<String, String>,
    scale: f64,
    faces: &Faces,
    deck: &Deck<'_>,
) {
    let rows: Vec<&Node> = table.children_named("a:tr").collect();
    if rows.is_empty() {
        return;
    }
    let columns_max = vocabulary().engine.pptx_table_columns_max;
    let mut columns: Vec<f64> = table.child("a:tblGrid").map_or_default(|grid| {
        grid.children_named("a:gridCol")
            .filter_map(|column| length(column, "w"))
            .take(columns_max)
            .collect()
    });
    if columns.is_empty() {
        // A table that states no grid gives its cells equal shares of the frame it stands in.
        let count = rows
            .first()
            .map_or(0, |row| row.children_named("a:tc").count())
            .min(columns_max);
        if count == 0 {
            return;
        }
        #[expect(
            clippy::cast_precision_loss,
            reason = "a table's column count is far below 2^53"
        )]
        let each = frame.width / count as f64;
        columns = vec![each; count];
    }
    let columns: Vec<f64> = columns
        .into_iter()
        .map(|width| scaled(width, scale))
        .collect();
    let (seeds, occupancy, overlap) = build_grid(&rows, columns.len());
    if seeds.is_empty() {
        return;
    }
    if overlap {
        page.note(
            vocabulary()
                .marks
                .format("render_table_merged_overlap", &[]),
        );
    }

    let mut issues = Vec::new();
    let map = paint::default_map();
    let context = paint::Context::with_rels(deck.formats, &map, rels);
    let styles = package.tree(PPTX_TABLE_STYLES_PART);
    let properties = table.child("a:tblPr");
    let look = Look::read(properties);
    let list = styles.as_ref().map(|root| {
        if root.name == "a:tblStyleLst" {
            root
        } else {
            root.child("a:tblStyleLst").unwrap_or(root)
        }
    });
    let explicit = properties
        .and_then(|properties| properties.child("a:tableStyleId"))
        .and_then(|id| {
            id.attribute("val")
                .or_else(|| (!id.text.trim().is_empty()).then_some(id.text.as_str()))
        })
        .map(str::trim)
        .filter(|id| !id.is_empty());
    let default = list
        .and_then(|list| list.attribute("def"))
        .map(str::trim)
        .filter(|id| !id.is_empty());
    let requested = explicit.or(default);
    let mut style: Option<&Node> = None;
    if let Some(id) = requested {
        if let Some(list) = list {
            style = list.children_named("a:tblStyle").find(|candidate| {
                candidate
                    .attribute("styleId")
                    .is_some_and(|value| value.eq_ignore_ascii_case(id))
                    || candidate
                        .attribute("styleName")
                        .is_some_and(|value| value == id)
            });
        }
        if style.is_none() {
            let named = crate::support::sentence_value(id.to_string());
            page.note(
                vocabulary()
                    .marks
                    .format("render_table_style_missing", &[("style", &named)]),
            );
        }
    }

    let mut cells: Vec<CellBox> = Vec::with_capacity(seeds.len());
    for seed in &seeds {
        let resolved = style.map_or_else(ResolvedStyle::default, |style| {
            resolve_table_style(
                style,
                seed.row,
                seed.col,
                seed.row_span,
                seed.col_span,
                rows.len(),
                columns.len(),
                look,
                &context,
                &mut issues,
            )
        });
        let fill = cell_fill_node(seed.node)
            .map(|node| read_table_fill(node, &context, &mut issues))
            .or_else(|| resolved.fill.clone())
            .unwrap_or(TableFill::None);
        let edges = resolve_edges(seed.node, &resolved, &context, &mut issues);
        let margins = margins(seed.node);
        let body = cell_body(seed.node, deck, &resolved);
        cells.push(CellBox {
            row: seed.row,
            col: seed.col,
            row_span: seed.row_span,
            col_span: seed.col_span,
            body,
            margins,
            fill,
            edges,
        });
    }

    let mut heights: Vec<f64> = rows
        .iter()
        .map(|row| scaled(length(row, "h").unwrap_or(0.0), scale))
        .collect();
    for cell in &cells {
        let across = (columns[cell.col..cell.col + cell.col_span]
            .iter()
            .sum::<f64>()
            - scaled(cell.margins.left + cell.margins.right, scale))
        .max(page::FIT);
        let tallest = body_height(&*page, &cell.body, across, scale, faces, deck.theme)
            + scaled(cell.margins.top + cell.margins.bottom, scale);
        let start_row = cell.row;
        let end_row = cell.row + cell.row_span - 1;
        let total: f64 = heights[start_row..=end_row].iter().sum();
        let needed = tallest.max(total);
        if needed > total {
            heights[end_row] += needed - total;
        }
    }

    let mut x_positions = vec![frame.x; columns.len() + 1];
    for (index, width) in columns.iter().enumerate() {
        x_positions[index + 1] = x_positions[index] + width;
    }
    let mut y_positions = vec![frame.y; heights.len() + 1];
    for (index, height) in heights.iter().enumerate() {
        y_positions[index + 1] = y_positions[index] + height;
    }
    let frames: Vec<Frame> = cells
        .iter()
        .map(|cell| Frame {
            x: x_positions[cell.col],
            y: y_positions[cell.row],
            width: x_positions[cell.col + cell.col_span] - x_positions[cell.col],
            height: y_positions[cell.row + cell.row_span] - y_positions[cell.row],
        })
        .collect();

    for (cell, box_frame) in cells.iter().zip(&frames) {
        draw_table_fill(page, package, *box_frame, &cell.fill, &mut issues);
    }
    for (cell, box_frame) in cells.iter().zip(&frames) {
        draw_body(page, *box_frame, &cell.body, scale, true, faces, deck.theme);
    }
    let mut segments = Vec::new();
    for (cell, box_frame) in cells.iter().zip(&frames) {
        let box_frame = *box_frame;
        for row in cell.row..cell.row + cell.row_span {
            let top = y_positions[row];
            let bottom = y_positions[row + 1];
            if cell.col == 0 || occupancy[row][cell.col - 1].is_none() {
                segments.push(shared_table::Segment {
                    edge: cell.edges.left.scaled(scale),
                    from: (box_frame.x, top),
                    to: (box_frame.x, bottom),
                });
            }
            let mut right = cell.edges.right.clone();
            let boundary = cell.col + cell.col_span;
            if let Some(index) = occupancy[row].get(boundary).copied().flatten() {
                right = Edge::heavier(&right, &cells[index].edges.left);
            }
            segments.push(shared_table::Segment {
                edge: right.scaled(scale),
                from: (box_frame.x + box_frame.width, top),
                to: (box_frame.x + box_frame.width, bottom),
            });
        }
        for col in cell.col..cell.col + cell.col_span {
            let left = x_positions[col];
            let right = x_positions[col + 1];
            if cell.row == 0 || occupancy[cell.row - 1][col].is_none() {
                segments.push(shared_table::Segment {
                    edge: cell.edges.top.scaled(scale),
                    from: (left, box_frame.y),
                    to: (right, box_frame.y),
                });
            }
            let mut bottom = cell.edges.bottom.clone();
            let boundary = cell.row + cell.row_span;
            if let Some(index) = occupancy
                .get(boundary)
                .and_then(|slots| slots.get(col))
                .copied()
                .flatten()
            {
                bottom = Edge::heavier(&bottom, &cells[index].edges.top);
            }
            segments.push(shared_table::Segment {
                edge: bottom.scaled(scale),
                from: (left, box_frame.y + box_frame.height),
                to: (right, box_frame.y + box_frame.height),
            });
        }
    }
    for segment in shared_table::merge_segments(segments) {
        if segment.edge.is_none() {
            continue;
        }
        segment.edge.note_fallback(page);
        segment.edge.draw(page, segment.from, segment.to);
    }
    for (cell, box_frame) in cells.iter().zip(&frames) {
        for (edge, from_left) in [(&cell.edges.tl2br, true), (&cell.edges.tr2bl, false)] {
            let edge = edge.scaled(scale);
            if edge.is_none() {
                continue;
            }
            let (x0, x1) = if from_left {
                (box_frame.x, box_frame.x + box_frame.width)
            } else {
                (box_frame.x + box_frame.width, box_frame.x)
            };
            edge.note_fallback(page);
            edge.draw(
                page,
                (x0, box_frame.y),
                (x1, box_frame.y + box_frame.height),
            );
        }
    }
    super::shape::note_issues(page, issues);
}

/// A cell attribute's span, at least one.
fn attr_span(cell: &Node, name: &str) -> usize {
    cell.attribute(name)
        .and_then(|value| value.trim().parse::<usize>().ok())
        .filter(|span| *span > 0)
        .unwrap_or(1)
}

/// Whether a cell's XML boolean attribute is true.
fn attr_flag(cell: &Node, name: &str) -> bool {
    cell.attribute(name)
        .and_then(|value| on(Some(value)))
        .unwrap_or(false)
}

/// Build the grid's anchor cells and the occupancy each grid slot names, naming whether two
/// anchors claimed the same slot.
fn build_grid<'a>(
    rows: &[&'a Node],
    columns: usize,
) -> (Vec<CellSeed<'a>>, Vec<Vec<Option<usize>>>, bool) {
    let mut cells = Vec::new();
    let mut occupancy = vec![vec![None; columns]; rows.len()];
    let mut overlap = false;
    for (row_index, row) in rows.iter().enumerate() {
        let mut column = 0usize;
        for cell in row.children_named("a:tc") {
            if attr_flag(cell, "hMerge") {
                continue;
            }
            if column >= columns {
                break;
            }
            let grid_span = attr_span(cell, "gridSpan").min(columns - column);
            if attr_flag(cell, "vMerge") {
                column = column.saturating_add(grid_span);
                continue;
            }
            let col_span = grid_span;
            let row_span = attr_span(cell, "rowSpan").min(rows.len() - row_index);
            let collides = occupancy[row_index..row_index + row_span]
                .iter()
                .any(|slots| slots[column..column + col_span].iter().any(Option::is_some));
            let (row_span, col_span) = if collides {
                overlap = true;
                (1, 1)
            } else {
                (row_span, col_span)
            };
            let index = cells.len();
            cells.push(CellSeed {
                node: cell,
                row: row_index,
                col: column,
                row_span,
                col_span,
            });
            if !collides {
                for slots in &mut occupancy[row_index..row_index + row_span] {
                    for slot in &mut slots[column..column + col_span] {
                        *slot = Some(index);
                    }
                }
            } else if occupancy[row_index][column].is_none() {
                occupancy[row_index][column] = Some(index);
            }
            column = column.saturating_add(grid_span);
        }
    }
    (cells, occupancy, overlap)
}

/// The style region named `name`, whether the style states the region directly or inside an
/// `a:tblStylePr` wrapper.
fn region_node<'a>(style: &'a Node, name: &str) -> Option<&'a Node> {
    let element = format!("a:{name}");
    style.children.iter().find_map(|child| {
        if child.name == element {
            return Some(child);
        }
        if child.name == "a:tblStylePr" {
            if child
                .attribute("type")
                .is_some_and(|kind| kind == name || kind == element)
            {
                return Some(child);
            }
            if let Some(inner) = child.child(&element) {
                return Some(inner);
            }
        }
        None
    })
}

/// The band index `0` or `1` of `index` in a table of `total`, after `first` and before `last`.
fn band(index: usize, total: usize, first: bool, last: bool) -> Option<usize> {
    let start = usize::from(first);
    let end = total.saturating_sub(usize::from(last));
    (index >= start && index < end).then(|| (index - start) % 2)
}

/// Resolve the table style region applicable to one cell, applying regions from general to
/// specific.
#[expect(
    clippy::too_many_arguments,
    clippy::too_many_lines,
    reason = "one cell: its style, place, table size, flags, paint context and issues"
)]
fn resolve_table_style(
    style: &Node,
    row: usize,
    col: usize,
    row_span: usize,
    col_span: usize,
    rows: usize,
    columns: usize,
    look: Look,
    context: &paint::Context<'_>,
    issues: &mut Vec<Issue>,
) -> ResolvedStyle {
    let mut resolved = ResolvedStyle::default();
    let table = GridBounds {
        top: 0,
        bottom: rows,
        left: 0,
        right: columns,
    };
    let mut regions = vec![("wholeTbl", table)];
    if look.band_col
        && let Some(band) = band(col, columns, look.first_col, look.last_col)
    {
        regions.push((
            if band == 0 { "band1Vert" } else { "band2Vert" },
            GridBounds {
                top: 0,
                bottom: rows,
                left: col,
                right: col + 1,
            },
        ));
    }
    if look.band_row
        && let Some(band) = band(row, rows, look.first_row, look.last_row)
    {
        regions.push((
            if band == 0 { "band1Horz" } else { "band2Horz" },
            GridBounds {
                top: row,
                bottom: row + 1,
                left: 0,
                right: columns,
            },
        ));
    }
    if look.first_col && col == 0 {
        regions.push((
            "firstCol",
            GridBounds {
                top: 0,
                bottom: rows,
                left: 0,
                right: 1,
            },
        ));
    }
    if look.last_col && col + 1 == columns {
        regions.push((
            "lastCol",
            GridBounds {
                top: 0,
                bottom: rows,
                left: columns - 1,
                right: columns,
            },
        ));
    }
    if look.first_row && row == 0 {
        regions.push((
            "firstRow",
            GridBounds {
                top: 0,
                bottom: 1,
                left: 0,
                right: columns,
            },
        ));
    }
    if look.last_row && row + 1 == rows {
        regions.push((
            "lastRow",
            GridBounds {
                top: rows - 1,
                bottom: rows,
                left: 0,
                right: columns,
            },
        ));
    }
    if look.first_row && look.first_col && row == 0 && col == 0 {
        regions.push((
            "nwCell",
            GridBounds {
                top: row,
                bottom: row + 1,
                left: col,
                right: col + 1,
            },
        ));
    }
    if look.first_row && look.last_col && row == 0 && col + 1 == columns {
        regions.push((
            "neCell",
            GridBounds {
                top: row,
                bottom: row + 1,
                left: col,
                right: col + 1,
            },
        ));
    }
    if look.last_row && look.first_col && row + 1 == rows && col == 0 {
        regions.push((
            "swCell",
            GridBounds {
                top: row,
                bottom: row + 1,
                left: col,
                right: col + 1,
            },
        ));
    }
    if look.last_row && look.last_col && row + 1 == rows && col + 1 == columns {
        regions.push((
            "seCell",
            GridBounds {
                top: row,
                bottom: row + 1,
                left: col,
                right: col + 1,
            },
        ));
    }
    let cell = GridBounds {
        top: row,
        bottom: row + row_span,
        left: col,
        right: col + col_span,
    };
    for (name, extent) in regions {
        if let Some(region) = region_node(style, name) {
            merge_region(region, extent, table, cell, &mut resolved, context, issues);
        }
    }
    resolved
}

/// Merge one style region's text, fill and border properties into a cell's resolved style.
fn merge_region(
    region: &Node,
    extent: GridBounds,
    table: GridBounds,
    cell: GridBounds,
    resolved: &mut ResolvedStyle,
    context: &paint::Context<'_>,
    issues: &mut Vec<Issue>,
) {
    if let Some(text) = region.child("a:tcTxStyle") {
        if let Some(bold) = style_flag(text, "b", "a:b") {
            resolved.bold = Some(bold);
        }
        if let Some(italic) = style_flag(text, "i", "a:i") {
            resolved.italic = Some(italic);
        }
        if let Some(colour) = tx_colour(text, context) {
            resolved.colour = Some(colour);
        }
    }
    let Some(tc_style) = region.child("a:tcStyle") else {
        return;
    };
    if let Some(fill) = style_fill_node(tc_style) {
        resolved.fill = Some(read_table_fill(fill, context, issues));
    }
    if let Some(borders) = tc_style.child("a:tcBdr") {
        merge_region_borders(
            borders,
            extent,
            table,
            cell,
            &mut resolved.borders,
            context,
            issues,
        );
    }
}

/// Apply one style region's borders to a cell: outer sides on the region's boundary, inside sides
/// on edges internal to it.
fn merge_region_borders(
    borders: &Node,
    extent: GridBounds,
    table: GridBounds,
    cell: GridBounds,
    resolved: &mut StyleBorders,
    context: &paint::Context<'_>,
    issues: &mut Vec<Issue>,
) {
    let left = borders
        .child("a:left")
        .and_then(|side| style_side(side, context, issues));
    let right = borders
        .child("a:right")
        .and_then(|side| style_side(side, context, issues));
    let top = borders
        .child("a:top")
        .and_then(|side| style_side(side, context, issues));
    let bottom = borders
        .child("a:bottom")
        .and_then(|side| style_side(side, context, issues));
    let inside_h = borders
        .child("a:insideH")
        .and_then(|side| style_side(side, context, issues));
    let inside_v = borders
        .child("a:insideV")
        .and_then(|side| style_side(side, context, issues));
    let tl2br = borders
        .child("a:tlToBr")
        .and_then(|side| style_side(side, context, issues));
    let tr2bl = borders
        .child("a:blToTr")
        .and_then(|side| style_side(side, context, issues));
    let left = if cell.left == extent.left {
        left.or_else(|| {
            if cell.left > table.left {
                inside_v.clone()
            } else {
                None
            }
        })
    } else {
        inside_v.clone()
    };
    let right = if cell.right == extent.right {
        right.or_else(|| {
            if cell.right < table.right {
                inside_v.clone()
            } else {
                None
            }
        })
    } else {
        inside_v
    };
    let top = if cell.top == extent.top {
        top.or_else(|| {
            if cell.top > table.top {
                inside_h.clone()
            } else {
                None
            }
        })
    } else {
        inside_h.clone()
    };
    let bottom = if cell.bottom == extent.bottom {
        bottom.or_else(|| {
            if cell.bottom < table.bottom {
                inside_h.clone()
            } else {
                None
            }
        })
    } else {
        inside_h
    };
    if let Some(edge) = left {
        resolved.left = Some(edge);
    }
    if let Some(edge) = right {
        resolved.right = Some(edge);
    }
    if let Some(edge) = top {
        resolved.top = Some(edge);
    }
    if let Some(edge) = bottom {
        resolved.bottom = Some(edge);
    }
    if let Some(edge) = tl2br {
        resolved.tl2br = Some(edge);
    }
    if let Some(edge) = tr2bl {
        resolved.tr2bl = Some(edge);
    }
}

/// A boolean a style text property states as an attribute or a `val` child.
fn style_flag(node: &Node, attribute: &str, child: &str) -> Option<bool> {
    node.attribute(attribute)
        .and_then(|value| on(Some(value)))
        .or_else(|| {
            node.child(child).map(|child| {
                child
                    .attribute("val")
                    .and_then(|value| on(Some(value)))
                    .unwrap_or(true)
            })
        })
}

/// Whether an element is one of the DrawingML fill choices a table style may state.
fn is_fill_node(node: &Node) -> bool {
    matches!(
        node.name.as_str(),
        "a:noFill" | "a:solidFill" | "a:gradFill" | "a:pattFill" | "a:blipFill" | "a:grpFill"
    )
}

/// Whether an element is a DrawingML colour choice.
fn is_colour_choice(node: &Node) -> bool {
    matches!(
        node.name.as_str(),
        "a:srgbClr" | "a:schemeClr" | "a:sysClr" | "a:scrgbClr" | "a:hslClr" | "a:prstClr"
    )
}

/// The colour a table style text region states: its font reference's colour or its own.
fn tx_colour(node: &Node, context: &paint::Context<'_>) -> Option<Colour> {
    let choice = node
        .child("a:fontRef")
        .and_then(|font| font.children.iter().find(|child| is_colour_choice(child)))
        .or_else(|| node.children.iter().find(|child| is_colour_choice(child)))
        .or_else(|| {
            node.child("a:solidFill")
                .and_then(|fill| fill.children.iter().find(|child| is_colour_choice(child)))
        })?;
    super::colour::read(choice, context.theme.colours.scheme(), context.map, None)
        .map(|ink| ink.colour)
}

/// The fill element a style's `a:tcStyle` states.
fn style_fill_node(tc_style: &Node) -> Option<&Node> {
    if is_fill_node(tc_style) {
        return Some(tc_style);
    }
    if let Some(fill) = tc_style.child("a:fill") {
        if is_fill_node(fill) {
            return Some(fill);
        }
        if let Some(child) = fill.children.iter().find(|child| is_fill_node(child)) {
            return Some(child);
        }
    }
    tc_style.children.iter().find(|child| is_fill_node(child))
}

/// The fill element a cell's `a:tcPr` states, in the format's precedence order.
fn cell_fill_node(cell: &Node) -> Option<&Node> {
    let properties = cell.child("a:tcPr")?;
    [
        "a:noFill",
        "a:solidFill",
        "a:gradFill",
        "a:pattFill",
        "a:blipFill",
    ]
    .into_iter()
    .find_map(|name| properties.child(name))
}

/// Read one fill element as the table draws it, keeping a picture fill's statement for its part
/// lookup and naming a fill form the page does not draw.
fn read_table_fill(
    node: &Node,
    context: &paint::Context<'_>,
    issues: &mut Vec<Issue>,
) -> TableFill {
    match node.name.as_str() {
        "a:noFill" => {
            let _ = paint::fill_element(node, context, issues);
            TableFill::None
        }
        "a:pattFill" => {
            let _ = paint::fill_element(node, context, issues);
            TableFill::Undrawn("pattern")
        }
        "a:blipFill" => {
            let read = paint::fill_element(node, context, issues);
            if let Some(picture) = read.picture {
                TableFill::Picture(Box::new(picture))
            } else {
                issues.push(Issue::Fill);
                TableFill::Undrawn("picture")
            }
        }
        _ => {
            let read = paint::fill_element(node, context, issues);
            if let Some(picture) = read.picture {
                TableFill::Picture(Box::new(picture))
            } else if matches!(read.fill, Fill::None) {
                TableFill::None
            } else {
                TableFill::Drawn(read.fill)
            }
        }
    }
}

/// Read one `a:ln` element as a table edge, with DrawingML's default width when it states none.
fn read_ln(node: &Node, context: &paint::Context<'_>, issues: &mut Vec<Issue>) -> Edge {
    let mut stroke_issues = Vec::new();
    let mut stroke = paint::stroke_element(node, context, &mut stroke_issues);
    issues.extend(stroke_issues);
    if stroke.is_none() && node.child("a:noFill").is_some() {
        return Edge {
            stroke: None,
            fallback: None,
            form: BorderForm::Nil,
        };
    }
    if node.attribute("w").is_none()
        && let Some(stroke) = &mut stroke
    {
        stroke.width_pt = DEFAULT_TABLE_LINE_PT;
        if let Some(dash) = &mut stroke.dash {
            for (on, off) in dash {
                *on *= DEFAULT_TABLE_LINE_PT;
                *off *= DEFAULT_TABLE_LINE_PT;
            }
        }
    }
    let fallback = unsupported_dash(node)
        .filter(|_| stroke.is_some())
        .map(|stated| {
            if stated == "wave" {
                FallbackForm::Wave
            } else if stroke
                .as_ref()
                .is_some_and(|stroke| stroke.compound != page::Compound::Single)
            {
                FallbackForm::DrawingCompound(stated)
            } else {
                FallbackForm::DrawingDash(stated)
            }
        });
    if fallback.is_some()
        && let Some(stroke) = &mut stroke
    {
        stroke.dash = shared_table::scaled_dash(&[4.0, 3.0], stroke.width_pt);
    }
    let form = stroke.as_ref().map_or(BorderForm::None, |stroke| {
        BorderForm::drawing(stroke.compound, stroke.dash.is_some(), fallback.as_ref())
    });
    Edge {
        stroke,
        fallback,
        form,
    }
}

/// The stated dash form when this renderer cannot draw it, as the form it replaced.
fn unsupported_dash(node: &Node) -> Option<String> {
    let value = node.child("a:prstDash")?.attribute("val")?;
    if paint::dash_pattern(value).is_some() {
        return None;
    }
    Some(if value.eq_ignore_ascii_case("wave") {
        "wave".to_string()
    } else {
        value.to_string()
    })
}

/// One side of a table style border region, which holds an `a:ln` or a style reference.
fn style_side(side: &Node, context: &paint::Context<'_>, issues: &mut Vec<Issue>) -> Option<Edge> {
    if let Some(line) = side.child("a:ln") {
        return Some(read_ln(line, context, issues));
    }
    if let Some(reference) = side.child("a:lnRef") {
        let index = reference
            .attribute("idx")
            .and_then(|value| value.trim().parse::<usize>().ok())
            .unwrap_or(0);
        if index > 0 {
            issues.push(Issue::Outline);
        }
        return Some(Edge::none());
    }
    None
}

/// The cell's four edges, its direct borders overriding the table style's.
fn resolve_edges(
    cell: &Node,
    style: &ResolvedStyle,
    context: &paint::Context<'_>,
    issues: &mut Vec<Issue>,
) -> Edges {
    let mut edges = Edges {
        left: style.borders.left.clone().unwrap_or_else(Edge::none),
        right: style.borders.right.clone().unwrap_or_else(Edge::none),
        top: style.borders.top.clone().unwrap_or_else(Edge::none),
        bottom: style.borders.bottom.clone().unwrap_or_else(Edge::none),
        tl2br: style.borders.tl2br.clone().unwrap_or_else(Edge::none),
        tr2bl: style.borders.tr2bl.clone().unwrap_or_else(Edge::none),
    };
    if let Some(properties) = cell.child("a:tcPr") {
        if let Some(line) = properties.child("a:lnL") {
            edges.left = read_ln(line, context, issues);
        }
        if let Some(line) = properties.child("a:lnR") {
            edges.right = read_ln(line, context, issues);
        }
        if let Some(line) = properties.child("a:lnT") {
            edges.top = read_ln(line, context, issues);
        }
        if let Some(line) = properties.child("a:lnB") {
            edges.bottom = read_ln(line, context, issues);
        }
        if let Some(line) = properties.child("a:lnTlToBr") {
            edges.tl2br = read_ln(line, context, issues);
        }
        if let Some(line) = properties.child("a:lnBlToTr") {
            edges.tr2bl = read_ln(line, context, issues);
        }
    }
    edges
}

/// Draw a cell's resolved fill behind its text and borders.
fn draw_table_fill(
    page: &mut Page,
    package: &Package<'_>,
    frame: Frame,
    fill: &TableFill,
    issues: &mut Vec<Issue>,
) {
    match fill {
        TableFill::None | TableFill::Drawn(Fill::None) => {}
        TableFill::Undrawn(form) => {
            page.state(
                vocabulary()
                    .marks
                    .format("render_table_fill_form", &[("form", form)]),
            );
        }
        TableFill::Drawn(Fill::Solid(ink)) if ink.alpha >= 1.0 => {
            page.push(Item::Rule(Rule {
                x_pt: frame.x,
                y_pt: frame.y,
                width_pt: frame.width,
                height_pt: frame.height,
                colour: ink.colour,
                transform: None,
                restate: None,
            }));
        }
        TableFill::Drawn(fill) => {
            push_shape_fill(page, frame, fill.clone());
        }
        TableFill::Picture(picture) => {
            let resolved = picture
                .part
                .as_deref()
                .and_then(|part| package.picture(part).map(|resolved| (part, resolved)));
            if resolved.is_some() {
                let paint = ShapePaint {
                    geometry: super::shape::geometry::rectangle_geometry(Frame {
                        x: 0.0,
                        y: 0.0,
                        width: frame.width,
                        height: frame.height,
                    }),
                    fill: Fill::None,
                    stroke: None,
                    effects: Vec::new(),
                    transform: identity_transform(frame),
                };
                let (item, ..) = super::picture::place(
                    page,
                    package,
                    picture.as_ref(),
                    None,
                    paint,
                    Vec::new(),
                    |paint| paint::to_item(&paint, frame),
                );
                if let Some(item) = item {
                    page.push(item);
                }
            } else {
                issues.push(Issue::Fill);
                page.state(
                    vocabulary()
                        .marks
                        .format("render_table_fill_form", &[("form", "picture")]),
                );
            }
        }
    }
}

/// The identity transform about a frame's centre.
fn identity_transform(frame: Frame) -> Transform {
    Transform {
        rotation_deg: 0.0,
        flip_h: false,
        flip_v: false,
        centre_x: frame.x + frame.width / 2.0,
        centre_y: frame.y + frame.height / 2.0,
        offset_x_pt: 0.0,
        offset_y_pt: 0.0,
    }
}

/// Draw a non-rectangle fill as a shape over `frame`.
fn push_shape_fill(page: &mut Page, frame: Frame, fill: Fill) {
    let (left, top) = (frame.x, frame.y);
    let (right, bottom) = (frame.x + frame.width, frame.y + frame.height);
    page.push(Item::Shape(page::Shape {
        paths: vec![page::ShapePath {
            segments: vec![
                page::PathSegment::Move(left, top),
                page::PathSegment::Line(right, top),
                page::PathSegment::Line(right, bottom),
                page::PathSegment::Line(left, bottom),
                page::PathSegment::Line(left, top),
            ],
            fill,
            stroke: None,
            space: page::FillSpace {
                frame,
                transform: identity_transform(frame),
            },
        }],
        effects: Vec::new(),
    }));
}

/// A cell's text body, with its own margins, anchor and table style formatting.
fn cell_body(cell: &Node, deck: &Deck<'_>, style: &ResolvedStyle) -> Body {
    let mut inherited = Inherited::plain(deck.defaults);
    if style.bold.is_some() || style.italic.is_some() || style.colour.is_some() {
        inherited.table = Some(Declared {
            bold: style.bold,
            italic: style.italic,
            colour: style.colour.map(|colour| Paint {
                base: Base::Rgb(colour),
                modifiers: Vec::new(),
            }),
            ..Declared::default()
        });
    }
    let mut body = match cell.child("a:txBody") {
        Some(text) => body(text, &inherited, deck),
        None => Body {
            left: 0.0,
            top: 0.0,
            right: 0.0,
            bottom: 0.0,
            anchor: Anchor::Top,
            wrap: true,
            paragraphs: Vec::new(),
            line_spacing: 1.0,
            vertical: Vertical::Horizontal,
            unscaled_autofit: false,
        },
    };
    let margins = margins(cell);
    body.left = margins.left;
    body.top = margins.top;
    body.right = margins.right;
    body.bottom = margins.bottom;
    body.anchor = cell_anchor(cell);
    body.wrap = true;
    body
}

/// The vertical anchor a cell's properties state, top when it states none.
fn cell_anchor(cell: &Node) -> Anchor {
    cell.child("a:tcPr")
        .and_then(|properties| properties.attribute("anchor"))
        .map_or(Anchor::Top, anchor_of)
}

/// The margins a cell states, in points: the format's own when it states none.
fn margins(cell: &Node) -> Margins {
    let properties = cell.child("a:tcPr");
    let margin = |name: &str, default: f64| {
        properties
            .and_then(|properties| length(properties, name))
            .unwrap_or(default)
    };
    Margins {
        left: margin("marL", DEFAULT_SIDE_INSET_PT),
        top: margin("marT", DEFAULT_END_INSET_PT),
        right: margin("marR", DEFAULT_SIDE_INSET_PT),
        bottom: margin("marB", DEFAULT_END_INSET_PT),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::render::page::PathSegment;
    use crate::render::{detail_lines, lines_of, pictures_of};

    /// [`super::render`] with the default formula input: a deck holds no formula.
    fn laid_out(parts: &[(String, Vec<u8>)], faces: &Faces) -> Result<Laid, Failure> {
        super::render(parts, "deck.pptx", faces, &crate::FormulaInput::default())
    }

    /// The namespaces a test's parts declare, as the format declares them.
    const A: &str = "http://schemas.openxmlformats.org/drawingml/2006/main";
    const C: &str = "http://schemas.openxmlformats.org/drawingml/2006/chart";
    const R: &str = "http://schemas.openxmlformats.org/officeDocument/2006/relationships";
    const P: &str = "http://schemas.openxmlformats.org/presentationml/2006/main";
    const REL: &str = "http://schemas.openxmlformats.org/package/2006/relationships";

    /// The size a test's deck is built at, in EMU: the widescreen deck, which is 960 by 540 points.
    const WIDESCREEN: (i64, i64) = (12_192_000, 6_858_000);

    /// A slide part holding `shapes` in its tree.
    fn slide(shapes: &str) -> String {
        slide_with(shapes, "")
    }

    /// A deck of one slide: the presentation part states `size` and names the slide, and `extra`
    /// holds any further part — a slide's own relationship list, a picture's media.
    fn deck(size: (i64, i64), shapes: &str, extra: &[(&str, Vec<u8>)]) -> Vec<(String, Vec<u8>)> {
        let presentation = format!(
            "<p:presentation xmlns:a=\"{A}\" xmlns:r=\"{R}\" xmlns:p=\"{P}\">\
             <p:sldIdLst><p:sldId id=\"256\" r:id=\"rId2\"/></p:sldIdLst>\
             <p:sldSz cx=\"{cx}\" cy=\"{cy}\"/></p:presentation>",
            cx = size.0,
            cy = size.1,
        );
        let relationships = format!(
            "<Relationships xmlns=\"{REL}\"><Relationship Id=\"rId2\" Type=\"{R}/slide\" \
             Target=\"slides/slide1.xml\"/></Relationships>"
        );
        let mut parts = vec![
            (PRESENTATION.to_string(), presentation.into_bytes()),
            (
                "ppt/_rels/presentation.xml.rels".to_string(),
                relationships.into_bytes(),
            ),
            (
                "ppt/slides/slide1.xml".to_string(),
                slide(shapes).into_bytes(),
            ),
        ];
        for (name, bytes) in extra {
            parts.push(((*name).to_string(), bytes.clone()));
        }
        parts
    }

    /// A `p:sp` at `frame` — x, y, width and height in EMU — holding `body` as its text body.
    fn text_box(frame: (i64, i64, i64, i64), body: &str) -> String {
        format!(
            "<p:sp><p:spPr><a:xfrm><a:off x=\"{x}\" y=\"{y}\"/>\
             <a:ext cx=\"{cx}\" cy=\"{cy}\"/></a:xfrm></p:spPr>\
             <p:txBody>{body}</p:txBody></p:sp>",
            x = frame.0,
            y = frame.1,
            cx = frame.2,
            cy = frame.3,
        )
    }

    /// One run of `text` at `size` hundredths of a point.
    fn run(text: &str, size: u32) -> String {
        format!("<a:r><a:rPr lang=\"en-US\" sz=\"{size}\"/><a:t>{text}</a:t></a:r>")
    }

    /// A slide part holding `shapes` and stating `ovr` as its `p:clrMapOvr`.
    fn slide_with(shapes: &str, ovr: &str) -> String {
        format!(
            "<p:sld xmlns:a=\"{A}\" xmlns:r=\"{R}\" xmlns:p=\"{P}\">\
             <p:cSld><p:spTree><p:nvGrpSpPr/><p:grpSpPr/>{shapes}</p:spTree></p:cSld>{ovr}</p:sld>"
        )
    }

    /// A `p:sp` naming `ph` as its placeholder, with `body` as its text body and no frame of its
    /// own: the shape a deck leaves to its layout.
    fn placeholder_shape(ph: &str, body: &str) -> String {
        format!(
            "<p:sp><p:nvSpPr><p:cNvPr id=\"2\" name=\"Placeholder\"/>\
             <p:cNvSpPr/><p:nvPr>{ph}</p:nvPr></p:nvSpPr><p:spPr/>\
             <p:txBody>{body}</p:txBody></p:sp>"
        )
    }

    /// A text body of one paragraph holding `text` in a run that states nothing.
    fn plain_body(text: &str) -> String {
        format!("<a:bodyPr/><a:p><a:r><a:rPr lang=\"en-US\"/><a:t>{text}</a:t></a:r></a:p>")
    }

    /// The theme the fixture's master draws through: the scheme's twelve slots, with `dk1` a system
    /// colour that states its last colour and `accent1` the Office blue.
    fn theme_part() -> Vec<u8> {
        format!(
            "<a:theme xmlns:a=\"{A}\" name=\"Test\"><a:themeElements><a:clrScheme name=\"Test\">\
             <a:dk1><a:sysClr val=\"windowText\" lastClr=\"000000\"/></a:dk1>\
             <a:lt1><a:sysClr val=\"window\" lastClr=\"FFFFFF\"/></a:lt1>\
             <a:dk2><a:srgbClr val=\"44546A\"/></a:dk2><a:lt2><a:srgbClr val=\"E7E6E6\"/></a:lt2>\
             <a:accent1><a:srgbClr val=\"4472C4\"/></a:accent1>\
             <a:accent2><a:srgbClr val=\"ED7D31\"/></a:accent2>\
             <a:accent3><a:srgbClr val=\"A5A5A5\"/></a:accent3>\
             <a:accent4><a:srgbClr val=\"FFC000\"/></a:accent4>\
             <a:accent5><a:srgbClr val=\"5B9BD5\"/></a:accent5>\
             <a:accent6><a:srgbClr val=\"70AD47\"/></a:accent6>\
             <a:hlink><a:srgbClr val=\"0563C1\"/></a:hlink>\
             <a:folHlink><a:srgbClr val=\"954F72\"/></a:folHlink>\
             </a:clrScheme></a:themeElements></a:theme>"
        )
        .into_bytes()
    }

    /// The fixture's master: no placeholders of its own, the colour map that resolves `tx1` to
    /// `dk1`, and a style per kind whose sizes the layout's own statements beat.
    fn master() -> String {
        format!(
            "<p:sldMaster xmlns:a=\"{A}\" xmlns:r=\"{R}\" xmlns:p=\"{P}\">\
             <p:cSld><p:spTree><p:nvGrpSpPr/><p:grpSpPr/></p:spTree></p:cSld>\
             <p:clrMap bg1=\"lt1\" tx1=\"dk1\" bg2=\"lt2\" tx2=\"dk2\" accent1=\"accent1\" \
             accent2=\"accent2\" accent3=\"accent3\" accent4=\"accent4\" accent5=\"accent5\" \
             accent6=\"accent6\" hlink=\"hlink\" folHlink=\"folHlink\"/>\
             <p:sldLayoutIdLst><p:sldLayoutId id=\"2147483649\" r:id=\"rId1\"/></p:sldLayoutIdLst>\
             <p:txStyles>\
             <p:titleStyle><a:lvl1pPr><a:defRPr sz=\"4400\" b=\"1\"/></a:lvl1pPr></p:titleStyle>\
             <p:bodyStyle><a:lvl1pPr><a:defRPr sz=\"2200\"/></a:lvl1pPr></p:bodyStyle>\
             <p:otherStyle><a:lvl1pPr><a:defRPr/></a:lvl1pPr></p:otherStyle>\
             </p:txStyles></p:sldMaster>"
        )
    }

    /// The fixture's layout: a title placeholder placed across the top and a content placeholder
    /// below it, each with `title` and `content` as its `a:bodyPr` and `a:lstStyle`.
    fn layout(title: &str, content: &str) -> String {
        format!(
            "<p:sldLayout xmlns:a=\"{A}\" xmlns:r=\"{R}\" xmlns:p=\"{P}\" type=\"obj\" preserve=\"1\">\
             <p:cSld name=\"Title and Content\"><p:spTree><p:nvGrpSpPr/><p:grpSpPr/>\
             <p:sp><p:nvSpPr><p:cNvPr id=\"2\" name=\"Title 1\"/><p:cNvSpPr/>\
             <p:nvPr><p:ph type=\"title\"/></p:nvPr></p:nvSpPr>\
             <p:spPr><a:xfrm><a:off x=\"838200\" y=\"365125\"/><a:ext cx=\"7772400\" cy=\"1325563\"/>\
             </a:xfrm></p:spPr><p:txBody>{title}<a:p/></p:txBody></p:sp>\
             <p:sp><p:nvSpPr><p:cNvPr id=\"3\" name=\"Content 2\"/><p:cNvSpPr/>\
             <p:nvPr><p:ph idx=\"1\"/></p:nvPr></p:nvSpPr>\
             <p:spPr><a:xfrm><a:off x=\"838200\" y=\"1825625\"/><a:ext cx=\"7772400\" cy=\"2387600\"/>\
             </a:xfrm></p:spPr><p:txBody>{content}<a:p/></p:txBody></p:sp>\
             </p:spTree></p:cSld><p:clrMapOvr><a:masterClrMapping/></p:clrMapOvr></p:sldLayout>"
        )
    }

    /// The title's own statement in the fixture's layout: 40 pt, bold, in the deck's text colour and
    /// its major face, anchored to the frame's bottom.
    const TITLE_STATES: &str = "<a:bodyPr anchor=\"b\"/><a:lstStyle><a:lvl1pPr algn=\"l\">\
        <a:defRPr sz=\"4000\" b=\"1\"><a:solidFill><a:schemeClr val=\"tx1\"/></a:solidFill>\
        <a:latin typeface=\"+mj-lt\"/></a:defRPr></a:lvl1pPr></a:lstStyle>";

    /// The content's own statement: 20 pt in the scheme's first accent, a bullet, and a hanging
    /// margin.
    const CONTENT_STATES: &str = "<a:bodyPr/><a:lstStyle><a:lvl1pPr marL=\"285750\" \
        indent=\"-285750\"><a:buChar char=\"&#8226;\"/><a:defRPr sz=\"2000\"><a:solidFill>\
        <a:schemeClr val=\"accent1\"/></a:solidFill><a:latin typeface=\"+mn-lt\"/></a:defRPr>\
        </a:lvl1pPr></a:lstStyle>";

    /// The layout that states nothing at all about its placeholders' text or boxes.
    const BARE_STATES: &str = "<a:bodyPr/><a:lstStyle/>";

    /// A deck of one slide on `layout` and the fixture's master and theme: the parts a slide that
    /// inherits its placeholders' frames and styles is read from.
    fn layout_deck(layout: &str, slide: &str) -> Vec<(String, Vec<u8>)> {
        layout_deck_in(&master(), layout, slide)
    }

    /// [`layout_deck`] with a master of the case's own: the text a placeholder inherits is the
    /// master's, so a case about which style a placeholder takes states one.
    fn layout_deck_in(master: &str, layout: &str, slide: &str) -> Vec<(String, Vec<u8>)> {
        let presentation = format!(
            "<p:presentation xmlns:a=\"{A}\" xmlns:r=\"{R}\" xmlns:p=\"{P}\">\
             <p:sldMasterIdLst><p:sldMasterId id=\"2147483648\" r:id=\"rId1\"/></p:sldMasterIdLst>\
             <p:sldIdLst><p:sldId id=\"256\" r:id=\"rId3\"/></p:sldIdLst>\
             <p:sldSz cx=\"{cx}\" cy=\"{cy}\"/></p:presentation>",
            cx = WIDESCREEN.0,
            cy = WIDESCREEN.1,
        );
        let presentation_rels = format!(
            "<Relationships xmlns=\"{REL}\">\
             <Relationship Id=\"rId1\" Type=\"{R}/slideMaster\" \
             Target=\"slideMasters/slideMaster1.xml\"/>\
             <Relationship Id=\"rId2\" Type=\"{R}/theme\" Target=\"theme/theme1.xml\"/>\
             <Relationship Id=\"rId3\" Type=\"{R}/slide\" Target=\"slides/slide1.xml\"/>\
             </Relationships>"
        );
        let slide_rels = format!(
            "<Relationships xmlns=\"{REL}\"><Relationship Id=\"rId1\" Type=\"{R}/slideLayout\" \
             Target=\"../slideLayouts/slideLayout1.xml\"/></Relationships>"
        );
        let layout_rels = format!(
            "<Relationships xmlns=\"{REL}\"><Relationship Id=\"rId1\" Type=\"{R}/slideMaster\" \
             Target=\"../slideMasters/slideMaster1.xml\"/></Relationships>"
        );
        let master_rels = format!(
            "<Relationships xmlns=\"{REL}\">\
             <Relationship Id=\"rId1\" Type=\"{R}/slideLayout\" \
             Target=\"../slideLayouts/slideLayout1.xml\"/>\
             <Relationship Id=\"rId2\" Type=\"{R}/theme\" Target=\"../theme/theme1.xml\"/>\
             </Relationships>"
        );
        vec![
            (PRESENTATION.to_string(), presentation.into_bytes()),
            (
                "ppt/_rels/presentation.xml.rels".to_string(),
                presentation_rels.into_bytes(),
            ),
            (
                "ppt/slideMasters/slideMaster1.xml".to_string(),
                master.as_bytes().to_vec(),
            ),
            (
                "ppt/slideMasters/_rels/slideMaster1.xml.rels".to_string(),
                master_rels.into_bytes(),
            ),
            (
                "ppt/slideLayouts/slideLayout1.xml".to_string(),
                layout.as_bytes().to_vec(),
            ),
            (
                "ppt/slideLayouts/_rels/slideLayout1.xml.rels".to_string(),
                layout_rels.into_bytes(),
            ),
            ("ppt/theme/theme1.xml".to_string(), theme_part()),
            (
                "ppt/slides/slide1.xml".to_string(),
                slide.as_bytes().to_vec(),
            ),
            (
                "ppt/slides/_rels/slide1.xml.rels".to_string(),
                slide_rels.into_bytes(),
            ),
        ]
    }

    /// The colours a test's parts resolve through when it states no scheme of its own.
    fn no_colours() -> Colours {
        Colours {
            palette: Rc::new(Palette::default()),
            map: ColourMap::default(),
        }
    }

    /// The text a page drew for `text`.
    fn text_of<'a>(page: &'a Page, text: &str) -> &'a Text {
        page.items
            .iter()
            .find_map(|item| match item {
                Item::Text(drawn) if drawn.text == text => Some(drawn),
                _ => None,
            })
            .unwrap_or_else(|| panic!("the page drew no {text}"))
    }

    /// One table cell holding `text`, with the margins the format states.
    fn cell(text: &str) -> String {
        format!(
            "<a:tc><a:txBody><a:bodyPr/><a:p>{}</a:p></a:txBody>\
             <a:tcPr marL=\"91440\" marR=\"91440\" marT=\"45720\" marB=\"45720\"/></a:tc>",
            run(text, 1_400),
        )
    }

    /// A small RGB PNG the picture reader decodes.
    fn png() -> Vec<u8> {
        crate::test_support::build::png()
    }

    /// The first shape item `page` drew.
    fn shape_of(page: &Page) -> &crate::render::page::Shape {
        page.items
            .iter()
            .find_map(|item| match item {
                Item::Shape(shape) => Some(shape),
                _ => None,
            })
            .expect("the page drew a shape")
    }

    /// The fill of the first path of the first shape `page` drew.
    fn fill_of(page: &Page) -> &Fill {
        &shape_of(page).paths[0].fill
    }

    /// The left, top, right and bottom of a path's segments.
    fn bounds(segments: &[PathSegment]) -> (f64, f64, f64, f64) {
        let (mut left, mut top, mut right, mut bottom) = (
            f64::INFINITY,
            f64::INFINITY,
            f64::NEG_INFINITY,
            f64::NEG_INFINITY,
        );
        let mut visit = |x: f64, y: f64| {
            left = left.min(x);
            top = top.min(y);
            right = right.max(x);
            bottom = bottom.max(y);
        };
        for segment in segments {
            match *segment {
                PathSegment::Move(x, y) | PathSegment::Line(x, y) => visit(x, y),
                PathSegment::Curve(x1, y1, x2, y2, x, y) => {
                    visit(x1, y1);
                    visit(x2, y2);
                    visit(x, y);
                }
            }
        }
        (left, top, right, bottom)
    }

    #[test]
    fn a_display_equation_stands_on_the_line_its_paragraph_measures() {
        // A display equation of its own is measured by the paragraph's mark, as a line of the same
        // paragraph's text is: the two baselines agree, so the equation stands where the text would
        // and not a fraction of a line lower. The paragraph states a face whose line is taller than
        // an equation of the same size, so the equation's own reach is not what the line stands on.
        let mark = r#"<a:pPr><a:defRPr><a:latin typeface="Noto Sans"/></a:defRPr></a:pPr>"#;
        let equation = format!(
            "<a:bodyPr/><a:p>{mark}<a14:m xmlns:a14=\"http://schemas.microsoft.com/office/drawing/2010/main\" \
             xmlns:m=\"http://schemas.openxmlformats.org/officeDocument/2006/math\"><m:oMathPara>\
             <m:oMath><m:r><m:t>x</m:t></m:r></m:oMath></m:oMathPara></a14:m></a:p>"
        );
        let text = format!("<a:bodyPr/><a:p>{mark}{}</a:p>", run("x", 1_800));
        let baseline = |body: &str| {
            let shapes = text_box((0, 0, 6_096_000, 914_400), body);
            let laid =
                laid_out(&deck(WIDESCREEN, &shapes, &[]), Faces::carried()).expect("it renders");
            let lines = lines_of(&laid.pages[0].items);
            assert_eq!(lines.len(), 1, "{lines:?}");
            lines[0].y_pt
        };
        let (equation, text) = (baseline(&equation), baseline(&text));
        assert!(
            (equation - text).abs() < 0.01,
            "the equation stands on the text's baseline: {equation} against {text}"
        );
    }

    #[test]
    fn an_equation_that_draws_nothing_is_counted_and_takes_no_line() {
        // An equation whose layout draws no piece — a phantom is drawn as the space it takes and as
        // nothing else — is the one kind a page counts as undrawn, exactly as the Word arm counts it:
        // it takes no line of its own, and the page says an equation was not drawn.
        let body = concat!(
            "<a:bodyPr/><a:p><a14:m xmlns:a14=\"http://schemas.microsoft.com/office/drawing/2010/main\" ",
            "xmlns:m=\"http://schemas.openxmlformats.org/officeDocument/2006/math\"><m:oMath>",
            "<m:phant><m:e><m:r><m:t>x</m:t></m:r></m:e></m:phant></m:oMath></a14:m></a:p>",
        );
        let shapes = text_box((0, 0, 6_096_000, 914_400), body);
        let laid = laid_out(&deck(WIDESCREEN, &shapes, &[]), Faces::carried()).expect("it renders");
        let page = &laid.pages[0];
        assert!(
            lines_of(&page.items).is_empty(),
            "the equation draws no line: {:?}",
            lines_of(&page.items)
        );
        let named = vocabulary()
            .marks
            .format("render_unshown_equation", &[("count", "1"), ("s", "")]);
        assert!(
            page.report.unshown.drawn().contains(&named),
            "the page says an equation was not drawn: {:?}",
            page.report.unshown.drawn()
        );
    }

    #[test]
    fn a_display_paragraph_counts_the_equation_that_draws_nothing_and_draws_the_rest() {
        // A display paragraph holding an equation that draws nothing beside one that draws: the page
        // is the one it would draw without it, and the count says an equation was not drawn — the
        // same answer the Word arm gives for the same markup.
        let deck_of = |phantom: bool| {
            let first = if phantom {
                "<m:oMath><m:phant><m:e><m:r><m:t>x</m:t></m:r></m:e></m:phant></m:oMath>"
            } else {
                ""
            };
            let body = format!(
                concat!(
                    "<a:bodyPr/><a:p><a14:m xmlns:a14=\"http://schemas.microsoft.com/office/drawing/2010/main\" ",
                    "xmlns:m=\"http://schemas.openxmlformats.org/officeDocument/2006/math\">",
                    "<m:oMathPara>{}<m:oMath><m:r><m:t>a</m:t></m:r></m:oMath></m:oMathPara></a14:m></a:p>",
                ),
                first,
            );
            let shapes = text_box((0, 0, 6_096_000, 914_400), &body);
            laid_out(&deck(WIDESCREEN, &shapes, &[]), Faces::carried()).expect("it renders")
        };
        let with = deck_of(true);
        let without = deck_of(false);
        assert_eq!(
            lines_of(&with.pages[0].items),
            lines_of(&without.pages[0].items),
            "the equation that draws nothing takes no line"
        );
        let named = vocabulary()
            .marks
            .format("render_unshown_equation", &[("count", "1"), ("s", "")]);
        assert!(
            with.pages[0].report.unshown.drawn().contains(&named),
            "the page says an equation was not drawn: {:?}",
            with.pages[0].report.unshown.drawn()
        );
        assert!(
            without.pages[0].report.unshown.drawn().is_empty(),
            "a display paragraph whose equations all draw names nothing: {:?}",
            without.pages[0].report.unshown.drawn()
        );
    }

    #[test]
    fn a_display_paragraph_that_draws_nothing_takes_no_line() {
        // A display paragraph whose equations all draw nothing states nothing the page draws: the
        // text after it stands where it would without it — the Word arm's answer for the same markup
        // — while the page still counts the equation it did not draw.
        let deck_of = |phantom: bool| {
            let first = if phantom {
                concat!(
                    "<a:p><a14:m xmlns:a14=\"http://schemas.microsoft.com/office/drawing/2010/main\" ",
                    "xmlns:m=\"http://schemas.openxmlformats.org/officeDocument/2006/math\">",
                    "<m:oMathPara><m:oMath><m:phant><m:e><m:r><m:t>x</m:t></m:r></m:e></m:phant>",
                    "</m:oMath></m:oMathPara></a14:m></a:p>",
                )
            } else {
                ""
            };
            let body = format!("<a:bodyPr/>{first}<a:p>{}</a:p>", run("After it", 1_800));
            let shapes = text_box((0, 0, 6_096_000, 914_400), &body);
            laid_out(&deck(WIDESCREEN, &shapes, &[]), Faces::carried()).expect("it renders")
        };
        let with = deck_of(true);
        let without = deck_of(false);
        assert_eq!(
            lines_of(&with.pages[0].items),
            lines_of(&without.pages[0].items),
            "the paragraph that draws nothing takes no line"
        );
        let named = vocabulary()
            .marks
            .format("render_unshown_equation", &[("count", "1"), ("s", "")]);
        assert!(
            with.pages[0].report.unshown.drawn().contains(&named),
            "the page says an equation was not drawn: {:?}",
            with.pages[0].report.unshown.drawn()
        );
        assert!(
            without.pages[0].report.unshown.drawn().is_empty(),
            "a paragraph that draws nothing and counts nothing names nothing: {:?}",
            without.pages[0].report.unshown.drawn()
        );
    }

    #[test]
    fn a_one_slide_deck_is_one_page_of_the_size_its_presentation_states() {
        let body = format!("<a:bodyPr/><a:p>{}</a:p>", run("Quarterly review", 2_800));
        let shapes = text_box((0, 0, 6_096_000, 914_400), &body);
        let laid = laid_out(&deck(WIDESCREEN, &shapes, &[]), Faces::carried()).expect("it renders");
        assert_eq!(laid.pages.len(), 1);
        let page = &laid.pages[0];
        assert!(
            (page.geometry.width_pt - 960.0).abs() < 0.01,
            "{}",
            page.geometry.width_pt
        );
        assert!(
            (page.geometry.height_pt - 540.0).abs() < 0.01,
            "{}",
            page.geometry.height_pt
        );
        let lines = lines_of(&page.items);
        assert_eq!(lines.len(), 1, "{lines:?}");
        assert_eq!(lines[0].text, "Quarterly review");
        assert!(
            (lines[0].size_pt - 28.0).abs() < 0.01,
            "{}",
            lines[0].size_pt
        );
    }

    #[test]
    fn a_page_of_unspaced_text_measures_each_line_a_handful_of_times() {
        // A slide's Chinese paragraph is one word with a break opportunity at every character. The
        // bound is the Word arm's witness: three measures a line, which page::last_break states.
        let text = "中华人民共和国成立了这是一个很长的中文段落用于测试断行".repeat(20);
        let body = format!("<a:bodyPr/><a:p>{}</a:p>", run(&text, 1_800));
        let shapes = text_box((0, 0, 8_000_000, 5_000_000), &body);
        let laid = laid_out(
            &deck(WIDESCREEN, &shapes, &[]),
            &crate::test_support::font::uniform(&text),
        )
        .expect("it renders");
        let page = &laid.pages[0];
        let lines = lines_of(&page.items);
        assert!(lines.len() > 4, "the paragraph runs over several lines");
        let drawn: String = lines.iter().map(|line| line.text.as_str()).collect();
        assert_eq!(drawn, text, "the lines carry the whole paragraph, in order");
        assert!(
            page.measures() <= 3 * lines.len(),
            "{} lines cost {} measures",
            lines.len(),
            page.measures()
        );
    }

    #[test]
    fn two_runs_on_one_line_are_one_placed_line_holding_both() {
        let body = format!(
            "<a:bodyPr/><a:p>{}{}</a:p>",
            run("Hello ", 1_800),
            run("world", 1_800)
        );
        let shapes = text_box((0, 0, 6_096_000, 914_400), &body);
        let laid = laid_out(&deck(WIDESCREEN, &shapes, &[]), Faces::carried()).expect("it renders");
        let lines = lines_of(&laid.pages[0].items);
        assert_eq!(lines.len(), 1, "{lines:?}");
        assert_eq!(lines[0].text, "Hello world");
    }

    #[test]
    fn a_bullet_paragraph_draws_its_character_before_its_text() {
        let body = format!(
            "<a:bodyPr/><a:p><a:pPr marL=\"342900\" indent=\"-342900\">\
             <a:buChar char=\"&#x2022;\"/></a:pPr>{}</a:p>",
            run("engine", 1_800),
        );
        let shapes = text_box((0, 0, 6_096_000, 914_400), &body);
        let laid = laid_out(&deck(WIDESCREEN, &shapes, &[]), Faces::carried()).expect("it renders");
        let page = &laid.pages[0];
        assert!(
            page.items
                .iter()
                .any(|item| matches!(item, Item::Text(text) if text.text == "\u{2022}")),
            "the marker is drawn on its own"
        );
        let lines = lines_of(&page.items);
        assert_eq!(lines.len(), 1, "{lines:?}");
        assert_eq!(lines[0].text, "\u{2022} engine");
        // The marker stands at the body's own left inset; the text a margin further in.
        assert!(
            (lines[0].x_pt - DEFAULT_SIDE_INSET_PT).abs() < 0.01,
            "{}",
            lines[0].x_pt
        );
    }

    #[test]
    fn a_picture_is_drawn_at_the_box_its_slide_states() {
        let shapes = "<p:pic><p:nvPicPr><p:cNvPr id=\"2\" name=\"Picture 0\"/></p:nvPicPr>\
             <p:blipFill><a:blip r:embed=\"rId1\"/><a:stretch><a:fillRect/></a:stretch></p:blipFill>\
             <p:spPr><a:xfrm rot=\"2700000\"><a:off x=\"1270000\" y=\"635000\"/>\
             <a:ext cx=\"2540000\" cy=\"1270000\"/></a:xfrm></p:spPr></p:pic>";
        let relationships = format!(
            "<Relationships xmlns=\"{REL}\"><Relationship Id=\"rId1\" Type=\"{R}/image\" \
             Target=\"../media/image1.png\"/></Relationships>"
        );
        let parts = deck(
            WIDESCREEN,
            shapes,
            &[
                (
                    "ppt/slides/_rels/slide1.xml.rels",
                    relationships.into_bytes(),
                ),
                ("ppt/media/image1.png", png()),
            ],
        );
        let laid = laid_out(&parts, Faces::carried()).expect("it renders");
        let pictures = pictures_of(&laid.pages[0].items);
        assert_eq!(pictures.len(), 1, "{pictures:?}");
        let side = 150.0 * std::f64::consts::SQRT_2;
        assert!(
            (pictures[0].x_pt - (200.0 - side / 2.0)).abs() < 0.001,
            "{:?}",
            pictures[0]
        );
        assert!(
            (pictures[0].y_pt - (100.0 - side / 2.0)).abs() < 0.001,
            "{:?}",
            pictures[0]
        );
        assert!(
            (pictures[0].width_pt - side).abs() < 0.001,
            "{:?}",
            pictures[0]
        );
        assert!(
            (pictures[0].height_pt - side).abs() < 0.001,
            "{:?}",
            pictures[0]
        );
        assert!(
            (pictures[0].rotation_deg - 45.0).abs() < 0.001,
            "the slide's stated turn is drawn: {:?}",
            pictures[0]
        );
    }

    #[test]
    fn a_flipped_picture_is_drawn_mirrored_without_being_named() {
        let shapes = "<p:pic><p:nvPicPr><p:cNvPr id=\"2\" name=\"Picture 0\"/></p:nvPicPr>\
             <p:blipFill><a:blip r:embed=\"rId1\"/><a:stretch><a:fillRect/></a:stretch></p:blipFill>\
             <p:spPr><a:xfrm flipH=\"1\"><a:off x=\"1270000\" y=\"635000\"/>\
             <a:ext cx=\"2540000\" cy=\"1270000\"/></a:xfrm></p:spPr></p:pic>";
        let relationships = format!(
            "<Relationships xmlns=\"{REL}\"><Relationship Id=\"rId1\" Type=\"{R}/image\" \
             Target=\"../media/image1.png\"/></Relationships>"
        );
        let parts = deck(
            WIDESCREEN,
            shapes,
            &[
                (
                    "ppt/slides/_rels/slide1.xml.rels",
                    relationships.into_bytes(),
                ),
                ("ppt/media/image1.png", png()),
            ],
        );
        let laid = laid_out(&parts, Faces::carried()).expect("it renders");
        let page = &laid.pages[0];
        assert_eq!(page.report.unshown.count(UnshownKind::ShapeProperty), 0);
        let shape = shape_of(page);
        assert!(
            matches!(shape.paths[0].fill, Fill::Picture { .. }),
            "the picture is drawn as a shape"
        );
        let transform = shape.paths[0].space.transform;
        assert!(
            transform.flip_h && !transform.flip_v,
            "the picture is drawn mirrored: {transform:?}"
        );
    }

    #[test]
    fn a_picture_playing_a_linked_video_is_named_as_the_link_it_is() {
        // The picture states the video it plays and links to it: the link names a file outside the
        // package, so nothing counts it and the page that states it names it. The still picture the
        // same frame carries is a part of its own, so the page draws it beside the link.
        let shapes = "<p:pic><p:nvPicPr><p:cNvPr id=\"2\" name=\"Video 1\"/>\
             <p:nvPr><a:videoFile r:link=\"rId2\"/></p:nvPr></p:nvPicPr>\
             <p:blipFill><a:blip r:embed=\"rId1\"/></p:blipFill>\
             <p:spPr><a:xfrm><a:off x=\"0\" y=\"0\"/>\
             <a:ext cx=\"1270000\" cy=\"635000\"/></a:xfrm></p:spPr></p:pic>";
        let relationships = format!(
            "<Relationships xmlns=\"{REL}\">\
             <Relationship Id=\"rId1\" Type=\"{R}/image\" Target=\"../media/image1.png\"/>\
             <Relationship Id=\"rId2\" Type=\"{R}/video\" Target=\"file:///clip.mp4\" \
             TargetMode=\"External\"/></Relationships>"
        );
        let parts = deck(
            WIDESCREEN,
            shapes,
            &[
                (
                    "ppt/slides/_rels/slide1.xml.rels",
                    relationships.into_bytes(),
                ),
                ("ppt/media/image1.png", png()),
            ],
        );
        let laid = laid_out(&parts, Faces::carried()).expect("it renders");
        assert_eq!(laid.pages[0].report.unshown.count(UnshownKind::Link), 1);
        assert!(laid.unshown.is_empty(), "{:?}", laid.unshown);
        assert_eq!(pictures_of(&laid.pages[0].items).len(), 1);
    }

    #[test]
    fn a_linked_video_the_package_holds_leaves_its_still_the_page_s() {
        // The link resolves to a video part the package holds, so the document's report counts it and
        // the page names nothing for it. The still the same frame carries is a raster part the census
        // does not count, so the page still draws it rather than leaving it neither drawn nor named.
        let shapes = "<p:pic><p:nvPicPr><p:cNvPr id=\"2\" name=\"Video 1\"/>\
             <p:nvPr><a:videoFile r:link=\"rId2\"/></p:nvPr></p:nvPicPr>\
             <p:blipFill><a:blip r:embed=\"rId1\"/></p:blipFill>\
             <p:spPr><a:xfrm><a:off x=\"0\" y=\"0\"/>\
             <a:ext cx=\"1270000\" cy=\"635000\"/></a:xfrm></p:spPr></p:pic>";
        let relationships = format!(
            "<Relationships xmlns=\"{REL}\">\
             <Relationship Id=\"rId1\" Type=\"{R}/image\" Target=\"../media/image1.png\"/>\
             <Relationship Id=\"rId2\" Type=\"{R}/video\" Target=\"../media/clip.mp4\"/>\
             </Relationships>"
        );
        let parts = deck(
            WIDESCREEN,
            shapes,
            &[
                (
                    "ppt/slides/_rels/slide1.xml.rels",
                    relationships.into_bytes(),
                ),
                ("ppt/media/image1.png", png()),
                ("ppt/media/clip.mp4", b"MP4".to_vec()),
            ],
        );
        let laid = laid_out(&parts, Faces::carried()).expect("it renders");
        assert_eq!(laid.pages[0].report.unshown.count(UnshownKind::Link), 0);
        assert_eq!(pictures_of(&laid.pages[0].items).len(), 1);
        assert_eq!(laid.unshown.len(), 1, "{:?}", laid.unshown);
    }

    #[test]
    fn a_linked_video_s_metafile_still_without_a_preview_is_named_as_a_picture() {
        // The still is a vector drawing the package holds, so the page places it; a metafile with no
        // embedded bitmap preview cannot be drawn and the page names it as the picture it is.
        let shapes = "<p:pic><p:nvPicPr><p:cNvPr id=\"2\" name=\"Video 1\"/>\
             <p:nvPr><a:videoFile r:link=\"rId2\"/></p:nvPr></p:nvPicPr>\
             <p:blipFill><a:blip r:embed=\"rId1\"/></p:blipFill>\
             <p:spPr><a:xfrm><a:off x=\"0\" y=\"0\"/>\
             <a:ext cx=\"1270000\" cy=\"635000\"/></a:xfrm></p:spPr></p:pic>";
        let relationships = format!(
            "<Relationships xmlns=\"{REL}\">\
             <Relationship Id=\"rId1\" Type=\"{R}/image\" Target=\"../media/still.emf\"/>\
             <Relationship Id=\"rId2\" Type=\"{R}/video\" Target=\"file:///clip.mp4\" \
             TargetMode=\"External\"/></Relationships>"
        );
        let parts = deck(
            WIDESCREEN,
            shapes,
            &[
                (
                    "ppt/slides/_rels/slide1.xml.rels",
                    relationships.into_bytes(),
                ),
                ("ppt/media/still.emf", b"EMF bytes".to_vec()),
            ],
        );
        let laid = laid_out(&parts, Faces::carried()).expect("it renders");
        assert_eq!(laid.pages[0].report.unshown.count(UnshownKind::Link), 1);
        assert_eq!(laid.pages[0].report.unshown.count(UnshownKind::Picture), 1);
        assert!(laid.unshown.is_empty(), "{:?}", laid.unshown);
    }

    #[test]
    fn a_cropped_picture_is_drawn_with_its_crop() {
        let shapes = "<p:pic><p:nvPicPr><p:cNvPr id=\"2\" name=\"Picture 0\"/></p:nvPicPr>\
             <p:blipFill><a:blip r:embed=\"rId1\"/><a:srcRect l=\"10000\"/></p:blipFill>\
             <p:spPr><a:xfrm><a:off x=\"0\" y=\"0\"/><a:ext cx=\"1270000\" cy=\"635000\"/>\
             </a:xfrm></p:spPr></p:pic>";
        let relationships = format!(
            "<Relationships xmlns=\"{REL}\"><Relationship Id=\"rId1\" Type=\"{R}/image\" \
             Target=\"../media/image1.png\"/></Relationships>"
        );
        let parts = deck(
            WIDESCREEN,
            shapes,
            &[
                (
                    "ppt/slides/_rels/slide1.xml.rels",
                    relationships.into_bytes(),
                ),
                ("ppt/media/image1.png", png()),
            ],
        );
        let laid = laid_out(&parts, Faces::carried()).expect("it renders");
        let pictures = pictures_of(&laid.pages[0].items);
        assert_eq!(pictures.len(), 1, "{pictures:?}");
        assert!(
            (pictures[0].width_pt - 100.0).abs() < 0.001,
            "{:?}",
            pictures[0]
        );
        let Fill::Picture { crop, .. } = fill_of(&laid.pages[0]) else {
            panic!("the picture is drawn as a shape");
        };
        assert_eq!(*crop, Some([0.1, 0.0, 0.0, 0.0]));
    }

    #[test]
    fn pictures_in_a_group_draw_under_the_group_transform() {
        let picture = |id: &str, embed: &str, x: &str| {
            format!(
                "<p:pic><p:nvPicPr><p:cNvPr id=\"{id}\" name=\"Picture {id}\"/></p:nvPicPr>\
                 <p:blipFill><a:blip r:embed=\"{embed}\"/><a:stretch><a:fillRect/></a:stretch></p:blipFill>\
                 <p:spPr><a:xfrm><a:off x=\"{x}\" y=\"0\"/>\
                 <a:ext cx=\"1270000\" cy=\"635000\"/></a:xfrm></p:spPr></p:pic>"
            )
        };
        let shapes = format!(
            "<p:grpSp><p:nvGrpSpPr><p:cNvPr id=\"1\" name=\"Group\"/><p:cNvGrpSpPr/><p:nvPr/>\
             </p:nvGrpSpPr><p:grpSpPr><a:xfrm rot=\"5400000\"><a:off x=\"0\" y=\"0\"/>\
             <a:ext cx=\"2540000\" cy=\"1270000\"/><a:chOff x=\"0\" y=\"0\"/>\
             <a:chExt cx=\"2540000\" cy=\"1270000\"/></a:xfrm></p:grpSpPr>{}{}</p:grpSp>",
            picture("2", "rId1", "0"),
            picture("3", "rId2", "1270000"),
        );
        let relationships = format!(
            "<Relationships xmlns=\"{REL}\">\
             <Relationship Id=\"rId1\" Type=\"{R}/image\" Target=\"../media/image1.png\"/>\
             <Relationship Id=\"rId2\" Type=\"{R}/image\" Target=\"../media/image2.png\"/>\
             </Relationships>"
        );
        let parts = deck(
            WIDESCREEN,
            &shapes,
            &[
                (
                    "ppt/slides/_rels/slide1.xml.rels",
                    relationships.into_bytes(),
                ),
                ("ppt/media/image1.png", png()),
                ("ppt/media/image2.png", png()),
            ],
        );
        let laid = laid_out(&parts, Faces::carried()).expect("it renders");
        let pictures = pictures_of(&laid.pages[0].items);
        assert_eq!(pictures.len(), 2, "{pictures:?}");
        for picture in &pictures {
            assert!((picture.rotation_deg - 90.0).abs() < 0.001, "{picture:?}");
            assert!((picture.x_pt - 100.0).abs() < 0.001, "{picture:?}");
            assert!((picture.width_pt - 50.0).abs() < 0.001, "{picture:?}");
            assert!((picture.height_pt - 100.0).abs() < 0.001, "{picture:?}");
        }
        assert!((pictures[0].y_pt + 50.0).abs() < 0.001, "{:?}", pictures[0]);
        assert!((pictures[1].y_pt - 50.0).abs() < 0.001, "{:?}", pictures[1]);
    }

    #[test]
    fn a_webp_picture_is_drawn_and_embedded() {
        let shapes = "<p:pic><p:nvPicPr><p:cNvPr id=\"2\" name=\"Picture 0\"/></p:nvPicPr>\
             <p:blipFill><a:blip r:embed=\"rId1\"/><a:stretch><a:fillRect/></a:stretch></p:blipFill>\
             <p:spPr><a:xfrm><a:off x=\"0\" y=\"0\"/><a:ext cx=\"1270000\" cy=\"635000\"/>\
             </a:xfrm></p:spPr></p:pic>";
        let relationships = format!(
            "<Relationships xmlns=\"{REL}\"><Relationship Id=\"rId1\" Type=\"{R}/image\" \
             Target=\"../media/image1.webp\"/></Relationships>"
        );
        let parts = deck(
            WIDESCREEN,
            shapes,
            &[
                (
                    "ppt/slides/_rels/slide1.xml.rels",
                    relationships.into_bytes(),
                ),
                (
                    "ppt/media/image1.webp",
                    crate::test_support::build::webp_picture(),
                ),
            ],
        );
        let laid = laid_out(&parts, Faces::carried()).expect("it renders");
        let Fill::Picture { picture, .. } = fill_of(&laid.pages[0]) else {
            panic!("the picture is drawn as a shape");
        };
        assert_eq!(picture.format(), crate::picture::Format::Webp);
        assert_eq!(pictures_of(&laid.pages[0].items).len(), 1);
        assert_eq!(laid.pages[0].report.unshown.count(UnshownKind::Picture), 0);
        let rendered =
            crate::render::finish::finish(crate::vocabulary::Family::Pptx, laid, |pages, fit| {
                crate::render::draw::draw_pages(
                    pages,
                    fit,
                    vocabulary().reading.raster_long_side_px,
                    vocabulary().reading.raster_max_scale,
                    Faces::carried(),
                )
            });
        let crate::render::Rendered::Pages { pages, .. } = rendered else {
            panic!("the deck renders");
        };
        let picture = &pages[0].picture.as_ref().expect("a page picture").rgba;
        assert!(
            picture.chunks(4).any(|pixel| pixel[..3] != [255, 255, 255]),
            "the WebP picture draws its ink"
        );
    }

    #[test]
    fn a_vector_drawing_without_a_bitmap_preview_is_a_page_picture_loss() {
        // A metafile the package holds is placed by its frame; with no embedded bitmap preview it
        // cannot be drawn, so the page names it as the picture it is and the document counts nothing.
        let shapes = "<p:pic><p:nvPicPr><p:cNvPr id=\"2\" name=\"Picture 0\"/></p:nvPicPr>\
             <p:blipFill><a:blip r:embed=\"rId1\"/></p:blipFill>\
             <p:spPr><a:xfrm><a:off x=\"0\" y=\"0\"/><a:ext cx=\"1270000\" cy=\"635000\"/>\
             </a:xfrm></p:spPr></p:pic>";
        let relationships = format!(
            "<Relationships xmlns=\"{REL}\"><Relationship Id=\"rId1\" Type=\"{R}/image\" \
             Target=\"../media/image1.emf\"/></Relationships>"
        );
        let parts = deck(
            WIDESCREEN,
            shapes,
            &[
                (
                    "ppt/slides/_rels/slide1.xml.rels",
                    relationships.into_bytes(),
                ),
                ("ppt/media/image1.emf", b"an EMF".to_vec()),
            ],
        );
        let laid = laid_out(&parts, Faces::carried()).expect("it renders");
        assert_eq!(laid.pages[0].report.unshown.count(UnshownKind::Drawing), 0);
        assert_eq!(laid.pages[0].report.unshown.count(UnshownKind::Picture), 1);
        assert!(laid.unshown.is_empty(), "{:?}", laid.unshown);
    }

    #[test]
    fn a_vector_drawing_the_package_does_not_hold_is_a_page_drawing() {
        // The frame holds a drawing the package lacks: the census has no part to count, so the page
        // that names it states the loss.
        let shapes = "<p:pic><p:nvPicPr><p:cNvPr id=\"2\" name=\"Picture 0\"/></p:nvPicPr>\
             <p:blipFill><a:blip r:embed=\"rId1\"/></p:blipFill>\
             <p:spPr><a:xfrm><a:off x=\"0\" y=\"0\"/><a:ext cx=\"1270000\" cy=\"635000\"/>\
             </a:xfrm></p:spPr></p:pic>";
        let relationships = format!(
            "<Relationships xmlns=\"{REL}\"><Relationship Id=\"rId1\" Type=\"{R}/image\" \
             Target=\"../media/missing.emf\"/></Relationships>"
        );
        let parts = deck(
            WIDESCREEN,
            shapes,
            &[(
                "ppt/slides/_rels/slide1.xml.rels",
                relationships.into_bytes(),
            )],
        );
        let laid = laid_out(&parts, Faces::carried()).expect("it renders");
        assert_eq!(
            laid.pages[0].report.unshown.count(UnshownKind::MissingPart),
            1
        );
        assert_eq!(
            laid.pages[0].report.unshown.drawn(),
            ["1 frame whose part is not drawn"],
            "{:?}",
            laid.pages[0].report.unshown
        );
        assert!(laid.unshown.is_empty(), "{:?}", laid.unshown);
    }

    #[test]
    fn a_picture_whose_media_part_is_absent_is_named() {
        let shapes = "<p:pic><p:nvPicPr><p:cNvPr id=\"2\" name=\"Picture 0\"/></p:nvPicPr>\
             <p:blipFill><a:blip r:embed=\"rId1\"/></p:blipFill>\
             <p:spPr><a:xfrm><a:off x=\"0\" y=\"0\"/><a:ext cx=\"1270000\" cy=\"635000\"/>\
             </a:xfrm></p:spPr></p:pic>";
        let relationships = format!(
            "<Relationships xmlns=\"{REL}\"><Relationship Id=\"rId1\" Type=\"{R}/image\" \
             Target=\"../media/missing.png\"/></Relationships>"
        );
        let parts = deck(
            WIDESCREEN,
            shapes,
            &[(
                "ppt/slides/_rels/slide1.xml.rels",
                relationships.into_bytes(),
            )],
        );
        let laid = laid_out(&parts, Faces::carried()).expect("it renders");
        assert_eq!(laid.pages[0].report.unshown.count(UnshownKind::Picture), 1);
        assert!(
            pictures_of(&laid.pages[0].items).is_empty(),
            "a picture the page names as not drawn is not also reported as drawn"
        );
    }

    #[test]
    fn a_hidden_slide_has_no_page_and_is_named() {
        // The page-layout comparison draws no slide the deck marks hidden, so the deck is one page
        // shorter: an empty page handed back would put the engine a page ahead of it for ever.
        let mut parts = deck(WIDESCREEN, "", &[]);
        for (name, bytes) in &mut parts {
            if name == "ppt/slides/slide1.xml" {
                *bytes = slide("")
                    .replace("<p:sld ", "<p:sld show=\"0\" ")
                    .into_bytes();
            }
        }
        let laid = laid_out(&parts, Faces::carried()).expect("it renders");
        assert!(laid.pages.is_empty(), "a hidden slide is not a page");
        assert_eq!(laid.unshown, ["slide 1 is hidden; it is not drawn"]);
    }

    #[test]
    fn a_slide_part_the_deck_s_own_list_does_not_name_is_named_by_its_part() {
        // The list is the deck's statement of its slides, so a part it does not name is not drawn —
        // and it is named by the part, because numbering it by its file would give two slides one
        // number.
        let mut parts = deck(WIDESCREEN, "", &[]);
        parts.push((
            "ppt/slides/slide7.xml".to_string(),
            slide(
                "<p:sp><p:spPr><a:xfrm><a:off x=\"0\" y=\"0\"/><a:ext cx=\"100\" cy=\"100\"/>\
                   </a:xfrm></p:spPr></p:sp>",
            )
            .into_bytes(),
        ));
        let laid = laid_out(&parts, Faces::carried()).expect("it renders");
        assert_eq!(laid.pages.len(), 1);
        assert_eq!(
            laid.unshown,
            [
                "the deck holds a slide part `ppt/slides/slide7.xml` its own list does not name; it is \
              not drawn"
            ]
        );
    }

    #[test]
    fn an_object_and_a_diagram_are_named_on_their_page_and_not_at_document_level() {
        let frame = |uri: &str, body: &str| {
            format!(
                "<p:graphicFrame><p:xfrm><a:off x=\"0\" y=\"0\"/>\
                 <a:ext cx=\"1270000\" cy=\"635000\"/></p:xfrm><a:graphic>\
                 <a:graphicData uri=\"{uri}\">{body}</a:graphicData></a:graphic></p:graphicFrame>"
            )
        };
        let shapes = format!(
            "{}{}",
            frame(
                &format!("{P}/ole"),
                "<p:oleObj r:id=\"rId9\" imgW=\"100\" imgH=\"100\"/>"
            ),
            frame(
                &format!("{A}/diagram"),
                "<dgm:relIds xmlns:dgm=\"http://schemas.openxmlformats.org/drawingml/2006/diagram\" \
                 r:dm=\"rId7\"/>"
            ),
        );
        let relationships = format!(
            "<Relationships xmlns=\"{REL}\">\
             <Relationship Id=\"rId9\" Type=\"{R}/oleObject\" \
             Target=\"../embeddings/oleObject1.bin\"/>\
             <Relationship Id=\"rId7\" Type=\"{R}/diagram\" \
             Target=\"../diagrams/data1.xml\"/></Relationships>"
        );
        let parts = deck(
            WIDESCREEN,
            &shapes,
            &[
                (
                    "ppt/slides/_rels/slide1.xml.rels",
                    relationships.into_bytes(),
                ),
                ("ppt/embeddings/oleObject1.bin", b"x".to_vec()),
                (
                    "ppt/diagrams/data1.xml",
                    br#"<dgm:dataModel xmlns:dgm="http://schemas.openxmlformats.org/drawingml/2006/diagram"/>"#
                        .to_vec(),
                ),
            ],
        );
        let laid = laid_out(&parts, Faces::carried()).expect("it renders");
        let page = &laid.pages[0];
        assert_eq!(page.report.unshown.count(UnshownKind::Object), 1);
        assert_eq!(page.report.unshown.count(UnshownKind::Diagram), 1);
        assert!(laid.unshown.is_empty(), "{:?}", laid.unshown);
    }

    #[test]
    fn an_object_whose_own_part_is_absent_is_no_object_and_its_preview_is_drawn() {
        // The document names the frame as an object's, but the package holds no object part: there is
        // no object to count, so the preview is a picture like any other and the page draws it.
        let shapes = format!(
            "<p:graphicFrame><p:xfrm><a:off x=\"0\" y=\"0\"/>\
             <a:ext cx=\"1270000\" cy=\"635000\"/></p:xfrm><a:graphic>\
             <a:graphicData uri=\"{P}/ole\">\
             <p:oleObj r:id=\"rId9\" imgW=\"100\" imgH=\"100\"><p:embed/>\
             <p:pic><p:nvPicPr><p:cNvPr id=\"3\" name=\"Preview\"/></p:nvPicPr>\
             <p:blipFill><a:blip r:embed=\"rId8\"/></p:blipFill>\
             <p:spPr><a:xfrm><a:off x=\"0\" y=\"0\"/><a:ext cx=\"1270000\" cy=\"635000\"/>\
             </a:xfrm></p:spPr></p:pic></p:oleObj>\
             </a:graphicData></a:graphic></p:graphicFrame>"
        );
        let relationships = format!(
            "<Relationships xmlns=\"{REL}\">\
             <Relationship Id=\"rId8\" Type=\"{R}/image\" Target=\"../media/preview.png\"/>\
             <Relationship Id=\"rId9\" Type=\"{R}/oleObject\" \
             Target=\"../embeddings/oleObject1.bin\"/></Relationships>"
        );
        let parts = deck(
            WIDESCREEN,
            &shapes,
            &[
                (
                    "ppt/slides/_rels/slide1.xml.rels",
                    relationships.into_bytes(),
                ),
                ("ppt/media/preview.png", crate::test_support::build::png()),
            ],
        );
        let laid = laid_out(&parts, Faces::carried()).expect("it renders");
        assert_eq!(
            pictures_of(&laid.pages[0].items).len(),
            1,
            "the preview is drawn"
        );
        assert!(laid.unshown.is_empty(), "{:?}", laid.unshown);
        assert_eq!(laid.pages[0].report.unshown.drawn(), Vec::<String>::new());
    }

    #[test]
    fn a_graphic_frame_holding_a_picture_draws_it() {
        // A frame holding a picture is a picture, not a shape this arm does not draw.
        let shapes = format!(
            "<p:graphicFrame><p:xfrm><a:off x=\"0\" y=\"0\"/>\
             <a:ext cx=\"1270000\" cy=\"635000\"/></p:xfrm><a:graphic>\
             <a:graphicData uri=\"{A}/picture\">\
             <p:pic><p:nvPicPr><p:cNvPr id=\"3\" name=\"Picture\"/></p:nvPicPr>\
             <p:blipFill><a:blip r:embed=\"rId8\"/></p:blipFill>\
             <p:spPr><a:xfrm><a:off x=\"0\" y=\"0\"/><a:ext cx=\"1270000\" cy=\"635000\"/>\
             </a:xfrm></p:spPr></p:pic>\
             </a:graphicData></a:graphic></p:graphicFrame>"
        );
        let relationships = format!(
            "<Relationships xmlns=\"{REL}\">\
             <Relationship Id=\"rId8\" Type=\"{R}/image\" Target=\"../media/picture.png\"/>\
             </Relationships>"
        );
        let parts = deck(
            WIDESCREEN,
            &shapes,
            &[
                (
                    "ppt/slides/_rels/slide1.xml.rels",
                    relationships.into_bytes(),
                ),
                ("ppt/media/picture.png", crate::test_support::build::png()),
            ],
        );
        let laid = laid_out(&parts, Faces::carried()).expect("it renders");
        assert_eq!(pictures_of(&laid.pages[0].items).len(), 1);
        assert_eq!(laid.pages[0].report.unshown.drawn(), Vec::<String>::new());
        assert!(laid.unshown.is_empty(), "{:?}", laid.unshown);
    }

    /// A deck of one empty slide, its presentation stating `size`: the size is what the test reads.
    fn sized_deck(size: &str) -> Vec<(String, Vec<u8>)> {
        let presentation = format!(
            "<p:presentation xmlns:a=\"{A}\" xmlns:r=\"{R}\" xmlns:p=\"{P}\">\
             <p:sldIdLst><p:sldId id=\"256\" r:id=\"rId2\"/></p:sldIdLst>\
             <p:sldSz {size}/></p:presentation>"
        );
        let relationships = format!(
            "<Relationships xmlns=\"{REL}\"><Relationship Id=\"rId2\" Type=\"{R}/slide\" \
             Target=\"slides/slide1.xml\"/></Relationships>"
        );
        vec![
            (PRESENTATION.to_string(), presentation.into_bytes()),
            (
                "ppt/_rels/presentation.xml.rels".to_string(),
                relationships.into_bytes(),
            ),
            ("ppt/slides/slide1.xml".to_string(), slide("").into_bytes()),
        ]
    }

    #[test]
    fn an_embedded_object_s_preview_is_the_object_not_a_drawing_of_its_own() {
        // The object's preview image is a vector part the census would otherwise count as a drawing:
        // the page names the object once, and its preview is neither a drawing nor a document loss.
        let shapes = format!(
            "<p:graphicFrame><p:xfrm><a:off x=\"0\" y=\"0\"/>\
             <a:ext cx=\"1270000\" cy=\"635000\"/></p:xfrm><a:graphic>\
             <a:graphicData uri=\"{P}/ole\">\
             <p:oleObj r:id=\"rId9\" imgW=\"100\" imgH=\"100\"><p:embed/>\
             <p:pic><p:nvPicPr><p:cNvPr id=\"3\" name=\"Preview\"/></p:nvPicPr>\
             <p:blipFill><a:blip r:embed=\"rId8\"/></p:blipFill>\
             <p:spPr><a:xfrm><a:off x=\"0\" y=\"0\"/><a:ext cx=\"1270000\" cy=\"635000\"/>\
             </a:xfrm></p:spPr></p:pic></p:oleObj>\
             </a:graphicData></a:graphic></p:graphicFrame>"
        );
        let relationships = format!(
            "<Relationships xmlns=\"{REL}\">\
             <Relationship Id=\"rId8\" Type=\"{R}/image\" Target=\"../media/preview.emf\"/>\
             <Relationship Id=\"rId9\" Type=\"{R}/oleObject\" \
             Target=\"../embeddings/oleObject1.bin\"/></Relationships>"
        );
        let parts = deck(
            WIDESCREEN,
            &shapes,
            &[
                (
                    "ppt/slides/_rels/slide1.xml.rels",
                    relationships.into_bytes(),
                ),
                ("ppt/media/preview.emf", b"an EMF".to_vec()),
                ("ppt/embeddings/oleObject1.bin", b"x".to_vec()),
            ],
        );
        let laid = laid_out(&parts, Faces::carried()).expect("it renders");
        let page = &laid.pages[0];
        assert_eq!(page.report.unshown.count(UnshownKind::Object), 1);
        assert_eq!(page.report.unshown.count(UnshownKind::Drawing), 0);
        assert!(
            page.report.notes.iter().any(|note| {
                *note == vocabulary().marks.get("render_object_preview_undecodable")
            }),
            "{:?}",
            page.report.notes
        );
        assert!(laid.unshown.is_empty(), "{:?}", laid.unshown);
    }

    #[test]
    fn a_hidden_slide_s_object_preview_is_still_the_object_not_a_drawing_of_its_own() {
        // No page is drawn for a hidden slide, but the package still holds that slide's object and
        // its preview image: the census counts the object once, and must not count the preview as a
        // drawing of its own just because no page recorded it.
        let object = format!(
            "<p:graphicFrame><p:xfrm><a:off x=\"0\" y=\"0\"/>\
             <a:ext cx=\"1270000\" cy=\"635000\"/></p:xfrm><a:graphic>\
             <a:graphicData uri=\"{P}/ole\">\
             <p:oleObj r:id=\"rId9\" imgW=\"100\" imgH=\"100\"><p:embed/>\
             <p:pic><p:nvPicPr><p:cNvPr id=\"3\" name=\"Preview\"/></p:nvPicPr>\
             <p:blipFill><a:blip r:embed=\"rId8\"/></p:blipFill>\
             <p:spPr><a:xfrm><a:off x=\"0\" y=\"0\"/><a:ext cx=\"1270000\" cy=\"635000\"/>\
             </a:xfrm></p:spPr></p:pic></p:oleObj>\
             </a:graphicData></a:graphic></p:graphicFrame>"
        );
        let presentation = format!(
            "<p:presentation xmlns:a=\"{A}\" xmlns:r=\"{R}\" xmlns:p=\"{P}\">\
             <p:sldIdLst><p:sldId id=\"256\" r:id=\"rId2\"/><p:sldId id=\"257\" r:id=\"rId3\"/>\
             </p:sldIdLst><p:sldSz cx=\"{cx}\" cy=\"{cy}\"/></p:presentation>",
            cx = WIDESCREEN.0,
            cy = WIDESCREEN.1,
        );
        let deck_relationships = format!(
            "<Relationships xmlns=\"{REL}\">\
             <Relationship Id=\"rId2\" Type=\"{R}/slide\" Target=\"slides/slide1.xml\"/>\
             <Relationship Id=\"rId3\" Type=\"{R}/slide\" Target=\"slides/slide2.xml\"/>\
             </Relationships>"
        );
        let slide_relationships = format!(
            "<Relationships xmlns=\"{REL}\">\
             <Relationship Id=\"rId8\" Type=\"{R}/image\" Target=\"../media/preview.emf\"/>\
             <Relationship Id=\"rId9\" Type=\"{R}/oleObject\" \
             Target=\"../embeddings/oleObject1.bin\"/></Relationships>"
        );
        let parts = vec![
            (PRESENTATION.to_string(), presentation.into_bytes()),
            (
                "ppt/_rels/presentation.xml.rels".to_string(),
                deck_relationships.into_bytes(),
            ),
            ("ppt/slides/slide1.xml".to_string(), slide("").into_bytes()),
            (
                "ppt/slides/slide2.xml".to_string(),
                slide(&object)
                    .replace("<p:sld ", "<p:sld show=\"0\" ")
                    .into_bytes(),
            ),
            (
                "ppt/slides/_rels/slide2.xml.rels".to_string(),
                slide_relationships.into_bytes(),
            ),
            ("ppt/media/preview.emf".to_string(), b"an EMF".to_vec()),
            ("ppt/embeddings/oleObject1.bin".to_string(), b"x".to_vec()),
        ];
        let laid = laid_out(&parts, Faces::carried()).expect("it renders");
        assert_eq!(laid.pages.len(), 1, "only the visible slide is a page");
        let lines: Vec<&str> = laid.unshown.iter().map(String::as_str).collect();
        assert!(
            lines.iter().any(|line| line.contains("hidden")),
            "the hidden slide is the one holding the object: {lines:?}"
        );
        assert_eq!(
            lines
                .iter()
                .filter(|line| line.contains("embedded object part"))
                .count(),
            1,
            "{lines:?}"
        );
        assert!(
            lines.iter().all(|line| !line.contains("embedded drawing")),
            "the object's preview is not a drawing of its own: {lines:?}"
        );
        assert_eq!(laid.pages[0].report.unshown.count(UnshownKind::Drawing), 0);
        assert_eq!(laid.pages[0].report.unshown.count(UnshownKind::Object), 0);
    }

    #[test]
    fn a_slide_size_stating_only_cx_honours_it_and_names_the_height() {
        // The width is the deck's own and the height is the default page's; the notes name the axis
        // the deck did not state rather than saying it stated a size that is no number.
        let laid = laid_out(&sized_deck("cx=\"12192000\""), Faces::carried()).expect("it renders");
        let page = &laid.pages[0];
        assert!(
            (page.geometry.width_pt - 960.0).abs() < 0.01,
            "{}",
            page.geometry.width_pt
        );
        assert!(
            (page.geometry.height_pt - default_slide_size().height).abs() < 0.01,
            "{}",
            page.geometry.height_pt
        );
        assert_eq!(
            laid.notes,
            [format!(
                "the deck states a slide width of 960 points but no height; the height is drawn at \
                 the default page's {} points",
                super::super::mark_value(default_slide_size().height)
            )]
        );
        assert!(laid.unshown.is_empty(), "{:?}", laid.unshown);
    }

    #[test]
    fn a_slide_size_stating_a_width_that_is_no_positive_number_names_the_width_and_the_default() {
        // A stated axis this arm cannot draw is named, not silently replaced by the default: the
        // other axis is still the deck's own.
        for invalid in ["wide", "0", "-100"] {
            let laid = laid_out(
                &sized_deck(&format!("cx=\"{invalid}\" cy=\"6858000\"")),
                Faces::carried(),
            )
            .expect("it renders");
            let page = &laid.pages[0];
            assert!(
                (page.geometry.width_pt - default_slide_size().width).abs() < 0.01,
                "{}",
                page.geometry.width_pt
            );
            assert!(
                (page.geometry.height_pt - 540.0).abs() < 0.01,
                "{}",
                page.geometry.height_pt
            );
            assert_eq!(
                laid.notes,
                [format!(
                    "the deck states a slide width that is not a positive number of points; the \
                     width is drawn at the default page's {} points",
                    super::super::mark_value(default_slide_size().width)
                )]
            );
            assert!(laid.unshown.is_empty(), "{:?}", laid.unshown);
        }
    }

    #[test]
    fn a_slide_size_stating_an_invalid_axis_and_leaving_the_other_out_names_both() {
        for size in ["cx=\"0\"", "cy=\"-100\""] {
            let laid = laid_out(&sized_deck(size), Faces::carried()).expect("it renders");
            let page = &laid.pages[0];
            assert!(
                (page.geometry.width_pt - default_slide_size().width).abs() < 0.01,
                "{}",
                page.geometry.width_pt
            );
            assert!(
                (page.geometry.height_pt - default_slide_size().height).abs() < 0.01,
                "{}",
                page.geometry.height_pt
            );
            assert_eq!(laid.notes.len(), 2, "{:?}", laid.notes);
            assert!(
                laid.notes
                    .iter()
                    .any(|line| line.contains("not a positive number"))
            );
            assert!(
                laid.notes
                    .iter()
                    .any(|line| line.contains("states no slide"))
            );
        }
    }

    #[test]
    fn a_slide_size_stating_both_axes_prints_nothing() {
        let laid = laid_out(&deck(WIDESCREEN, "", &[]), Faces::carried()).expect("it renders");
        assert!(laid.unshown.is_empty(), "{:?}", laid.unshown);
        let page = &laid.pages[0];
        assert!(
            (page.geometry.width_pt - 960.0).abs() < 0.01,
            "{}",
            page.geometry.width_pt
        );
        assert!(
            (page.geometry.height_pt - 540.0).abs() < 0.01,
            "{}",
            page.geometry.height_pt
        );
    }

    #[test]
    fn a_deck_stating_no_slide_size_is_drawn_at_the_assumed_default_and_named() {
        let stated = sized_deck("");
        let mut missing = sized_deck("");
        if let Some((_, bytes)) = missing.iter_mut().find(|(name, _)| name == PRESENTATION) {
            *bytes = String::from_utf8(bytes.clone())
                .expect("the presentation is text")
                .replace("<p:sldSz />", "")
                .into_bytes();
        }
        for parts in [stated, missing] {
            let laid = laid_out(&parts, Faces::carried()).expect("it renders");
            let page = &laid.pages[0];
            assert!(
                (page.geometry.width_pt - 720.0).abs() < 0.01,
                "{}",
                page.geometry.width_pt
            );
            assert!(
                (page.geometry.height_pt - 540.0).abs() < 0.01,
                "{}",
                page.geometry.height_pt
            );
            assert_eq!(
                laid.notes,
                [
                    "the deck states no slide size; the page is drawn at the format's assumed \
                 720 by 540 points"
                ]
            );
            assert!(laid.unshown.is_empty(), "{:?}", laid.unshown);
        }
    }

    #[test]
    fn a_slide_part_the_package_does_not_hold_is_named_and_has_no_page() {
        let mut parts = deck(WIDESCREEN, "", &[]);
        parts.retain(|(name, _)| name != "ppt/slides/slide1.xml");
        let laid = laid_out(&parts, Faces::carried()).expect("it renders");
        // A page the renderer cannot produce at all is named as such, never handed back as a blank
        // page, so the deck is one page shorter and the loss is stated.
        assert!(laid.pages.is_empty());
        assert_eq!(
            laid.unshown,
            ["slide 1 is not drawn: the package holds no readable part for it"]
        );
    }

    #[test]
    fn the_nearest_stated_background_is_the_only_one_drawn() {
        let layout = layout(TITLE_STATES, CONTENT_STATES).replace(
            "<p:cSld name=\"Title and Content\">",
            "<p:cSld name=\"Title and Content\"><p:bg><p:bgPr><a:solidFill>\
             <a:srgbClr val=\"0000FF\"/></a:solidFill></p:bgPr></p:bg>",
        );
        let plain = slide("");
        let parts = layout_deck(&layout, &plain);
        let laid = laid_out(&parts, Faces::carried()).expect("it renders");
        assert!(
            matches!(
                fill_of(&laid.pages[0]),
                Fill::Solid(ink)
                    if ink.colour.map(f64::to_bits)
                        == page::colour(Some("0000FF"))
                            .expect("a colour")
                            .map(f64::to_bits)
            ),
            "{:?}",
            fill_of(&laid.pages[0])
        );
        let with_slide = plain.replace(
            "<p:cSld>",
            "<p:cSld><p:bg><p:bgPr><a:solidFill><a:srgbClr val=\"00FF00\"/></a:solidFill>\
             </p:bgPr></p:bg>",
        );
        let parts = layout_deck(&layout, &with_slide);
        let laid = laid_out(&parts, Faces::carried()).expect("it renders");
        let page = &laid.pages[0];
        assert!(
            matches!(
                fill_of(page),
                Fill::Solid(ink)
                    if ink.colour.map(f64::to_bits)
                        == page::colour(Some("00FF00"))
                            .expect("a colour")
                            .map(f64::to_bits)
            ),
            "{:?}",
            fill_of(page)
        );
        assert_eq!(
            page.items
                .iter()
                .filter(|item| matches!(item, Item::Shape(_)))
                .count(),
            1,
            "only the nearest background is drawn"
        );
    }

    #[test]
    fn a_theme_without_a_stated_background_draws_its_first_background_style() {
        let theme = String::from_utf8(theme_part())
            .expect("the theme is text")
            .replace(
                "</a:themeElements>",
                "<a:fmtScheme name=\"Test\"><a:bgFillStyleLst>\
                 <a:solidFill><a:schemeClr val=\"phClr\"/></a:solidFill>\
                 </a:bgFillStyleLst></a:fmtScheme></a:themeElements>",
            );
        let mut parts = layout_deck(&layout(TITLE_STATES, CONTENT_STATES), &slide(""));
        if let Some((_, bytes)) = parts
            .iter_mut()
            .find(|(name, _)| name == "ppt/theme/theme1.xml")
        {
            *bytes = theme.into_bytes();
        }
        let laid = laid_out(&parts, Faces::carried()).expect("it renders");
        let page = &laid.pages[0];
        assert!(
            matches!(
                fill_of(page),
                Fill::Solid(ink) if ink.colour.iter().zip([1.0, 1.0, 1.0]).all(|(got, want)| (*got - want).abs() < 1e-9)
            ),
            "{:?}",
            fill_of(page)
        );
    }

    #[test]
    fn a_background_reference_resolves_its_theme_style_and_colour() {
        let theme = String::from_utf8(theme_part())
            .expect("the theme is text")
            .replace(
                "</a:themeElements>",
                "<a:fmtScheme name=\"Test\"><a:fillStyleLst>\
                 <a:solidFill><a:schemeClr val=\"phClr\"/></a:solidFill></a:fillStyleLst>\
                 <a:bgFillStyleLst>\
                 <a:solidFill><a:schemeClr val=\"phClr\"/></a:solidFill></a:bgFillStyleLst>\
                 </a:fmtScheme></a:themeElements>",
            );
        for (index, slot, expected) in [("1", "accent1", "4472C4"), ("1001", "accent2", "ED7D31")] {
            let layout = layout(TITLE_STATES, CONTENT_STATES).replace(
                "<p:cSld name=\"Title and Content\">",
                &format!(
                    "<p:cSld name=\"Title and Content\"><p:bg><p:bgRef idx=\"{index}\">\
                     <a:schemeClr val=\"{slot}\"/></p:bgRef></p:bg>"
                ),
            );
            let mut parts = layout_deck(&layout, &slide(""));
            if let Some((_, bytes)) = parts
                .iter_mut()
                .find(|(name, _)| name == "ppt/theme/theme1.xml")
            {
                *bytes = theme.clone().into_bytes();
            }
            let laid = laid_out(&parts, Faces::carried()).expect("it renders");
            assert!(
                matches!(
                    fill_of(&laid.pages[0]),
                    Fill::Solid(ink)
                        if ink.colour.map(f64::to_bits)
                            == page::colour(Some(expected))
                                .expect("a colour")
                                .map(f64::to_bits)
                ),
                "{:?}",
                fill_of(&laid.pages[0])
            );
        }
    }

    #[test]
    fn inherited_shapes_draw_in_master_layout_slide_order_and_honour_show_master() {
        let bar = |text: &str| text_box((0, 0, 1_000_000, 500_000), &plain_body(text));
        let master = master().replace("</p:spTree>", &format!("{}</p:spTree>", bar("Masterbar")));
        let layout = layout(TITLE_STATES, CONTENT_STATES)
            .replace("</p:spTree>", &format!("{}</p:spTree>", bar("Layoutbar")));
        let slide = slide(&bar("Slidebar"));
        let parts = layout_deck_in(&master, &layout, &slide);
        let laid = laid_out(&parts, Faces::carried()).expect("it renders");
        let texts: Vec<&str> = laid.pages[0]
            .items
            .iter()
            .filter_map(|item| match item {
                Item::Text(text) => Some(text.text.as_str()),
                _ => None,
            })
            .collect();
        assert_eq!(texts, ["Masterbar", "Layoutbar", "Slidebar"]);
        let hidden = slide.replace("<p:sld ", "<p:sld showMasterSp=\"0\" ");
        let parts = layout_deck_in(&master, &layout, &hidden);
        let laid = laid_out(&parts, Faces::carried()).expect("it renders");
        let texts: Vec<&str> = laid.pages[0]
            .items
            .iter()
            .filter_map(|item| match item {
                Item::Text(text) => Some(text.text.as_str()),
                _ => None,
            })
            .collect();
        assert_eq!(texts, ["Slidebar"]);
    }

    #[test]
    fn a_layout_placeholder_the_slide_fills_is_drawn_once_from_the_slide() {
        let layout = layout(
            &format!("{TITLE_STATES}<a:p>{}</a:p>", run("Layout title", 1_800)),
            CONTENT_STATES,
        );
        let slide = slide(&placeholder_shape(
            r#"<p:ph type="title"/>"#,
            &plain_body("Slide title"),
        ));
        let parts = layout_deck(&layout, &slide);
        let laid = laid_out(&parts, Faces::carried()).expect("it renders");
        let texts: Vec<&str> = laid.pages[0]
            .items
            .iter()
            .filter_map(|item| match item {
                Item::Text(text) => Some(text.text.as_str()),
                _ => None,
            })
            .collect();
        assert_eq!(texts, ["Slide title"]);
    }

    #[test]
    fn a_layout_placeholder_without_a_type_is_matched_by_a_slide_placeholder_without_an_idx() {
        let layout = layout(
            TITLE_STATES,
            &format!(
                "{CONTENT_STATES}<a:p>{}</a:p>",
                run("Layout placeholder text", 2_000)
            ),
        )
        .replace("<p:ph idx=\"1\"/>", "<p:ph/>");
        let slide = slide(&placeholder_shape(
            r#"<p:ph type="body"/>"#,
            &plain_body("Slide body"),
        ));
        let laid = laid_out(&layout_deck(&layout, &slide), Faces::carried()).expect("it renders");
        let texts: Vec<&str> = laid.pages[0]
            .items
            .iter()
            .filter_map(|item| match item {
                Item::Text(text) => Some(text.text.as_str()),
                _ => None,
            })
            .collect();
        assert!(texts.contains(&"Slide body"), "{texts:?}");
        assert!(
            !texts.iter().any(|text| text.contains("Layout placeholder")),
            "the layout placeholder is not drawn a second time: {texts:?}"
        );
    }

    #[test]
    fn a_slide_background_picture_is_drawn_as_the_page_s_first_item() {
        let layout = layout(TITLE_STATES, CONTENT_STATES);
        let picture = slide("").replace(
            "<p:cSld>",
            "<p:cSld><p:bg><p:bgPr><a:blipFill><a:blip r:embed=\"rId2\"/>\
             <a:stretch><a:fillRect/></a:stretch></a:blipFill></p:bgPr></p:bg>",
        );
        let mut parts = layout_deck(&layout, &picture);
        for (name, bytes) in &mut parts {
            if name == "ppt/slides/_rels/slide1.xml.rels" {
                let text = String::from_utf8(bytes.clone())
                    .expect("the relationships are text")
                    .replace(
                        "</Relationships>",
                        &format!(
                            "<Relationship Id=\"rId2\" Type=\"{R}/image\" \
                             Target=\"../media/image1.png\"/></Relationships>"
                        ),
                    );
                *bytes = text.into_bytes();
            }
        }
        parts.push(("ppt/media/image1.png".to_string(), png()));
        let laid = laid_out(&parts, Faces::carried()).expect("it renders");
        let page = &laid.pages[0];
        assert!(matches!(page.items.first(), Some(Item::Shape(_))));
        assert_eq!(pictures_of(&page.items).len(), 1);
        assert_eq!(page.report.unshown.count(UnshownKind::Background), 0);
    }

    #[test]
    fn a_table_placeholder_the_slide_fills_inherits_its_frame_and_suppresses_the_layout_s() {
        let layout = layout(
            TITLE_STATES,
            &format!(
                "{CONTENT_STATES}<a:p>{}</a:p>",
                run("Layout placeholder text", 2_000)
            ),
        );
        let table = format!(
            "<p:graphicFrame><p:nvGraphicFramePr><p:cNvPr id=\"2\" name=\"Table\"/>\
             <p:cNvGraphicFramePr/><p:nvPr><p:ph idx=\"1\"/></p:nvPr></p:nvGraphicFramePr>\
             <a:graphic><a:graphicData uri=\"{A}/table\"><a:tbl><a:tblPr/>\
             <a:tblGrid><a:gridCol w=\"3048000\"/></a:tblGrid>\
             <a:tr h=\"457200\">{}</a:tr></a:tbl></a:graphicData></a:graphic></p:graphicFrame>",
            cell("CellText")
        );
        let slide = slide(&table);
        let parts = layout_deck(&layout, &slide);
        let laid = laid_out(&parts, Faces::carried()).expect("it renders");
        let page = &laid.pages[0];
        let lines = lines_of(&page.items);
        let texts: Vec<&str> = lines.iter().map(|line| line.text.as_str()).collect();
        assert_eq!(texts, ["CellText"]);
        let line = &lines[0];
        assert!((line.x_pt - 73.2).abs() < 0.5, "{line:?}");
        assert!(
            line.y_pt > 143.0,
            "the layout's content frame is inherited: {line:?}"
        );
        assert_eq!(page.report.unshown.count(UnshownKind::ShapeProperty), 0);
    }

    #[test]
    fn a_picture_placeholder_the_slide_fills_inherits_its_frame_and_suppresses_the_layout_s() {
        let layout = layout(
            TITLE_STATES,
            &format!(
                "{CONTENT_STATES}<a:p>{}</a:p>",
                run("Layout placeholder text", 2_000)
            ),
        );
        let picture = "<p:pic><p:nvPicPr><p:cNvPr id=\"2\" name=\"Picture\"/>\
             <p:cNvPicPr/><p:nvPr><p:ph idx=\"1\"/></p:nvPr></p:nvPicPr>\
             <p:blipFill><a:blip r:embed=\"rId2\"/></p:blipFill></p:pic>";
        let mut parts = layout_deck(&layout, &slide(picture));
        for (name, bytes) in &mut parts {
            if name == "ppt/slides/_rels/slide1.xml.rels" {
                let text = String::from_utf8(bytes.clone())
                    .expect("the relationships are text")
                    .replace(
                        "</Relationships>",
                        &format!(
                            "<Relationship Id=\"rId2\" Type=\"{R}/image\" \
                             Target=\"../media/image1.png\"/></Relationships>"
                        ),
                    );
                *bytes = text.into_bytes();
            }
        }
        parts.push(("ppt/media/image1.png".to_string(), png()));
        let laid = laid_out(&parts, Faces::carried()).expect("it renders");
        let page = &laid.pages[0];
        assert!(
            lines_of(&page.items).is_empty(),
            "the layout's text is suppressed"
        );
        let pictures = pictures_of(&page.items);
        assert_eq!(pictures.len(), 1);
        assert!((pictures[0].x_pt - 66.0).abs() < 0.5, "{:?}", pictures[0]);
        assert!((pictures[0].y_pt - 143.75).abs() < 0.5, "{:?}", pictures[0]);
        assert_eq!(page.report.unshown.count(UnshownKind::Picture), 0);
    }

    #[test]
    fn an_inherited_footer_placeholder_draws_only_when_the_master_enables_it() {
        let footer = placeholder_shape(r#"<p:ph type="ftr"/>"#, &plain_body("Footer"));
        let master_with_footer = |flag: &str| {
            master()
                .replace("</p:spTree>", &format!("{footer}</p:spTree>"))
                .replace(
                    "<p:txStyles>",
                    &format!("<p:hf ftr=\"{flag}\"/><p:txStyles>"),
                )
        };
        let layout = layout(TITLE_STATES, CONTENT_STATES);
        let slide = slide("");
        for (flag, expected) in [("1", vec!["Footer"]), ("0", vec![])] {
            let parts = layout_deck_in(&master_with_footer(flag), &layout, &slide);
            let laid = laid_out(&parts, Faces::carried()).expect("it renders");
            let texts: Vec<&str> = laid.pages[0]
                .items
                .iter()
                .filter_map(|item| match item {
                    Item::Text(text) => Some(text.text.as_str()),
                    _ => None,
                })
                .collect();
            assert_eq!(texts, expected, "ftr={flag}");
        }
    }

    #[test]
    fn a_placeholder_no_part_frames_is_drawn_in_a_default_area_and_noted() {
        let shapes = "<p:sp><p:nvSpPr><p:cNvPr id=\"2\" name=\"Title 1\"/>\
             <p:nvPr><p:ph type=\"title\"/></p:nvPr></p:nvSpPr>\
             <p:txBody><a:bodyPr/><a:p><a:r><a:rPr lang=\"en-US\" sz=\"2800\"/>\
             <a:t>Agenda</a:t></a:r></a:p></p:txBody></p:sp>";
        let laid = laid_out(&deck(WIDESCREEN, shapes, &[]), Faces::carried()).expect("it renders");
        let page = &laid.pages[0];
        // The text is drawn where the placeholder's kind puts it, so nothing was lost — but where it
        // stands is not what the document stated, so the answer's notes say so rather than a report.
        let lines = lines_of(&page.items);
        assert_eq!(lines.len(), 1);
        assert_eq!(page.defaulted(), 1);
        assert!(
            page.report.unshown.drawn().is_empty(),
            "{:?}",
            page.report.unshown
        );
        // The engine places an unframed title in `TITLE_PLACE`'s band of the page, which the writer
        // states in EMU: a regression to another frame would put the line outside it.
        let (x, y, width, height) = crate::deck::TITLE_PLACE;
        let (page_width, page_height) = (960.0, 540.0);
        assert!(
            (page_width * x..=page_width * (x + width)).contains(&lines[0].x_pt),
            "{}",
            lines[0].x_pt
        );
        assert!(
            (page_height * y..=page_height * (y + height)).contains(&lines[0].y_pt),
            "{}",
            lines[0].y_pt
        );
    }

    #[test]
    fn a_sub_title_placeholder_takes_the_master_s_other_style() {
        // Which of the master's three text styles a placeholder's text takes is not the family
        // question the master-placeholder lookup asks: a subtitle is body text for framing, but the
        // format states its text through `p:otherStyle`, as it does a chart's or a table's
        // placeholder. The master here states 12 pt there and 22 pt for body text.
        let master = master().replace(
            r"<p:otherStyle><a:lvl1pPr><a:defRPr/></a:lvl1pPr></p:otherStyle>",
            r#"<p:otherStyle><a:lvl1pPr><a:defRPr sz="1200"/></a:lvl1pPr></p:otherStyle>"#,
        );
        let layout = layout(TITLE_STATES, BARE_STATES)
            .replace(r#"<p:ph idx="1"/>"#, r#"<p:ph idx="1" type="subTitle"/>"#);
        let shapes = placeholder_shape(
            r#"<p:ph idx="1" type="subTitle"/>"#,
            &plain_body("Subtitle"),
        );
        let parts = layout_deck_in(&master, &layout, &slide(&shapes));
        let laid = laid_out(&parts, Faces::carried()).expect("it renders");
        let subtitle = text_of(&laid.pages[0], "Subtitle");
        assert!(
            (subtitle.geometry.size_pt - 12.0).abs() < 0.01,
            "{}",
            subtitle.geometry.size_pt
        );
    }

    #[test]
    fn a_placeholder_stating_both_an_idx_and_a_title_type_is_placed_in_the_title_band() {
        // A placeholder may state both; the writer reads its kind from the type, so the renderer
        // places it in the title's band rather than in the content area the `idx` would name.
        let shapes = "<p:sp><p:nvSpPr><p:cNvPr id=\"2\" name=\"Title 1\"/>\
             <p:nvPr><p:ph idx=\"1\" type=\"title\"/></p:nvPr></p:nvSpPr>\
             <p:txBody><a:bodyPr/><a:p><a:r><a:rPr lang=\"en-US\" sz=\"2800\"/>\
             <a:t>Agenda</a:t></a:r></a:p></p:txBody></p:sp>";
        let laid = laid_out(&deck(WIDESCREEN, shapes, &[]), Faces::carried()).expect("it renders");
        let page = &laid.pages[0];
        let lines = lines_of(&page.items);
        assert_eq!(lines.len(), 1);
        let (_, y, _, height) = crate::deck::TITLE_PLACE;
        assert!(
            (540.0 * y..=540.0 * (y + height)).contains(&lines[0].y_pt),
            "{}",
            lines[0].y_pt
        );
        let (_, content_y, _, content_height) = crate::deck::CONTENT_PLACE;
        assert!(
            !(540.0 * content_y..=540.0 * (content_y + content_height)).contains(&lines[0].y_pt),
            "the content area the idx names: {}",
            lines[0].y_pt
        );
    }

    #[test]
    fn an_empty_placeholder_draws_nothing_and_is_not_a_loss() {
        // A placeholder that holds neither text nor decoration draws nothing — and an empty `p:ph`
        // shape is what `add_slide` instantiates a deck's spare content placeholders with, so it is no
        // loss either. An empty body, a body of spaces and one stating no `p:txBody` at all are each
        // the same answer: nothing was drawn, so neither the note nor the count fires. A fill this arm
        // cannot draw is named as a fill.
        let shapes = "<p:sp><p:nvSpPr><p:cNvPr id=\"2\" name=\"Title 1\"/>\
             <p:nvPr><p:ph type=\"title\"/></p:nvPr></p:nvSpPr></p:sp>\
             <p:sp><p:nvSpPr><p:cNvPr id=\"3\" name=\"Title 2\"/>\
             <p:nvPr><p:ph type=\"title\"/></p:nvPr></p:nvSpPr>\
             <p:txBody><a:bodyPr/></p:txBody></p:sp>\
             <p:sp><p:nvSpPr><p:cNvPr id=\"4\" name=\"Title 3\"/>\
             <p:nvPr><p:ph type=\"title\"/></p:nvPr></p:nvSpPr>\
             <p:txBody><a:bodyPr/><a:p><a:r><a:t> </a:t></a:r></a:p></p:txBody></p:sp>\
             <p:sp><p:nvSpPr><p:cNvPr id=\"5\" name=\"Title 4\"/>\
             <p:nvPr><p:ph type=\"title\"/></p:nvPr></p:nvSpPr>\
             <p:spPr><a:gradFill/></p:spPr></p:sp>";
        let laid = laid_out(&deck(WIDESCREEN, shapes, &[]), Faces::carried()).expect("it renders");
        let page = &laid.pages[0];
        assert_eq!(page.defaulted(), 0);
        assert_eq!(page.report.unshown.count(UnshownKind::ShapeFill), 1);
        assert_eq!(page.report.unshown.count(UnshownKind::Shape), 0);
        assert!(laid.notes.is_empty(), "{:?}", laid.notes);
    }

    #[test]
    fn an_empty_paragraph_draws_no_bullet() {
        // The layout states a bullet for the content placeholder, and the paragraph states no run at
        // all: it keeps its line height and draws no marker, exactly as the faithful `<a:p/>` does.
        let shapes = placeholder_shape(r#"<p:ph idx="1"/>"#, "<a:bodyPr/><a:p/>");
        let parts = layout_deck(&layout(TITLE_STATES, CONTENT_STATES), &slide(&shapes));
        let laid = laid_out(&parts, Faces::carried()).expect("it renders");
        let page = &laid.pages[0];
        assert!(page.items.is_empty(), "{} items", page.items.len());
        assert_eq!(page.report.unshown.count(UnshownKind::Shape), 0);
        assert_eq!(page.defaulted(), 0);
    }

    #[test]
    fn a_shape_s_solid_fill_is_drawn_behind_its_text() {
        let shapes = "<p:sp><p:nvSpPr><p:cNvPr id=\"2\" name=\"Box\"/></p:nvSpPr>\
             <p:spPr><a:xfrm><a:off x=\"0\" y=\"0\"/><a:ext cx=\"1270000\" cy=\"635000\"/></a:xfrm>\
             <a:solidFill><a:srgbClr val=\"FF0000\"/></a:solidFill></p:spPr>\
             <p:txBody><a:bodyPr/><a:p><a:r><a:rPr lang=\"en-US\" sz=\"1600\"/>\
             <a:t>Filled</a:t></a:r></a:p></p:txBody></p:sp>";
        let parts = deck(WIDESCREEN, shapes, &[]);
        let laid = laid_out(&parts, Faces::carried()).expect("it renders");
        let page = &laid.pages[0];
        let shape = shape_of(page);
        let (left, top, right, bottom) = bounds(&shape.paths[0].segments);
        assert!((left - 0.0).abs() < 0.001, "{left}");
        assert!((top - 0.0).abs() < 0.001, "{top}");
        assert!((right - 100.0).abs() < 0.001, "{right}");
        assert!((bottom - 50.0).abs() < 0.001, "{bottom}");
        assert!(
            matches!(fill_of(page), Fill::Solid(ink)
                if (ink.colour[0] - 1.0).abs() < f64::EPSILON
                    && ink.colour[1].abs() < f64::EPSILON
                    && ink.colour[2].abs() < f64::EPSILON),
            "{:?}",
            fill_of(page)
        );
        assert!(
            lines_of(&laid.pages[0].items)
                .iter()
                .any(|line| line.text == "Filled")
        );
    }

    #[test]
    fn a_table_draws_its_cells_text() {
        let shapes = format!(
            "<p:graphicFrame><p:xfrm><a:off x=\"0\" y=\"0\"/>\
             <a:ext cx=\"6096000\" cy=\"914400\"/></p:xfrm><a:graphic>\
             <a:graphicData uri=\"{A}/table\"><a:tbl><a:tblPr/>\
             <a:tblGrid><a:gridCol w=\"3048000\"/><a:gridCol w=\"3048000\"/></a:tblGrid>\
             <a:tr h=\"457200\">{}{}</a:tr></a:tbl></a:graphicData></a:graphic></p:graphicFrame>",
            cell("Region"),
            cell("Revenue"),
        );
        let laid = laid_out(&deck(WIDESCREEN, &shapes, &[]), Faces::carried()).expect("it renders");
        let page = &laid.pages[0];
        let lines = lines_of(&page.items);
        assert_eq!(lines.len(), 1, "{lines:?}");
        assert_eq!(lines[0].text, "Region Revenue");
        assert!(
            (lines[0].x_pt - DEFAULT_SIDE_INSET_PT).abs() < 0.01,
            "{}",
            lines[0].x_pt
        );
        let revenue = page
            .items
            .iter()
            .find_map(|item| match item {
                Item::Text(text) if text.text == "Revenue" => Some(text),
                _ => None,
            })
            .expect("the second cell's text is drawn");
        assert!(
            (revenue.geometry.x_pt - (240.0 + DEFAULT_SIDE_INSET_PT)).abs() < 0.01,
            "{}",
            revenue.geometry.x_pt
        );
    }

    #[test]
    fn an_unreadable_chart_and_a_frame_naming_none_are_named_chart_on_their_page() {
        // An unreadable chart part is named on the page that holds it, and a frame that names no
        // relationship at all is named there too; neither is a document-level loss.
        let frame = |body: &str| {
            format!(
                "<p:graphicFrame><p:xfrm><a:off x=\"0\" y=\"0\"/>\
                 <a:ext cx=\"6096000\" cy=\"3657600\"/></p:xfrm><a:graphic>\
                 <a:graphicData uri=\"{C}\">{body}</a:graphicData></a:graphic>\
                 </p:graphicFrame>"
            )
        };
        let shapes = format!(
            "{}{}",
            frame(&format!("<c:chart xmlns:c=\"{C}\" r:id=\"rId1\"/>")),
            frame(""),
        );
        let rels = format!(
            "<Relationships xmlns=\"{REL}\"><Relationship Id=\"rId1\" Type=\"{R}/chart\" \
             Target=\"../charts/chart1.xml\"/></Relationships>"
        );
        let chart = format!("<c:chartSpace xmlns:c=\"{C}\"/>");
        let laid = laid_out(
            &deck(
                WIDESCREEN,
                &shapes,
                &[
                    ("ppt/slides/_rels/slide1.xml.rels", rels.into_bytes()),
                    ("ppt/charts/chart1.xml", chart.into_bytes()),
                ],
            ),
            Faces::carried(),
        )
        .expect("it renders");
        let page = &laid.pages[0];
        assert_eq!(page.report.unshown.count(UnshownKind::Chart), 2);
        assert_eq!(page.report.unshown.count(UnshownKind::Shape), 0);
        assert_eq!(page.report.unshown.count(UnshownKind::MissingPart), 0);
        assert!(laid.unshown.is_empty(), "{:?}", laid.unshown);
        assert_eq!(lines_of(&page.items).len(), 0);
        assert_eq!(pictures_of(&page.items).len(), 0);
    }

    #[test]
    fn a_chart_part_the_package_does_not_hold_is_named_on_its_page() {
        let shapes = format!(
            "<p:graphicFrame><p:xfrm><a:off x=\"0\" y=\"0\"/>\
             <a:ext cx=\"6096000\" cy=\"3657600\"/></p:xfrm><a:graphic>\
             <a:graphicData uri=\"{C}\">\
             <c:chart xmlns:c=\"{C}\" r:id=\"rId1\"/></a:graphicData></a:graphic>\
             </p:graphicFrame>"
        );
        let relationships = format!(
            "<Relationships xmlns=\"{REL}\"><Relationship Id=\"rId1\" Type=\"{R}/chart\" \
             Target=\"../charts/gone.xml\"/></Relationships>"
        );
        let parts = deck(
            WIDESCREEN,
            &shapes,
            &[(
                "ppt/slides/_rels/slide1.xml.rels",
                relationships.into_bytes(),
            )],
        );
        let laid = laid_out(&parts, Faces::carried()).expect("it renders");
        let page = &laid.pages[0];
        assert_eq!(page.report.unshown.count(UnshownKind::Chart), 1);
        assert_eq!(page.report.unshown.count(UnshownKind::MissingPart), 0);
        assert!(laid.unshown.is_empty(), "{:?}", laid.unshown);
    }

    #[test]
    fn a_chart_part_the_census_does_not_visit_is_named_on_its_page() {
        let shapes = format!(
            "<p:graphicFrame><p:xfrm><a:off x=\"0\" y=\"0\"/>\
             <a:ext cx=\"6096000\" cy=\"3657600\"/></p:xfrm><a:graphic>\
             <a:graphicData uri=\"{C}\">\
             <c:chart xmlns:c=\"{C}\" r:id=\"rId1\"/></a:graphicData></a:graphic>\
             </p:graphicFrame>"
        );
        let relationships = format!(
            "<Relationships xmlns=\"{REL}\"><Relationship Id=\"rId1\" Type=\"{R}/chart\" \
             Target=\"../chart/chart1.xml\"/></Relationships>"
        );
        let parts = deck(
            WIDESCREEN,
            &shapes,
            &[
                (
                    "ppt/slides/_rels/slide1.xml.rels",
                    relationships.into_bytes(),
                ),
                (
                    "ppt/chart/chart1.xml",
                    format!("<c:chartSpace xmlns:c=\"{C}\"/>").into_bytes(),
                ),
            ],
        );
        let laid = laid_out(&parts, Faces::carried()).expect("it renders");
        let page = &laid.pages[0];
        assert_eq!(page.report.unshown.count(UnshownKind::Chart), 1);
        assert_eq!(page.report.unshown.count(UnshownKind::MissingPart), 0);
        assert!(laid.unshown.is_empty(), "{:?}", laid.unshown);
    }

    #[test]
    fn a_picture_stating_no_frame_is_named_as_the_picture_it_is() {
        // A picture naming no placeholder inherits no frame, so it cannot be placed and is named as
        // the picture it holds rather than as a shape.
        let shapes = "<p:pic><p:nvPicPr><p:cNvPr id=\"2\" name=\"Picture\"/></p:nvPicPr>\
             <p:blipFill><a:blip r:embed=\"rId1\"/></p:blipFill></p:pic>";
        let relationships = format!(
            "<Relationships xmlns=\"{REL}\"><Relationship Id=\"rId1\" Type=\"{R}/image\" \
             Target=\"../media/image1.png\"/></Relationships>"
        );
        let parts = deck(
            WIDESCREEN,
            shapes,
            &[
                (
                    "ppt/slides/_rels/slide1.xml.rels",
                    relationships.into_bytes(),
                ),
                ("ppt/media/image1.png", png()),
            ],
        );
        let laid = laid_out(&parts, Faces::carried()).expect("it renders");
        assert_eq!(laid.pages[0].report.unshown.count(UnshownKind::Picture), 1);
        assert_eq!(laid.pages[0].report.unshown.count(UnshownKind::Shape), 0);
    }

    #[test]
    fn an_object_frame_whose_part_is_absent_is_named_by_its_kind_on_its_page() {
        let shapes = format!(
            "<p:graphicFrame><p:xfrm><a:off x=\"0\" y=\"0\"/>\
             <a:ext cx=\"1270000\" cy=\"635000\"/></p:xfrm><a:graphic>\
             <a:graphicData uri=\"{A}/ole\"><p:oleObj r:id=\"rId9\" progId=\"Package\"/>\
             </a:graphicData></a:graphic></p:graphicFrame>"
        );
        let relationships = format!(
            "<Relationships xmlns=\"{REL}\"><Relationship Id=\"rId9\" Type=\"{R}/oleObject\" \
             Target=\"../embeddings/oleObject1.bin\"/></Relationships>"
        );
        let parts = deck(
            WIDESCREEN,
            &shapes,
            &[(
                "ppt/slides/_rels/slide1.xml.rels",
                relationships.into_bytes(),
            )],
        );
        let laid = laid_out(&parts, Faces::carried()).expect("it renders");
        let page = &laid.pages[0];
        assert_eq!(page.report.unshown.count(UnshownKind::Object), 1);
        assert_eq!(page.report.unshown.count(UnshownKind::MissingPart), 0);
        assert_eq!(page.report.unshown.count(UnshownKind::Shape), 0);
        let named = vocabulary()
            .marks
            .format("render_object_kind", &[("kind", "Package")]);
        assert!(
            page.report.notes.contains(&named),
            "{:?}",
            page.report.notes
        );
        assert!(laid.unshown.is_empty(), "{:?}", laid.unshown);
    }

    #[test]
    fn an_object_reference_that_resolves_nowhere_is_named_by_its_kind_on_its_page() {
        let shapes = format!(
            "<p:graphicFrame><p:xfrm><a:off x=\"0\" y=\"0\"/>\
             <a:ext cx=\"1270000\" cy=\"635000\"/></p:xfrm><a:graphic>\
             <a:graphicData uri=\"{A}/ole\"><p:oleObj r:id=\"rId9\" progId=\"Package\"/>\
             </a:graphicData></a:graphic></p:graphicFrame>"
        );
        let laid = laid_out(&deck(WIDESCREEN, &shapes, &[]), Faces::carried()).expect("it renders");
        let page = &laid.pages[0];
        assert_eq!(page.report.unshown.count(UnshownKind::Object), 1);
        assert_eq!(page.report.unshown.count(UnshownKind::MissingPart), 0);
        assert_eq!(page.report.unshown.count(UnshownKind::Shape), 0);
        assert!(laid.unshown.is_empty(), "{:?}", laid.unshown);
    }

    #[test]
    fn a_chart_named_by_two_slides_is_named_on_each_page_and_not_at_document_level() {
        let frame = format!(
            "<p:graphicFrame><p:xfrm><a:off x=\"0\" y=\"0\"/>\
             <a:ext cx=\"6096000\" cy=\"3657600\"/></p:xfrm><a:graphic>\
             <a:graphicData uri=\"{C}\">\
             <c:chart xmlns:c=\"{C}\" r:id=\"rId1\"/></a:graphicData></a:graphic>\
             </p:graphicFrame>"
        );
        let presentation = format!(
            "<p:presentation xmlns:a=\"{A}\" xmlns:r=\"{R}\" xmlns:p=\"{P}\">\
             <p:sldIdLst><p:sldId id=\"256\" r:id=\"rId2\"/><p:sldId id=\"257\" r:id=\"rId3\"/>\
             </p:sldIdLst><p:sldSz cx=\"{cx}\" cy=\"{cy}\"/></p:presentation>",
            cx = WIDESCREEN.0,
            cy = WIDESCREEN.1,
        );
        let relationships = format!(
            "<Relationships xmlns=\"{REL}\">\
             <Relationship Id=\"rId2\" Type=\"{R}/slide\" Target=\"slides/slide1.xml\"/>\
             <Relationship Id=\"rId3\" Type=\"{R}/slide\" Target=\"slides/slide2.xml\"/>\
             </Relationships>"
        );
        let slide_relationships = format!(
            "<Relationships xmlns=\"{REL}\"><Relationship Id=\"rId1\" Type=\"{R}/chart\" \
             Target=\"../charts/chart1.xml\"/></Relationships>"
        );
        let chart = format!("<c:chartSpace xmlns:c=\"{C}\"/>");
        let parts = vec![
            (PRESENTATION.to_string(), presentation.into_bytes()),
            (
                "ppt/_rels/presentation.xml.rels".to_string(),
                relationships.into_bytes(),
            ),
            (
                "ppt/slides/slide1.xml".to_string(),
                slide(&frame).into_bytes(),
            ),
            (
                "ppt/slides/slide2.xml".to_string(),
                slide(&frame).into_bytes(),
            ),
            (
                "ppt/slides/_rels/slide1.xml.rels".to_string(),
                slide_relationships.clone().into_bytes(),
            ),
            (
                "ppt/slides/_rels/slide2.xml.rels".to_string(),
                slide_relationships.into_bytes(),
            ),
            ("ppt/charts/chart1.xml".to_string(), chart.into_bytes()),
        ];
        let laid = laid_out(&parts, Faces::carried()).expect("it renders");
        assert_eq!(laid.pages.len(), 2);
        for page in &laid.pages {
            assert_eq!(
                page.report.unshown.count(UnshownKind::Chart),
                1,
                "{:?}",
                page.report.unshown
            );
        }
        assert!(laid.unshown.is_empty(), "{:?}", laid.unshown);
    }

    #[test]
    fn a_group_transform_scales_its_child() {
        let child = text_box(
            (0, 0, 1_270_000, 1_270_000),
            &format!("<a:bodyPr/><a:p>{}</a:p>", run("scaled", 1_800)),
        );
        let shapes = format!(
            "<p:grpSp><p:grpSpPr><a:xfrm><a:off x=\"1270000\" y=\"0\"/>\
             <a:ext cx=\"2540000\" cy=\"2540000\"/><a:chOff x=\"0\" y=\"0\"/>\
             <a:chExt cx=\"1270000\" cy=\"1270000\"/></a:xfrm></p:grpSpPr>{child}</p:grpSp>"
        );
        let laid = laid_out(&deck(WIDESCREEN, &shapes, &[]), Faces::carried()).expect("it renders");
        let lines = lines_of(&laid.pages[0].items);
        assert_eq!(lines.len(), 1, "{lines:?}");
        // The group doubles its child: its box starts 100 points right, and its text is drawn at
        // twice the inset and twice the size.
        assert!(
            (lines[0].x_pt - (100.0 + DEFAULT_SIDE_INSET_PT * 2.0)).abs() < 0.01,
            "{}",
            lines[0].x_pt
        );
        assert!(
            (lines[0].size_pt - 36.0).abs() < 0.01,
            "{}",
            lines[0].size_pt
        );
    }

    #[test]
    fn a_group_that_collapses_a_run_leaves_no_line_and_the_page_states_it() {
        // Two nested groups each state one thousandth of the extent their children are drawn in, so
        // an eighteen-point run is drawn at eighteen millionths of a point: below the tolerance the
        // page places things to, and so removed from the page rather than drawn as no glyph at all.
        let body = format!("<a:bodyPr wrap=\"none\"/><a:p>{}</a:p>", run("tiny", 1_800));
        let child = text_box((0, 0, 6_096_000, 914_400), &body);
        let collapsed = |inner: &str| {
            format!(
                "<p:grpSp><p:grpSpPr><a:xfrm><a:off x=\"0\" y=\"0\"/>\
                 <a:ext cx=\"12192\" cy=\"6858\"/><a:chOff x=\"0\" y=\"0\"/>\
                 <a:chExt cx=\"12192000\" cy=\"6858000\"/></a:xfrm></p:grpSpPr>{inner}</p:grpSp>"
            )
        };
        let laid = laid_out(
            &deck(WIDESCREEN, &collapsed(&collapsed(&child)), &[]),
            Faces::carried(),
        )
        .expect("it renders");
        // The run is only removed by the finishing pass every family shares, so the arm's own layout
        // is handed to it with the producer the Office arms use.
        let rendered =
            crate::render::finish::finish(crate::vocabulary::Family::Pptx, laid, |pages, fit| {
                crate::render::draw::draw_pages(
                    pages,
                    fit,
                    vocabulary().reading.raster_long_side_px,
                    vocabulary().reading.raster_max_scale,
                    Faces::carried(),
                )
            });
        let crate::render::Rendered::Pages { pages, .. } = rendered else {
            panic!("the deck renders");
        };
        let page = &pages[0];
        assert!(page.lines.is_empty(), "{:?}", page.lines);
        let stated = page
            .unshown
            .iter()
            .find(|line| line.contains("scaled to nothing"))
            .expect("the run is named");
        assert!(stated.contains("1 run"), "{stated}");
    }

    /// A theme part stating the two font sets a test names, each as its own elements.
    fn theme(major: &str, minor: &str) -> Vec<u8> {
        format!(
            "<a:theme xmlns:a=\"{A}\"><a:themeElements><a:fontScheme name=\"Test\">\
             <a:majorFont>{major}</a:majorFont><a:minorFont>{minor}</a:minorFont>\
             </a:fontScheme></a:themeElements></a:theme>"
        )
        .into_bytes()
    }

    #[test]
    fn a_paragraph_stating_rtl_zero_is_drawn_left_to_right_over_arabic_text() {
        // `a:pPr@rtl="0"` states a left-to-right paragraph, which is not the same as stating nothing:
        // a paragraph that states nothing runs the way its first strong character does, and this
        // one's is Arabic. A left-to-right paragraph is placed from the body's left inset; a
        // right-to-left one is mirrored across the column, so the two stand at opposite ends.
        let paragraph = |properties: &str| {
            let body = format!("<a:bodyPr/><a:p>{properties}{}</a:p>", run("مرحبا", 1_800));
            let shapes = text_box((0, 0, 6_096_000, 914_400), &body);
            let laid =
                laid_out(&deck(WIDESCREEN, &shapes, &[]), Faces::carried()).expect("it renders");
            lines_of(&laid.pages[0].items)
        };
        let stated = paragraph(r#"<a:pPr rtl="0"/>"#);
        assert_eq!(stated.len(), 1, "{stated:?}");
        assert!(
            (stated[0].x_pt - DEFAULT_SIDE_INSET_PT).abs() < 0.01,
            "the line stands at the body's left inset: {}",
            stated[0].x_pt
        );
        let silent = paragraph("");
        assert!(
            silent[0].x_pt > 300.0,
            "a paragraph that states nothing is mirrored: {}",
            silent[0].x_pt
        );
    }

    #[test]
    fn a_kerning_size_is_a_threshold_rather_than_a_switch() {
        // `a:rPr@kern` names the smallest size a run is kerned at, in hundredths of a point:
        // `kern="1200"` is twelve points, so a ten-point run is drawn unkerned and a sixteen-point
        // one is kerned. The words are a pair the carried face kerns, so the two widths differ by
        // more than rounding.
        let width = |size: u32, kern: &str| {
            let body = format!(
                "<a:bodyPr/><a:p><a:r><a:rPr lang=\"en-US\" sz=\"{size}\"{kern}/>\
                 <a:t>AVATAR</a:t></a:r></a:p>"
            );
            let shapes = text_box((0, 0, 6_096_000, 914_400), &body);
            let laid =
                laid_out(&deck(WIDESCREEN, &shapes, &[]), Faces::carried()).expect("it renders");
            laid.pages[0]
                .items
                .iter()
                .find_map(|item| match item {
                    Item::Text(text) => text.shape.as_ref().map(|shape| shape.width_pt),
                    _ => None,
                })
                .expect("the run is shaped")
        };
        let small = width(1_000, r#" kern="1200""#);
        let small_plain = width(1_000, "");
        assert!(
            (small - small_plain).abs() < 1e-9,
            "a run below the stated size is not kerned: {small} against {small_plain}"
        );
        let large = width(1_600, r#" kern="1200""#);
        let large_plain = width(1_600, "");
        assert!(
            large < large_plain - 0.01,
            "a run at or above the stated size is kerned: {large} against {large_plain}"
        );
    }

    #[test]
    fn a_run_naming_a_theme_reference_takes_the_theme_s_face_for_the_slot() {
        // A run's `+mn-lt` is a reference and not a family: the slot it names is drawn in the
        // theme's own minor Latin face, and a `+mj-ea` run takes the major set's Chinese face — the
        // set the run named, not the one the deck's body text uses.
        let parts = vec![(
            "ppt/theme/theme1.xml".to_string(),
            theme(
                concat!(
                    r#"<a:latin typeface="Major Latin"/>"#,
                    r#"<a:ea typeface="Major East Asian"/>"#,
                    r#"<a:font script="Hans" typeface="Major Han"/>"#,
                ),
                concat!(
                    r#"<a:latin typeface="Minor Latin"/>"#,
                    r#"<a:ea typeface="Minor East Asian"/>"#,
                    r#"<a:font script="Hans" typeface="Minor Han"/>"#,
                ),
            ),
        )];
        let package = crate::render::package::Package::new(&parts);
        let read = Theme::read(&package, THEME_PART);
        let style = |properties: &str| {
            let (properties, _) =
                crate::render::xml::tree(properties.as_bytes()).expect("run properties");
            let fallback = Declared {
                size: Some(18.0),
                ..Declared::default()
            };
            Style::of(Some(&properties), &fallback, &no_colours())
        };
        let latin = style(&format!(
            r#"<a:rPr xmlns:a="{A}"><a:latin typeface="+mn-lt"/></a:rPr>"#
        ));
        assert_eq!(
            latin.named(&read, "Hello").latin.as_deref(),
            Some("Minor Latin")
        );
        let han = style(&format!(
            r#"<a:rPr xmlns:a="{A}"><a:ea typeface="+mj-ea"/></a:rPr>"#
        ));
        assert_eq!(
            han.named(&read, "漢").east_asian.as_deref(),
            Some("Major Han")
        );
        // A run that names a family of its own keeps it: the theme answers only what a run leaves to
        // it, and a theme reference's own set is where its script's face is read from.
        let named = style(&format!(
            r#"<a:rPr xmlns:a="{A}"><a:latin typeface="Arial"/></a:rPr>"#
        ));
        assert_eq!(named.named(&read, "Hello").latin.as_deref(), Some("Arial"));
    }

    #[test]
    fn a_title_placeholder_takes_its_size_colour_and_frame_from_its_layout() {
        // The title states nothing of its own: the layout places it, states 40 pt bold in the deck's
        // text colour where the master's title style states 44, and anchors it to the frame's bottom.
        let shapes = placeholder_shape(r#"<p:ph type="title"/>"#, &plain_body("Deck title"));
        let parts = layout_deck(&layout(TITLE_STATES, CONTENT_STATES), &slide(&shapes));
        let laid = laid_out(&parts, Faces::carried()).expect("it renders");
        let title = text_of(&laid.pages[0], "Deck title");
        assert!(
            (title.geometry.size_pt - 40.0).abs() < 0.01,
            "{}",
            title.geometry.size_pt
        );
        assert!(title.style.bold, "the layout states it bold");
        assert_eq!(
            title.style.colour,
            page::BLACK,
            "the deck's text colour is the scheme's dk1"
        );
        // The layout's frame: 66 pt from the page's left edge and 28.75 from its top, with the left
        // inset the body states none of. The bottom anchor puts the line's descent at the frame's
        // bottom inset, 129.525 pt down the page.
        assert!(
            (title.geometry.x_pt - 73.2).abs() < 0.01,
            "{}",
            title.geometry.x_pt
        );
        assert!(
            (title.geometry.baseline_pt + title.descent() - 129.525).abs() < 0.05,
            "{}",
            title.geometry.baseline_pt + title.descent()
        );
    }

    #[test]
    fn a_content_placeholder_takes_its_size_colour_bullet_and_margin_from_its_layout() {
        let shapes = placeholder_shape(r#"<p:ph idx="1"/>"#, &plain_body("Content"));
        let parts = layout_deck(&layout(TITLE_STATES, CONTENT_STATES), &slide(&shapes));
        let laid = laid_out(&parts, Faces::carried()).expect("it renders");
        let page = &laid.pages[0];
        let content = text_of(page, "Content");
        assert!(
            (content.geometry.size_pt - 20.0).abs() < 0.01,
            "{}",
            content.geometry.size_pt
        );
        assert_eq!(
            content.style.colour,
            page::colour(Some("4472C4")).expect("the scheme's first accent"),
            "the layout states the scheme's accent1"
        );
        // The bullet stands at the frame's left edge plus the left inset, and the text a hanging
        // margin further in.
        let marker = text_of(page, "\u{2022}");
        assert!(
            (marker.geometry.x_pt - 73.2).abs() < 0.01,
            "{}",
            marker.geometry.x_pt
        );
        assert!(
            (content.geometry.x_pt - 95.7).abs() < 0.01,
            "{}",
            content.geometry.x_pt
        );
    }

    #[test]
    fn a_slide_is_drawn_in_the_theme_its_own_master_names() {
        // Two masters, each naming its own theme, and a layout that names no master of its own: the
        // master that lists it decides its theme, so the content placeholder's `accent1` is the
        // second theme's red rather than the first theme's Office blue. This is the deck the
        // writer's layout resolution reads and the renderer must resolve the same way.
        let shapes = placeholder_shape(r#"<p:ph idx="1"/>"#, &plain_body("Themed"));
        let mut parts = layout_deck(&layout(TITLE_STATES, CONTENT_STATES), &slide(&shapes));
        let presentation = format!(
            "<p:presentation xmlns:a=\"{A}\" xmlns:r=\"{R}\" xmlns:p=\"{P}\">\
             <p:sldMasterIdLst><p:sldMasterId id=\"2147483648\" r:id=\"rId1\"/>\
             <p:sldMasterId id=\"2147483647\" r:id=\"rId4\"/></p:sldMasterIdLst>\
             <p:sldIdLst><p:sldId id=\"256\" r:id=\"rId3\"/></p:sldIdLst>\
             <p:sldSz cx=\"{cx}\" cy=\"{cy}\"/></p:presentation>",
            cx = WIDESCREEN.0,
            cy = WIDESCREEN.1,
        );
        let presentation_rels = format!(
            "<Relationships xmlns=\"{REL}\">\
             <Relationship Id=\"rId1\" Type=\"{R}/slideMaster\" Target=\"slideMasters/slideMaster1.xml\"/>\
             <Relationship Id=\"rId2\" Type=\"{R}/theme\" Target=\"theme/theme1.xml\"/>\
             <Relationship Id=\"rId3\" Type=\"{R}/slide\" Target=\"slides/slide1.xml\"/>\
             <Relationship Id=\"rId4\" Type=\"{R}/slideMaster\" Target=\"slideMasters/slideMaster2.xml\"/>\
             </Relationships>"
        );
        for (name, bytes) in &mut parts {
            match name.as_str() {
                PRESENTATION => {
                    *bytes = presentation.clone().into_bytes();
                }
                "ppt/_rels/presentation.xml.rels" => {
                    *bytes = presentation_rels.clone().into_bytes();
                }
                "ppt/slides/_rels/slide1.xml.rels" => {
                    *bytes = format!(
                        "<Relationships xmlns=\"{REL}\"><Relationship Id=\"rId1\" \
                         Type=\"{R}/slideLayout\" Target=\"../slideLayouts/slideLayout2.xml\"/>\
                         </Relationships>"
                    )
                    .into_bytes();
                }
                _ => {}
            }
        }
        parts.extend([
            (
                "ppt/slideMasters/slideMaster2.xml".to_string(),
                master().into_bytes(),
            ),
            (
                "ppt/slideMasters/_rels/slideMaster2.xml.rels".to_string(),
                format!(
                    "<Relationships xmlns=\"{REL}\">\
                     <Relationship Id=\"rId1\" Type=\"{R}/slideLayout\" \
                     Target=\"../slideLayouts/slideLayout2.xml\"/>\
                     <Relationship Id=\"rId2\" Type=\"{R}/theme\" Target=\"../theme/theme2.xml\"/>\
                     </Relationships>"
                )
                .into_bytes(),
            ),
            (
                "ppt/slideLayouts/slideLayout2.xml".to_string(),
                layout(TITLE_STATES, CONTENT_STATES).into_bytes(),
            ),
            (
                "ppt/theme/theme2.xml".to_string(),
                String::from_utf8(theme_part())
                    .expect("the fixture's theme is text")
                    .replace("4472C4", "FF0000")
                    .into_bytes(),
            ),
        ]);
        let laid = laid_out(&parts, Faces::carried()).expect("it renders");
        let content = text_of(&laid.pages[0], "Themed");
        assert_eq!(
            content.style.colour,
            page::colour(Some("FF0000")).expect("a colour"),
            "the second master's theme states the accent, not the first's"
        );
    }

    #[test]
    fn a_run_stating_its_own_size_weight_and_colour_keeps_them() {
        // The layout states 20 pt in accent1 for the content placeholder; the run states 12 pt, bold
        // and red, and every one of those is what the deck says about that run.
        let body = "<a:bodyPr/><a:p><a:r><a:rPr lang=\"en-US\" sz=\"1200\" b=\"1\"><a:solidFill>\
                    <a:srgbClr val=\"FF0000\"/></a:solidFill></a:rPr><a:t>Stated</a:t></a:r></a:p>";
        let shapes = placeholder_shape(r#"<p:ph idx="1"/>"#, body);
        let parts = layout_deck(&layout(TITLE_STATES, CONTENT_STATES), &slide(&shapes));
        let laid = laid_out(&parts, Faces::carried()).expect("it renders");
        let stated = text_of(&laid.pages[0], "Stated");
        assert!(
            (stated.geometry.size_pt - 12.0).abs() < 0.01,
            "{}",
            stated.geometry.size_pt
        );
        assert!(stated.style.bold);
        assert_eq!(
            stated.style.colour,
            page::colour(Some("FF0000")).expect("a colour")
        );
    }

    #[test]
    fn a_paragraph_mark_states_the_size_a_run_stating_none_takes() {
        // The paragraph mark's `a:endParaRPr` sits above the paragraph's `a:defRPr` and below a run's
        // own `a:rPr`: a run that states no size takes the mark's, so the line is drawn at the size
        // the deck says its paragraph is.
        let body = "<a:bodyPr/><a:p><a:r><a:rPr lang=\"en-US\"/><a:t>Marked</a:t></a:r>\
                    <a:endParaRPr sz=\"4000\"/></a:p>";
        let shapes = text_box((0, 0, 6_096_000, 914_400), body);
        let laid = laid_out(&deck(WIDESCREEN, &shapes, &[]), Faces::carried()).expect("it renders");
        let marked = text_of(&laid.pages[0], "Marked");
        assert!(
            (marked.geometry.size_pt - 40.0).abs() < 0.01,
            "{}",
            marked.geometry.size_pt
        );
    }

    #[test]
    fn a_placeholder_its_layout_states_nothing_for_takes_the_master_s_style() {
        // The layout places both placeholders and states nothing about their text, so the master's
        // own title style and body style are what the deck says the two are drawn at.
        let shapes = format!(
            "{}{}",
            placeholder_shape(r#"<p:ph type="title"/>"#, &plain_body("Deck title")),
            placeholder_shape(r#"<p:ph idx="1"/>"#, &plain_body("Content")),
        );
        let parts = layout_deck(&layout(BARE_STATES, BARE_STATES), &slide(&shapes));
        let laid = laid_out(&parts, Faces::carried()).expect("it renders");
        let page = &laid.pages[0];
        let title = text_of(page, "Deck title");
        assert!(
            (title.geometry.size_pt - 44.0).abs() < 0.01,
            "{}",
            title.geometry.size_pt
        );
        assert!(title.style.bold, "the master's title style states it bold");
        let content = text_of(page, "Content");
        assert!(
            (content.geometry.size_pt - 22.0).abs() < 0.01,
            "{}",
            content.geometry.size_pt
        );
    }

    #[test]
    fn a_slide_overriding_its_colour_map_resolves_the_text_colour_through_it() {
        // The slide states its own map: `tx1` is the scheme's second accent there, not the master's
        // dark one, so the title the layout draws in `tx1` is drawn in that accent.
        let ovr = "<p:clrMapOvr><a:overrideClrMapping bg1=\"lt1\" tx1=\"accent2\" bg2=\"lt2\" \
                   tx2=\"dk2\" accent1=\"accent1\" accent2=\"accent2\" accent3=\"accent3\" \
                   accent4=\"accent4\" accent5=\"accent5\" accent6=\"accent6\" hlink=\"hlink\" \
                   folHlink=\"folHlink\"/></p:clrMapOvr>";
        let shapes = placeholder_shape(r#"<p:ph type="title"/>"#, &plain_body("Deck title"));
        let parts = layout_deck(
            &layout(TITLE_STATES, CONTENT_STATES),
            &slide_with(&shapes, ovr),
        );
        let laid = laid_out(&parts, Faces::carried()).expect("it renders");
        let title = text_of(&laid.pages[0], "Deck title");
        assert_eq!(
            title.style.colour,
            page::colour(Some("ED7D31")).expect("the scheme's second accent")
        );
    }

    #[test]
    fn a_paragraph_stating_level_one_takes_the_second_level_s_properties() {
        // `a:pPr/@lvl` is zero-based: a paragraph that states `lvl="1"` is drawn at `a:lvl2pPr`, and
        // one that states no level at `a:lvl1pPr`.
        let body = |properties: &str| {
            format!(
                "<a:bodyPr/><a:lstStyle><a:lvl1pPr><a:defRPr sz=\"4000\"/></a:lvl1pPr>\
                 <a:lvl2pPr><a:defRPr sz=\"2000\"/></a:lvl2pPr></a:lstStyle>\
                 <a:p>{properties}<a:r><a:rPr lang=\"en-US\"/><a:t>Level</a:t></a:r></a:p>"
            )
        };
        let size = |properties: &str| {
            let shapes = text_box((0, 0, 6_096_000, 914_400), &body(properties));
            let laid =
                laid_out(&deck(WIDESCREEN, &shapes, &[]), Faces::carried()).expect("it renders");
            text_of(&laid.pages[0], "Level").geometry.size_pt
        };
        assert!((size("") - 40.0).abs() < 0.01, "{}", size(""));
        let second = size(r#"<a:pPr lvl="1"/>"#);
        assert!((second - 20.0).abs() < 0.01, "{second}");
    }

    #[test]
    fn a_list_style_stating_an_absurd_level_is_read_as_the_deepest() {
        // A part that names `a:lvl999999999pPr` states a level no deck may set: it is read as the
        // deepest, so the style costs the vocabulary's nine levels rather than the number it states,
        // and a paragraph that states that level takes it.
        let body = "<a:bodyPr/><a:lstStyle><a:lvl999999999pPr><a:defRPr sz=\"2000\"/>\
                    </a:lvl999999999pPr></a:lstStyle><a:p><a:pPr lvl=\"999999999\"/>\
                    <a:r><a:rPr lang=\"en-US\"/><a:t>Deep</a:t></a:r></a:p>";
        let shapes = text_box((0, 0, 6_096_000, 914_400), body);
        let laid = laid_out(&deck(WIDESCREEN, &shapes, &[]), Faces::carried()).expect("it renders");
        let deep = text_of(&laid.pages[0], "Deep");
        assert!(
            (deep.geometry.size_pt - 20.0).abs() < 0.01,
            "{}",
            deep.geometry.size_pt
        );
    }

    #[test]
    fn a_shape_naming_no_placeholder_is_drawn_as_it_was() {
        // A text box of the engine's own states nothing: it names no placeholder, so no layout or
        // master answers for it and it is drawn at the deck's own default size in black.
        let shapes = text_box((0, 0, 6_096_000, 914_400), &plain_body("Text box"));
        let laid = laid_out(&deck(WIDESCREEN, &shapes, &[]), Faces::carried()).expect("it renders");
        let text = text_of(&laid.pages[0], "Text box");
        assert!(
            (text.geometry.size_pt - DECK_SIZE_PT).abs() < 0.01,
            "{}",
            text.geometry.size_pt
        );
        assert_eq!(text.style.colour, page::BLACK);
    }

    #[test]
    fn a_shape_filled_with_a_scheme_colour_draws_its_fill() {
        // A fill that names the scheme states a colour like any other: the shape is drawn in the
        // scheme's first accent rather than left as a shape the page could not draw.
        let shapes = "<p:sp><p:nvSpPr><p:cNvPr id=\"2\" name=\"Rule\"/><p:cNvSpPr/><p:nvPr/>\
                      </p:nvSpPr><p:spPr><a:xfrm><a:off x=\"1270000\" y=\"635000\"/>\
                      <a:ext cx=\"2540000\" cy=\"127000\"/></a:xfrm><a:solidFill>\
                      <a:schemeClr val=\"accent1\"/></a:solidFill></p:spPr></p:sp>";
        let parts = layout_deck(&layout(TITLE_STATES, CONTENT_STATES), &slide(shapes));
        let laid = laid_out(&parts, Faces::carried()).expect("it renders");
        let page = &laid.pages[0];
        let (left, _, right, _) = bounds(&shape_of(page).paths[0].segments);
        assert!(
            matches!(fill_of(page), Fill::Solid(ink) if ink.colour.iter().zip(page::colour(Some("4472C4")).expect("the scheme's first accent")).all(|(got, want)| (*got - want).abs() < f64::EPSILON)),
            "{:?}",
            fill_of(page)
        );
        assert!((left - 100.0).abs() < 0.01, "{left}");
        assert!((right - 300.0).abs() < 0.01, "{right}");
        assert_eq!(page.report.unshown.count(UnshownKind::Shape), 0);
    }

    #[test]
    fn a_scheme_colour_states_the_modifiers_it_applies_in_order() {
        // `a:lumMod` darkens the scheme's own colour and `a:tint` lightens it: the modifiers the deck
        // states are what the fill is drawn in, not the scheme's colour as it stands.
        let fill = |modifier: &str| {
            let shapes = format!(
                "<p:sp><p:nvSpPr><p:cNvPr id=\"2\" name=\"Rule\"/><p:cNvSpPr/><p:nvPr/>\
                 </p:nvSpPr><p:spPr><a:xfrm><a:off x=\"0\" y=\"0\"/>\
                 <a:ext cx=\"1270000\" cy=\"127000\"/></a:xfrm><a:solidFill>\
                 <a:schemeClr val=\"accent1\">{modifier}</a:schemeClr></a:solidFill>\
                 </p:spPr></p:sp>"
            );
            let parts = layout_deck(&layout(TITLE_STATES, CONTENT_STATES), &slide(&shapes));
            let laid = laid_out(&parts, Faces::carried()).expect("it renders");
            match fill_of(&laid.pages[0]) {
                Fill::Solid(ink) => ink.colour,
                other => panic!("the shape's fill is solid: {other:?}"),
            }
        };
        let brightness = |colour: Colour| colour.iter().sum::<f64>();
        let plain = brightness(fill(""));
        assert!(
            brightness(fill(r#"<a:lumMod val="50000"/>"#)) < plain,
            "a luminance modulation darkens the colour"
        );
        assert!(
            brightness(fill(r#"<a:tint val="50000"/>"#)) > plain,
            "a tint lightens the colour"
        );
        assert!(
            brightness(fill(r#"<a:shade val="50000"/>"#)) < plain,
            "a shade darkens the colour"
        );
    }

    /// The fixture's theme with one fill and one line style entry, each taking the placeholder
    /// colour its reference states.
    fn styled_theme() -> Vec<u8> {
        let text = String::from_utf8(theme_part()).expect("the theme is UTF-8");
        text.replace(
            "</a:themeElements>",
            "<a:fmtScheme name=\"Test\"><a:fillStyleLst>\
             <a:solidFill><a:schemeClr val=\"phClr\"/></a:solidFill>\
             </a:fillStyleLst><a:lnStyleLst>\
             <a:ln w=\"25400\"><a:solidFill><a:schemeClr val=\"phClr\"/></a:solidFill></a:ln>\
             </a:lnStyleLst><a:effectStyleLst><a:effectStyle><a:effectLst/></a:effectStyle>\
             <a:effectStyle><a:effectLst><a:outerShdw dist=\"127000\" dir=\"0\" rotWithShape=\"0\">\
             <a:srgbClr val=\"000000\"/></a:outerShdw></a:effectLst></a:effectStyle>\
             </a:effectStyleLst></a:fmtScheme></a:themeElements>",
        )
        .into_bytes()
    }

    #[test]
    fn an_ellipse_preset_is_drawn_as_four_curves() {
        let shapes = "<p:sp><p:nvSpPr><p:cNvPr id=\"2\" name=\"Oval\"/></p:nvSpPr>\
             <p:spPr><a:xfrm><a:off x=\"0\" y=\"0\"/><a:ext cx=\"1270000\" cy=\"635000\"/></a:xfrm>\
             <a:prstGeom prst=\"ellipse\"><a:avLst/></a:prstGeom>\
             <a:solidFill><a:srgbClr val=\"00FF00\"/></a:solidFill></p:spPr></p:sp>";
        let laid = laid_out(&deck(WIDESCREEN, shapes, &[]), Faces::carried()).expect("it renders");
        let page = &laid.pages[0];
        let shape = shape_of(page);
        let curves = shape.paths[0]
            .segments
            .iter()
            .filter(|segment| matches!(segment, PathSegment::Curve(..)))
            .count();
        assert_eq!(curves, 4, "{:?}", shape.paths[0].segments);
        let (left, top, right, bottom) = bounds(&shape.paths[0].segments);
        assert!(
            (left - 0.0).abs() < 0.01 && (top - 0.0).abs() < 0.01,
            "{left} {top}"
        );
        assert!(
            (right - 100.0).abs() < 0.01 && (bottom - 50.0).abs() < 0.01,
            "{right} {bottom}"
        );
    }

    #[test]
    fn a_gradient_fill_keeps_its_stops() {
        let shapes = "<p:sp><p:nvSpPr><p:cNvPr id=\"2\" name=\"Gradient\"/></p:nvSpPr>\
             <p:spPr><a:xfrm><a:off x=\"0\" y=\"0\"/><a:ext cx=\"1270000\" cy=\"635000\"/></a:xfrm>\
             <a:gradFill><a:gsLst>\
             <a:gs pos=\"0\"><a:srgbClr val=\"FF0000\"/></a:gs>\
             <a:gs pos=\"100000\"><a:srgbClr val=\"0000FF\"/></a:gs>\
             </a:gsLst><a:lin ang=\"5400000\"/></a:gradFill></p:spPr></p:sp>";
        let laid = laid_out(&deck(WIDESCREEN, shapes, &[]), Faces::carried()).expect("it renders");
        let page = &laid.pages[0];
        let Fill::Gradient(gradient) = fill_of(page) else {
            panic!("the fill is a gradient: {:?}", fill_of(page));
        };
        assert!(
            matches!(
                gradient.kind,
                crate::render::shape::GradientKind::Linear { angle_deg }
                    if (angle_deg - 90.0).abs() < 0.001
            ),
            "{:?}",
            gradient.kind
        );
        assert_eq!(gradient.stops.len(), 2);
        assert!((gradient.stops[0].0 - 0.0).abs() < 0.001);
        assert!((gradient.stops[1].0 - 1.0).abs() < 0.001);
        assert_eq!(gradient.stops[0].1.colour, [1.0, 0.0, 0.0]);
        assert_eq!(gradient.stops[1].1.colour, [0.0, 0.0, 1.0]);
    }

    #[test]
    fn a_picture_fill_resolves_through_its_relationship_and_package_media() {
        let shapes = "<p:sp><p:nvSpPr><p:cNvPr id=\"2\" name=\"Picture fill\"/></p:nvSpPr>\
             <p:spPr><a:xfrm><a:off x=\"0\" y=\"0\"/><a:ext cx=\"1270000\" cy=\"635000\"/></a:xfrm>\
             <a:blipFill><a:blip r:embed=\"rId1\"/><a:stretch><a:fillRect/></a:stretch>\
             </a:blipFill></p:spPr></p:sp>";
        let relationships = format!(
            "<Relationships xmlns=\"{REL}\"><Relationship Id=\"rId1\" Type=\"{R}/image\" \
             Target=\"../media/image1.png\"/></Relationships>"
        );
        let parts = deck(
            WIDESCREEN,
            shapes,
            &[
                (
                    "ppt/slides/_rels/slide1.xml.rels",
                    relationships.into_bytes(),
                ),
                ("ppt/media/image1.png", png()),
            ],
        );
        let laid = laid_out(&parts, Faces::carried()).expect("it renders");
        let page = &laid.pages[0];
        let Fill::Picture {
            picture, crop, fit, ..
        } = fill_of(page)
        else {
            panic!("the fill is a picture: {:?}", fill_of(page));
        };
        assert_eq!(*crop, None);
        assert_eq!(*fit, crate::render::shape::PictureFit::Stretch);
        assert_eq!(picture.format(), crate::picture::Format::Png);
    }

    #[test]
    fn a_custom_geometry_is_evaluated_in_the_shape_frame() {
        let shapes = "<p:sp><p:nvSpPr><p:cNvPr id=\"2\" name=\"Custom\"/></p:nvSpPr>\
             <p:spPr><a:xfrm><a:off x=\"0\" y=\"0\"/><a:ext cx=\"1270000\" cy=\"635000\"/></a:xfrm>\
             <a:custGeom><a:pathLst><a:path w=\"100\" h=\"100\">\
             <a:moveTo><a:pt x=\"0\" y=\"0\"/></a:moveTo>\
             <a:lnTo><a:pt x=\"100\" y=\"0\"/></a:lnTo>\
             <a:lnTo><a:pt x=\"100\" y=\"100\"/></a:lnTo>\
             <a:close/></a:path></a:pathLst></a:custGeom>\
             <a:solidFill><a:srgbClr val=\"FF0000\"/></a:solidFill></p:spPr></p:sp>";
        let laid = laid_out(&deck(WIDESCREEN, shapes, &[]), Faces::carried()).expect("it renders");
        let page = &laid.pages[0];
        let shape = shape_of(page);
        let (left, top, right, bottom) = bounds(&shape.paths[0].segments);
        assert!(
            (left - 0.0).abs() < 0.01 && (top - 0.0).abs() < 0.01,
            "{left} {top}"
        );
        assert!(
            (right - 100.0).abs() < 0.01 && (bottom - 50.0).abs() < 0.01,
            "{right} {bottom}"
        );
        assert_eq!(page.report.unshown.count(UnshownKind::ShapeGeometry), 0);
    }

    #[test]
    fn a_shape_styled_from_the_theme_format_scheme_draws_its_fill_and_outline() {
        let shapes = "<p:sp><p:nvSpPr><p:cNvPr id=\"2\" name=\"Styled\"/></p:nvSpPr>\
             <p:spPr><a:xfrm><a:off x=\"0\" y=\"0\"/><a:ext cx=\"1270000\" cy=\"635000\"/></a:xfrm>\
             </p:spPr><p:style><a:lnRef idx=\"1\"><a:schemeClr val=\"accent2\"/></a:lnRef>\
             <a:fillRef idx=\"1\"><a:schemeClr val=\"accent1\"/></a:fillRef>\
             <a:effectRef idx=\"0\"><a:schemeClr val=\"accent1\"/></a:effectRef>\
             <a:fontRef idx=\"minor\"><a:schemeClr val=\"tx1\"/></a:fontRef></p:style></p:sp>";
        let parts = deck(
            WIDESCREEN,
            shapes,
            &[("ppt/theme/theme1.xml", styled_theme())],
        );
        let laid = laid_out(&parts, Faces::carried()).expect("it renders");
        let page = &laid.pages[0];
        let shape = shape_of(page);
        assert!(
            matches!(fill_of(page), Fill::Solid(ink) if ink.colour.iter().zip(page::colour(Some("4472C4")).expect("accent1")).all(|(got, want)| (*got - want).abs() < f64::EPSILON)),
            "{:?}",
            fill_of(page)
        );
        let stroke = shape.paths[0]
            .stroke
            .as_ref()
            .expect("the line style states an outline");
        assert_eq!(
            stroke.ink.colour,
            page::colour(Some("ED7D31")).expect("accent2")
        );
        assert!((stroke.width_pt - 2.0).abs() < 0.001, "{}", stroke.width_pt);
    }

    #[test]
    fn a_shape_styled_from_the_theme_draws_the_theme_s_effect() {
        let shapes = "<p:sp><p:nvSpPr><p:cNvPr id=\"2\" name=\"Styled effect\"/></p:nvSpPr>\
             <p:spPr><a:xfrm><a:off x=\"0\" y=\"0\"/><a:ext cx=\"1270000\" cy=\"635000\"/></a:xfrm>\
             </p:spPr><p:style><a:lnRef idx=\"1\"><a:schemeClr val=\"accent2\"/></a:lnRef>\
             <a:fillRef idx=\"1\"><a:schemeClr val=\"accent1\"/></a:fillRef>\
             <a:effectRef idx=\"2\"><a:schemeClr val=\"accent1\"/></a:effectRef>\
             <a:fontRef idx=\"minor\"><a:schemeClr val=\"tx1\"/></a:fontRef></p:style></p:sp>";
        let parts = deck(
            WIDESCREEN,
            shapes,
            &[("ppt/theme/theme1.xml", styled_theme())],
        );
        let laid = laid_out(&parts, Faces::carried()).expect("it renders");
        let page = &laid.pages[0];
        let shape = shape_of(page);
        assert!(
            matches!(
                shape.effects.as_slice(),
                [crate::render::shape::Effect::Shadow { offset_x_pt, offset_y_pt, .. }]
                    if (offset_x_pt - 10.0).abs() < 0.001 && offset_y_pt.abs() < 0.001
            ),
            "{:?}",
            shape.effects
        );
        assert_eq!(page.report.unshown.count(UnshownKind::ShapeEffect), 0);
    }

    #[test]
    fn a_shadow_effect_is_kept_on_the_shape() {
        let shapes = "<p:sp><p:nvSpPr><p:cNvPr id=\"2\" name=\"Shadowed\"/></p:nvSpPr>\
             <p:spPr><a:xfrm><a:off x=\"0\" y=\"0\"/><a:ext cx=\"1270000\" cy=\"635000\"/></a:xfrm>\
             <a:solidFill><a:srgbClr val=\"FF0000\"/></a:solidFill>\
             <a:effectLst><a:outerShdw dist=\"127000\" dir=\"0\" rotWithShape=\"0\">\
             <a:srgbClr val=\"000000\"/></a:outerShdw></a:effectLst></p:spPr></p:sp>";
        let laid = laid_out(&deck(WIDESCREEN, shapes, &[]), Faces::carried()).expect("it renders");
        let shape = shape_of(&laid.pages[0]);
        assert!(
            matches!(
                shape.effects.as_slice(),
                [crate::render::shape::Effect::Shadow { offset_x_pt, offset_y_pt, .. }]
                    if (offset_x_pt - 10.0).abs() < 0.001 && offset_y_pt.abs() < 0.001
            ),
            "{:?}",
            shape.effects
        );
    }

    #[test]
    fn a_shape_s_outline_and_effects_carry_their_stated_details() {
        let shapes = "<p:sp><p:nvSpPr><p:cNvPr id=\"2\" name=\"Detailed\"/></p:nvSpPr>\
             <p:spPr><a:xfrm><a:off x=\"0\" y=\"0\"/><a:ext cx=\"2540000\" cy=\"1270000\"/></a:xfrm>\
             <a:prstGeom prst=\"rect\"><a:avLst/></a:prstGeom>\
             <a:solidFill><a:srgbClr val=\"FF0000\"/></a:solidFill>\
             <a:ln w=\"25400\" cap=\"rnd\" cmpd=\"dbl\">\
             <a:solidFill><a:srgbClr val=\"0000FF\"/></a:solidFill>\
             <a:prstDash val=\"dash\"/><a:round/>\
             <a:headEnd type=\"triangle\" w=\"lg\" len=\"sm\"/>\
             <a:tailEnd type=\"stealth\"/></a:ln>\
             <a:effectLst><a:outerShdw dist=\"127000\" dir=\"0\" rotWithShape=\"1\">\
             <a:srgbClr val=\"000000\"/></a:outerShdw>\
             <a:reflection dist=\"63500\" dir=\"0\" stA=\"50000\" endA=\"0\"/></a:effectLst>\
             </p:spPr></p:sp>";
        let laid = laid_out(&deck(WIDESCREEN, shapes, &[]), Faces::carried()).expect("it renders");
        let shape = shape_of(&laid.pages[0]);
        let stroke = shape.paths[0].stroke.as_ref().expect("an outline");
        assert!((stroke.width_pt - 2.0).abs() < 0.001);
        assert!(matches!(stroke.cap, crate::render::shape::LineCap::Round));
        assert!(matches!(stroke.join, crate::render::shape::LineJoin::Round));
        assert!(matches!(
            stroke.compound,
            crate::render::shape::Compound::Double
        ));
        assert!(matches!(stroke.dash.as_deref(), Some([(8.0, 6.0), ..])));
        assert!(matches!(
            stroke.head.kind,
            crate::render::shape::ArrowType::Triangle
        ));
        assert!(matches!(
            stroke.head.width,
            crate::render::shape::ArrowSize::Large
        ));
        assert!(matches!(
            stroke.head.length,
            crate::render::shape::ArrowSize::Small
        ));
        assert!(matches!(
            stroke.tail.kind,
            crate::render::shape::ArrowType::Stealth
        ));
        assert!(
            matches!(
                shape.effects.as_slice(),
                [
                    crate::render::shape::Effect::Shadow {
                        offset_x_pt,
                        offset_y_pt,
                        ..
                    },
                    crate::render::shape::Effect::Reflection {
                        offset_x_pt: rx,
                        offset_y_pt: ry,
                        ..
                    }
                ] if (*offset_x_pt - 10.0).abs() < 0.001
                    && offset_y_pt.abs() < 0.001
                    && (*rx - 5.0).abs() < 0.001
                    && ry.abs() < 0.001
            ),
            "{:?}",
            shape.effects
        );
    }

    #[test]
    fn a_three_dimensional_shape_is_drawn_flat_and_its_property_is_named() {
        let shapes = "<p:sp><p:nvSpPr><p:cNvPr id=\"2\" name=\"Solid\"/></p:nvSpPr>\
             <p:spPr><a:xfrm><a:off x=\"0\" y=\"0\"/><a:ext cx=\"1270000\" cy=\"635000\"/></a:xfrm>\
             <a:solidFill><a:srgbClr val=\"FF0000\"/></a:solidFill>\
             <a:sp3d><a:extrusionH val=\"63500\"/></a:sp3d></p:spPr></p:sp>";
        let laid = laid_out(&deck(WIDESCREEN, shapes, &[]), Faces::carried()).expect("it renders");
        let page = &laid.pages[0];
        assert!(!shape_of(page).paths.is_empty());
        assert_eq!(page.report.unshown.count(UnshownKind::ShapeProperty), 1);
    }

    #[test]
    fn a_pattern_fill_is_named_and_draws_no_flat_fill() {
        let shapes = "<p:sp><p:nvSpPr><p:cNvPr id=\"2\" name=\"Pattern\"/></p:nvSpPr>\
             <p:spPr><a:xfrm><a:off x=\"0\" y=\"0\"/><a:ext cx=\"1270000\" cy=\"635000\"/></a:xfrm>\
             <a:pattFill prst=\"pct5\"><a:fgClr><a:srgbClr val=\"FF0000\"/></a:fgClr>\
             <a:bgClr><a:srgbClr val=\"FFFFFF\"/></a:bgClr></a:pattFill></p:spPr></p:sp>";
        let laid = laid_out(&deck(WIDESCREEN, shapes, &[]), Faces::carried()).expect("it renders");
        let page = &laid.pages[0];
        assert_eq!(page.report.unshown.count(UnshownKind::ShapeFill), 1);
        assert!(
            page.items
                .iter()
                .all(|item| !matches!(item, Item::Shape(_))),
            "a pattern fill draws no flat fill"
        );
    }

    #[test]
    fn a_rotated_and_flipped_shape_moves_its_geometry_and_text_together() {
        let body = format!("<a:bodyPr/><a:p>{}</a:p>", run("Turned", 1_800));
        let shapes = format!(
            "<p:sp><p:nvSpPr><p:cNvPr id=\"2\" name=\"Turned\"/></p:nvSpPr>\
             <p:spPr><a:xfrm rot=\"5400000\" flipH=\"1\"><a:off x=\"1270000\" y=\"635000\"/>\
             <a:ext cx=\"2540000\" cy=\"1270000\"/></a:xfrm>\
             <a:solidFill><a:srgbClr val=\"FF0000\"/></a:solidFill></p:spPr>\
             <p:txBody>{body}</p:txBody></p:sp>"
        );
        let laid = laid_out(&deck(WIDESCREEN, &shapes, &[]), Faces::carried()).expect("it renders");
        let page = &laid.pages[0];
        let shape = shape_of(page);
        assert!(
            matches!(
                shape.paths[0].segments[0],
                PathSegment::Move(x, y) if (x - 250.0).abs() < 0.01 && (y - 200.0).abs() < 0.01
            ),
            "{:?}",
            shape.paths[0].segments[0]
        );
        let transform = text_of(page, "Turned")
            .geometry
            .transform
            .expect("the text carries its shape's transform");
        assert!((transform.rotation_deg - 90.0).abs() < 0.01);
        assert!(transform.flip_h && !transform.flip_v);
        assert!((transform.centre_x - 200.0).abs() < 0.01);
        assert!((transform.centre_y - 100.0).abs() < 0.01);
        let text = text_of(page, "Turned");
        let (x_pt, y_pt) = transform.apply(text.geometry.x_pt, text.geometry.baseline_pt);
        let line = &lines_of(&page.items)[0];
        assert!((line.x_pt - x_pt).abs() < 0.01 && (line.y_pt - y_pt).abs() < 0.01);
        assert!(
            (line.x_pt - text.geometry.x_pt).abs() > page::FIT
                || (line.y_pt - text.geometry.baseline_pt).abs() > page::FIT
        );
    }

    #[test]
    fn a_rotated_multi_run_line_reports_one_coherent_baseline() {
        let body = "<a:bodyPr/><a:p><a:r><a:rPr lang=\"en-US\" sz=\"1800\"/><a:t>One</a:t></a:r>\
             <a:r><a:rPr lang=\"en-US\" sz=\"1800\"/><a:t>Two</a:t></a:r></a:p>";
        let shapes = format!(
            "<p:sp><p:nvSpPr><p:cNvPr id=\"2\" name=\"Turned\"/></p:nvSpPr>\
             <p:spPr><a:xfrm rot=\"5400000\"><a:off x=\"1270000\" y=\"635000\"/>\
             <a:ext cx=\"2540000\" cy=\"1270000\"/></a:xfrm></p:spPr>\
             <p:txBody>{body}</p:txBody></p:sp>"
        );
        let laid = laid_out(&deck(WIDESCREEN, &shapes, &[]), Faces::carried()).expect("it renders");
        let page = &laid.pages[0];
        let first = page
            .items
            .iter()
            .find_map(|item| match item {
                Item::Text(text) if text.text.contains("One") => Some(text),
                _ => None,
            })
            .expect("the first run is drawn");
        let transform = first
            .geometry
            .transform
            .expect("the text carries its shape's transform");
        let (x_pt, y_pt) = transform.apply(first.geometry.x_pt, first.geometry.baseline_pt);
        let line = &lines_of(&page.items)[0];
        assert!((line.x_pt - x_pt).abs() < 0.01 && (line.y_pt - y_pt).abs() < 0.01);
    }

    #[test]
    fn a_connector_is_drawn_with_its_arrowhead() {
        let shapes = "<p:cxnSp><p:nvCxnSpPr><p:cNvPr id=\"2\" name=\"Connector\"/></p:nvCxnSpPr>\
             <p:spPr><a:xfrm><a:off x=\"1270000\" y=\"635000\"/>\
             <a:ext cx=\"2540000\" cy=\"1270000\"/></a:xfrm>\
             <a:prstGeom prst=\"line\"><a:avLst/></a:prstGeom>\
             <a:ln w=\"19050\"><a:solidFill><a:srgbClr val=\"FF0000\"/></a:solidFill>\
             <a:tailEnd type=\"triangle\"/></a:ln></p:spPr></p:cxnSp>";
        let laid = laid_out(&deck(WIDESCREEN, shapes, &[]), Faces::carried()).expect("it renders");
        let page = &laid.pages[0];
        assert_eq!(page.report.unshown.count(UnshownKind::Shape), 0);
        let shape = shape_of(page);
        assert!(
            matches!(&shape.paths[0].stroke, Some(stroke) if stroke.tail.kind == crate::render::shape::ArrowType::Triangle),
            "a connector draws its outline"
        );
    }

    #[test]
    fn a_none_arrow_with_malformed_sizes_is_not_an_outline_loss() {
        let shapes = "<p:cxnSp><p:nvCxnSpPr><p:cNvPr id=\"2\" name=\"Connector\"/></p:nvCxnSpPr>\
             <p:spPr><a:xfrm><a:off x=\"1270000\" y=\"635000\"/>\
             <a:ext cx=\"2540000\" cy=\"1270000\"/></a:xfrm>\
             <a:prstGeom prst=\"line\"><a:avLst/></a:prstGeom>\
             <a:ln w=\"19050\"><a:solidFill><a:srgbClr val=\"FF0000\"/></a:solidFill>\
             <a:tailEnd type=\"none\" w=\"bogus\" len=\"bogus\"/></a:ln></p:spPr></p:cxnSp>";
        let laid = laid_out(&deck(WIDESCREEN, shapes, &[]), Faces::carried()).expect("it renders");
        let page = &laid.pages[0];
        assert_eq!(page.report.unshown.count(UnshownKind::ShapeOutline), 0);
        let shape = shape_of(page);
        assert_eq!(
            shape.paths[0]
                .stroke
                .as_ref()
                .expect("an outline")
                .tail
                .kind,
            crate::render::shape::ArrowType::None
        );
    }

    #[test]
    fn a_rotated_group_turns_its_children() {
        let child = "<p:sp><p:nvSpPr><p:cNvPr id=\"2\" name=\"Child\"/></p:nvSpPr>\
             <p:spPr><a:xfrm><a:off x=\"0\" y=\"0\"/><a:ext cx=\"1270000\" cy=\"635000\"/></a:xfrm>\
             <a:solidFill><a:srgbClr val=\"FF0000\"/></a:solidFill></p:spPr></p:sp>";
        let shapes = format!(
            "<p:grpSp><p:grpSpPr><a:xfrm rot=\"5400000\"><a:off x=\"0\" y=\"0\"/>\
             <a:ext cx=\"1270000\" cy=\"635000\"/><a:chOff x=\"0\" y=\"0\"/>\
             <a:chExt cx=\"1270000\" cy=\"635000\"/></a:xfrm></p:grpSpPr>{child}</p:grpSp>"
        );
        let laid = laid_out(&deck(WIDESCREEN, &shapes, &[]), Faces::carried()).expect("it renders");
        let page = &laid.pages[0];
        assert_eq!(page.report.unshown.count(UnshownKind::ShapeProperty), 0);
        let (left, top, right, bottom) = bounds(&shape_of(page).paths[0].segments);
        assert!((right - left - 50.0).abs() < 0.01, "{left}..{right}");
        assert!((bottom - top - 100.0).abs() < 0.01, "{top}..{bottom}");
    }

    #[test]
    fn a_group_fill_is_inherited_by_its_children() {
        let child = "<p:sp><p:nvSpPr><p:cNvPr id=\"2\" name=\"Child\"/></p:nvSpPr>\
             <p:spPr><a:xfrm><a:off x=\"0\" y=\"0\"/><a:ext cx=\"1270000\" cy=\"635000\"/></a:xfrm>\
             <a:grpFill/></p:spPr></p:sp>";
        let shapes = format!(
            "<p:grpSp><p:grpSpPr><a:xfrm><a:off x=\"0\" y=\"0\"/>\
             <a:ext cx=\"1270000\" cy=\"635000\"/><a:chOff x=\"0\" y=\"0\"/>\
             <a:chExt cx=\"1270000\" cy=\"635000\"/></a:xfrm>\
             <a:solidFill><a:srgbClr val=\"00FF00\"/></a:solidFill></p:grpSpPr>{child}</p:grpSp>"
        );
        let laid = laid_out(&deck(WIDESCREEN, &shapes, &[]), Faces::carried()).expect("it renders");
        assert!(
            matches!(fill_of(&laid.pages[0]), Fill::Solid(ink)
                if ink.colour.iter().zip([0.0, 1.0, 0.0]).all(|(got, want)| (*got - want).abs() < f64::EPSILON)),
            "{:?}",
            fill_of(&laid.pages[0])
        );
    }

    #[test]
    fn a_nested_group_s_solid_fill_overrides_an_outer_picture_fill() {
        let child = "<p:sp><p:nvSpPr><p:cNvPr id=\"3\" name=\"Child\"/></p:nvSpPr>\
             <p:spPr><a:xfrm><a:off x=\"0\" y=\"0\"/><a:ext cx=\"1270000\" cy=\"635000\"/></a:xfrm>\
             <a:grpFill/></p:spPr></p:sp>";
        let inner = format!(
            "<p:grpSp><p:grpSpPr><a:xfrm><a:off x=\"0\" y=\"0\"/>\
             <a:ext cx=\"1270000\" cy=\"635000\"/><a:chOff x=\"0\" y=\"0\"/>\
             <a:chExt cx=\"1270000\" cy=\"635000\"/></a:xfrm>\
             <a:solidFill><a:srgbClr val=\"00FF00\"/></a:solidFill></p:grpSpPr>{child}</p:grpSp>"
        );
        let shapes = format!(
            "<p:grpSp><p:grpSpPr><a:xfrm><a:off x=\"0\" y=\"0\"/>\
             <a:ext cx=\"1270000\" cy=\"635000\"/><a:chOff x=\"0\" y=\"0\"/>\
             <a:chExt cx=\"1270000\" cy=\"635000\"/></a:xfrm>\
             <a:blipFill><a:blip r:embed=\"rId1\"/></a:blipFill></p:grpSpPr>{inner}</p:grpSp>"
        );
        let relationships = format!(
            "<Relationships xmlns=\"{REL}\"><Relationship Id=\"rId1\" Type=\"{R}/image\" \
             Target=\"../media/image1.png\"/></Relationships>"
        );
        let parts = deck(
            WIDESCREEN,
            &shapes,
            &[
                (
                    "ppt/slides/_rels/slide1.xml.rels",
                    relationships.into_bytes(),
                ),
                ("ppt/media/image1.png", png()),
            ],
        );
        let laid = laid_out(&parts, Faces::carried()).expect("it renders");
        assert_eq!(pictures_of(&laid.pages[0].items).len(), 0);
        assert!(
            matches!(fill_of(&laid.pages[0]), Fill::Solid(ink)
                if ink.colour.iter().zip([0.0, 1.0, 0.0]).all(|(got, want)| (*got - want).abs() < f64::EPSILON)),
            "{:?}",
            fill_of(&laid.pages[0])
        );
    }

    #[test]
    fn a_table_without_a_usable_transform_is_named() {
        let table = |xfrm: &str| {
            format!(
                "<p:graphicFrame>{xfrm}<a:graphic><a:graphicData uri=\"{A}/table\">\
                 <a:tbl><a:tblPr/><a:tblGrid><a:gridCol w=\"3048000\"/></a:tblGrid>\
                 <a:tr h=\"457200\">{}</a:tr></a:tbl></a:graphicData></a:graphic></p:graphicFrame>",
                cell("Cell")
            )
        };
        for xfrm in [
            String::new(),
            "<p:xfrm><a:off x=\"bad\" y=\"0\"/><a:ext cx=\"6096000\" cy=\"914400\"/></p:xfrm>"
                .to_string(),
        ] {
            let laid = laid_out(&deck(WIDESCREEN, &table(&xfrm), &[]), Faces::carried())
                .expect("it renders");
            assert_eq!(
                laid.pages[0]
                    .report
                    .unshown
                    .count(UnshownKind::ShapeProperty),
                1
            );
            assert!(
                lines_of(&laid.pages[0].items).is_empty(),
                "the table drew text"
            );
        }
    }

    #[test]
    fn malformed_gradient_and_effect_values_are_named() {
        let shapes = "<p:sp><p:nvSpPr><p:cNvPr id=\"2\" name=\"Bad\"/></p:nvSpPr>\
             <p:spPr><a:xfrm><a:off x=\"0\" y=\"0\"/><a:ext cx=\"1270000\" cy=\"635000\"/></a:xfrm>\
             <a:prstGeom prst=\"rect\"><a:avLst/></a:prstGeom><a:gradFill><a:gsLst>\
             <a:gs pos=\"bad\"><a:srgbClr val=\"FF0000\"/></a:gs>\
             <a:gs pos=\"100000\"><a:srgbClr val=\"0000FF\"/></a:gs></a:gsLst>\
             <a:lin ang=\"bad\"/></a:gradFill><a:effectLst>\
             <a:outerShdw dist=\"bad\" dir=\"bad\"><a:srgbClr val=\"000000\"/></a:outerShdw>\
             <a:reflection dist=\"bad\" dir=\"bad\"/></a:effectLst></p:spPr></p:sp>";
        let laid = laid_out(&deck(WIDESCREEN, shapes, &[]), Faces::carried()).expect("it renders");
        let page = &laid.pages[0];
        assert_eq!(page.report.unshown.count(UnshownKind::ShapeFill), 1);
        assert_eq!(page.report.unshown.count(UnshownKind::ShapeEffect), 1);
    }

    #[test]
    fn malformed_outline_and_style_reference_values_are_named() {
        let outline = "<p:sp><p:nvSpPr><p:cNvPr id=\"2\" name=\"Bad outline\"/></p:nvSpPr>\
             <p:spPr><a:xfrm><a:off x=\"0\" y=\"0\"/><a:ext cx=\"1270000\" cy=\"635000\"/></a:xfrm>\
             <a:ln w=\"bad\"><a:solidFill><a:srgbClr val=\"000000\"/></a:solidFill>\
             <a:miter lim=\"bad\"/></a:ln></p:spPr></p:sp>";
        let laid = laid_out(&deck(WIDESCREEN, outline, &[]), Faces::carried()).expect("it renders");
        assert_eq!(
            laid.pages[0]
                .report
                .unshown
                .count(UnshownKind::ShapeOutline),
            1
        );

        let references = "<p:sp><p:nvSpPr><p:cNvPr id=\"2\" name=\"Bad refs\"/></p:nvSpPr>\
             <p:spPr><a:xfrm><a:off x=\"0\" y=\"0\"/><a:ext cx=\"1270000\" cy=\"635000\"/></a:xfrm>\
             </p:spPr><p:style><a:lnRef idx=\"bad\"/><a:fillRef idx=\"bad\"/>\
             <a:effectRef idx=\"bad\"/></p:style></p:sp>";
        let laid =
            laid_out(&deck(WIDESCREEN, references, &[]), Faces::carried()).expect("it renders");
        let page = &laid.pages[0];
        assert_eq!(page.report.unshown.count(UnshownKind::ShapeFill), 1);
        assert_eq!(page.report.unshown.count(UnshownKind::ShapeOutline), 1);
        assert_eq!(page.report.unshown.count(UnshownKind::ShapeEffect), 1);
    }

    #[test]
    fn a_malformed_custom_dash_stop_is_named() {
        let outline = "<p:sp><p:nvSpPr><p:cNvPr id=\"2\" name=\"Bad dash\"/></p:nvSpPr>\
             <p:spPr><a:xfrm><a:off x=\"0\" y=\"0\"/><a:ext cx=\"1270000\" cy=\"635000\"/></a:xfrm>\
             <a:ln w=\"25400\"><a:solidFill><a:srgbClr val=\"000000\"/></a:solidFill>\
             <a:custDash><a:ds d=\"bad\" sp=\"100000\"/></a:custDash></a:ln></p:spPr></p:sp>";
        let laid = laid_out(&deck(WIDESCREEN, outline, &[]), Faces::carried()).expect("it renders");
        let page = &laid.pages[0];
        let shape = shape_of(page);
        assert!(shape.paths[0].stroke.is_some(), "the outline is drawn");
        assert_eq!(page.report.unshown.count(UnshownKind::ShapeOutline), 1);
    }

    #[test]
    fn a_malformed_picture_alpha_is_named() {
        let shapes = "<p:sp><p:nvSpPr><p:cNvPr id=\"2\" name=\"Bad alpha\"/></p:nvSpPr>\
             <p:spPr><a:xfrm><a:off x=\"0\" y=\"0\"/><a:ext cx=\"1270000\" cy=\"635000\"/></a:xfrm>\
             <a:blipFill><a:blip r:embed=\"rId1\"><a:alphaModFix amt=\"bad\"/></a:blip>\
             <a:stretch><a:fillRect/></a:stretch></a:blipFill></p:spPr></p:sp>";
        let relationships = format!(
            "<Relationships xmlns=\"{REL}\"><Relationship Id=\"rId1\" Type=\"{R}/image\" \
             Target=\"../media/image1.png\"/></Relationships>"
        );
        let parts = deck(
            WIDESCREEN,
            shapes,
            &[
                (
                    "ppt/slides/_rels/slide1.xml.rels",
                    relationships.into_bytes(),
                ),
                ("ppt/media/image1.png", png()),
            ],
        );
        let laid = laid_out(&parts, Faces::carried()).expect("it renders");
        let page = &laid.pages[0];
        assert_eq!(page.report.unshown.count(UnshownKind::ShapeFill), 1);
        assert!(
            matches!(fill_of(page), Fill::Picture { alpha, .. } if (*alpha - 1.0).abs() < 1e-9),
            "{:?}",
            fill_of(page)
        );
    }

    #[test]
    fn picture_fill_insets_are_named() {
        for (rect, expected) in [
            ("<a:fillRect l=\"10000\"/>", 1),
            ("<a:fillRect l=\"bad\"/>", 1),
            ("<a:fillRect l=\"0\"/>", 0),
        ] {
            let shapes = format!(
                "<p:sp><p:nvSpPr><p:cNvPr id=\"2\" name=\"Inset\"/></p:nvSpPr>\
                 <p:spPr><a:xfrm><a:off x=\"0\" y=\"0\"/><a:ext cx=\"1270000\" cy=\"635000\"/></a:xfrm>\
                 <a:blipFill><a:blip r:embed=\"rId1\"/><a:stretch>{rect}</a:stretch></a:blipFill>\
                 </p:spPr></p:sp>"
            );
            let relationships = format!(
                "<Relationships xmlns=\"{REL}\"><Relationship Id=\"rId1\" Type=\"{R}/image\" \
                 Target=\"../media/image1.png\"/></Relationships>"
            );
            let parts = deck(
                WIDESCREEN,
                &shapes,
                &[
                    (
                        "ppt/slides/_rels/slide1.xml.rels",
                        relationships.into_bytes(),
                    ),
                    ("ppt/media/image1.png", png()),
                ],
            );
            let laid = laid_out(&parts, Faces::carried()).expect("it renders");
            let page = &laid.pages[0];
            assert_eq!(
                page.report.unshown.count(UnshownKind::ShapeFill),
                expected,
                "{rect}"
            );
            assert!(
                matches!(fill_of(page), Fill::Picture { .. }),
                "{:?}",
                fill_of(page)
            );
        }
    }

    #[test]
    fn stored_norm_autofit_scales_runs_and_reduces_line_spacing() {
        let render = |autofit: &str| {
            let body = format!(
                "<a:bodyPr>{autofit}</a:bodyPr><a:p>{}</a:p><a:p>{}</a:p>",
                run("One", 2_000),
                run("Two", 2_000),
            );
            let shapes = text_box((0, 0, 6_096_000, 1_828_800), &body);
            laid_out(&deck(WIDESCREEN, &shapes, &[]), Faces::carried()).expect("it renders")
        };
        let scaled = render("<a:normAutofit fontScale=\"75000\" lnSpcReduction=\"20000\"/>");
        let plain = render("");
        let one = text_of(&scaled.pages[0], "One");
        assert!(
            (one.geometry.size_pt - 15.0).abs() < 0.01,
            "{}",
            one.geometry.size_pt
        );
        let gap = |laid: &Laid| {
            let lines = lines_of(&laid.pages[0].items);
            lines[1].y_pt - lines[0].y_pt
        };
        let scaled_gap = gap(&scaled);
        let plain_gap = gap(&plain);
        assert!(
            (scaled_gap - plain_gap * 0.6).abs() < 0.05,
            "line spacing scales by fontScale and lnSpcReduction: {scaled_gap} against {plain_gap}"
        );
    }

    #[test]
    fn norm_autofit_without_a_stored_scale_is_drawn_stated_and_named() {
        let body = format!(
            "<a:bodyPr><a:normAutofit/></a:bodyPr><a:p>{}</a:p>",
            run("Stated", 2_000)
        );
        let shapes = text_box((0, 0, 6_096_000, 914_400), &body);
        let laid = laid_out(&deck(WIDESCREEN, &shapes, &[]), Faces::carried()).expect("it renders");
        let page = &laid.pages[0];
        let text = text_of(page, "Stated");
        assert!(
            (text.geometry.size_pt - 20.0).abs() < 0.01,
            "{}",
            text.geometry.size_pt
        );
        let named = vocabulary().marks.get("render_autofit_unscaled");
        assert!(
            page.report.notes.iter().any(|note| note.as_str() == named),
            "the page names the unscaled autofit: {:?}",
            page.report.notes
        );
        let shape = format!(
            "<a:bodyPr><a:spAutoFit/></a:bodyPr><a:p>{}</a:p>",
            run("Stated", 2_000)
        );
        let shapes = text_box((0, 0, 6_096_000, 914_400), &shape);
        let laid = laid_out(&deck(WIDESCREEN, &shapes, &[]), Faces::carried()).expect("it renders");
        assert!(
            !laid.pages[0]
                .report
                .notes
                .iter()
                .any(|note| note.as_str() == named),
            "spAutoFit resizes the shape rather than naming an unscaled shrink: {:?}",
            laid.pages[0].report.notes
        );
    }

    #[test]
    fn a_rotated_shape_rotates_its_run_decorations_with_it() {
        let body = "<a:bodyPr/><a:p><a:r><a:rPr lang=\"en-US\" sz=\"1800\" u=\"sng\"/>\
             <a:t>Under</a:t></a:r></a:p>";
        let shapes = format!(
            "<p:sp><p:nvSpPr><p:cNvPr id=\"2\" name=\"Turned\"/></p:nvSpPr>\
             <p:spPr><a:xfrm rot=\"5400000\"><a:off x=\"1270000\" y=\"635000\"/>\
             <a:ext cx=\"2540000\" cy=\"1270000\"/></a:xfrm></p:spPr>\
             <p:txBody>{body}</p:txBody></p:sp>"
        );
        let laid = laid_out(&deck(WIDESCREEN, &shapes, &[]), Faces::carried()).expect("it renders");
        let page = &laid.pages[0];
        let text = text_of(page, "Under");
        assert!(
            (text
                .geometry
                .transform
                .expect("text transform")
                .rotation_deg
                - 90.0)
                .abs()
                < 0.01
        );
        assert!(
            page.items.iter().any(|item| matches!(
                item,
                Item::Rule(rule)
                    if rule.transform.is_some_and(|transform| (transform.rotation_deg - 90.0).abs() < 0.01)
            )),
            "the underline carries the shape's rotation"
        );
    }

    #[test]
    fn a_rotated_shape_turns_its_equation_s_strokes_with_it() {
        let body = concat!(
            "<a:bodyPr/><a:p><a14:m xmlns:a14=\"http://schemas.microsoft.com/office/drawing/2010/main\" ",
            "xmlns:m=\"http://schemas.openxmlformats.org/officeDocument/2006/math\"><m:oMath>",
            "<m:rad><m:radPr><m:degHide m:val=\"1\"/></m:radPr><m:deg/>",
            "<m:e><m:r><m:t>x</m:t></m:r></m:e></m:rad></m:oMath></a14:m></a:p>",
        );
        let box_of = |turn: &str| {
            let shapes = format!(
                "<p:sp><p:nvSpPr><p:cNvPr id=\"2\" name=\"Turned\"/></p:nvSpPr>\
                 <p:spPr><a:xfrm {turn}><a:off x=\"1270000\" y=\"635000\"/>\
                 <a:ext cx=\"2540000\" cy=\"1270000\"/></a:xfrm></p:spPr>\
                 <p:txBody>{body}</p:txBody></p:sp>"
            );
            let laid =
                laid_out(&deck(WIDESCREEN, &shapes, &[]), Faces::carried()).expect("it renders");
            let path = laid.pages[0]
                .items
                .iter()
                .find_map(|item| match item {
                    Item::Path(path) => Some(path),
                    _ => None,
                })
                .expect("the radical draws its stroke");
            let (mut left, mut right) = (f64::INFINITY, f64::NEG_INFINITY);
            let (mut top, mut bottom) = (f64::INFINITY, f64::NEG_INFINITY);
            for segment in &path.segments {
                let (x, y) = match *segment {
                    PathSegment::Move(x, y)
                    | PathSegment::Line(x, y)
                    | PathSegment::Curve(_, _, _, _, x, y) => (x, y),
                };
                left = left.min(path.x_pt + x);
                right = right.max(path.x_pt + x);
                top = top.min(path.y_pt + y);
                bottom = bottom.max(path.y_pt + y);
            }
            (right - left, bottom - top)
        };
        let (width, height) = box_of("");
        let (turned_width, turned_height) = box_of("rot=\"5400000\"");
        assert!(
            (turned_width - height).abs() < 0.5 && (turned_height - width).abs() < 0.5,
            "the equation's stroke turns with the shape: {turned_width}x{turned_height} against \
             {width}x{height}"
        );
    }

    #[test]
    fn vertical_text_lays_out_in_a_swapped_frame_and_rotates_its_glyphs() {
        let text = "one two three four";
        let frame = (0, 0, 1_270_000, 6_350_000);
        let render = |properties: &str| {
            let body = format!("<a:bodyPr {properties}/><a:p>{}</a:p>", run(text, 1_800));
            let shapes = text_box(frame, &body);
            laid_out(&deck(WIDESCREEN, &shapes, &[]), Faces::carried()).expect("it renders")
        };
        let horizontal = render("");
        assert!(
            lines_of(&horizontal.pages[0].items).len() > 1,
            "the narrow box wraps horizontal text"
        );
        for (mode, degrees) in [("vert", 90.0), ("vert270", 270.0)] {
            let laid = render(&format!("vert=\"{mode}\""));
            let page = &laid.pages[0];
            let transform = text_of(page, text)
                .geometry
                .transform
                .expect("vertical text carries a transform");
            assert!(
                (transform.rotation_deg - degrees).abs() < 0.01,
                "{mode} turns {degrees} degrees: {}",
                transform.rotation_deg
            );
            assert_eq!(
                lines_of(&page.items).len(),
                1,
                "{mode} wraps at the box's height rather than its width"
            );
        }
        let stacked = render("vert=\"eaVert\"");
        let page = &stacked.pages[0];
        assert!(
            page.report
                .notes
                .iter()
                .any(|note| { note.as_str() == vocabulary().marks.get("render_vertical_stacked") }),
            "a stacked mode is named: {:?}",
            page.report.notes
        );
        assert!(
            page.items.iter().all(|item| match item {
                Item::Text(text) => text.geometry.transform.is_none(),
                _ => true,
            }),
            "stacked text draws horizontally"
        );
    }

    #[test]
    fn transformed_text_is_reported_outside_by_its_drawn_box() {
        let frame = (0, 0, 6_096_000, 914_400);
        let text_of = |laid: &Laid, needle: &str| {
            laid.pages[0]
                .items
                .iter()
                .find_map(|item| match item {
                    Item::Text(text) if text.text.contains(needle) => Some(text.clone()),
                    _ => None,
                })
                .expect("the text")
        };
        for mode in ["vert", "vert270"] {
            let body = format!(
                "<a:bodyPr vert=\"{mode}\"/><a:p>{}</a:p>",
                run("one two", 1_800)
            );
            let shapes = text_box(frame, &body);
            let laid =
                laid_out(&deck(WIDESCREEN, &shapes, &[]), Faces::carried()).expect("it renders");
            let page = &laid.pages[0];
            let text = text_of(&laid, "one");
            assert!(
                !Page::outside(&text, page.geometry.width_pt, page.geometry.height_pt),
                "{mode}: the rotated text lies inside the page"
            );
        }
        let body = format!("<a:bodyPr/><a:p>{}</a:p>", run("one two", 1_800));
        let shapes = format!(
            "<p:sp><p:spPr><a:xfrm rot=\"5400000\"><a:off x=\"0\" y=\"0\"/>\
             <a:ext cx=\"6096000\" cy=\"914400\"/></a:xfrm></p:spPr>\
             <p:txBody>{body}</p:txBody></p:sp>"
        );
        let laid = laid_out(&deck(WIDESCREEN, &shapes, &[]), Faces::carried()).expect("it renders");
        let page = &laid.pages[0];
        let text = text_of(&laid, "one");
        assert!(
            Page::outside(&text, page.geometry.width_pt, page.geometry.height_pt),
            "the rotated box reaches above the page and is named"
        );
    }

    #[test]
    fn a_break_ends_the_line_and_a_slide_number_field_prints_the_slide_s_position() {
        let body = format!(
            "<a:bodyPr/><a:p>{}<a:br/><a:fld id=\"{{1}}\" type=\"slidenum\">\
             <a:rPr lang=\"en-US\" sz=\"1800\"/><a:t>Seven</a:t></a:fld></a:p>",
            run("First", 1_800),
        );
        let shapes = text_box((0, 0, 6_096_000, 1_828_800), &body);
        let laid = laid_out(&deck(WIDESCREEN, &shapes, &[]), Faces::carried()).expect("it renders");
        let page = &laid.pages[0];
        let lines = lines_of(&page.items);
        assert_eq!(lines.len(), 2, "{lines:?}");
        assert_eq!(lines[0].text, "First", "{lines:?}");
        assert_eq!(lines[1].text, "1", "{lines:?}");
        assert!(text_of(page, "1").geometry.size_pt > 17.0);
    }

    #[test]
    fn a_date_field_prints_the_given_moment_and_names_the_missing_one() {
        let body = "<a:bodyPr/><a:p><a:fld id=\"{1}\" type=\"datetime\">\
                    <a:rPr lang=\"en-US\" sz=\"1800\"/><a:t>cached</a:t></a:fld></a:p>";
        let shapes = text_box((0, 0, 6_096_000, 1_828_800), body);
        let parts = deck(WIDESCREEN, &shapes, &[]);
        let moment = crate::FormulaInput {
            moment: Some(crate::Moment {
                unix_seconds: 0,
                zone_offset_minutes: 0,
            }),
            seed: None,
        };
        let laid =
            super::render(&parts, "deck.pptx", Faces::carried(), &moment).expect("it renders");
        assert_eq!(lines_of(&laid.pages[0].items)[0].text, "1970-01-01 00:00");
        let laid = laid_out(&parts, Faces::carried()).expect("it renders");
        let page = &laid.pages[0];
        assert!(
            lines_of(&page.items).is_empty(),
            "{:?}",
            lines_of(&page.items)
        );
        assert_eq!(
            page.report.stated,
            [
                "a printed date or time field is stated, and no moment was given, so it prints \
              nothing"
            ]
        );
    }

    #[test]
    fn a_run_draws_its_highlight_underline_and_strike() {
        let body = "<a:bodyPr/><a:p><a:r><a:rPr lang=\"en-US\" sz=\"2000\" u=\"sng\" \
             strike=\"sngStrike\"><a:solidFill><a:srgbClr val=\"000000\"/></a:solidFill>\
             <a:highlight><a:srgbClr val=\"FFFF00\"/></a:highlight></a:rPr>\
             <a:t>Marked</a:t></a:r></a:p>";
        let shapes = text_box((0, 0, 6_096_000, 914_400), body);
        let laid = laid_out(&deck(WIDESCREEN, &shapes, &[]), Faces::carried()).expect("it renders");
        let page = &laid.pages[0];
        let text_at = page
            .items
            .iter()
            .position(|item| matches!(item, Item::Text(text) if text.text == "Marked"))
            .expect("the run is drawn");
        let rules: Vec<usize> = page
            .items
            .iter()
            .enumerate()
            .filter_map(|(index, item)| matches!(item, Item::Rule(_)).then_some(index))
            .collect();
        assert!(
            rules.iter().any(|index| {
                matches!(
                    &page.items[*index],
                    Item::Rule(rule)
                        if rule.colour.iter().zip([1.0, 1.0, 0.0]).all(|(got, want)| {
                            (got - want).abs() < 1e-9
                        })
                ) && *index < text_at
            }),
            "the highlight stands behind the run"
        );
        assert_eq!(
            rules.len(),
            3,
            "one highlight, one underline and one strike"
        );
    }

    #[test]
    fn an_underline_style_the_arm_cannot_draw_falls_back_and_is_named() {
        let body = "<a:bodyPr/><a:p><a:r><a:rPr lang=\"en-US\" sz=\"1800\" u=\"dashLong\"/>\
             <a:t>Dashed</a:t></a:r></a:p>";
        let shapes = text_box((0, 0, 6_096_000, 914_400), body);
        let laid = laid_out(&deck(WIDESCREEN, &shapes, &[]), Faces::carried()).expect("it renders");
        let page = &laid.pages[0];
        assert!(
            page.report.notes.iter().any(|note| {
                note.as_str()
                    == vocabulary()
                        .marks
                        .format("render_underline_style", &[("style", "dashLong")])
            }),
            "the fallback is named: {:?}",
            page.report.notes
        );
        assert_eq!(
            page.items
                .iter()
                .filter(|item| matches!(item, Item::Rule(_)))
                .count(),
            1,
            "the underline is drawn as a single stroke"
        );
    }

    #[test]
    fn all_caps_draw_capitals_and_report_the_source() {
        let body = "<a:bodyPr/><a:p><a:r><a:rPr lang=\"en-US\" sz=\"1800\" cap=\"all\"/>\
             <a:t>Mixed Case</a:t></a:r></a:p>";
        let shapes = text_box((0, 0, 6_096_000, 914_400), body);
        let laid = laid_out(&deck(WIDESCREEN, &shapes, &[]), Faces::carried()).expect("it renders");
        let page = &laid.pages[0];
        let drawn = text_of(page, "MIXED CASE");
        assert_eq!(drawn.reported.as_deref(), Some("Mixed Case"));
        assert!(
            (drawn.geometry.size_pt - 18.0).abs() < 0.01,
            "{}",
            drawn.geometry.size_pt
        );
        assert_eq!(lines_of(&page.items)[0].text, "Mixed Case");
    }

    #[test]
    fn small_caps_draw_lowercase_letters_smaller_and_report_the_source() {
        let body = "<a:bodyPr/><a:p><a:r><a:rPr lang=\"en-US\" sz=\"2000\" cap=\"small\"/>\
             <a:t>Hello</a:t></a:r></a:p>";
        let shapes = text_box((0, 0, 6_096_000, 914_400), body);
        let laid = laid_out(&deck(WIDESCREEN, &shapes, &[]), Faces::carried()).expect("it renders");
        let page = &laid.pages[0];
        let capital = text_of(page, "H");
        assert!(
            (capital.geometry.size_pt - 20.0).abs() < 0.01,
            "{}",
            capital.geometry.size_pt
        );
        let small = text_of(page, "ELLO");
        assert!(
            (small.geometry.size_pt - 16.0).abs() < 0.01,
            "{}",
            small.geometry.size_pt
        );
        assert_eq!(small.reported.as_deref(), Some("ello"));
        assert_eq!(lines_of(&page.items)[0].text, "Hello");
    }

    #[test]
    fn a_baseline_shift_raises_a_smaller_run_and_spacing_widens_its_advance() {
        let body = "<a:bodyPr/><a:p>\
             <a:r><a:rPr lang=\"en-US\" sz=\"2000\"/><a:t>A</a:t></a:r>\
             <a:r><a:rPr lang=\"en-US\" sz=\"2000\" baseline=\"30000\"/>\
             <a:t>B</a:t></a:r></a:p>";
        let shapes = text_box((0, 0, 6_096_000, 914_400), body);
        let laid = laid_out(&deck(WIDESCREEN, &shapes, &[]), Faces::carried()).expect("it renders");
        let page = &laid.pages[0];
        let base = text_of(page, "A");
        let raised = text_of(page, "B");
        assert!(
            (raised.geometry.size_pt - 13.0).abs() < 0.01,
            "{}",
            raised.geometry.size_pt
        );
        assert!(
            (base.geometry.baseline_pt - raised.geometry.baseline_pt - 6.0).abs() < 0.01,
            "a 30% baseline rises six points at 20 pt: {} against {}",
            base.geometry.baseline_pt,
            raised.geometry.baseline_pt
        );
        let spaced = "<a:bodyPr/><a:p><a:r><a:rPr lang=\"en-US\" sz=\"1000\" spc=\"600\"/>\
             <a:t>ab</a:t></a:r></a:p>";
        let shapes = text_box((0, 0, 6_096_000, 914_400), spaced);
        let laid = laid_out(&deck(WIDESCREEN, &shapes, &[]), Faces::carried()).expect("it renders");
        assert!((text_of(&laid.pages[0], "ab").style.letter_spacing_pt - 6.0).abs() < 0.01);
    }

    #[test]
    fn justified_lines_stretch_spaces_and_justlow_stretches_the_last_line() {
        let body = |align: &str| {
            format!(
                "<a:bodyPr/><a:p><a:pPr algn=\"{align}\"/>{}<a:br/>{}</a:p>",
                run("one two", 1_800),
                run("three four", 1_800),
            )
        };
        let render = |align: &str| {
            let shapes = text_box((0, 0, 4_064_000, 1_828_800), &body(align));
            laid_out(&deck(WIDESCREEN, &shapes, &[]), Faces::carried()).expect("it renders")
        };
        let widths = |align: &str| -> Vec<f64> {
            let laid = render(align);
            detail_lines(&laid.pages[0].items)
                .into_iter()
                .map(|line| line.width_pt)
                .collect()
        };
        let left = widths("l");
        let justified = widths("just");
        let distributed = widths("justLow");
        assert!(
            justified[0] > left[0] + 5.0,
            "the first justified line stretches: {} against {}",
            justified[0],
            left[0]
        );
        assert!(
            (justified[1] - left[1]).abs() < 0.5,
            "the last justified line is not stretched: {} against {}",
            justified[1],
            left[1]
        );
        assert!(
            distributed[0] > left[0] + 5.0 && distributed[1] > left[1] + 5.0,
            "justLow stretches both lines: {distributed:?} against {left:?}"
        );
    }

    #[test]
    fn a_justified_right_to_left_line_stretches() {
        let body = |align: &str| {
            format!(
                "<a:bodyPr/><a:p><a:pPr algn=\"{align}\" rtl=\"1\"/>{}<a:br/>{}</a:p>",
                run("one two", 1_800),
                run("three four", 1_800),
            )
        };
        let width = |align: &str| {
            let shapes = text_box((0, 0, 4_064_000, 1_828_800), &body(align));
            let laid =
                laid_out(&deck(WIDESCREEN, &shapes, &[]), Faces::carried()).expect("it renders");
            detail_lines(&laid.pages[0].items)[0].width_pt
        };
        let justified = width("just");
        let left = width("l");
        assert!(
            justified > left + 5.0,
            "the justified right-to-left line stretches: {justified} against {left}"
        );
    }

    #[test]
    fn a_right_to_left_paragraph_aligns_to_the_frame_s_stated_edge() {
        let edge = |align: &str| -> (f64, f64) {
            let body = format!(
                r#"<a:bodyPr lIns="0" rIns="0"/><a:p><a:pPr algn="{align}" rtl="1"/>{}</a:p>"#,
                run("one", 1_800)
            );
            let shapes = text_box((0, 0, 3_657_600, 1_270_000), &body);
            let laid =
                laid_out(&deck(WIDESCREEN, &shapes, &[]), Faces::carried()).expect("it renders");
            let line = &detail_lines(&laid.pages[0].items)[0];
            (line.line.x_pt, line.line.x_pt + line.width_pt)
        };
        let (left, _) = edge("l");
        assert!(
            left.abs() < 0.5,
            "a right-to-left left-aligned line starts at the frame's left edge: {left}"
        );
        let (centre_left, centre_right) = edge("ctr");
        assert!(
            (f64::midpoint(centre_left, centre_right) - 144.0).abs() < 0.5,
            "the line is centred in the frame: {}",
            f64::midpoint(centre_left, centre_right)
        );
        let (_, right) = edge("r");
        assert!(
            (right - 288.0).abs() < 0.5,
            "a right-to-left right-aligned line ends at the frame's right edge: {right}"
        );
    }

    #[test]
    fn a_right_to_left_paragraph_ignores_an_inherited_alignment() {
        // The layout states `algn="l"` for the content placeholder. A right-to-left paragraph that
        // states no alignment of its own stands at its start edge — the reference's placement —
        // rather than at the physical left edge the layout's statement would put it.
        let content = CONTENT_STATES.replace("<a:lvl1pPr ", r#"<a:lvl1pPr algn="l" "#);
        let layout = layout(TITLE_STATES, &content);
        let shapes = placeholder_shape(
            r#"<p:ph idx="1"/>"#,
            &format!(
                r#"<a:bodyPr/><a:p><a:pPr rtl="1"/>{}</a:p>"#,
                run("one", 1_800)
            ),
        );
        let parts = layout_deck(&layout, &slide(&shapes));
        let laid = laid_out(&parts, Faces::carried()).expect("it renders");
        let x = laid.pages[0]
            .items
            .iter()
            .find_map(|item| match item {
                Item::Text(text) if text.text == "one" => Some(text.geometry.x_pt),
                _ => None,
            })
            .expect("the paragraph is drawn");
        assert!(
            x > 500.0,
            "a right-to-left paragraph with no alignment of its own stands at its start edge: {x}"
        );
    }

    #[test]
    fn a_justified_line_keeps_its_spaces_at_a_small_size() {
        let body = format!(
            "<a:bodyPr lIns=\"0\" rIns=\"0\"/><a:p><a:pPr algn=\"just\"/>{}</a:p>",
            run("a b c", 200)
        );
        let shapes = text_box((0, 0, 32_100, 914_400), &body);
        let laid = laid_out(
            &deck(WIDESCREEN, &shapes, &[]),
            &crate::test_support::font::uniform("a b c"),
        )
        .expect("it renders");
        let lines = lines_of(&laid.pages[0].items);
        assert_eq!(lines[0].text, "a b", "the justified line reports its space");
    }

    #[test]
    fn a_soft_hyphen_breaks_with_its_hyphen_and_a_wide_word_is_clipped() {
        let body = "<a:bodyPr/><a:p><a:r><a:rPr lang=\"en-US\" sz=\"1800\"/>\
             <a:t>hy\u{AD}phenation</a:t></a:r></a:p>";
        let shapes = text_box((0, 0, 1_000_000, 1_500_000), body);
        let laid = laid_out(&deck(WIDESCREEN, &shapes, &[]), Faces::carried()).expect("it renders");
        let page = &laid.pages[0];
        let drawn: Vec<&Text> = page
            .items
            .iter()
            .filter_map(|item| match item {
                Item::Text(text) => Some(text),
                _ => None,
            })
            .collect();
        assert!(
            drawn.iter().any(|text| text.text == "hy-"),
            "the break draws the run's own hyphen: {drawn:?}"
        );
        let rest = drawn
            .iter()
            .find(|text| text.text == "phenation")
            .expect("the rest of the word is on the next line");
        assert!(
            rest.clip_x.is_some(),
            "a word wider than the shape is clipped"
        );

        let body = "<a:bodyPr/><a:p><a:r><a:rPr lang=\"en-US\" sz=\"1800\"/>\
             <a:t>left\u{A0}right</a:t></a:r></a:p>";
        let shapes = text_box((0, 0, 1_000_000, 1_500_000), body);
        let laid = laid_out(&deck(WIDESCREEN, &shapes, &[]), Faces::carried()).expect("it renders");
        let page = &laid.pages[0];
        let texts: Vec<&str> = page
            .items
            .iter()
            .filter_map(|item| match item {
                Item::Text(text) => Some(text.text.as_str()),
                _ => None,
            })
            .collect();
        assert_eq!(
            texts,
            vec!["left\u{A0}right"],
            "a non-breaking space is not a break opportunity"
        );
    }

    /// Whether two colours agree channel by channel.
    fn same_colour(one: page::Colour, other: page::Colour) -> bool {
        one.iter()
            .zip(other.iter())
            .all(|(left, right)| (left - right).abs() < 1e-9)
    }

    /// A `p:graphicFrame` table over `columns` EMU widths, with `pr` as its `a:tblPr` and `rows`
    /// as its `a:tr` elements.
    fn table_frame(pr: &str, columns: &[i64], rows: &str) -> String {
        let grid = columns.iter().fold(String::new(), |mut grid, width| {
            use std::fmt::Write as _;
            let _ = write!(grid, "<a:gridCol w=\"{width}\"/>");
            grid
        });
        let width: i64 = columns.iter().sum();
        format!(
            "<p:graphicFrame><p:xfrm><a:off x=\"0\" y=\"0\"/>\
             <a:ext cx=\"{width}\" cy=\"914400\"/></p:xfrm><a:graphic>\
             <a:graphicData uri=\"{A}/table\"><a:tbl>{pr}\
             <a:tblGrid>{grid}</a:tblGrid>{rows}</a:tbl></a:graphicData></a:graphic></p:graphicFrame>"
        )
    }

    /// A table cell holding `text`, with `cell_attributes` on `a:tc`, `tc_attributes` on `a:tcPr`
    /// and `tc_properties` inside it.
    fn cell_xml(
        cell_attributes: &str,
        text: &str,
        tc_attributes: &str,
        tc_properties: &str,
    ) -> String {
        format!(
            "<a:tc{cell_attributes}><a:txBody><a:bodyPr/><a:p>{}</a:p></a:txBody>\
             <a:tcPr{tc_attributes}>{tc_properties}</a:tcPr></a:tc>",
            run(text, 1_400)
        )
    }

    /// An empty table cell with `cell_attributes` on `a:tc`, `tc_attributes` on `a:tcPr` and
    /// `tc_properties` inside it.
    fn empty_cell_xml(cell_attributes: &str, tc_attributes: &str, tc_properties: &str) -> String {
        format!(
            "<a:tc{cell_attributes}><a:txBody><a:bodyPr/><a:p/></a:txBody>\
             <a:tcPr{tc_attributes}>{tc_properties}</a:tcPr></a:tc>"
        )
    }

    /// Every `Item::Rule` the page drew.
    fn rules_of(page: &Page) -> Vec<&Rule> {
        page.items
            .iter()
            .filter_map(|item| match item {
                Item::Rule(rule) => Some(rule),
                _ => None,
            })
            .collect()
    }

    /// The rules that fill a cell's box, rather than draw a thin border.
    fn cell_fills(page: &Page) -> Vec<&Rule> {
        rules_of(page)
            .into_iter()
            .filter(|rule| rule.height_pt > 20.0 && rule.width_pt > 20.0)
            .collect()
    }

    #[test]
    fn a_table_style_colours_its_header_and_bands() {
        let styles = format!(
            "<a:tblStyleLst xmlns:a=\"{A}\" def=\"Style1\">\
             <a:tblStyle styleId=\"Style1\" styleName=\"Test\">\
             <a:wholeTbl><a:tcTxStyle><a:fontRef idx=\"minor\">\
             <a:schemeClr val=\"tx1\"/></a:fontRef></a:tcTxStyle>\
             <a:tcStyle><a:fill><a:solidFill><a:srgbClr val=\"FFFFFF\"/></a:solidFill></a:fill>\
             </a:tcStyle></a:wholeTbl>\
             <a:firstRow><a:tcTxStyle b=\"1\"><a:srgbClr val=\"112233\"/></a:tcTxStyle>\
             <a:tcStyle><a:fill><a:solidFill><a:schemeClr val=\"accent1\"/></a:solidFill></a:fill>\
             <a:tcBdr><a:bottom><a:ln w=\"25400\"><a:solidFill>\
             <a:schemeClr val=\"accent2\"/></a:solidFill></a:ln></a:bottom></a:tcBdr>\
             </a:tcStyle></a:firstRow>\
             <a:band1Horz><a:tcStyle><a:fill><a:solidFill>\
             <a:srgbClr val=\"DDEEFF\"/></a:solidFill></a:fill></a:tcStyle></a:band1Horz>\
             </a:tblStyle></a:tblStyleLst>"
        );
        let pr = "<a:tblPr firstRow=\"1\" bandRow=\"1\">\
                  <a:tableStyleId val=\"Style1\"/></a:tblPr>";
        let rows = format!(
            "<a:tr h=\"914400\">{}{}</a:tr><a:tr h=\"914400\">{}{}</a:tr>",
            cell_xml("", "Head", "", ""),
            cell_xml("", "Head2", "", ""),
            cell_xml("", "Band", "", ""),
            cell_xml("", "Band2", "", ""),
        );
        let shapes = table_frame(pr, &[2_000_000, 2_000_000], &rows);
        let parts = deck(
            WIDESCREEN,
            &shapes,
            &[
                ("ppt/theme/theme1.xml", theme_part()),
                ("ppt/tableStyles.xml", styles.into_bytes()),
            ],
        );
        let laid = laid_out(&parts, Faces::carried()).expect("it renders");
        let page = &laid.pages[0];
        let accent1 = page::colour(Some("4472C4")).expect("accent1");
        let accent2 = page::colour(Some("ED7D31")).expect("accent2");
        let band = page::colour(Some("DDEEFF")).expect("band");
        let fills = cell_fills(page);
        assert_eq!(
            fills
                .iter()
                .filter(|rule| same_colour(rule.colour, accent1))
                .count(),
            2,
            "both header cells take firstRow's accent1 fill: {fills:?}"
        );
        assert_eq!(
            fills
                .iter()
                .filter(|rule| same_colour(rule.colour, band))
                .count(),
            2,
            "the banded row takes band1Horz's fill: {fills:?}"
        );
        assert!(
            rules_of(page).into_iter().any(
                |rule| same_colour(rule.colour, accent2) && (rule.height_pt - 2.0).abs() < 0.01
            ),
            "firstRow's bottom border is drawn"
        );
        let head = text_of(page, "Head");
        assert!(head.style.bold, "firstRow states bold");
        assert!(
            same_colour(
                head.style.colour,
                page::colour(Some("112233")).expect("header colour")
            ),
            "firstRow states the header colour"
        );
    }

    #[test]
    fn a_missing_table_style_is_named_and_direct_formatting_is_drawn() {
        let rows = format!(
            "<a:tr h=\"914400\">{}</a:tr>",
            cell_xml(
                "",
                "Cell",
                "",
                "<a:solidFill><a:srgbClr val=\"FF0000\"/></a:solidFill>"
            )
        );
        let shapes = table_frame(
            "<a:tblPr><a:tableStyleId val=\"Missing\"/></a:tblPr>",
            &[2_000_000],
            &rows,
        );
        let styles = format!(
            "<a:tblStyleLst xmlns:a=\"{A}\" def=\"Other\">\
             <a:tblStyle styleId=\"Other\"/></a:tblStyleLst>"
        );
        let parts = deck(
            WIDESCREEN,
            &shapes,
            &[("ppt/tableStyles.xml", styles.into_bytes())],
        );
        let laid = laid_out(&parts, Faces::carried()).expect("it renders");
        let page = &laid.pages[0];
        let fills = cell_fills(page);
        assert_eq!(fills.len(), 1);
        assert!(
            same_colour(fills[0].colour, page::colour(Some("FF0000")).expect("red")),
            "the direct fill is drawn"
        );
        let named = vocabulary()
            .marks
            .format("render_table_style_missing", &[("style", "Missing")]);
        assert!(
            page.report.notes.iter().any(|line| line == &named),
            "the page states the missing style: {:?}",
            page.report.notes
        );
    }

    #[test]
    fn a_cell_fill_draws_its_direct_theme_and_literal_colours() {
        let rows = format!(
            "<a:tr h=\"914400\">{}{}</a:tr>",
            cell_xml(
                "",
                "Theme",
                "",
                "<a:solidFill><a:schemeClr val=\"accent1\"/></a:solidFill>"
            ),
            cell_xml(
                "",
                "Literal",
                "",
                "<a:solidFill><a:srgbClr val=\"00FF00\"/></a:solidFill>"
            ),
        );
        let shapes = table_frame("<a:tblPr/>", &[2_000_000, 2_000_000], &rows);
        let parts = deck(
            WIDESCREEN,
            &shapes,
            &[("ppt/theme/theme1.xml", theme_part())],
        );
        let laid = laid_out(&parts, Faces::carried()).expect("it renders");
        let page = &laid.pages[0];
        let fills = cell_fills(page);
        assert!(
            fills.iter().any(|rule| same_colour(
                rule.colour,
                page::colour(Some("4472C4")).expect("accent1")
            )),
            "the theme fill is drawn: {fills:?}"
        );
        assert!(
            fills
                .iter()
                .any(|rule| same_colour(rule.colour, page::colour(Some("00FF00")).expect("green"))),
            "the literal fill is drawn: {fills:?}"
        );
    }

    #[test]
    fn a_theme_coloured_border_keeps_its_dash_and_double_form() {
        let rows = format!(
            "<a:tr h=\"914400\">{}</a:tr>",
            cell_xml(
                "",
                "Border",
                "",
                "<a:lnT w=\"25400\" cmpd=\"dbl\"><a:solidFill>\
                 <a:schemeClr val=\"accent2\"/></a:solidFill>\
                 <a:prstDash val=\"dash\"/></a:lnT>"
            )
        );
        let shapes = table_frame("<a:tblPr/>", &[4_000_000], &rows);
        let parts = deck(
            WIDESCREEN,
            &shapes,
            &[("ppt/theme/theme1.xml", theme_part())],
        );
        let laid = laid_out(&parts, Faces::carried()).expect("it renders");
        let shape = shape_of(&laid.pages[0]);
        let stroke = shape.paths[0]
            .stroke
            .as_ref()
            .expect("the border is stroked");
        assert!(
            same_colour(
                stroke.ink.colour,
                page::colour(Some("ED7D31")).expect("accent2")
            ),
            "the border takes the theme colour"
        );
        assert_eq!(stroke.compound, page::Compound::Double);
        assert!(stroke.dash.is_some(), "the dash pattern is kept");
        assert!((stroke.width_pt - 2.0).abs() < 0.001, "{}", stroke.width_pt);
    }

    #[test]
    fn merged_cells_are_drawn_once_across_their_boxes() {
        let red = "<a:solidFill><a:srgbClr val=\"FF0000\"/></a:solidFill>";
        let blue = "<a:solidFill><a:srgbClr val=\"0000FF\"/></a:solidFill>";
        let rows = format!(
            "<a:tr h=\"457200\">{}{}</a:tr>\
             <a:tr h=\"457200\">{}{}</a:tr>\
             <a:tr h=\"457200\">{}{}</a:tr>",
            cell_xml(" gridSpan=\"2\"", "Across", "", red),
            cell_xml(" hMerge=\"1\"", "", "", ""),
            cell_xml(" rowSpan=\"2\"", "Tall", "", blue),
            cell_xml("", "TopRight", "", ""),
            cell_xml(" vMerge=\"1\"", "", "", ""),
            cell_xml("", "BottomRight", "", ""),
        );
        let shapes = table_frame("<a:tblPr/>", &[2_000_000, 2_000_000], &rows);
        let laid = laid_out(&deck(WIDESCREEN, &shapes, &[]), Faces::carried()).expect("it renders");
        let page = &laid.pages[0];
        let texts: Vec<&str> = page
            .items
            .iter()
            .filter_map(|item| match item {
                Item::Text(text) => Some(text.text.as_str()),
                _ => None,
            })
            .collect();
        assert_eq!(
            texts.iter().filter(|text| **text == "Across").count(),
            1,
            "the horizontally merged cell draws its text once: {texts:?}"
        );
        assert_eq!(
            texts.iter().filter(|text| **text == "Tall").count(),
            1,
            "the vertically merged cell draws its text once: {texts:?}"
        );
        let rules = rules_of(page);
        let across = rules
            .iter()
            .find(|rule| same_colour(rule.colour, page::colour(Some("FF0000")).expect("red")))
            .expect("the merged cell's fill");
        let tall = rules
            .iter()
            .find(|rule| same_colour(rule.colour, page::colour(Some("0000FF")).expect("blue")))
            .expect("the tall cell's fill");
        assert!(
            (across.width_pt - 4_000_000.0 / page::EMU_PER_POINT).abs() < 0.1,
            "the horizontal merge spans both columns: {}",
            across.width_pt
        );
        assert!(
            (tall.height_pt - 914_400.0 / page::EMU_PER_POINT).abs() < 0.1,
            "the vertical merge spans both rows: {}",
            tall.height_pt
        );
        let across_text = text_of(page, "Across");
        let tall_text = text_of(page, "Tall");
        assert!(
            across_text.geometry.baseline_pt < tall_text.geometry.baseline_pt,
            "the vertical merge's text stands below the first row"
        );
    }

    #[test]
    fn a_cell_anchor_centres_and_bottoms_its_text() {
        let attrs = " marL=\"91440\" marR=\"91440\" marT=\"45720\" marB=\"45720\"";
        let rows = format!(
            "<a:tr h=\"1270000\">{}{}{}</a:tr>",
            cell_xml("", "Top", &format!("{attrs} anchor=\"t\""), ""),
            cell_xml("", "Middle", &format!("{attrs} anchor=\"ctr\""), ""),
            cell_xml("", "Bottom", &format!("{attrs} anchor=\"b\""), ""),
        );
        let shapes = table_frame("<a:tblPr/>", &[1_500_000, 1_500_000, 1_500_000], &rows);
        let laid = laid_out(&deck(WIDESCREEN, &shapes, &[]), Faces::carried()).expect("it renders");
        let page = &laid.pages[0];
        let top = text_of(page, "Top").geometry.baseline_pt;
        let middle = text_of(page, "Middle").geometry.baseline_pt;
        let bottom = text_of(page, "Bottom").geometry.baseline_pt;
        assert!(middle > top + 1.0, "the centre anchor sits below the top");
        assert!(
            bottom > middle + 1.0,
            "the bottom anchor sits below the centre"
        );
        assert!(
            ((bottom - middle) - (middle - top)).abs() < 0.1,
            "the centre anchor sits halfway: {top} {middle} {bottom}"
        );
    }

    #[test]
    fn a_row_height_is_a_floor_and_merged_content_grows_the_last_row() {
        let red = "<a:solidFill><a:srgbClr val=\"FF0000\"/></a:solidFill>";
        let green = "<a:solidFill><a:srgbClr val=\"00FF00\"/></a:solidFill>";
        let blue = "<a:solidFill><a:srgbClr val=\"0000FF\"/></a:solidFill>";
        let long = "one two three four five six seven eight nine ten eleven twelve";
        let rows = format!(
            "<a:tr h=\"457200\">{}{}</a:tr><a:tr h=\"457200\">{}{}</a:tr>",
            cell_xml(" rowSpan=\"2\"", long, "", red),
            empty_cell_xml("", "", green),
            cell_xml(" vMerge=\"1\"", "", "", ""),
            empty_cell_xml("", "", blue),
        );
        let shapes = table_frame("<a:tblPr/>", &[1_000_000, 1_000_000], &rows);
        let laid = laid_out(&deck(WIDESCREEN, &shapes, &[]), Faces::carried()).expect("it renders");
        let page = &laid.pages[0];
        let rules = rules_of(page);
        let fill = |name: &str| {
            let colour = page::colour(Some(name)).expect("a colour");
            rules
                .iter()
                .find(|rule| same_colour(rule.colour, colour) && rule.height_pt > 20.0)
                .expect("the cell fill")
                .height_pt
        };
        let green = fill("00FF00");
        let blue = fill("0000FF");
        let red = fill("FF0000");
        let row = 457_200.0 / page::EMU_PER_POINT;
        assert!(
            (green - row).abs() < 0.1,
            "the first row keeps its stated floor: {green}"
        );
        assert!(
            blue > row + 1.0,
            "the merged cell's shortfall grows the last spanned row: {blue}"
        );
        assert!(
            (red - (green + blue)).abs() < 0.2,
            "the merged cell's fill spans both rows: {red} against {}",
            green + blue
        );
    }

    #[test]
    fn a_shared_border_edge_takes_the_heavier_line() {
        let rows = format!(
            "<a:tr h=\"914400\">{}{}{}</a:tr>",
            cell_xml(
                "",
                "One",
                "",
                "<a:lnR w=\"25400\"><a:solidFill><a:srgbClr val=\"FF0000\"/>\
                 </a:solidFill></a:lnR>"
            ),
            cell_xml(
                "",
                "Two",
                "",
                "<a:lnL w=\"25400\"><a:solidFill><a:srgbClr val=\"0000FF\"/>\
                 </a:solidFill></a:lnL>\
                 <a:lnR w=\"12700\"><a:solidFill><a:srgbClr val=\"00FF00\"/>\
                 </a:solidFill></a:lnR>"
            ),
            cell_xml(
                "",
                "Three",
                "",
                "<a:lnL w=\"38100\"><a:solidFill><a:srgbClr val=\"FFC000\"/>\
                 </a:solidFill></a:lnL>"
            ),
        );
        let shapes = table_frame("<a:tblPr/>", &[1_000_000, 1_000_000, 1_000_000], &rows);
        let laid = laid_out(&deck(WIDESCREEN, &shapes, &[]), Faces::carried()).expect("it renders");
        let page = &laid.pages[0];
        let verticals: Vec<&Rule> = rules_of(page)
            .into_iter()
            .filter(|rule| rule.height_pt > 60.0 && rule.width_pt < 10.0)
            .collect();
        let red = page::colour(Some("FF0000")).expect("red");
        let blue = page::colour(Some("0000FF")).expect("blue");
        let green = page::colour(Some("00FF00")).expect("green");
        let yellow = page::colour(Some("FFC000")).expect("yellow");
        assert!(
            verticals
                .iter()
                .any(|rule| same_colour(rule.colour, red) && (rule.width_pt - 2.0).abs() < 0.01),
            "an equal tie keeps the left cell's line: {verticals:?}"
        );
        assert!(
            verticals
                .iter()
                .any(|rule| same_colour(rule.colour, yellow) && (rule.width_pt - 3.0).abs() < 0.01),
            "the heavier right cell's line wins: {verticals:?}"
        );
        assert!(
            verticals
                .iter()
                .all(|rule| !same_colour(rule.colour, blue) && !same_colour(rule.colour, green)),
            "the lighter and tied-away lines are not drawn: {verticals:?}"
        );
    }

    #[test]
    fn a_nofill_border_suppresses_the_opposing_line() {
        let rows = format!(
            "<a:tr h=\"914400\">{}{}</a:tr>",
            cell_xml(
                "",
                "One",
                "",
                "<a:lnR w=\"25400\"><a:solidFill><a:srgbClr val=\"FF0000\"/>\
                 </a:solidFill></a:lnR>"
            ),
            cell_xml("", "Two", "", "<a:lnL><a:noFill/></a:lnL>"),
        );
        let shapes = table_frame("<a:tblPr/>", &[1_000_000, 1_000_000], &rows);
        let laid = laid_out(&deck(WIDESCREEN, &shapes, &[]), Faces::carried()).expect("it renders");
        let red = page::colour(Some("FF0000")).expect("red");
        assert!(
            rules_of(&laid.pages[0])
                .iter()
                .all(|rule| !same_colour(rule.colour, red)),
            "the explicit noFill suppresses the opposing red line"
        );
    }

    #[test]
    fn a_distributed_cell_spreads_its_paragraphs_top_to_bottom() {
        let cell = format!(
            "<a:tc><a:txBody><a:bodyPr/><a:p>{}</a:p><a:p>{}</a:p></a:txBody>\
             <a:tcPr anchor=\"dist\"/></a:tc>",
            run("one", 1_400),
            run("two", 1_400)
        );
        let rows = format!("<a:tr h=\"1270000\">{cell}</a:tr>");
        let shapes = table_frame("<a:tblPr/>", &[4_000_000], &rows);
        let laid = laid_out(&deck(WIDESCREEN, &shapes, &[]), Faces::carried()).expect("it renders");
        let page = &laid.pages[0];
        let one = text_of(page, "one").geometry.baseline_pt;
        let two = text_of(page, "two").geometry.baseline_pt;
        assert!(
            two - one > 30.0,
            "the distributed paragraphs are spread apart: {one} {two}"
        );
    }

    #[test]
    fn a_table_style_inside_borders_draw_a_grid() {
        let line =
            "<a:ln w=\"12700\"><a:solidFill><a:srgbClr val=\"FF0000\"/></a:solidFill></a:ln>";
        let styles = format!(
            "<a:tblStyleLst xmlns:a=\"{A}\" def=\"Style1\">\
             <a:tblStyle styleId=\"Style1\"><a:wholeTbl><a:tcStyle><a:tcBdr>\
             <a:insideH>{line}</a:insideH><a:insideV>{line}</a:insideV>\
             </a:tcBdr></a:tcStyle></a:wholeTbl></a:tblStyle></a:tblStyleLst>"
        );
        let rows = format!(
            "<a:tr h=\"457200\">{}{}</a:tr><a:tr h=\"457200\">{}{}</a:tr>",
            cell_xml("", "A", "", ""),
            cell_xml("", "B", "", ""),
            cell_xml("", "C", "", ""),
            cell_xml("", "D", "", ""),
        );
        let shapes = table_frame(
            "<a:tblPr><a:tableStyleId val=\"Style1\"/></a:tblPr>",
            &[2_000_000, 2_000_000],
            &rows,
        );
        let parts = deck(
            WIDESCREEN,
            &shapes,
            &[("ppt/tableStyles.xml", styles.into_bytes())],
        );
        let laid = laid_out(&parts, Faces::carried()).expect("it renders");
        let rules = rules_of(&laid.pages[0]);
        let middle_x = 2_000_000.0 / page::EMU_PER_POINT;
        let middle_y = 457_200.0 / page::EMU_PER_POINT;
        assert!(
            rules.iter().any(|rule| rule.width_pt < 2.0
                && rule.height_pt > 2.0
                && (rule.x_pt + rule.width_pt / 2.0 - middle_x).abs() < 0.1),
            "the inner vertical grid line is drawn: {rules:?}"
        );
        assert!(
            rules.iter().any(|rule| rule.height_pt < 2.0
                && rule.width_pt > 2.0
                && (rule.y_pt + rule.height_pt / 2.0 - middle_y).abs() < 0.1),
            "the inner horizontal grid line is drawn: {rules:?}"
        );
        assert!(
            rules.iter().all(|rule| {
                let vertical = rule.width_pt < 2.0 && rule.height_pt > 2.0;
                let horizontal = rule.height_pt < 2.0 && rule.width_pt > 2.0;
                (vertical && (rule.x_pt + rule.width_pt / 2.0 - middle_x).abs() < 0.1)
                    || (horizontal && (rule.y_pt + rule.height_pt / 2.0 - middle_y).abs() < 0.1)
            }),
            "only the inner grid lines are drawn: {rules:?}"
        );
    }

    #[test]
    fn a_table_style_outer_borders_draw_no_interior_lines() {
        let line =
            "<a:ln w=\"12700\"><a:solidFill><a:srgbClr val=\"FF0000\"/></a:solidFill></a:ln>";
        let styles = format!(
            "<a:tblStyleLst xmlns:a=\"{A}\" def=\"Style1\">\
             <a:tblStyle styleId=\"Style1\"><a:wholeTbl><a:tcStyle><a:tcBdr>\
             <a:left>{line}</a:left><a:right>{line}</a:right>\
             <a:top>{line}</a:top><a:bottom>{line}</a:bottom>\
             </a:tcBdr></a:tcStyle></a:wholeTbl></a:tblStyle></a:tblStyleLst>"
        );
        let rows = format!(
            "<a:tr h=\"457200\">{}{}</a:tr><a:tr h=\"457200\">{}{}</a:tr>",
            cell_xml("", "A", "", ""),
            cell_xml("", "B", "", ""),
            cell_xml("", "C", "", ""),
            cell_xml("", "D", "", ""),
        );
        let shapes = table_frame(
            "<a:tblPr><a:tableStyleId val=\"Style1\"/></a:tblPr>",
            &[2_000_000, 2_000_000],
            &rows,
        );
        let parts = deck(
            WIDESCREEN,
            &shapes,
            &[("ppt/tableStyles.xml", styles.into_bytes())],
        );
        let laid = laid_out(&parts, Faces::carried()).expect("it renders");
        let rules = rules_of(&laid.pages[0]);
        let width = 4_000_000.0 / page::EMU_PER_POINT;
        let height = 914_400.0 / page::EMU_PER_POINT;
        let on_edge = |value: f64, total: f64| value.abs() < 0.1 || (value - total).abs() < 0.1;
        assert!(
            rules.iter().all(|rule| {
                let vertical = rule.width_pt < 2.0 && rule.height_pt > 2.0;
                let horizontal = rule.height_pt < 2.0 && rule.width_pt > 2.0;
                (vertical && on_edge(rule.x_pt + rule.width_pt / 2.0, width))
                    || (horizontal && on_edge(rule.y_pt + rule.height_pt / 2.0, height))
            }),
            "only the outer border is drawn: {rules:?}"
        );
        assert!(
            rules
                .iter()
                .any(|rule| rule.width_pt < 2.0 && (rule.x_pt + rule.width_pt / 2.0).abs() < 0.1),
            "the outer left edge is drawn: {rules:?}"
        );
        assert!(
            rules
                .iter()
                .any(|rule| rule.height_pt < 2.0 && (rule.y_pt + rule.height_pt / 2.0).abs() < 0.1),
            "the outer top edge is drawn: {rules:?}"
        );
    }

    #[test]
    fn a_merged_cell_resolves_its_border_against_each_row_neighbour() {
        let red =
            "<a:lnL w=\"25400\"><a:solidFill><a:srgbClr val=\"FF0000\"/></a:solidFill></a:lnL>";
        let rows = format!(
            "<a:tr h=\"457200\">{}{}</a:tr><a:tr h=\"457200\">{}{}</a:tr>",
            cell_xml(" rowSpan=\"2\"", "Tall", "", ""),
            cell_xml("", "Right", "", red),
            cell_xml(" vMerge=\"1\"", "", "", ""),
            cell_xml("", "Below", "", ""),
        );
        let shapes = table_frame("<a:tblPr/>", &[2_000_000, 2_000_000], &rows);
        let laid = laid_out(&deck(WIDESCREEN, &shapes, &[]), Faces::carried()).expect("it renders");
        let page = &laid.pages[0];
        let red = page::colour(Some("FF0000")).expect("red");
        let drawn: Vec<&Rule> = rules_of(page)
            .into_iter()
            .filter(|rule| same_colour(rule.colour, red))
            .collect();
        let row_height = 457_200.0 / page::EMU_PER_POINT;
        assert_eq!(drawn.len(), 1, "the direct border is drawn once: {drawn:?}");
        assert!(
            (drawn[0].height_pt - row_height).abs() < 0.1,
            "the direct border spans only its own row segment: {drawn:?}"
        );
    }

    #[test]
    fn just_and_dist_anchor_bodies_and_cells_alike() {
        let read = |xml: &str| {
            crate::render::xml::tree(xml.as_bytes())
                .expect("the element parses")
                .0
        };
        for anchor in ["just", "dist"] {
            let body = read(&format!("<a:bodyPr xmlns:a=\"{A}\" anchor=\"{anchor}\"/>"));
            assert!(
                matches!(Boxed::read(Some(&body)).anchor, Some(Anchor::Distributed)),
                "bodyPr anchor {anchor} is distributed"
            );
            let cell = read(&format!(
                "<a:tc xmlns:a=\"{A}\"><a:tcPr anchor=\"{anchor}\"/></a:tc>"
            ));
            assert!(
                matches!(cell_anchor(&cell), Anchor::Distributed),
                "cell anchor {anchor} is distributed"
            );
        }
    }

    #[test]
    fn a_huge_grid_span_and_column_count_are_clamped_to_the_bound() {
        let rows = format!(
            "<a:tr h=\"457200\">{}</a:tr><a:tr h=\"457200\">{}</a:tr>",
            cell_xml(&format!(" gridSpan=\"{}\"", usize::MAX), "Wide", "", ""),
            cell_xml(
                &format!(" vMerge=\"1\" gridSpan=\"{}\"", usize::MAX),
                "",
                "",
                ""
            ),
        );
        let shapes = table_frame("<a:tblPr/>", &[1_000_000, 1_000_000], &rows);
        let laid = laid_out(&deck(WIDESCREEN, &shapes, &[]), Faces::carried()).expect("it renders");
        assert!(
            laid.pages[0]
                .items
                .iter()
                .any(|item| matches!(item, Item::Text(text) if text.text == "Wide")),
            "the spanned cell is drawn"
        );
        let bound = vocabulary().engine.pptx_table_columns_max;
        let columns = vec![10_000_i64; bound + 1];
        let mut cells = String::new();
        for index in 0..=bound {
            if index == bound {
                cells.push_str(&cell_xml("", "Beyond", "", ""));
            } else {
                cells.push_str(&empty_cell_xml("", "", ""));
            }
        }
        let rows = format!("<a:tr h=\"457200\">{cells}</a:tr>");
        let shapes = table_frame("<a:tblPr/>", &columns, &rows);
        let laid = laid_out(&deck(WIDESCREEN, &shapes, &[]), Faces::carried()).expect("it renders");
        assert!(
            !laid.pages[0]
                .items
                .iter()
                .any(|item| matches!(item, Item::Text(text) if text.text == "Beyond")),
            "a cell past the column bound is left out"
        );
        let shapes = table_frame("<a:tblPr/>", &[], &rows);
        let laid = laid_out(&deck(WIDESCREEN, &shapes, &[]), Faces::carried()).expect("it renders");
        assert!(
            !laid.pages[0]
                .items
                .iter()
                .any(|item| matches!(item, Item::Text(text) if text.text == "Beyond")),
            "a cell past the first-row column bound is left out"
        );
    }

    #[test]
    fn a_vertical_band_style_inside_border_draws() {
        let line =
            "<a:ln w=\"12700\"><a:solidFill><a:srgbClr val=\"FF0000\"/></a:solidFill></a:ln>";
        let styles = format!(
            "<a:tblStyleLst xmlns:a=\"{A}\" def=\"Style1\">\
             <a:tblStyle styleId=\"Style1\"><a:band1Vert><a:tcStyle><a:tcBdr>\
             <a:insideV>{line}</a:insideV></a:tcBdr></a:tcStyle></a:band1Vert>\
             </a:tblStyle></a:tblStyleLst>"
        );
        let rows = format!(
            "<a:tr h=\"457200\">{}{}</a:tr><a:tr h=\"457200\">{}{}</a:tr>",
            cell_xml("", "A", "", ""),
            cell_xml("", "B", "", ""),
            cell_xml("", "C", "", ""),
            cell_xml("", "D", "", ""),
        );
        let shapes = table_frame(
            "<a:tblPr bandCol=\"1\"><a:tableStyleId val=\"Style1\"/></a:tblPr>",
            &[2_000_000, 2_000_000],
            &rows,
        );
        let parts = deck(
            WIDESCREEN,
            &shapes,
            &[("ppt/tableStyles.xml", styles.into_bytes())],
        );
        let laid = laid_out(&parts, Faces::carried()).expect("it renders");
        let rules = rules_of(&laid.pages[0]);
        let middle_x = 2_000_000.0 / page::EMU_PER_POINT;
        assert!(
            rules.iter().any(|rule| rule.width_pt < 2.0
                && rule.height_pt > 2.0
                && (rule.x_pt + rule.width_pt / 2.0 - middle_x).abs() < 0.1),
            "the band's inside vertical border is drawn: {rules:?}"
        );
    }

    #[test]
    fn a_diagonal_cell_border_draws() {
        let red = page::colour(Some("FF0000")).unwrap();
        let properties = "<a:lnTlToBr w=\"12700\"><a:solidFill><a:srgbClr val=\"FF0000\"/>\
                          </a:solidFill></a:lnTlToBr>";
        let rows = format!(
            "<a:tr h=\"457200\">{}</a:tr>",
            cell_xml("", "Diag", "", properties)
        );
        let shapes = table_frame("<a:tblPr/>", &[2_000_000], &rows);
        let laid = laid_out(&deck(WIDESCREEN, &shapes, &[]), Faces::carried()).expect("it renders");
        let drawn = laid.pages[0].items.iter().any(|item| match item {
            Item::Shape(shape) => shape.paths.iter().any(|path| {
                let stroke = path
                    .stroke
                    .as_ref()
                    .is_some_and(|stroke| same_colour(stroke.ink.colour, red));
                let diagonal = matches!(
                    (path.segments.first(), path.segments.get(1)),
                    (
                        Some(page::PathSegment::Move(x1, y1)),
                        Some(page::PathSegment::Line(x2, y2))
                    ) if (x1 - x2).abs() > 1.0 && (y1 - y2).abs() > 1.0
                );
                stroke && diagonal
            }),
            _ => false,
        });
        assert!(drawn, "the diagonal border is drawn");
    }

    #[test]
    fn comments_on_a_missing_slide_are_named_at_document_level() {
        let presentation = format!(
            "<p:presentation xmlns:a=\"{A}\" xmlns:r=\"{R}\" xmlns:p=\"{P}\">\
             <p:sldIdLst><p:sldId id=\"256\" r:id=\"rId2\"/></p:sldIdLst>\
             <p:sldSz cx=\"12192000\" cy=\"6858000\"/></p:presentation>"
        );
        let relationships = format!(
            "<Relationships xmlns=\"{REL}\"><Relationship Id=\"rId2\" Type=\"{R}/slide\" \
             Target=\"slides/slide1.xml\"/></Relationships>"
        );
        let slide_rels = format!(
            "<Relationships xmlns=\"{REL}\"><Relationship Id=\"rId1\" Type=\"{R}/comments\" \
             Target=\"../comments/comment1.xml\"/></Relationships>"
        );
        let comments = format!("<p:cmLst xmlns:p=\"{P}\"><p:cm id=\"1\"/></p:cmLst>");
        let parts = vec![
            (PRESENTATION.to_string(), presentation.into_bytes()),
            (
                "ppt/_rels/presentation.xml.rels".to_string(),
                relationships.into_bytes(),
            ),
            (
                "ppt/slides/_rels/slide1.xml.rels".to_string(),
                slide_rels.into_bytes(),
            ),
            (
                "ppt/comments/comment1.xml".to_string(),
                comments.into_bytes(),
            ),
        ];
        let laid = laid_out(&parts, Faces::carried()).expect("it renders");
        assert!(
            laid.notes.iter().any(|note| note == "1 comment not drawn"),
            "{:?}",
            laid.notes
        );
    }

    #[test]
    fn a_chart_graphic_frame_draws_into_its_frame_and_is_not_document_level() {
        let shapes = format!(
            "<p:graphicFrame><p:xfrm><a:off x=\"1270000\" y=\"635000\"/>\
             <a:ext cx=\"6096000\" cy=\"3657600\"/></p:xfrm><a:graphic>\
             <a:graphicData uri=\"{C}\"><c:chart xmlns:c=\"{C}\" r:id=\"rId1\"/>\
             </a:graphicData></a:graphic></p:graphicFrame>"
        );
        let relationships = format!(
            "<Relationships xmlns=\"{REL}\"><Relationship Id=\"rId1\" Type=\"{R}/chart\" \
             Target=\"../charts/chart1.xml\"/></Relationships>"
        );
        let chart = format!(
            "<c:chartSpace xmlns:c=\"{C}\" xmlns:a=\"{A}\">\
             <c:spPr><a:solidFill><a:srgbClr val=\"FF0000\"/></a:solidFill></c:spPr>\
             <c:chart/></c:chartSpace>"
        );
        let parts = deck(
            WIDESCREEN,
            &shapes,
            &[
                (
                    "ppt/slides/_rels/slide1.xml.rels",
                    relationships.into_bytes(),
                ),
                ("ppt/charts/chart1.xml", chart.into_bytes()),
            ],
        );
        let laid = laid_out(&parts, Faces::carried()).expect("it renders");
        let page = &laid.pages[0];
        assert_eq!(page.report.unshown.count(UnshownKind::Chart), 0);
        assert!(laid.unshown.is_empty(), "{:?}", laid.unshown);
        let (left, top, right, bottom) = bounds(&shape_of(page).paths[0].segments);
        assert!((left - 100.0).abs() < 0.01, "{left}");
        assert!((top - 50.0).abs() < 0.01, "{top}");
        assert!((right - 580.0).abs() < 0.01, "{right}");
        assert!((bottom - 338.0).abs() < 0.01, "{bottom}");
        assert!(
            matches!(fill_of(page), Fill::Solid(ink)
                if (ink.colour[0] - 1.0).abs() < f64::EPSILON
                    && ink.colour[1].abs() < f64::EPSILON
                    && ink.colour[2].abs() < f64::EPSILON),
            "{:?}",
            fill_of(page)
        );
    }

    #[test]
    fn an_unreadable_or_extended_chart_frame_is_named_chart_on_its_page_once() {
        let cx = "http://schemas.microsoft.com/office/drawing/2014/chartex";
        let frame = |uri: &str, body: &str| {
            format!(
                "<p:graphicFrame><p:xfrm><a:off x=\"0\" y=\"0\"/>\
                 <a:ext cx=\"6096000\" cy=\"3657600\"/></p:xfrm><a:graphic>\
                 <a:graphicData uri=\"{uri}\">{body}</a:graphicData></a:graphic></p:graphicFrame>"
            )
        };
        let shapes = format!(
            "{}{}",
            frame(
                &format!("{C}/chart"),
                &format!("<c:chart xmlns:c=\"{C}\" r:id=\"rId1\"/>")
            ),
            frame(
                &format!("{cx}/chart"),
                &format!("<cx:chart xmlns:cx=\"{cx}\" r:id=\"rId2\"/>")
            ),
        );
        let relationships = format!(
            "<Relationships xmlns=\"{REL}\">\
             <Relationship Id=\"rId1\" Type=\"{R}/chart\" Target=\"../charts/chart1.xml\"/>\
             <Relationship Id=\"rId2\" Type=\"{R}/chart\" Target=\"../charts/chart2.xml\"/>\
             </Relationships>"
        );
        let unreadable = format!("<c:chartSpace xmlns:c=\"{C}\"/>");
        let extended = format!("<cx:chartSpace xmlns:cx=\"{cx}\"/>");
        let parts = deck(
            WIDESCREEN,
            &shapes,
            &[
                (
                    "ppt/slides/_rels/slide1.xml.rels",
                    relationships.into_bytes(),
                ),
                ("ppt/charts/chart1.xml", unreadable.into_bytes()),
                ("ppt/charts/chart2.xml", extended.into_bytes()),
            ],
        );
        let laid = laid_out(&parts, Faces::carried()).expect("it renders");
        let page = &laid.pages[0];
        assert_eq!(page.report.unshown.count(UnshownKind::Chart), 2);
        let marks = &vocabulary().marks;
        assert!(
            page.report
                .notes
                .iter()
                .any(|note| *note == marks.get("render_chart_extended")),
            "{:?}",
            page.report.notes
        );
        let unreadable = marks.format("render_chart_unreadable", &[("name", "chart1.xml")]);
        assert!(
            page.report
                .notes
                .iter()
                .filter(|note| **note == unreadable)
                .count()
                == 1,
            "{:?}",
            page.report.notes
        );
        assert!(laid.unshown.is_empty(), "{:?}", laid.unshown);
    }

    #[test]
    fn a_diagram_with_a_cached_drawing_draws_it() {
        let shapes = format!(
            "<p:graphicFrame><p:xfrm><a:off x=\"0\" y=\"0\"/>\
             <a:ext cx=\"6096000\" cy=\"3657600\"/></p:xfrm><a:graphic>\
             <a:graphicData uri=\"{A}/diagram\">\
             <dgm:relIds xmlns:dgm=\"http://schemas.openxmlformats.org/drawingml/2006/diagram\" \
             r:dm=\"rId7\"/></a:graphicData></a:graphic></p:graphicFrame>"
        );
        let slide_rels = format!(
            "<Relationships xmlns=\"{REL}\"><Relationship Id=\"rId7\" Type=\"{R}/diagram\" \
             Target=\"../diagrams/data1.xml\"/></Relationships>"
        );
        let data_rels = format!(
            "<Relationships xmlns=\"{REL}\"><Relationship Id=\"rId1\" \
             Type=\"{R}/diagramDrawing\" Target=\"drawing1.xml\"/></Relationships>"
        );
        let data = br#"<dgm:dataModel xmlns:dgm="http://schemas.openxmlformats.org/drawingml/2006/diagram"/>"#.to_vec();
        let drawing = br#"<dsp:drawing xmlns:dsp="http://schemas.microsoft.com/office/drawing/2008/diagram" xmlns:a="http://schemas.openxmlformats.org/drawingml/2006/main"><dsp:spTree><dsp:sp><dsp:spPr><a:xfrm><a:off x="127000" y="254000"/><a:ext cx="1270000" cy="635000"/></a:xfrm><a:prstGeom prst="rect"><a:avLst/></a:prstGeom><a:solidFill><a:srgbClr val="FF0000"/></a:solidFill></dsp:spPr></dsp:sp></dsp:spTree></dsp:drawing>"#.to_vec();
        let parts = deck(
            WIDESCREEN,
            &shapes,
            &[
                ("ppt/slides/_rels/slide1.xml.rels", slide_rels.into_bytes()),
                ("ppt/diagrams/data1.xml", data),
                ("ppt/diagrams/_rels/data1.xml.rels", data_rels.into_bytes()),
                ("ppt/diagrams/drawing1.xml", drawing),
            ],
        );
        let laid = laid_out(&parts, Faces::carried()).expect("it renders");
        let page = &laid.pages[0];
        assert_eq!(page.report.unshown.count(UnshownKind::Diagram), 0);
        assert!(page.items.iter().any(|item| matches!(item, Item::Shape(_))));
        assert!(laid.unshown.is_empty(), "{:?}", laid.unshown);
    }

    #[test]
    fn a_diagram_without_a_cached_drawing_is_named_diagram_once() {
        let shapes = format!(
            "<p:graphicFrame><p:xfrm><a:off x=\"0\" y=\"0\"/>\
             <a:ext cx=\"6096000\" cy=\"3657600\"/></p:xfrm><a:graphic>\
             <a:graphicData uri=\"{A}/diagram\">\
             <dgm:relIds xmlns:dgm=\"http://schemas.openxmlformats.org/drawingml/2006/diagram\" \
             r:dm=\"rId7\"/></a:graphicData></a:graphic></p:graphicFrame>"
        );
        let slide_rels = format!(
            "<Relationships xmlns=\"{REL}\"><Relationship Id=\"rId7\" Type=\"{R}/diagram\" \
             Target=\"../diagrams/data1.xml\"/></Relationships>"
        );
        let data = br#"<dgm:dataModel xmlns:dgm="http://schemas.openxmlformats.org/drawingml/2006/diagram"/>"#.to_vec();
        let parts = deck(
            WIDESCREEN,
            &shapes,
            &[
                ("ppt/slides/_rels/slide1.xml.rels", slide_rels.into_bytes()),
                ("ppt/diagrams/data1.xml", data),
            ],
        );
        let laid = laid_out(&parts, Faces::carried()).expect("it renders");
        let page = &laid.pages[0];
        assert_eq!(page.report.unshown.count(UnshownKind::Diagram), 1);
        assert!(
            page.report
                .notes
                .iter()
                .any(|note| *note == vocabulary().marks.get("render_diagram_no_cache")),
            "{:?}",
            page.report.notes
        );
        assert!(laid.unshown.is_empty(), "{:?}", laid.unshown);
    }

    #[test]
    fn an_object_with_a_decodable_preview_draws_it_and_is_not_named() {
        let shapes = format!(
            "<p:graphicFrame><p:xfrm><a:off x=\"0\" y=\"0\"/>\
             <a:ext cx=\"1270000\" cy=\"635000\"/></p:xfrm><a:graphic>\
             <a:graphicData uri=\"{P}/ole\">\
             <p:oleObj r:id=\"rId9\" progId=\"Excel.Sheet.12\" imgW=\"100\" imgH=\"100\">\
             <p:embed/><p:pic><p:nvPicPr><p:cNvPr id=\"3\" name=\"Preview\"/></p:nvPicPr>\
             <p:blipFill><a:blip r:embed=\"rId8\"/></p:blipFill>\
             <p:spPr><a:xfrm><a:off x=\"0\" y=\"0\"/><a:ext cx=\"1270000\" cy=\"635000\"/>\
             </a:xfrm></p:spPr></p:pic></p:oleObj>\
             </a:graphicData></a:graphic></p:graphicFrame>"
        );
        let relationships = format!(
            "<Relationships xmlns=\"{REL}\">\
             <Relationship Id=\"rId8\" Type=\"{R}/image\" Target=\"../media/preview.png\"/>\
             <Relationship Id=\"rId9\" Type=\"{R}/oleObject\" \
             Target=\"../embeddings/oleObject1.bin\"/></Relationships>"
        );
        let parts = deck(
            WIDESCREEN,
            &shapes,
            &[
                (
                    "ppt/slides/_rels/slide1.xml.rels",
                    relationships.into_bytes(),
                ),
                ("ppt/media/preview.png", png()),
                ("ppt/embeddings/oleObject1.bin", b"x".to_vec()),
            ],
        );
        let laid = laid_out(&parts, Faces::carried()).expect("it renders");
        let page = &laid.pages[0];
        assert_eq!(pictures_of(&page.items).len(), 1);
        assert_eq!(page.report.unshown.count(UnshownKind::Object), 0);
        assert!(laid.unshown.is_empty(), "{:?}", laid.unshown);
    }

    #[test]
    fn an_object_preview_whose_raster_fails_draws_its_svg_part() {
        let shapes = format!(
            "<p:graphicFrame><p:xfrm><a:off x=\"0\" y=\"0\"/>\
             <a:ext cx=\"1270000\" cy=\"635000\"/></p:xfrm><a:graphic>\
             <a:graphicData uri=\"{P}/ole\">\
             <p:oleObj r:id=\"rId9\" progId=\"Excel.Sheet.12\" imgW=\"100\" imgH=\"100\">\
             <p:embed/><p:pic><p:nvPicPr><p:cNvPr id=\"3\" name=\"Preview\"/></p:nvPicPr>\
             <p:blipFill><a:blip r:embed=\"rId8\"><a:extLst><a:ext \
             uri=\"{{96DAC541-7B7A-43D3-8B79-37D633B846F1}}\">\
             <asvg:svgBlip xmlns:asvg=\"http://schemas.microsoft.com/office/drawing/2016/SVG/main\" \
             r:embed=\"rIdSvg\"/></a:ext></a:extLst></a:blip></p:blipFill>\
             <p:spPr><a:xfrm><a:off x=\"0\" y=\"0\"/><a:ext cx=\"1270000\" cy=\"635000\"/>\
             </a:xfrm></p:spPr></p:pic></p:oleObj>\
             </a:graphicData></a:graphic></p:graphicFrame>"
        );
        let relationships = format!(
            "<Relationships xmlns=\"{REL}\">\
             <Relationship Id=\"rId8\" Type=\"{R}/image\" Target=\"../media/preview.png\"/>\
             <Relationship Id=\"rIdSvg\" Type=\"{R}/image\" Target=\"../media/preview.svg\"/>\
             <Relationship Id=\"rId9\" Type=\"{R}/oleObject\" \
             Target=\"../embeddings/oleObject1.bin\"/></Relationships>"
        );
        let parts = deck(
            WIDESCREEN,
            &shapes,
            &[
                (
                    "ppt/slides/_rels/slide1.xml.rels",
                    relationships.into_bytes(),
                ),
                ("ppt/media/preview.png", b"not a picture".to_vec()),
                ("ppt/media/preview.svg", png()),
                ("ppt/embeddings/oleObject1.bin", b"x".to_vec()),
            ],
        );
        let laid = laid_out(&parts, Faces::carried()).expect("it renders");
        let page = &laid.pages[0];
        assert_eq!(pictures_of(&page.items).len(), 1);
        assert_eq!(page.report.unshown.count(UnshownKind::Object), 0);
        assert!(laid.unshown.is_empty(), "{:?}", laid.unshown);
    }

    #[test]
    fn an_object_choice_draws_its_fallback_sibling_svg_preview() {
        let shapes = "<mc:AlternateContent xmlns:mc=\"http://schemas.openxmlformats.org/\
             markup-compatibility/2006\"><mc:Choice Requires=\"a14\">\
             <p:graphicFrame><p:xfrm><a:off x=\"0\" y=\"0\"/>\
             <a:ext cx=\"1270000\" cy=\"635000\"/></p:xfrm><a:graphic>\
             <a:graphicData uri=\"{P}/ole\">\
             <p:oleObj r:id=\"rId9\" progId=\"Excel.Sheet.12\" imgW=\"100\" imgH=\"100\">\
             <p:embed/><p:pic><p:nvPicPr><p:cNvPr id=\"3\" name=\"Preview\"/></p:nvPicPr>\
             <p:blipFill><a:blip r:embed=\"rId8\"/></p:blipFill>\
             <p:spPr><a:xfrm><a:off x=\"0\" y=\"0\"/><a:ext cx=\"1270000\" cy=\"635000\"/>\
             </a:xfrm></p:spPr></p:pic></p:oleObj>\
             </a:graphicData></a:graphic></p:graphicFrame></mc:Choice>\
             <mc:Fallback><p:pic><p:nvPicPr><p:cNvPr id=\"4\" name=\"Fallback\"/>\
             </p:nvPicPr><p:blipFill><a:blip r:embed=\"rIdBroken\"><a:extLst><a:ext \
             uri=\"{96DAC541-7B7A-43D3-8B79-37D633B846F1}\">\
             <asvg:svgBlip xmlns:asvg=\"http://schemas.microsoft.com/office/drawing/2016/SVG/main\" \
             r:embed=\"rIdSvg\"/></a:ext></a:extLst></a:blip></p:blipFill>\
             <p:spPr><a:xfrm><a:off x=\"4000000\" y=\"0\"/>\
             <a:ext cx=\"1270000\" cy=\"635000\"/></a:xfrm></p:spPr></p:pic></mc:Fallback>\
             </mc:AlternateContent>";
        let relationships = format!(
            "<Relationships xmlns=\"{REL}\">\
             <Relationship Id=\"rId8\" Type=\"{R}/image\" Target=\"../media/preview.png\"/>\
             <Relationship Id=\"rIdBroken\" Type=\"{R}/image\" Target=\"../media/fallback.png\"/>\
             <Relationship Id=\"rIdSvg\" Type=\"{R}/image\" Target=\"../media/fallback.svg\"/>\
             <Relationship Id=\"rId9\" Type=\"{R}/oleObject\" \
             Target=\"../embeddings/oleObject1.bin\"/></Relationships>"
        );
        let parts = deck(
            WIDESCREEN,
            shapes,
            &[
                (
                    "ppt/slides/_rels/slide1.xml.rels",
                    relationships.into_bytes(),
                ),
                ("ppt/media/preview.png", b"not a picture".to_vec()),
                ("ppt/media/fallback.png", b"not a picture".to_vec()),
                ("ppt/media/fallback.svg", png()),
                ("ppt/embeddings/oleObject1.bin", b"x".to_vec()),
            ],
        );
        let laid = laid_out(&parts, Faces::carried()).expect("it renders");
        let page = &laid.pages[0];
        assert_eq!(pictures_of(&page.items).len(), 1);
        assert_eq!(page.report.unshown.count(UnshownKind::Object), 0);
        let (left, ..) = bounds(&shape_of(page).paths[0].segments);
        assert!(left.abs() < 1.0, "{left}");
    }

    #[test]
    fn an_object_with_an_undecodable_or_missing_preview_is_named_by_its_kind_once() {
        let object = |id: &str, prog: &str, preview: &str| {
            format!(
                "<p:graphicFrame><p:xfrm><a:off x=\"0\" y=\"0\"/>\
                 <a:ext cx=\"1270000\" cy=\"635000\"/></p:xfrm><a:graphic>\
                 <a:graphicData uri=\"{P}/ole\">\
                 <p:oleObj r:id=\"{id}\" progId=\"{prog}\" imgW=\"100\" imgH=\"100\">\
                 <p:embed/>{preview}</p:oleObj></a:graphicData></a:graphic></p:graphicFrame>"
            )
        };
        let preview = "<p:pic><p:nvPicPr><p:cNvPr id=\"3\" name=\"Preview\"/></p:nvPicPr>\
             <p:blipFill><a:blip r:embed=\"rId8\"/></p:blipFill>\
             <p:spPr><a:xfrm><a:off x=\"0\" y=\"0\"/><a:ext cx=\"1270000\" cy=\"635000\"/>\
             </a:xfrm></p:spPr></p:pic>";
        let shapes = format!(
            "{}{}",
            object("rId9", "Excel.Sheet.12", preview),
            object("rId10", "Word.Document.12", ""),
        );
        let relationships = format!(
            "<Relationships xmlns=\"{REL}\">\
             <Relationship Id=\"rId8\" Type=\"{R}/image\" Target=\"../media/preview.emf\"/>\
             <Relationship Id=\"rId9\" Type=\"{R}/oleObject\" \
             Target=\"../embeddings/oleObject1.bin\"/>\
             <Relationship Id=\"rId10\" Type=\"{R}/oleObject\" \
             Target=\"../embeddings/oleObject2.bin\"/></Relationships>"
        );
        let parts = deck(
            WIDESCREEN,
            &shapes,
            &[
                (
                    "ppt/slides/_rels/slide1.xml.rels",
                    relationships.into_bytes(),
                ),
                ("ppt/media/preview.emf", b"an EMF".to_vec()),
                ("ppt/embeddings/oleObject1.bin", b"x".to_vec()),
                ("ppt/embeddings/oleObject2.bin", b"y".to_vec()),
            ],
        );
        let laid = laid_out(&parts, Faces::carried()).expect("it renders");
        let page = &laid.pages[0];
        assert_eq!(page.report.unshown.count(UnshownKind::Object), 2);
        let marks = &vocabulary().marks;
        for kind in ["Excel.Sheet.12", "Word.Document.12"] {
            let named = marks.format("render_object_kind", &[("kind", kind)]);
            assert_eq!(
                page.report
                    .notes
                    .iter()
                    .filter(|note| **note == named)
                    .count(),
                1,
                "{:?}",
                page.report.notes
            );
        }
        assert!(
            page.report
                .notes
                .iter()
                .any(|note| *note == marks.get("render_object_preview_undecodable")),
            "{:?}",
            page.report.notes
        );
        assert!(laid.unshown.is_empty(), "{:?}", laid.unshown);
    }

    #[test]
    fn a_model_in_alternate_content_draws_its_fallback_once_and_is_named_once() {
        let shapes = "<mc:AlternateContent xmlns:mc=\"http://schemas.openxmlformats.org/markup-compatibility/2006\">\
             <mc:Choice Requires=\"am3d\"><p:pic>\
             <p:nvPicPr><p:cNvPr id=\"2\" name=\"Model\"/><p:cNvPicPr/><p:nvPr>\
             <am3d:model3d xmlns:am3d=\"http://schemas.microsoft.com/office/drawing/2017/model3d\" \
             r:embed=\"rIdModel\"><am3d:raster><am3d:blip r:embed=\"rIdPoster\"/>\
             </am3d:raster></am3d:model3d></p:nvPr></p:nvPicPr>\
             <p:blipFill><a:blip r:embed=\"rIdPoster\"/></p:blipFill>\
             <p:spPr><a:xfrm><a:off x=\"0\" y=\"0\"/><a:ext cx=\"1270000\" cy=\"635000\"/>\
             </a:xfrm></p:spPr></p:pic></mc:Choice>\
             <mc:Fallback><p:pic><p:nvPicPr><p:cNvPr id=\"3\" name=\"Fallback\"/></p:nvPicPr>\
             <p:blipFill><a:blip r:embed=\"rIdFallback\"/></p:blipFill>\
             <p:spPr><a:xfrm><a:off x=\"0\" y=\"0\"/><a:ext cx=\"1270000\" cy=\"635000\"/>\
             </a:xfrm></p:spPr></p:pic></mc:Fallback></mc:AlternateContent>";
        let relationships = format!(
            "<Relationships xmlns=\"{REL}\">\
             <Relationship Id=\"rIdModel\" Type=\"{R}/media\" Target=\"../media/model.glb\"/>\
             <Relationship Id=\"rIdPoster\" Type=\"{R}/image\" Target=\"../media/poster.emf\"/>\
             <Relationship Id=\"rIdFallback\" Type=\"{R}/image\" \
             Target=\"../media/fallback.png\"/></Relationships>"
        );
        let parts = deck(
            WIDESCREEN,
            shapes,
            &[
                (
                    "ppt/slides/_rels/slide1.xml.rels",
                    relationships.into_bytes(),
                ),
                ("ppt/media/model.glb", b"glTF".to_vec()),
                ("ppt/media/poster.emf", b"an EMF".to_vec()),
                ("ppt/media/fallback.png", png()),
            ],
        );
        let laid = laid_out(&parts, Faces::carried()).expect("it renders");
        let page = &laid.pages[0];
        assert_eq!(pictures_of(&page.items).len(), 1);
        assert_eq!(page.report.unshown.count(UnshownKind::Model), 1);
        assert_eq!(laid.unshown, ["1 embedded drawing not drawn"]);
    }

    #[test]
    fn an_ink_drawing_and_a_media_frame_draw_their_stills_and_are_named_once() {
        let shapes = "<p:pic><p:nvPicPr><p:cNvPr id=\"2\" name=\"Ink\"/><p:cNvPicPr/><p:nvPr>\
             <aink:ink xmlns:aink=\"http://schemas.microsoft.com/office/drawing/2016/ink\" \
             r:embed=\"rIdInk\"/></p:nvPr></p:nvPicPr>\
             <p:blipFill><a:blip r:embed=\"rIdStill\"/></p:blipFill>\
             <p:spPr><a:xfrm><a:off x=\"0\" y=\"0\"/><a:ext cx=\"1270000\" cy=\"635000\"/>\
             </a:xfrm></p:spPr></p:pic>\
             <p:pic><p:nvPicPr><p:cNvPr id=\"3\" name=\"Media\"/><p:cNvPicPr/><p:nvPr>\
             <p14:media xmlns:p14=\"http://schemas.microsoft.com/office/powerpoint/2010/main\" \
             r:embed=\"rIdMedia\"/></p:nvPr></p:nvPicPr>\
             <p:blipFill><a:blip r:embed=\"rIdStill2\"/></p:blipFill>\
             <p:spPr><a:xfrm><a:off x=\"0\" y=\"0\"/><a:ext cx=\"1270000\" cy=\"635000\"/>\
             </a:xfrm></p:spPr></p:pic>";
        let relationships = format!(
            "<Relationships xmlns=\"{REL}\">\
             <Relationship Id=\"rIdInk\" Type=\"{R}/ink\" Target=\"../ink/ink1.xml\"/>\
             <Relationship Id=\"rIdStill\" Type=\"{R}/image\" Target=\"../media/still.png\"/>\
             <Relationship Id=\"rIdMedia\" Type=\"{R}/media\" Target=\"../media/clip.mp4\"/>\
             <Relationship Id=\"rIdStill2\" Type=\"{R}/image\" Target=\"../media/still2.png\"/>\
             </Relationships>"
        );
        let parts = deck(
            WIDESCREEN,
            shapes,
            &[
                (
                    "ppt/slides/_rels/slide1.xml.rels",
                    relationships.into_bytes(),
                ),
                ("ppt/ink/ink1.xml", b"<ink/>".to_vec()),
                ("ppt/media/still.png", png()),
                ("ppt/media/clip.mp4", b"mp4".to_vec()),
                ("ppt/media/still2.png", png()),
            ],
        );
        let laid = laid_out(&parts, Faces::carried()).expect("it renders");
        let page = &laid.pages[0];
        assert_eq!(pictures_of(&page.items).len(), 2);
        assert_eq!(page.report.unshown.count(UnshownKind::Ink), 1);
        assert_eq!(page.report.unshown.count(UnshownKind::MediaFrame), 1);
        assert!(laid.unshown.is_empty(), "{:?}", laid.unshown);
    }

    #[test]
    fn an_alternate_content_with_a_picture_in_each_branch_draws_one() {
        let picture = |id: &str| {
            format!(
                "<p:pic><p:nvPicPr><p:cNvPr id=\"2\" name=\"Picture\"/></p:nvPicPr>\
                 <p:blipFill><a:blip r:embed=\"{id}\"/></p:blipFill>\
                 <p:spPr><a:xfrm><a:off x=\"0\" y=\"0\"/><a:ext cx=\"1270000\" cy=\"635000\"/>\
                 </a:xfrm></p:spPr></p:pic>"
            )
        };
        let shapes = format!(
            "<mc:AlternateContent \
             xmlns:mc=\"http://schemas.openxmlformats.org/markup-compatibility/2006\">\
             <mc:Choice Requires=\"a14\">{}</mc:Choice>\
             <mc:Choice Requires=\"p14\">{}</mc:Choice>\
             <mc:Fallback>{}</mc:Fallback></mc:AlternateContent>",
            picture("rIdChoice"),
            picture("rIdSecond"),
            picture("rIdFallback"),
        );
        let relationships = format!(
            "<Relationships xmlns=\"{REL}\">\
             <Relationship Id=\"rIdChoice\" Type=\"{R}/image\" Target=\"../media/choice.png\"/>\
             <Relationship Id=\"rIdSecond\" Type=\"{R}/image\" Target=\"../media/second.png\"/>\
             <Relationship Id=\"rIdFallback\" Type=\"{R}/image\" \
             Target=\"../media/fallback.png\"/></Relationships>"
        );
        let parts = deck(
            WIDESCREEN,
            &shapes,
            &[
                (
                    "ppt/slides/_rels/slide1.xml.rels",
                    relationships.into_bytes(),
                ),
                ("ppt/media/choice.png", png()),
                ("ppt/media/fallback.png", png()),
            ],
        );
        let laid = laid_out(&parts, Faces::carried()).expect("it renders");
        let page = &laid.pages[0];
        assert_eq!(pictures_of(&page.items).len(), 1);
        assert_eq!(page.report.unshown.count(UnshownKind::Picture), 0);
        assert!(laid.unshown.is_empty(), "{:?}", laid.unshown);
    }

    #[test]
    fn an_ink_content_part_in_a_choice_draws_its_fallback_and_is_named_ink_once() {
        let shapes = "<mc:AlternateContent \
             xmlns:mc=\"http://schemas.openxmlformats.org/markup-compatibility/2006\">\
             <mc:Choice Requires=\"p14\"><p:contentPart \
             xmlns:p14=\"http://schemas.microsoft.com/office/powerpoint/2010/main\" \
             r:id=\"rIdInk\"/></mc:Choice>\
             <mc:Fallback><p:pic><p:nvPicPr><p:cNvPr id=\"10\" name=\"Ink 1\"/></p:nvPicPr>\
             <p:blipFill><a:blip r:embed=\"rIdStill\"/></p:blipFill>\
             <p:spPr><a:xfrm><a:off x=\"0\" y=\"0\"/><a:ext cx=\"1270000\" cy=\"635000\"/>\
             </a:xfrm></p:spPr></p:pic></mc:Fallback></mc:AlternateContent>";
        let relationships = format!(
            "<Relationships xmlns=\"{REL}\">\
             <Relationship Id=\"rIdInk\" Type=\"{R}/ink\" Target=\"../ink/ink1.xml\"/>\
             <Relationship Id=\"rIdStill\" Type=\"{R}/image\" Target=\"../media/ink.png\"/>\
             </Relationships>"
        );
        let parts = deck(
            WIDESCREEN,
            shapes,
            &[
                (
                    "ppt/slides/_rels/slide1.xml.rels",
                    relationships.into_bytes(),
                ),
                ("ppt/ink/ink1.xml", b"<ink/>".to_vec()),
                ("ppt/media/ink.png", png()),
            ],
        );
        let laid = laid_out(&parts, Faces::carried()).expect("it renders");
        let page = &laid.pages[0];
        assert_eq!(pictures_of(&page.items).len(), 1);
        assert_eq!(page.report.unshown.count(UnshownKind::Ink), 1);
        assert_eq!(page.report.unshown.count(UnshownKind::Shape), 0);
        assert!(laid.unshown.is_empty(), "{:?}", laid.unshown);
    }

    #[test]
    fn an_ink_fallback_still_that_cannot_be_decoded_is_named_ink_once() {
        let shapes = "<mc:AlternateContent \
             xmlns:mc=\"http://schemas.openxmlformats.org/markup-compatibility/2006\">\
             <mc:Choice Requires=\"p14\"><p:contentPart \
             xmlns:p14=\"http://schemas.microsoft.com/office/powerpoint/2010/main\" \
             r:id=\"rIdInk\"/></mc:Choice>\
             <mc:Fallback><p:pic><p:nvPicPr><p:cNvPr id=\"10\" name=\"Ink 1\"/></p:nvPicPr>\
             <p:blipFill><a:blip r:embed=\"rIdStill\"/></p:blipFill>\
             <p:spPr><a:xfrm><a:off x=\"0\" y=\"0\"/><a:ext cx=\"1270000\" cy=\"635000\"/>\
             </a:xfrm></p:spPr></p:pic></mc:Fallback></mc:AlternateContent>";
        let relationships = format!(
            "<Relationships xmlns=\"{REL}\">\
             <Relationship Id=\"rIdInk\" Type=\"{R}/ink\" Target=\"../ink/ink1.xml\"/>\
             <Relationship Id=\"rIdStill\" Type=\"{R}/image\" Target=\"../media/ink.emf\"/>\
             </Relationships>"
        );
        let parts = deck(
            WIDESCREEN,
            shapes,
            &[
                (
                    "ppt/slides/_rels/slide1.xml.rels",
                    relationships.into_bytes(),
                ),
                ("ppt/ink/ink1.xml", b"<ink/>".to_vec()),
                ("ppt/media/ink.emf", b"an EMF".to_vec()),
            ],
        );
        let laid = laid_out(&parts, Faces::carried()).expect("it renders");
        let page = &laid.pages[0];
        assert_eq!(page.report.unshown.count(UnshownKind::Ink), 1);
        assert_eq!(page.report.unshown.count(UnshownKind::Picture), 0);
        assert!(laid.unshown.is_empty(), "{:?}", laid.unshown);
    }

    #[test]
    fn a_chart_branch_whose_part_is_missing_falls_back_to_its_picture() {
        let shapes = format!(
            "<mc:AlternateContent \
             xmlns:mc=\"http://schemas.openxmlformats.org/markup-compatibility/2006\">\
             <mc:Choice Requires=\"c\"><p:graphicFrame><p:xfrm><a:off x=\"0\" y=\"0\"/>\
             <a:ext cx=\"1270000\" cy=\"635000\"/></p:xfrm><a:graphic>\
             <a:graphicData uri=\"{C}\"><c:chart xmlns:c=\"{C}\" r:id=\"rIdChart\"/>\
             </a:graphicData></a:graphic></p:graphicFrame></mc:Choice>\
             <mc:Fallback><p:pic><p:nvPicPr><p:cNvPr id=\"10\" name=\"Fallback\"/></p:nvPicPr>\
             <p:blipFill><a:blip r:embed=\"rIdFallback\"/></p:blipFill>\
             <p:spPr><a:xfrm><a:off x=\"0\" y=\"0\"/><a:ext cx=\"1270000\" cy=\"635000\"/>\
             </a:xfrm></p:spPr></p:pic></mc:Fallback></mc:AlternateContent>"
        );
        let relationships = format!(
            "<Relationships xmlns=\"{REL}\">\
             <Relationship Id=\"rIdChart\" Type=\"{R}/chart\" Target=\"../charts/chart1.xml\"/>\
             <Relationship Id=\"rIdFallback\" Type=\"{R}/image\" \
             Target=\"../media/fallback.png\"/></Relationships>"
        );
        let parts = deck(
            WIDESCREEN,
            &shapes,
            &[
                (
                    "ppt/slides/_rels/slide1.xml.rels",
                    relationships.into_bytes(),
                ),
                ("ppt/media/fallback.png", png()),
            ],
        );
        let laid = laid_out(&parts, Faces::carried()).expect("it renders");
        let page = &laid.pages[0];
        assert_eq!(pictures_of(&page.items).len(), 1);
        assert_eq!(page.report.unshown.count(UnshownKind::Chart), 0);
        assert!(laid.unshown.is_empty(), "{:?}", laid.unshown);
    }

    #[test]
    fn an_empty_shape_branch_falls_back_to_its_picture() {
        let empty = "<p:sp><p:nvSpPr><p:cNvPr id=\"2\" name=\"Empty\"/></p:nvSpPr>\
             <p:spPr><a:xfrm><a:off x=\"0\" y=\"0\"/><a:ext cx=\"1270000\" cy=\"635000\"/>\
             </a:xfrm></p:spPr></p:sp>";
        let painted = "<p:sp><p:nvSpPr><p:cNvPr id=\"2\" name=\"Painted\"/></p:nvSpPr>\
             <p:spPr><a:xfrm><a:off x=\"0\" y=\"0\"/><a:ext cx=\"1270000\" cy=\"635000\"/>\
             </a:xfrm><a:solidFill><a:srgbClr val=\"FF0000\"/></a:solidFill></p:spPr></p:sp>";
        let grouped = format!(
            "<p:grpSp><p:grpSpPr><a:xfrm><a:off x=\"0\" y=\"0\"/>\
             <a:ext cx=\"1270000\" cy=\"635000\"/><a:chOff x=\"0\" y=\"0\"/>\
             <a:chExt cx=\"1270000\" cy=\"635000\"/></a:xfrm></p:grpSpPr>{empty}</p:grpSp>"
        );
        let zero_group = format!(
            "<p:grpSp><p:grpSpPr><a:xfrm><a:off x=\"0\" y=\"0\"/>\
             <a:ext cx=\"0\" cy=\"0\"/><a:chOff x=\"0\" y=\"0\"/>\
             <a:chExt cx=\"1270000\" cy=\"635000\"/></a:xfrm></p:grpSpPr>{painted}</p:grpSp>"
        );
        let effect = "<p:sp><p:nvSpPr><p:cNvPr id=\"2\" name=\"Effect\"/></p:nvSpPr>\
             <p:spPr><a:xfrm><a:off x=\"0\" y=\"0\"/><a:ext cx=\"1270000\" cy=\"635000\"/>\
             </a:xfrm><a:effectLst><a:outerShdw blurRad=\"0\" dist=\"0\" dir=\"0\">\
             <a:srgbClr val=\"000000\"/></a:outerShdw></a:effectLst></p:spPr></p:sp>"
            .to_string();
        for branch in [empty.to_string(), grouped, zero_group, effect] {
            let shapes = format!(
                "<mc:AlternateContent \
                 xmlns:mc=\"http://schemas.openxmlformats.org/markup-compatibility/2006\">\
                 <mc:Choice Requires=\"a14\">{branch}</mc:Choice>\
                 <mc:Fallback><p:pic><p:nvPicPr><p:cNvPr id=\"10\" name=\"Fallback\"/></p:nvPicPr>\
                 <p:blipFill><a:blip r:embed=\"rIdFallback\"/></p:blipFill>\
                 <p:spPr><a:xfrm><a:off x=\"0\" y=\"0\"/><a:ext cx=\"1270000\" cy=\"635000\"/>\
                 </a:xfrm></p:spPr></p:pic></mc:Fallback></mc:AlternateContent>"
            );
            let relationships = format!(
                "<Relationships xmlns=\"{REL}\">\
                 <Relationship Id=\"rIdFallback\" Type=\"{R}/image\" \
                 Target=\"../media/fallback.png\"/></Relationships>"
            );
            let parts = deck(
                WIDESCREEN,
                &shapes,
                &[
                    (
                        "ppt/slides/_rels/slide1.xml.rels",
                        relationships.into_bytes(),
                    ),
                    ("ppt/media/fallback.png", png()),
                ],
            );
            let laid = laid_out(&parts, Faces::carried()).expect("it renders");
            let page = &laid.pages[0];
            assert_eq!(pictures_of(&page.items).len(), 1, "{branch}");
            assert_eq!(page.report.unshown.count(UnshownKind::Shape), 0);
            assert!(laid.unshown.is_empty(), "{:?}", laid.unshown);
        }
    }

    #[test]
    fn an_effect_only_shape_is_named_not_drawn() {
        let shapes = "<p:sp><p:nvSpPr><p:cNvPr id=\"2\" name=\"Effect\"/></p:nvSpPr>\
             <p:spPr><a:xfrm><a:off x=\"0\" y=\"0\"/>\
             <a:ext cx=\"1270000\" cy=\"635000\"/></a:xfrm>\
             <a:effectLst><a:outerShdw blurRad=\"0\" dist=\"0\" dir=\"0\">\
             <a:srgbClr val=\"000000\"/></a:outerShdw></a:effectLst></p:spPr></p:sp>";
        let parts = deck(WIDESCREEN, shapes, &[]);
        let laid = laid_out(&parts, Faces::carried()).expect("it renders");
        assert_eq!(laid.pages[0].report.unshown.count(UnshownKind::Shape), 1);
    }

    #[test]
    fn an_empty_bullet_shape_is_named_not_drawn() {
        let shapes = "<p:sp><p:nvSpPr><p:cNvPr id=\"2\" name=\"Bullet\"/></p:nvSpPr>\
             <p:spPr><a:xfrm><a:off x=\"0\" y=\"0\"/>\
             <a:ext cx=\"1270000\" cy=\"635000\"/></a:xfrm>\
             <a:effectLst><a:outerShdw blurRad=\"0\" dist=\"0\" dir=\"0\">\
             <a:srgbClr val=\"000000\"/></a:outerShdw></a:effectLst></p:spPr>\
             <p:txBody><a:bodyPr/><a:lstStyle/><a:p><a:pPr><a:buChar/></a:pPr>\
             <a:r><a:t/></a:r></a:p></p:txBody></p:sp>";
        let parts = deck(WIDESCREEN, shapes, &[]);
        let laid = laid_out(&parts, Faces::carried()).expect("it renders");
        assert_eq!(laid.pages[0].report.unshown.count(UnshownKind::Shape), 1);
    }

    #[test]
    fn a_model_still_is_drawn_from_its_decodable_svg_part() {
        let shapes = "<p:pic><p:nvPicPr><p:cNvPr id=\"2\" name=\"Model\"/><p:nvPr>\
             <am3d:model3d xmlns:am3d=\"http://schemas.microsoft.com/office/drawing/2017/model3d\" \
             r:embed=\"rIdModel\"/></p:nvPr></p:nvPicPr>\
             <p:blipFill><a:blip r:embed=\"rIdBroken\"><a:extLst><a:ext \
             uri=\"{96DAC541-7B7A-43D3-8B79-37D633B846F1}\">\
             <asvg:svgBlip xmlns:asvg=\"http://schemas.microsoft.com/office/drawing/2016/SVG/main\" \
             r:embed=\"rIdSvg\"/></a:ext></a:extLst></a:blip></p:blipFill>\
             <p:spPr><a:xfrm><a:off x=\"0\" y=\"0\"/><a:ext cx=\"1270000\" cy=\"635000\"/>\
             </a:xfrm></p:spPr></p:pic>";
        let relationships = format!(
            "<Relationships xmlns=\"{REL}\">\
             <Relationship Id=\"rIdModel\" Type=\"{R}/media\" Target=\"../media/model.glb\"/>\
             <Relationship Id=\"rIdBroken\" Type=\"{R}/image\" Target=\"../media/broken.png\"/>\
             <Relationship Id=\"rIdSvg\" Type=\"{R}/image\" Target=\"../media/still.svg\"/>\
             </Relationships>"
        );
        let parts = deck(
            WIDESCREEN,
            shapes,
            &[
                (
                    "ppt/slides/_rels/slide1.xml.rels",
                    relationships.into_bytes(),
                ),
                ("ppt/media/model.glb", b"glTF".to_vec()),
                ("ppt/media/broken.png", b"not a picture".to_vec()),
                ("ppt/media/still.svg", png()),
            ],
        );
        let laid = laid_out(&parts, Faces::carried()).expect("it renders");
        let page = &laid.pages[0];
        assert_eq!(pictures_of(&page.items).len(), 1);
        assert_eq!(page.report.unshown.count(UnshownKind::Model), 1);
        assert_eq!(page.report.unshown.count(UnshownKind::Picture), 0);
    }

    #[test]
    fn a_model_choice_draws_its_fallback_still_svg_part() {
        let shapes = "<mc:AlternateContent xmlns:mc=\"http://schemas.openxmlformats.org/\
             markup-compatibility/2006\"><mc:Choice Requires=\"a14\">\
             <p:pic><p:nvPicPr><p:cNvPr id=\"2\" name=\"Model\"/><p:nvPr>\
             <am3d:model3d xmlns:am3d=\"http://schemas.microsoft.com/office/drawing/2017/model3d\" \
             r:embed=\"rIdModel\"/></p:nvPr></p:nvPicPr><p:blipFill/>\
             <p:spPr><a:xfrm><a:off x=\"0\" y=\"0\"/>\
             <a:ext cx=\"1270000\" cy=\"635000\"/></a:xfrm></p:spPr></p:pic></mc:Choice>\
             <mc:Fallback><p:pic><p:nvPicPr><p:cNvPr id=\"3\" name=\"Fallback\"/>\
             </p:nvPicPr><p:blipFill><a:blip r:embed=\"rIdBroken\"><a:extLst><a:ext \
             uri=\"{96DAC541-7B7A-43D3-8B79-37D633B846F1}\">\
             <asvg:svgBlip xmlns:asvg=\"http://schemas.microsoft.com/office/drawing/2016/SVG/main\" \
             r:embed=\"rIdSvg\"/></a:ext></a:extLst></a:blip></p:blipFill>\
             <p:spPr><a:xfrm><a:off x=\"0\" y=\"0\"/>\
             <a:ext cx=\"1270000\" cy=\"635000\"/></a:xfrm></p:spPr></p:pic></mc:Fallback>\
             </mc:AlternateContent>";
        let relationships = format!(
            "<Relationships xmlns=\"{REL}\">\
             <Relationship Id=\"rIdModel\" Type=\"{R}/media\" Target=\"../media/model.glb\"/>\
             <Relationship Id=\"rIdBroken\" Type=\"{R}/image\" Target=\"../media/broken.png\"/>\
             <Relationship Id=\"rIdSvg\" Type=\"{R}/image\" Target=\"../media/still.svg\"/>\
             </Relationships>"
        );
        let parts = deck(
            WIDESCREEN,
            shapes,
            &[
                (
                    "ppt/slides/_rels/slide1.xml.rels",
                    relationships.into_bytes(),
                ),
                ("ppt/media/model.glb", b"glTF".to_vec()),
                ("ppt/media/broken.png", b"not a picture".to_vec()),
                ("ppt/media/still.svg", png()),
            ],
        );
        let laid = laid_out(&parts, Faces::carried()).expect("it renders");
        let page = &laid.pages[0];
        assert_eq!(pictures_of(&page.items).len(), 1);
        assert_eq!(page.report.unshown.count(UnshownKind::Model), 1);
        assert_eq!(page.report.unshown.count(UnshownKind::Picture), 0);
    }

    #[test]
    fn a_group_fill_and_text_choice_branches_draw_as_the_draw_path_does() {
        let xfrm = "<a:xfrm><a:off x=\"0\" y=\"0\"/>\
             <a:ext cx=\"1270000\" cy=\"635000\"/></a:xfrm>";
        let fallback = "<mc:Fallback><p:pic><p:nvPicPr><p:cNvPr id=\"10\" name=\"Fallback\"/>\
             </p:nvPicPr><p:blipFill><a:blip r:embed=\"rIdFallback\"/></p:blipFill>\
             <p:spPr><a:xfrm><a:off x=\"0\" y=\"0\"/>\
             <a:ext cx=\"1270000\" cy=\"635000\"/></a:xfrm></p:spPr></p:pic></mc:Fallback>";
        let choices = [
            (
                "<p:grpSp><p:grpSpPr><a:xfrm><a:off x=\"0\" y=\"0\"/>\
                 <a:ext cx=\"1270000\" cy=\"635000\"/><a:chOff x=\"0\" y=\"0\"/>\
                 <a:chExt cx=\"1270000\" cy=\"635000\"/></a:xfrm>\
                 <a:solidFill><a:srgbClr val=\"FF0000\"/></a:solidFill></p:grpSpPr>\
                 <mc:AlternateContent xmlns:mc=\"http://schemas.openxmlformats.org/\
                 markup-compatibility/2006\"><mc:Choice Requires=\"a14\">\
                 <p:sp><p:nvSpPr><p:cNvPr id=\"2\" name=\"Filled\"/></p:nvSpPr>\
                 <p:spPr><a:xfrm><a:off x=\"0\" y=\"0\"/>\
                 <a:ext cx=\"1270000\" cy=\"635000\"/></a:xfrm><a:grpFill/></p:spPr></p:sp>\
                 </mc:Choice><mc:Fallback><p:pic><p:nvPicPr>\
                 <p:cNvPr id=\"10\" name=\"Fallback\"/></p:nvPicPr><p:blipFill>\
                 <a:blip r:embed=\"rIdFallback\"/></p:blipFill><p:spPr><a:xfrm>\
                 <a:off x=\"0\" y=\"0\"/><a:ext cx=\"1270000\" cy=\"635000\"/>\
                 </a:xfrm></p:spPr></p:pic></mc:Fallback></mc:AlternateContent></p:grpSp>"
                    .to_string(),
                false,
            ),
            (
                format!(
                    "<mc:AlternateContent xmlns:mc=\"http://schemas.openxmlformats.org/\
                     markup-compatibility/2006\"><mc:Choice Requires=\"a14\">\
                     <p:sp><p:nvSpPr><p:cNvPr id=\"2\" name=\"Math\"/></p:nvSpPr>\
                     <p:spPr>{xfrm}</p:spPr><p:txBody><a:bodyPr/><a:lstStyle/><a:p>\
                     <a14:m xmlns:a14=\"http://schemas.microsoft.com/office/drawing/2010/main\" \
                     xmlns:m=\"http://schemas.openxmlformats.org/officeDocument/2006/math\">\
                     <m:oMathPara><m:oMath><m:r><m:t>x</m:t></m:r></m:oMath></m:oMathPara>\
                     </a14:m></a:p></p:txBody></p:sp></mc:Choice>{fallback}</mc:AlternateContent>"
                ),
                false,
            ),
            (
                format!(
                    "<mc:AlternateContent xmlns:mc=\"http://schemas.openxmlformats.org/\
                     markup-compatibility/2006\"><mc:Choice Requires=\"a14\">\
                     <p:sp><p:nvSpPr><p:cNvPr id=\"2\" name=\"Unshown\"/></p:nvSpPr>\
                     <p:spPr>{xfrm}</p:spPr><p:txBody><a:bodyPr/><a:lstStyle/><a:p>\
                     <mc:AlternateContent><mc:Choice Requires=\"zz\">\
                     <zz:thing xmlns:zz=\"urn:zz\"/></mc:Choice></mc:AlternateContent>\
                     </a:p></p:txBody></p:sp></mc:Choice>{fallback}</mc:AlternateContent>"
                ),
                false,
            ),
            (
                format!(
                    "<mc:AlternateContent xmlns:mc=\"http://schemas.openxmlformats.org/\
                     markup-compatibility/2006\"><mc:Choice Requires=\"a14\">\
                     <p:sp><p:nvSpPr><p:cNvPr id=\"2\" name=\"Bullet\"/></p:nvSpPr>\
                     <p:spPr>{xfrm}</p:spPr><p:txBody><a:bodyPr/><a:lstStyle/><a:p>\
                     <a:pPr><a:buBlip><a:blip r:embed=\"rIdFallback\"/></a:buBlip></a:pPr>\
                     </a:p></p:txBody></p:sp></mc:Choice>{fallback}</mc:AlternateContent>"
                ),
                true,
            ),
        ];
        for (shapes, fallback_drawn) in choices {
            let relationships = format!(
                "<Relationships xmlns=\"{REL}\"><Relationship Id=\"rIdFallback\" \
                 Type=\"{R}/image\" Target=\"../media/fallback.png\"/></Relationships>"
            );
            let parts = deck(
                WIDESCREEN,
                &shapes,
                &[
                    (
                        "ppt/slides/_rels/slide1.xml.rels",
                        relationships.into_bytes(),
                    ),
                    ("ppt/media/fallback.png", png()),
                ],
            );
            let laid = laid_out(&parts, Faces::carried()).expect("it renders");
            let page = &laid.pages[0];
            assert_eq!(
                pictures_of(&page.items).len(),
                usize::from(fallback_drawn),
                "{shapes}"
            );
        }
    }

    #[test]
    fn a_field_and_paragraph_alternate_choice_draws_as_the_draw_path_does() {
        let xfrm = "<a:xfrm><a:off x=\"0\" y=\"0\"/>\
             <a:ext cx=\"1270000\" cy=\"635000\"/></a:xfrm>";
        let fallback = "<mc:Fallback><p:pic><p:nvPicPr><p:cNvPr id=\"10\" name=\"Fallback\"/>\
             </p:nvPicPr><p:blipFill><a:blip r:embed=\"rIdFallback\"/></p:blipFill>\
             <p:spPr><a:xfrm><a:off x=\"0\" y=\"0\"/>\
             <a:ext cx=\"1270000\" cy=\"635000\"/></a:xfrm></p:spPr></p:pic></mc:Fallback>";
        let shape = |body: &str| {
            format!(
                "<p:sp><p:nvSpPr><p:cNvPr id=\"2\" name=\"Text\"/></p:nvSpPr>\
                 <p:spPr>{xfrm}</p:spPr><p:txBody><a:bodyPr/><a:lstStyle/><a:p>{body}</a:p>\
                 </p:txBody></p:sp>"
            )
        };
        let cases = [
            (
                shape("<a:fld type=\"datetime\"><a:t>cached</a:t></a:fld>"),
                true,
            ),
            (shape("<a:fld type=\"slidenum\"/>"), false),
            (
                shape(
                    "<mc:AlternateContent><mc:Choice Requires=\"zz\"><a:r><a:t/></a:r>\
                     </mc:Choice><mc:Choice Requires=\"a14\"><a:r><a:t>Text</a:t></a:r>\
                     </mc:Choice></mc:AlternateContent>",
                ),
                true,
            ),
        ];
        for (shape, fallback_drawn) in cases {
            let shapes = format!(
                "<mc:AlternateContent \
                 xmlns:mc=\"http://schemas.openxmlformats.org/markup-compatibility/2006\">\
                 <mc:Choice Requires=\"a14\">{shape}</mc:Choice>{fallback}</mc:AlternateContent>"
            );
            let relationships = format!(
                "<Relationships xmlns=\"{REL}\"><Relationship Id=\"rIdFallback\" \
                 Type=\"{R}/image\" Target=\"../media/fallback.png\"/></Relationships>"
            );
            let parts = deck(
                WIDESCREEN,
                &shapes,
                &[
                    (
                        "ppt/slides/_rels/slide1.xml.rels",
                        relationships.into_bytes(),
                    ),
                    ("ppt/media/fallback.png", png()),
                ],
            );
            let laid = laid_out(&parts, Faces::carried()).expect("it renders");
            assert_eq!(
                pictures_of(&laid.pages[0].items).len(),
                usize::from(fallback_drawn),
                "{shape}"
            );
        }
    }

    #[test]
    fn a_bullet_probe_uses_inherited_bullets_and_ignores_an_empty_character() {
        let fallback = "<mc:Fallback><p:pic><p:nvPicPr><p:cNvPr id=\"10\" name=\"Fallback\"/>\
             </p:nvPicPr><p:blipFill><a:blip r:embed=\"rIdFallback\"/></p:blipFill>\
             <p:spPr><a:xfrm><a:off x=\"0\" y=\"0\"/>\
             <a:ext cx=\"1270000\" cy=\"635000\"/></a:xfrm></p:spPr></p:pic></mc:Fallback>";
        let add_fallback_picture = |parts: &mut Vec<(String, Vec<u8>)>| {
            for (name, bytes) in parts.iter_mut() {
                if name == "ppt/slides/_rels/slide1.xml.rels" {
                    let text = String::from_utf8(bytes.clone()).expect("utf8");
                    *bytes = text
                        .replace(
                            "</Relationships>",
                            &format!(
                                "<Relationship Id=\"rIdFallback\" Type=\"{R}/image\" \
                                 Target=\"../media/fallback.png\"/></Relationships>"
                            ),
                        )
                        .into_bytes();
                }
            }
            parts.push(("ppt/media/fallback.png".to_string(), png()));
        };
        let alternate = |choice: &str| {
            format!(
                "<mc:AlternateContent xmlns:mc=\"http://schemas.openxmlformats.org/\
                 markup-compatibility/2006\"><mc:Choice Requires=\"a14\">{choice}</mc:Choice>\
                 {fallback}</mc:AlternateContent>"
            )
        };

        let inherited = placeholder_shape(
            r#"<p:ph idx="1"/>"#,
            "<a:bodyPr/><a:lstStyle/><a:p><a:r><a:t> </a:t></a:r></a:p>",
        );
        let mut parts = layout_deck(
            &layout(TITLE_STATES, CONTENT_STATES),
            &slide(&alternate(&inherited)),
        );
        add_fallback_picture(&mut parts);
        let laid = laid_out(&parts, Faces::carried()).expect("it renders");
        assert_eq!(pictures_of(&laid.pages[0].items).len(), 0);

        let empty_bullet = "<p:sp><p:nvSpPr><p:cNvPr id=\"2\" name=\"Text\"/></p:nvSpPr>\
             <p:spPr><a:xfrm><a:off x=\"0\" y=\"0\"/>\
             <a:ext cx=\"1270000\" cy=\"635000\"/></a:xfrm></p:spPr>\
             <p:txBody><a:bodyPr/><a:lstStyle/><a:p><a:pPr><a:buChar/></a:pPr>\
             <a:r><a:t/></a:r></a:p></p:txBody></p:sp>";
        let mut parts = layout_deck(
            &layout(TITLE_STATES, CONTENT_STATES),
            &slide(&alternate(empty_bullet)),
        );
        add_fallback_picture(&mut parts);
        let laid = laid_out(&parts, Faces::carried()).expect("it renders");
        assert_eq!(pictures_of(&laid.pages[0].items).len(), 1);
    }

    #[test]
    fn a_picture_with_a_decodable_svg_part_draws_it() {
        let shapes = "<mc:AlternateContent xmlns:mc=\"http://schemas.openxmlformats.org/\
             markup-compatibility/2006\"><mc:Choice Requires=\"a14\">\
             <p:pic><p:nvPicPr><p:cNvPr id=\"1\" name=\"Picture\" descr=\"Choice\"/>\
             </p:nvPicPr><p:blipFill><a:blip r:embed=\"rIdMissing\"><a:extLst><a:ext \
             uri=\"{96DAC541-7B7A-43D3-8B79-37D633B846F1}\">\
             <asvg:svgBlip xmlns:asvg=\"http://schemas.microsoft.com/office/drawing/2016/SVG/main\" \
             r:embed=\"rIdSvg\"/></a:ext></a:extLst></a:blip>\
             <a:stretch><a:fillRect/></a:stretch></p:blipFill><p:spPr><a:xfrm>\
             <a:off x=\"0\" y=\"0\"/><a:ext cx=\"1270000\" cy=\"635000\"/>\
             </a:xfrm></p:spPr></p:pic></mc:Choice>\
             <mc:Fallback><p:pic><p:nvPicPr><p:cNvPr id=\"2\" name=\"Picture\" descr=\"Fallback\"/>\
             </p:nvPicPr><p:blipFill><a:blip r:embed=\"rIdFallback\"/>\
             <a:stretch><a:fillRect/></a:stretch></p:blipFill><p:spPr><a:xfrm>\
             <a:off x=\"0\" y=\"0\"/><a:ext cx=\"1270000\" cy=\"635000\"/>\
             </a:xfrm></p:spPr></p:pic></mc:Fallback></mc:AlternateContent>";
        let relationships = format!(
            "<Relationships xmlns=\"{REL}\">\
             <Relationship Id=\"rIdMissing\" Type=\"{R}/image\" Target=\"../media/missing.png\"/>\
             <Relationship Id=\"rIdSvg\" Type=\"{R}/image\" Target=\"../media/image.svg\"/>\
             <Relationship Id=\"rIdFallback\" Type=\"{R}/image\" \
             Target=\"../media/fallback.png\"/></Relationships>"
        );
        let parts = deck(
            WIDESCREEN,
            shapes,
            &[
                (
                    "ppt/slides/_rels/slide1.xml.rels",
                    relationships.into_bytes(),
                ),
                ("ppt/media/image.svg", png()),
                ("ppt/media/fallback.png", png()),
            ],
        );
        let laid = laid_out(&parts, Faces::carried()).expect("it renders");
        let page = &laid.pages[0];
        assert_eq!(pictures_of(&page.items).len(), 1);
        assert_eq!(page.report.unshown.count(UnshownKind::Picture), 0);
        assert!(
            page.report.notes.iter().any(|note| note.contains("Choice")),
            "{:?}",
            page.report.notes
        );
        assert!(
            page.report
                .notes
                .iter()
                .all(|note| !note.contains("Fallback")),
            "{:?}",
            page.report.notes
        );
    }

    #[test]
    fn an_unknown_choice_in_a_paragraph_is_named_not_blank() {
        let shapes = "<p:sp><p:nvSpPr><p:cNvPr id=\"2\" name=\"Text\"/><p:cNvSpPr/>\
             <p:nvPr/></p:nvSpPr><p:spPr><a:xfrm><a:off x=\"0\" y=\"0\"/>\
             <a:ext cx=\"1270000\" cy=\"635000\"/></a:xfrm></p:spPr><p:txBody><a:bodyPr/>\
             <a:lstStyle/><a:p><mc:AlternateContent xmlns:mc=\"http://schemas.openxmlformats.org/\
             markup-compatibility/2006\"><mc:Choice Requires=\"zz\"><zz:thing xmlns:zz=\"urn:zz\"/>\
             </mc:Choice></mc:AlternateContent></a:p></p:txBody></p:sp>";
        let parts = deck(WIDESCREEN, shapes, &[]);
        let laid = laid_out(&parts, Faces::carried()).expect("it renders");
        let page = &laid.pages[0];
        assert_eq!(page.report.unshown.count(UnshownKind::Shape), 1);
        assert!(laid.unshown.is_empty(), "{:?}", laid.unshown);
    }

    #[test]
    fn an_unknown_choice_without_a_fallback_is_named_not_blank() {
        let shapes = "<mc:AlternateContent \
             xmlns:mc=\"http://schemas.openxmlformats.org/markup-compatibility/2006\">\
             <mc:Choice Requires=\"zz\"><zz:thing xmlns:zz=\"urn:zz\"/></mc:Choice>\
             </mc:AlternateContent>";
        let parts = deck(WIDESCREEN, shapes, &[]);
        let laid = laid_out(&parts, Faces::carried()).expect("it renders");
        let page = &laid.pages[0];
        assert_eq!(page.report.unshown.count(UnshownKind::Shape), 1);
        assert!(laid.unshown.is_empty(), "{:?}", laid.unshown);
    }

    #[test]
    fn a_picture_still_is_chosen_as_the_drawer_resolves_its_blip() {
        let xml = format!(
            "<p:pic xmlns:p=\"{P}\" xmlns:a=\"{A}\" xmlns:p14=\"http://schemas.microsoft.com/office/powerpoint/2010/main\">\
             <p:nvPicPr><p:cNvPr id=\"1\" name=\"Media\"/><p:nvPr><p14:media r:embed=\"rIdMedia\"/></p:nvPr></p:nvPicPr>\
             <p:blipFill/><p:spPr/><a:blip r:embed=\"rIdOuter\"/></p:pic>"
        );
        let (root, _) = crate::render::xml::tree(xml.as_bytes()).expect("a picture tree");
        let pic = root.children.into_iter().next().expect("a picture");
        let rels = BTreeMap::from([
            ("rIdMedia".to_string(), "media/clip.mp4".to_string()),
            ("rIdOuter".to_string(), "media/outer.png".to_string()),
            ("rIdFallback".to_string(), "media/fallback.png".to_string()),
        ]);
        assert_eq!(
            still_candidates(
                &pic,
                &rels,
                UnshownKind::MediaFrame,
                &[String::from("media/fallback.png")],
                pic_fill_part(&pic, &rels).as_deref(),
                None,
            )
            .first()
            .map(String::as_str),
            Some("media/fallback.png")
        );
    }
    #[test]
    fn a_chart_frame_without_a_transform_or_placeholder_falls_back_to_its_picture() {
        let shapes = format!(
            "<mc:AlternateContent \
             xmlns:mc=\"http://schemas.openxmlformats.org/markup-compatibility/2006\">\
             <mc:Choice Requires=\"c\"><p:graphicFrame><a:graphic>\
             <a:graphicData uri=\"{C}\"><c:chart xmlns:c=\"{C}\" r:id=\"rIdChart\"/>\
             </a:graphicData></a:graphic></p:graphicFrame></mc:Choice>\
             <mc:Fallback><p:pic><p:nvPicPr><p:cNvPr id=\"10\" name=\"Fallback\"/></p:nvPicPr>\
             <p:blipFill><a:blip r:embed=\"rIdFallback\"/></p:blipFill>\
             <p:spPr><a:xfrm><a:off x=\"0\" y=\"0\"/><a:ext cx=\"1270000\" cy=\"635000\"/>\
             </a:xfrm></p:spPr></p:pic></mc:Fallback></mc:AlternateContent>"
        );
        let relationships = format!(
            "<Relationships xmlns=\"{REL}\">\
             <Relationship Id=\"rIdChart\" Type=\"{R}/chart\" Target=\"../charts/chart1.xml\"/>\
             <Relationship Id=\"rIdFallback\" Type=\"{R}/image\" \
             Target=\"../media/fallback.png\"/></Relationships>"
        );
        let chart = format!(
            "<c:chartSpace xmlns:c=\"{C}\" xmlns:a=\"{A}\">\
             <c:spPr><a:solidFill><a:srgbClr val=\"FF0000\"/></a:solidFill></c:spPr>\
             <c:chart/></c:chartSpace>"
        );
        let parts = deck(
            WIDESCREEN,
            &shapes,
            &[
                (
                    "ppt/slides/_rels/slide1.xml.rels",
                    relationships.into_bytes(),
                ),
                ("ppt/charts/chart1.xml", chart.into_bytes()),
                ("ppt/media/fallback.png", png()),
            ],
        );
        let laid = laid_out(&parts, Faces::carried()).expect("it renders");
        let page = &laid.pages[0];
        assert_eq!(pictures_of(&page.items).len(), 1);
        assert_eq!(page.report.unshown.count(UnshownKind::Chart), 0);
    }

    #[test]
    fn a_diagram_frame_without_a_transform_or_placeholder_falls_back_to_its_picture() {
        let shapes = format!(
            "<mc:AlternateContent \
             xmlns:mc=\"http://schemas.openxmlformats.org/markup-compatibility/2006\">\
             <mc:Choice Requires=\"dgm\"><p:graphicFrame><a:graphic>\
             <a:graphicData uri=\"{A}/diagram\">\
             <dgm:relIds xmlns:dgm=\"http://schemas.openxmlformats.org/drawingml/2006/diagram\" \
             r:dm=\"rId7\" r:lo=\"rId8\" r:qs=\"rId9\" r:cs=\"rId10\"/>\
             </a:graphicData></a:graphic></p:graphicFrame></mc:Choice>\
             <mc:Fallback><p:pic><p:nvPicPr><p:cNvPr id=\"10\" name=\"Fallback\"/></p:nvPicPr>\
             <p:blipFill><a:blip r:embed=\"rIdFallback\"/></p:blipFill>\
             <p:spPr><a:xfrm><a:off x=\"0\" y=\"0\"/><a:ext cx=\"1270000\" cy=\"635000\"/>\
             </a:xfrm></p:spPr></p:pic></mc:Fallback></mc:AlternateContent>"
        );
        let relationships = format!(
            "<Relationships xmlns=\"{REL}\">\
             <Relationship Id=\"rId7\" Type=\"{R}/diagram\" \
             Target=\"../diagrams/data1.xml\"/>\
             <Relationship Id=\"rIdFallback\" Type=\"{R}/image\" \
             Target=\"../media/fallback.png\"/></Relationships>"
        );
        let data_rels = format!(
            "<Relationships xmlns=\"{REL}\">\
             <Relationship Id=\"rId1\" Type=\"{R}/diagramDrawing\" \
             Target=\"drawing1.xml\"/></Relationships>"
        );
        let data = br#"<dgm:dataModel xmlns:dgm="http://schemas.openxmlformats.org/drawingml/2006/diagram"/>"#.to_vec();
        let drawing = br#"<dsp:drawing xmlns:dsp="http://schemas.microsoft.com/office/drawing/2008/diagram" xmlns:a="http://schemas.openxmlformats.org/drawingml/2006/main"><dsp:spTree><dsp:sp><dsp:spPr><a:xfrm><a:off x="127000" y="254000"/><a:ext cx="1270000" cy="635000"/></a:xfrm><a:prstGeom prst="rect"><a:avLst/></a:prstGeom><a:solidFill><a:srgbClr val="FF0000"/></a:solidFill></dsp:spPr></dsp:sp></dsp:spTree></dsp:drawing>"#.to_vec();
        let parts = deck(
            WIDESCREEN,
            &shapes,
            &[
                (
                    "ppt/slides/_rels/slide1.xml.rels",
                    relationships.into_bytes(),
                ),
                ("ppt/diagrams/data1.xml", data),
                ("ppt/diagrams/_rels/data1.xml.rels", data_rels.into_bytes()),
                ("ppt/diagrams/drawing1.xml", drawing),
                ("ppt/media/fallback.png", png()),
            ],
        );
        let laid = laid_out(&parts, Faces::carried()).expect("it renders");
        let page = &laid.pages[0];
        assert_eq!(pictures_of(&page.items).len(), 1);
        assert_eq!(page.report.unshown.count(UnshownKind::Diagram), 0);
    }

    #[test]
    fn an_object_choice_without_a_held_preview_falls_back_to_its_picture() {
        let shapes = "<mc:AlternateContent xmlns:mc=\"http://schemas.openxmlformats.org/\
             markup-compatibility/2006\"><mc:Choice Requires=\"a14\">\
             <p:graphicFrame><p:xfrm><a:off x=\"0\" y=\"0\"/>\
             <a:ext cx=\"1270000\" cy=\"635000\"/></p:xfrm><a:graphic>\
             <a:graphicData uri=\"{P}/ole\">\
             <p:oleObj r:id=\"rIdObj\" progId=\"Excel.Sheet.12\"><p:embed/></p:oleObj>\
             </a:graphicData></a:graphic></p:graphicFrame></mc:Choice>\
             <mc:Fallback><p:pic><p:nvPicPr><p:cNvPr id=\"10\" name=\"Fallback\"/></p:nvPicPr>\
             <p:blipFill><a:blip r:embed=\"rIdFallback\"/></p:blipFill>\
             <p:spPr><a:xfrm><a:off x=\"0\" y=\"0\"/>\
             <a:ext cx=\"1270000\" cy=\"635000\"/></a:xfrm></p:spPr></p:pic></mc:Fallback>\
             </mc:AlternateContent>";
        let relationships = format!(
            "<Relationships xmlns=\"{REL}\">\
             <Relationship Id=\"rIdObj\" Type=\"{R}/oleObject\" \
             Target=\"../embeddings/oleObject1.bin\"/>\
             <Relationship Id=\"rIdFallback\" Type=\"{R}/image\" \
             Target=\"../media/fallback.png\"/></Relationships>"
        );
        let parts = deck(
            WIDESCREEN,
            shapes,
            &[
                (
                    "ppt/slides/_rels/slide1.xml.rels",
                    relationships.into_bytes(),
                ),
                ("ppt/embeddings/oleObject1.bin", b"x".to_vec()),
                ("ppt/media/fallback.png", png()),
            ],
        );
        let laid = laid_out(&parts, Faces::carried()).expect("it renders");
        let page = &laid.pages[0];
        assert_eq!(pictures_of(&page.items).len(), 1);
        assert_eq!(page.report.unshown.count(UnshownKind::Object), 0);
    }

    #[test]
    fn an_object_choice_with_a_non_drawing_held_preview_falls_back_to_its_picture() {
        for extent in ["0", "NaN"] {
            let shapes = format!(
                "<mc:AlternateContent xmlns:mc=\"http://schemas.openxmlformats.org/\
                 markup-compatibility/2006\"><mc:Choice Requires=\"a14\">\
                 <p:graphicFrame><p:xfrm><a:off x=\"0\" y=\"0\"/>\
                 <a:ext cx=\"1270000\" cy=\"635000\"/></p:xfrm><a:graphic>\
                 <a:graphicData uri=\"{P}/ole\">\
                 <p:oleObj r:id=\"rIdObj\" progId=\"Excel.Sheet.12\"><p:embed/>\
                 <p:pic><p:nvPicPr><p:cNvPr id=\"3\" name=\"Preview\"/></p:nvPicPr>\
                 <p:blipFill><a:blip r:embed=\"rIdPreview\"/></p:blipFill>\
                 <p:spPr><a:xfrm><a:off x=\"0\" y=\"0\"/>\
                 <a:ext cx=\"{extent}\" cy=\"{extent}\"/></a:xfrm></p:spPr></p:pic>\
                 </p:oleObj></a:graphicData></a:graphic></p:graphicFrame></mc:Choice>\
                 <mc:Fallback><p:pic><p:nvPicPr><p:cNvPr id=\"10\" name=\"Fallback\"/>\
                 </p:nvPicPr><p:blipFill><a:blip r:embed=\"rIdFallback\"/></p:blipFill>\
                 <p:spPr><a:xfrm><a:off x=\"0\" y=\"0\"/>\
                 <a:ext cx=\"1270000\" cy=\"635000\"/></a:xfrm></p:spPr></p:pic></mc:Fallback>\
                 </mc:AlternateContent>"
            );
            let relationships = format!(
                "<Relationships xmlns=\"{REL}\">\
                 <Relationship Id=\"rIdObj\" Type=\"{R}/oleObject\" \
                 Target=\"../embeddings/oleObject1.bin\"/>\
                 <Relationship Id=\"rIdPreview\" Type=\"{R}/image\" \
                 Target=\"../media/preview.png\"/>\
                 <Relationship Id=\"rIdFallback\" Type=\"{R}/image\" \
                 Target=\"../media/fallback.png\"/></Relationships>"
            );
            let parts = deck(
                WIDESCREEN,
                &shapes,
                &[
                    (
                        "ppt/slides/_rels/slide1.xml.rels",
                        relationships.into_bytes(),
                    ),
                    ("ppt/embeddings/oleObject1.bin", b"x".to_vec()),
                    ("ppt/media/preview.png", png()),
                    ("ppt/media/fallback.png", png()),
                ],
            );
            let laid = laid_out(&parts, Faces::carried()).expect("it renders");
            let page = &laid.pages[0];
            assert_eq!(pictures_of(&page.items).len(), 1, "{extent}");
            assert_eq!(
                page.report.unshown.count(UnshownKind::Object),
                0,
                "{extent}"
            );
            assert_eq!(
                page.report.unshown.count(UnshownKind::Picture),
                0,
                "{extent}"
            );
        }
    }

    #[test]
    fn a_picture_blip_fill_choice_draws_its_drawable_fallback() {
        let shapes = "<p:pic><p:nvPicPr><p:cNvPr id=\"2\" name=\"Picture\"/></p:nvPicPr>\
             <p:blipFill><mc:AlternateContent \
             xmlns:mc=\"http://schemas.openxmlformats.org/markup-compatibility/2006\">\
             <mc:Choice Requires=\"a14\"><a:blip r:embed=\"rIdBad\"/></mc:Choice>\
             <mc:Fallback><a:blip r:embed=\"rIdGood\"/></mc:Fallback></mc:AlternateContent>\
             </p:blipFill><p:spPr><a:xfrm><a:off x=\"0\" y=\"0\"/>\
             <a:ext cx=\"1270000\" cy=\"635000\"/></a:xfrm></p:spPr></p:pic>";
        let relationships = format!(
            "<Relationships xmlns=\"{REL}\">\
             <Relationship Id=\"rIdBad\" Type=\"{R}/image\" Target=\"../media/bad.png\"/>\
             <Relationship Id=\"rIdGood\" Type=\"{R}/image\" Target=\"../media/good.png\"/>\
             </Relationships>"
        );
        let parts = deck(
            WIDESCREEN,
            shapes,
            &[
                (
                    "ppt/slides/_rels/slide1.xml.rels",
                    relationships.into_bytes(),
                ),
                ("ppt/media/good.png", png()),
            ],
        );
        let laid = laid_out(&parts, Faces::carried()).expect("it renders");
        let page = &laid.pages[0];
        assert_eq!(pictures_of(&page.items).len(), 1);
        assert_eq!(page.report.unshown.count(UnshownKind::Picture), 0);
        assert!(laid.unshown.is_empty(), "{:?}", laid.unshown);
    }

    #[test]
    fn a_shape_properties_choice_draws_its_drawable_fallback() {
        let shapes = "<p:sp><p:nvSpPr><p:cNvPr id=\"2\" name=\"Shape\"/></p:nvSpPr>\
             <p:spPr><a:xfrm><a:off x=\"0\" y=\"0\"/>\
             <a:ext cx=\"1270000\" cy=\"635000\"/></a:xfrm>\
             <mc:AlternateContent \
             xmlns:mc=\"http://schemas.openxmlformats.org/markup-compatibility/2006\">\
             <mc:Choice Requires=\"a14\"><a:blipFill><a:blip r:embed=\"rIdBad\"/>\
             </a:blipFill></mc:Choice>\
             <mc:Fallback><a:solidFill><a:srgbClr val=\"FF0000\"/></a:solidFill></mc:Fallback>\
             </mc:AlternateContent></p:spPr></p:sp>";
        let relationships = format!(
            "<Relationships xmlns=\"{REL}\"><Relationship Id=\"rIdBad\" Type=\"{R}/image\" \
             Target=\"../media/bad.png\"/></Relationships>"
        );
        let parts = deck(
            WIDESCREEN,
            shapes,
            &[(
                "ppt/slides/_rels/slide1.xml.rels",
                relationships.into_bytes(),
            )],
        );
        let laid = laid_out(&parts, Faces::carried()).expect("it renders");
        let page = &laid.pages[0];
        assert!(
            matches!(fill_of(page), Fill::Solid(ink)
                if (ink.colour[0] - 1.0).abs() < f64::EPSILON
                    && ink.colour[1].abs() < f64::EPSILON
                    && ink.colour[2].abs() < f64::EPSILON),
            "{:?}",
            fill_of(page)
        );
        assert_eq!(page.report.unshown.count(UnshownKind::Picture), 0);
    }

    #[test]
    fn a_zero_extent_picture_or_still_draws_nothing_and_is_named_once() {
        let picture = "<p:pic><p:nvPicPr><p:cNvPr id=\"2\" name=\"Picture\"/></p:nvPicPr>\
             <p:blipFill><a:blip r:embed=\"rIdPicture\"/></p:blipFill>\
             <p:spPr><a:xfrm><a:off x=\"0\" y=\"0\"/>\
             <a:ext cx=\"0\" cy=\"0\"/></a:xfrm></p:spPr></p:pic>";
        let relationships = format!(
            "<Relationships xmlns=\"{REL}\">\
             <Relationship Id=\"rIdPicture\" Type=\"{R}/image\" \
             Target=\"../media/picture.png\"/></Relationships>"
        );
        let parts = deck(
            WIDESCREEN,
            picture,
            &[
                (
                    "ppt/slides/_rels/slide1.xml.rels",
                    relationships.into_bytes(),
                ),
                ("ppt/media/picture.png", png()),
            ],
        );
        let laid = laid_out(&parts, Faces::carried()).expect("it renders");
        let page = &laid.pages[0];
        assert_eq!(pictures_of(&page.items).len(), 0);
        assert_eq!(page.report.unshown.count(UnshownKind::Picture), 1);
        assert!(laid.unshown.is_empty(), "{:?}", laid.unshown);

        let model = "<p:pic><p:nvPicPr><p:cNvPr id=\"2\" name=\"Model\"/><p:cNvPicPr/>\
             <p:nvPr><am3d:model3d \
             xmlns:am3d=\"http://schemas.microsoft.com/office/drawing/2017/model3d\" \
             r:embed=\"rIdModel\"><am3d:raster><am3d:blip r:embed=\"rIdPoster\"/>\
             </am3d:raster></am3d:model3d></p:nvPr></p:nvPicPr>\
             <p:blipFill><a:blip r:embed=\"rIdPoster\"/></p:blipFill>\
             <p:spPr><a:xfrm><a:off x=\"0\" y=\"0\"/>\
             <a:ext cx=\"0\" cy=\"0\"/></a:xfrm></p:spPr></p:pic>";
        let relationships = format!(
            "<Relationships xmlns=\"{REL}\">\
             <Relationship Id=\"rIdModel\" Type=\"{R}/media\" \
             Target=\"../media/model.glb\"/>\
             <Relationship Id=\"rIdPoster\" Type=\"{R}/image\" \
             Target=\"../media/poster.png\"/></Relationships>"
        );
        let parts = deck(
            WIDESCREEN,
            model,
            &[
                (
                    "ppt/slides/_rels/slide1.xml.rels",
                    relationships.into_bytes(),
                ),
                ("ppt/media/model.glb", b"glTF".to_vec()),
                ("ppt/media/poster.png", png()),
            ],
        );
        let laid = laid_out(&parts, Faces::carried()).expect("it renders");
        let page = &laid.pages[0];
        assert_eq!(pictures_of(&page.items).len(), 0);
        assert_eq!(page.report.unshown.count(UnshownKind::Model), 1);
        assert_eq!(page.report.unshown.count(UnshownKind::Picture), 0);
        assert!(laid.unshown.is_empty(), "{:?}", laid.unshown);

        let ink = "<p:pic><p:nvPicPr><p:cNvPr id=\"2\" name=\"Ink\"/><p:cNvPicPr/>\
             <p:nvPr><aink:ink \
             xmlns:aink=\"http://schemas.microsoft.com/office/drawing/2016/ink\" \
             r:embed=\"rIdInk\"/></p:nvPr></p:nvPicPr>\
             <p:blipFill><a:blip r:embed=\"rIdStill\"/></p:blipFill>\
             <p:spPr><a:xfrm><a:off x=\"0\" y=\"0\"/>\
             <a:ext cx=\"0\" cy=\"0\"/></a:xfrm></p:spPr></p:pic>";
        let relationships = format!(
            "<Relationships xmlns=\"{REL}\">\
             <Relationship Id=\"rIdInk\" Type=\"{R}/ink\" Target=\"../ink/ink1.xml\"/>\
             <Relationship Id=\"rIdStill\" Type=\"{R}/image\" \
             Target=\"../media/still.png\"/></Relationships>"
        );
        let parts = deck(
            WIDESCREEN,
            ink,
            &[
                (
                    "ppt/slides/_rels/slide1.xml.rels",
                    relationships.into_bytes(),
                ),
                ("ppt/ink/ink1.xml", b"<ink/>".to_vec()),
                ("ppt/media/still.png", png()),
            ],
        );
        let laid = laid_out(&parts, Faces::carried()).expect("it renders");
        let page = &laid.pages[0];
        assert_eq!(pictures_of(&page.items).len(), 0);
        assert_eq!(page.report.unshown.count(UnshownKind::Ink), 1);
        assert_eq!(page.report.unshown.count(UnshownKind::Picture), 0);
        assert!(laid.unshown.is_empty(), "{:?}", laid.unshown);
    }
}
