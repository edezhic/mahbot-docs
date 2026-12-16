//! The docx arm of the page renderer.
//!
//! A Word document is laid out from the package's own parts: `word/document.xml` states the body's
//! blocks and the section's geometry, `word/styles.xml` and `word/numbering.xml` state what a
//! paragraph and a run inherit, the relationships list names the header, the footer, the footnotes
//! and the pictures the body draws, and `word/theme/theme1.xml` states the faces a theme reference
//! resolves to. Nothing outside the package is consulted: every run is measured and drawn with the
//! faces the set the arm was handed holds, which is the caller's set plus the faces the document
//! embeds, so a run's placement, its line's breaking and the gap between two runs are measured on
//! the glyphs that are drawn.
//!
//! Every name this arm asks for is the one the tree ([`super::xml`]) stores, which [`crate::names`]
//! resolves. The strict spelling is the same vocabulary under other URIs, and the names strict spells
//! differently — an indent's `w:start` and `w:end`, a `w:jc` of `start` and `end` — are read beside
//! their transitional forms ([`crate::names::EDGE_START`]).
//!
//! # What it lays out
//!
//! The page geometry of the last body-level `w:sectPr` (a paragraph's own `w:sectPr` ends a section
//! and starts a page), the body's paragraphs and tables in order, each paragraph's own properties
//! and its style chain's, the numbering a list level states, the tables' grids, margins and borders,
//! the header and the footer each page draws — the body's, or the first page's or even pages' the
//! section states — with their `PAGE` and `NUMPAGES` fields filled in, the footnotes at the bottom of
//! the page their reference starts on, and pictures at their stated size, inline or anchored where
//! the document places them, the content of an inline content control, a text box's own blocks drawn
//! in the box its shape states, an equation's own construct — its fractions, scripts, radicals,
//! limits, matrices and delimiters, laid out as its markup states them — and the branch an
//! `mc:AlternateContent` selects — one branch, never both, so the text a producer wrote twice is
//! drawn once. A page whose kind the document states draws
//! the part the section references for that kind rather than the body's, so a stated first page with
//! no first-page header draws none. A frame it cannot draw is named on its page, and a part
//! of the package no page draws in the document's report; [`crate::render`] states which loss belongs
//! to which level.
//!
//! # Where it deliberately differs
//!
//! * A footnote's mark — the superscript number at its reference and the number before the note's
//!   own text — is drawn in a smaller size and raised by [`SUPERSCRIPT_RISE`] of the run's size. It
//!   belongs to its line while that rise is inside the band [`lines_of`](super::lines_of) groups by,
//!   which it is for a run up to about thirteen points — every size a created document states. A
//!   larger run's mark is grouped as its own line, by the same rule the record's extractor applies.
//! * A section stating more than one column is drawn as one column, and the answer's notes say how
//!   many it stated: the flow does not balance text across columns.
//! * A document stating more than one section is drawn on the last one — the section the body ends
//!   with — and the notes say how many sections it stated.
//! * A run is drawn in the face the document embeds for it, else the face it names for the run's
//!   slot — or its metric-compatible counterpart — else a face of that family's class that can draw
//!   it, else a face the set holds that can. `src/font/set.rs` states the order, what each step
//!   leaves undrawn, and which of them the notes name. Where that moves a line break compared with
//!   the outside suite, the comparison names the divergence rather than this arm borrowing another
//!   face's metrics.
//! * A word that does not fit on the line it stands on is broken at the last opportunity the break
//!   rule finds that fits ([`crate::font::break`]) — so a sentence with no spaces in it is laid out
//!   rather than left running off the page. A word of a
//!   script whose boundaries need a dictionary this engine has not is drawn as it stands and the
//!   page says so once.
//! * A paragraph the document states right-to-left, or one whose first strong character is, is
//!   drawn right to left: its runs are placed from the column's right edge and each run's own
//!   characters are ordered by the face that shaped them. A paragraph it states left-to-right with
//!   `w:bidi w:val="0"` is drawn left to right however its characters read, because that is what the
//!   document states.
//! * A footnote's text is drawn in the space below the body's last line and never reflows the body:
//!   a page whose notes would not fit under it still draws them, overlapping the body, rather than
//!   being laid out again. A created document's one note is far shorter than the space it has.
//! * A text box's blocks are drawn from the top of the box its shape states and are not clipped to
//!   the height it states: a box whose text is taller than its frame draws past it rather than
//!   dropping the text, and a run that ends up past the page's edge is named by the finishing pass
//!   every family shares.
//! * A table row that does not fit moves to the next page whole; it is not split between its lines.
//!   A created table's rows are one line high and the report's fit, so the split is unreached.
//! * A `PAGEREF` and a `TOC` field are drawn from the cached result the document carries, not
//!   worked out again: the writer filled them from its own layout pass rather than this arm's, and a
//!   document that states no result shows nothing where the field stands.
//! * Justified text is drawn left-aligned and the notes say so: a justified line's spaces are inside
//!   the runs the document states, and stretching them would be a second layout of text the document
//!   already laid out.
//! * A run stating a size taller than its page is drawn at the page's height, and the notes say so;
//!   the tabs past the tabs a paragraph may hold are not drawn, and the page names them.
//!
//! The bounds it enforces are the vocabulary's: the pages one call may produce, the largest page a
//! document may state, the things one page may hold ([`Page::push`]), and the tabs one paragraph may
//! state.

use std::collections::{BTreeMap, HashMap};

use crate::font::order::{self, Direction};
use crate::font::set::{Embedded, Faces, Metrics, Named, Run};
use crate::font::unicode::Slot;
use crate::operation::Failure;
use crate::unshown::UnshownKind;
use crate::vocabulary::vocabulary;
use crate::writing::docx::layout::read::{self, attribute_any, on, twips};
use crate::writing::docx::layout::text::{Font, tab_stop};

use super::frame::{Holds, Media, Stated};
use super::package::Package;
use super::page::{self, ROTATION_UNITS};
use super::shape::{
    Arrow, ArrowSize, ArrowType, Effect, Fill, Gradient, GradientKind, Ink, Issue, LineCap,
    LineJoin, Orientation, Placement as GroupPlacement, ShapePaint, Stroke, Transform,
    apply_placement, fill_child, geometry, paint, truthy, unique_issues,
};
use super::theme::{self, Theme};
use super::xml::Node;
use super::{Item, Laid, Page, Rule, Text, parsed};

/// Lay a docx document out as its pages.
///
/// The formula input is unused: a Word document holds no formula. The arm takes it because the
/// dispatcher hands every Office arm the same three arguments — the package, the faces and the
/// workbook's formula input — so a family's arm has one signature.
///
/// # Errors
///
/// The package holds no readable `word/document.xml`. That is the caller's to fix and is refused with
/// the vocabulary's own sentence; a page past the size bound is refused by the finishing pass every
/// family shares.
pub(crate) fn render(
    parts: &[(String, Vec<u8>)],
    faces: &Faces,
    _formula: &crate::FormulaInput,
) -> Result<Laid, Failure> {
    let package = Package::new(parts);
    // The body part read as its tree. One that reaches a bound is named as that bound — malformed
    // XML names the part and the fault, too many elements names the element bound — rather than as
    // a file that could not be read; only a package holding no such part is unreadable. A body that
    // nests past the depth bound is read down to it, and the block that names a part a render could
    // not read whole states the bound.
    let Some(document) = package.tree("word/document.xml") else {
        return Err(match package.refused() {
            Some((part, bound)) => bound.failure(&part),
            None => super::refusal("render_unreadable"),
        });
    };
    // A body part that reads but states no body holds no block to draw: the document is empty, not
    // unreadable, so it answers the sentence a document with no page answers — unless the part was
    // cut before its own element, which the reading of the same bytes names with the part too.
    let Some(body) = document.child("w:body") else {
        return match package.refused_for("word/document.xml") {
            Some(bound @ super::PartBound::CutShort) => Err(bound.failure("word/document.xml")),
            _ => Ok(Laid::default()),
        };
    };
    let settings = read_settings(&package);
    let styles = Styles::read(&package, &settings.scheme_map);
    // The faces the document embeds outrank everything the caller's set holds. The pages' glyphs and
    // face ids are recorded against this set, so it is the one the drawing half is handed.
    let faces = &faces.with_document(embedded(&package));
    let ideographs = settings.ideographs;
    // The media parts an object's preview names, from the package's own statement before any page is
    // laid out: an object is one loss where the census counts the object's own part, so its preview
    // is not also a drawing, whether or not a page draws the part that holds it. An object states
    // that the `v:imagedata` or `a:blip` inside it is its preview, in any of the three elements this
    // arm classifies frames by (`w:drawing`, `w:pict` and `w:object` alike).
    let previews = super::package::object_previews(&package, ROOT, &OBJECTS);
    let last = last_section(body);
    let section = Section::of(last);
    let body_rels = package.targets("word/document.xml");
    let context = Context {
        rels: &body_rels,
        package: &package,
        faces,
        note: None,
    };
    let blocks = read_blocks(
        body,
        &styles,
        &mut Counters::new(),
        &mut Fields::default(),
        None,
        &context,
    );
    let (header, header_first, header_even) = section_parts(&body_rels, last, "w:headerReference");
    let (footer, footer_first, footer_even) = section_parts(&body_rels, last, "w:footerReference");
    let furniture = Furniture {
        body: (
            read_part(&package, &styles, faces, header),
            read_part(&package, &styles, faces, footer),
        ),
        first: (
            read_part(&package, &styles, faces, header_first),
            read_part(&package, &styles, faces, footer_first),
        ),
        even: (
            read_part(&package, &styles, faces, header_even),
            read_part(&package, &styles, faces, footer_even),
        ),
        title_pg: title_pg(last),
        even_and_odd: settings.even_and_odd,
    };
    let footnotes = read_footnotes(&package, &styles, faces);

    let mut layout = Layout::new(&styles, &package, section, faces, ideographs);
    layout.open();
    layout.blocks(&blocks, section.column());
    layout.close();
    layout.settle();
    layout.furnish(&furniture, &footnotes);

    let mut unshown = Vec::new();
    let mut notes = Vec::new();
    if layout.truncated {
        unshown.push(super::finish::truncated_mark());
    }
    // A page size the section states and this arm cannot draw is stated in a note, not silently
    // replaced by the default page.
    if page_size_ignored(last) {
        let ignored = vocabulary().marks.get("render_page_size_ignored");
        notes.push(ignored.to_string());
    }
    // A document may state more than one section, each with its own geometry, columns and header.
    // The pages are drawn on the last one — the section the body ends with — so a document stating
    // another page size or another column count says so in a note rather than being drawn as if it
    // did not.
    let stated: Vec<Section> = sections(body)
        .into_iter()
        .map(|section| Section::of(Some(section)))
        .collect();
    if stated.len() > 1 {
        notes.push(
            vocabulary()
                .marks
                .format("render_sections", &[("count", &stated.len().to_string())]),
        );
    }
    for other in &stated {
        if other.columns > 1 {
            notes.push(
                vocabulary()
                    .marks
                    .format("render_columns", &[("count", &other.columns.to_string())]),
            );
        }
    }
    notes.extend(layout.justified_note());
    // An auxiliary part — a header, a style table, a footnote list — refused for reaching one of its
    // bounds is named rather than passed off as absent, each one the reading half names too.
    unshown.extend(package.refused_lines());
    // The media, diagram and embedded-object parts the package holds and no page draws are counted
    // from the parts themselves, as a reading counts them, rather than from where the body references
    // them: one part is one loss however many drawings name it, and an object's preview is skipped
    // where the census counts the object's own part.
    for line in super::package::unopened(&package, ROOT, &previews).drawn() {
        unshown.push(line);
    }
    Ok(Laid {
        faces: Some(faces.clone()),
        pages: layout.pages,
        unshown,
        notes,
    })
}

// ── the faces the document states ─────────────────────────────────────────────────────────────

/// The faces a Word package embeds: `word/fontTable.xml` names each family and, beside it, the
/// relationship of each member the package carries under `word/fonts/`.
///
/// A member's bytes are the package's, obfuscated with the key the font entry states: the first
/// thirty-two bytes are XORed with that key, and the rest stand as they are. The deobfuscated bytes
/// are tried first and the bytes as the package holds them second, because a package that states a
/// key it did not use must still draw; a member that is neither is held as an unreadable face, which
/// the answer names.
fn embedded(package: &Package<'_>) -> Vec<Embedded> {
    const MEMBERS: [(&str, bool, bool); 4] = [
        ("w:embedRegular", false, false),
        ("w:embedBold", true, false),
        ("w:embedItalic", false, true),
        ("w:embedBoldItalic", true, true),
    ];
    let Some(table) = package.tree("word/fontTable.xml") else {
        return Vec::new();
    };
    let relationships = package.targets("word/fontTable.xml");
    let mut faces = Vec::new();
    for font in table.children_named("w:font") {
        let Some(family) = font.attribute("w:name").filter(|name| !name.is_empty()) else {
            continue;
        };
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
            let key = member.attribute("w:fontKey").and_then(super::package::guid);
            let bytes =
                super::package::face_bytes(bytes, key, crate::font::FaceFile::deobfuscate, false);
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

/// What a Word document's `word/settings.xml` states for the renderer.
struct Settings {
    /// Whether the document breaks between Chinese and Japanese characters: its compatibility mode
    /// is at or past Word 2010's, the default when it states none.
    ideographs: bool,
    /// Whether it draws its even pages differently.
    even_and_odd: bool,
    /// The scheme slots its own `w:clrSchemeMapping` applies.
    scheme_map: BTreeMap<String, String>,
}

/// Read the settings part once for every setting the renderer reads from it.
fn read_settings(package: &Package<'_>) -> Settings {
    let Some(settings) = package.tree("word/settings.xml") else {
        return Settings {
            ideographs: true,
            even_and_odd: false,
            scheme_map: paint::default_map(),
        };
    };
    let ideographs = settings
        .child("w:compat")
        .into_iter()
        .flat_map(|compat| compat.children_named("w:compatSetting"))
        .find(|setting| setting.attribute("w:name") == Some("compatibilityMode"))
        .and_then(|setting| setting.attribute("w:val"))
        .and_then(|value| value.trim().parse::<u32>().ok())
        .is_none_or(|mode| mode >= 14);
    let even_and_odd = settings
        .child("w:evenAndOddHeaders")
        .is_some_and(|even| on(even.attribute("w:val")).unwrap_or(true));
    Settings {
        ideographs,
        even_and_odd,
        scheme_map: word_scheme_map(&settings),
    }
}

/// What a Word package states an embedded object by: the elements the arm reads a frame from —
/// `w:drawing`, the older `w:pict` and `w:object` — the `o:OLEObject` inside one that names the
/// object's own part, and the elements that name its preview. The census reads the same elements the
/// arm classifies its frames by, so a preview written in any of them is the object's.
const OBJECTS: super::package::Objects<'_> = super::package::Objects {
    owners: &[("w", "drawing"), ("w", "pict"), ("w", "object")],
    object: ("o", "OLEObject", "r:id"),
    preview: &[("v", "imagedata", "r:id"), ("a", "blip", "r:embed")],
};

/// The parts a section's header or footer references name, by the page they belong to: the one a
/// page of the body draws, the first page's, and an even page's. A type the section references none
/// for answers `None`, and the page that kind names draws no part rather than the body's.
fn section_parts(
    rels: &BTreeMap<String, String>,
    section: Option<&Node>,
    name: &str,
) -> (Option<String>, Option<String>, Option<String>) {
    let mut parts: (Option<String>, Option<String>, Option<String>) = (None, None, None);
    let references = section
        .map(|section| section.children_named(name))
        .into_iter()
        .flatten();
    for reference in references {
        let slot = match reference.attribute("w:type") {
            Some("first") => &mut parts.1,
            Some("even") => &mut parts.2,
            _ => &mut parts.0,
        };
        if slot.is_none() {
            *slot = reference
                .attribute("r:id")
                .and_then(|id| rels.get(id))
                .cloned();
        }
    }
    parts
}

/// Whether the section states a page size this arm cannot draw: one whose stated length is no finite
/// number of points, so the default page stands in its place.
fn page_size_ignored(section: Option<&Node>) -> bool {
    let Some(size) = section.and_then(|section| section.child("w:pgSz")) else {
        return false;
    };
    ["w:w", "w:h"].iter().any(|name| {
        size.attribute(name)
            .is_some_and(|value| twips(Some(value)).is_none())
    })
}

/// The header and footer parts a section states, by the page that draws them, and whether it states
/// a different first page or draws its even pages differently.
struct Furniture {
    /// What a page of the body draws.
    body: (Vec<Block>, Vec<Block>),
    /// What the section's first page draws, when it states a different one.
    first: (Vec<Block>, Vec<Block>),
    /// What its even pages draw, when the document states those.
    even: (Vec<Block>, Vec<Block>),
    /// Whether the section states a first page of its own.
    title_pg: bool,
    /// Whether the document draws its even pages differently.
    even_and_odd: bool,
}

impl Furniture {
    /// The header and footer page `number` draws: the section's first page's when it states a
    /// different one, an even page's when the document states those, and the body's otherwise.
    ///
    /// A section that states a kind of page draws that kind's own parts even when it references
    /// none for it: a first page stated through `w:titlePg` with no first-page header draws no
    /// header there rather than the body's, because the document states which pages differ, not
    /// that a differing page repeats the body's.
    fn of(&self, number: usize) -> (&[Block], &[Block]) {
        if number == 1 && self.title_pg {
            (&self.first.0, &self.first.1)
        } else if self.even_and_odd && number.is_multiple_of(2) {
            (&self.even.0, &self.even.1)
        } else {
            (&self.body.0, &self.body.1)
        }
    }
}

/// Whether the section states a different first page: `w:titlePg`, unless it states `w:val="false"`.
fn title_pg(section: Option<&Node>) -> bool {
    section
        .and_then(|section| section.child("w:titlePg"))
        .is_some_and(|title| on(title.attribute("w:val")).unwrap_or(true))
}

/// The blocks of one part — a header or a footer — or none when the package does not hold it.
fn read_part(
    package: &Package<'_>,
    styles: &Styles,
    faces: &Faces,
    name: Option<String>,
) -> Vec<Block> {
    let Some(name) = name else {
        return Vec::new();
    };
    let Some(root) = package.tree(&name) else {
        return Vec::new();
    };
    let rels = package.targets(&name);
    let context = Context {
        rels: &rels,
        package,
        faces,
        note: None,
    };
    read_blocks(
        &root,
        styles,
        &mut Counters::new(),
        &mut Fields::default(),
        None,
        &context,
    )
}

/// The footnotes a package states, by the number a reference names them with, in id order. The two
/// separator notes a document carries are not notes.
fn read_footnotes(
    package: &Package<'_>,
    styles: &Styles,
    faces: &Faces,
) -> Vec<(usize, Vec<Block>)> {
    let Some(root) = package.tree("word/footnotes.xml") else {
        return Vec::new();
    };
    let rels = package.targets("word/footnotes.xml");
    let mut notes = Vec::new();
    for note in root.children_named("w:footnote") {
        if note.attribute("w:type").is_some() {
            continue;
        }
        let Some(id) = note
            .attribute("w:id")
            .and_then(|id| id.parse::<usize>().ok())
        else {
            continue;
        };
        let context = Context {
            rels: &rels,
            package,
            faces,
            note: Some(id),
        };
        let blocks = read_blocks(
            note,
            styles,
            &mut Counters::new(),
            &mut Fields::default(),
            Some("FootnoteText"),
            &context,
        );
        notes.push((id, blocks));
    }
    notes
}

/// The section a body ends with: the last `w:sectPr` that stands in the body itself rather than in a
/// paragraph's own properties, which is the section the document's pages are drawn on.
fn last_section(body: &Node) -> Option<&Node> {
    body.children_named("w:sectPr").last()
}

/// Every section a body states: each paragraph's own `w:sectPr`, which ends a section, then the
/// body-level one that ends the document. Only the last is drawn on, so the notes name the others.
fn sections(body: &Node) -> Vec<&Node> {
    let mut found: Vec<&Node> = body
        .children_named("w:p")
        .filter_map(|paragraph| paragraph.child("w:pPr")?.child("w:sectPr"))
        .collect();
    found.extend(body.children_named("w:sectPr"));
    found
}

/// The relationships one part's drawings and references are resolved through, and the package they
/// name parts in.
struct Context<'a> {
    rels: &'a BTreeMap<String, String>,
    /// The package, so a drawing can ask whether it holds the part the drawing names.
    package: &'a Package<'a>,
    /// The faces the document draws with, so an equation is laid out against the glyphs it is drawn
    /// with while its paragraph is read.
    faces: &'a Faces,
    /// The note being read, when the part is a footnote: its own number is the mark its text opens
    /// with.
    note: Option<usize>,
}

/// One axis of an anchor as a position, in points: its offset from what it is measured from, or its
/// alignment within that area. `None` when it states neither, or names a reference the caller
/// cannot measure from.
fn placement(
    placement: Option<&Placement>,
    origin: impl Fn(&str) -> Option<f64>,
    extent: impl Fn(&str) -> Option<f64>,
    size: f64,
) -> Option<f64> {
    let placement = placement?;
    let start = origin(&placement.relative)?;
    if let Some(offset) = placement.offset_pt {
        return Some(start + offset);
    }
    let area = extent(&placement.relative)?;
    match placement.align.as_deref()? {
        "left" | "top" => Some(start),
        "center" => Some(start + (area - size) / 2.0),
        "right" | "bottom" => Some(start + area - size),
        _ => None,
    }
}

/// The share of the column one unit of a table's stated percentage is: `w:w` counts fiftieths of a
/// percent, so the whole column is `5000` of them.
const SHARE_OF_COLUMN: f64 = 0.0002;

/// Where a Word package keeps its media, diagrams, charts and embedded parts.
const ROOT: &str = "word";

/// The namespace URI Word binds `wps` to.
const WPS_URI: &str = "http://schemas.microsoft.com/office/word/2010/wordprocessingShape";
/// The namespace URI Word binds `wpg` to.
const WPG_URI: &str = "http://schemas.microsoft.com/office/word/2010/wordprocessingGroup";
/// The VML vector elements: the older shapes besides `v:shape` and `v:group`.
const VML_VECTORS: &[&str] = &[
    "v:rect",
    "v:roundrect",
    "v:oval",
    "v:line",
    "v:polyline",
    "v:curve",
    "v:arc",
    "v:group",
];

// ── the page ────────────────────────────────────────────────────────────────────────────────────

/// One Word section's page: its own size, its margins, where its header and footer stand, and how
/// many columns it states. A document's last body-level section is the page its pages are drawn on;
/// a section stating another geometry is named in the report rather than drawn on its own.
#[derive(Clone, Copy)]
struct Section {
    page: read::Page,
    columns: usize,
}

impl Section {
    /// The page a section states, or the vocabulary's own canvas when the document states none.
    ///
    /// The attributes are read by the writer's own `page_of`, which both halves share; a length
    /// that is not a finite number is not stated at all and the default stands.
    fn of(stated: Option<&Node>) -> Self {
        let canvas = page::Canvas::default();
        let default = read::Page {
            width: canvas.size.width,
            height: canvas.size.height,
            top: canvas.top,
            right: canvas.right,
            bottom: canvas.bottom,
            left: canvas.left,
            header: canvas.header,
            footer: canvas.footer,
        };
        let (page, columns) = read::page_of(stated, default);
        Self { page, columns }
    }

    /// The width of the text column the margins leave.
    fn column(&self) -> f64 {
        (self.page.width - self.page.left - self.page.right).max(0.0)
    }

    /// The lowest a body line may reach before the flow moves to the next page.
    fn body_bottom(&self) -> f64 {
        self.page.height - self.page.bottom
    }
}

// ── styles ─────────────────────────────────────────────────────────────────────────────────────

/// A run's own properties, before they are resolved against the styles.
#[derive(Default, Clone)]
struct RunStyle {
    /// The faces the run states, by slot, with each theme reference resolved through the theme.
    named: Named,
    size: Option<f64>,
    bold: Option<bool>,
    italic: Option<bool>,
    colour: Option<page::Colour>,
    /// What it states about kerning: `w:kern` names the smallest size it kerns at rather than a
    /// switch, so the attribute's own value decides whether a run is kerned.
    kerning: Option<Kern>,
    /// Whether it states its ligatures on: `w:ligatures`, which states `none` to turn them off.
    ligatures: Option<bool>,
}

/// A paragraph style's own properties, before they are resolved against the styles it is based on.
#[derive(Default, Clone)]
struct ParagraphStyle {
    based_on: Option<String>,
    indent_left: Option<f64>,
    indent_right: Option<f64>,
    first_line: Option<f64>,
    hanging: Option<f64>,
    space_before: Option<f64>,
    space_after: Option<f64>,
    line_spacing: Option<LineSpacing>,
    page_break_before: Option<bool>,
    tabs: Vec<TabStop>,
    run: RunStyle,
}

/// The room a table's cells take around their text, each side `None` where nothing states it.
#[derive(Clone, Copy, Default)]
struct CellMargins {
    left: Option<f64>,
    right: Option<f64>,
    top: Option<f64>,
    bottom: Option<f64>,
}

/// The style table and the numbering definitions a package states.
#[derive(Default)]
struct Styles {
    paragraphs: HashMap<String, ParagraphStyle>,
    runs: HashMap<String, RunStyle>,
    default_paragraph: ParagraphStyle,
    default_run: RunStyle,
    /// The id of the paragraph style a paragraph that names none is drawn in.
    default_style: Option<String>,
    /// The room the default table style's cells take around their text.
    table_margins: CellMargins,
    numbering: Numbering,
    /// The theme the document's runs resolve their face references through.
    theme: Theme,
    /// The theme's fill, line and effect styles, plus its colour scheme, for shape paint.
    formats: paint::ThemeScheme,
    /// The scheme slots a document's own `w:clrSchemeMapping` resolves logical colours to.
    scheme_map: BTreeMap<String, String>,
}

impl Styles {
    /// Read the style table and the numbering definitions a package states.
    fn read(package: &Package<'_>, scheme_map: &BTreeMap<String, String>) -> Self {
        let (theme, formats) = match package.tree(THEME_PART) {
            Some(root) => (Theme::from_root(&root), paint::ThemeScheme::read(&root)),
            None => (Theme::default(), paint::ThemeScheme::default()),
        };
        let mut table = Self {
            theme,
            formats,
            scheme_map: scheme_map.clone(),
            ..Self::default()
        };
        if let Some(root) = package.tree("word/styles.xml") {
            if let Some(defaults) = root.child("w:docDefaults") {
                if let Some(run) = defaults
                    .child("w:rPrDefault")
                    .and_then(|node| node.child("w:rPr"))
                {
                    table.default_run = read_run_style(run, &table.theme);
                }
                if let Some(paragraph) = defaults
                    .child("w:pPrDefault")
                    .and_then(|node| node.child("w:pPr"))
                {
                    table.default_paragraph = read_paragraph_style(paragraph);
                }
            }
            for style in root.children_named("w:style") {
                let Some(id) = style.attribute("w:styleId") else {
                    continue;
                };
                match style.attribute("w:type") {
                    Some("paragraph") => {
                        if matches!(style.attribute("w:default"), Some("1" | "true")) {
                            table.default_style = Some(id.to_string());
                        }
                        let mut read = style.child("w:pPr").map_or_default(read_paragraph_style);
                        read.based_on = style
                            .child("w:basedOn")
                            .and_then(|base| base.attribute("w:val"))
                            .map(str::to_string);
                        read.run = style
                            .child("w:rPr")
                            .map_or_default(|run| read_run_style(run, &table.theme));
                        table.paragraphs.insert(id.to_string(), read);
                    }
                    Some("character") => {
                        let read = style
                            .child("w:rPr")
                            .map_or_default(|run| read_run_style(run, &table.theme));
                        table.runs.insert(id.to_string(), read);
                    }
                    Some("table") if matches!(style.attribute("w:default"), Some("1" | "true")) => {
                        table.table_margins = cell_margins(
                            style
                                .child("w:tblPr")
                                .and_then(|properties| properties.child("w:tblCellMar")),
                        );
                    }
                    _ => {}
                }
            }
        }
        table.numbering = Numbering::read(package);
        table
    }

    /// A paragraph style's chain, from the one it is based on to its own. A style that is based on
    /// itself, or on one of its own descendants, ends the chain where it repeats rather than
    /// running on.
    fn chain(&self, style: Option<&str>) -> Vec<&ParagraphStyle> {
        let mut chain: Vec<&ParagraphStyle> = Vec::new();
        let mut visited: Vec<&str> = Vec::new();
        let mut current = style;
        while let Some(id) = current {
            let Some(read) = self.paragraphs.get(id) else {
                break;
            };
            if visited.contains(&id) {
                break;
            }
            visited.push(id);
            chain.push(read);
            current = read.based_on.as_deref();
        }
        chain.reverse();
        chain
    }

    /// A paragraph's resolved format: the document's defaults, its style chain's properties, and its
    /// own, in that order; a numbered paragraph then takes the level's own indent.
    fn format(
        &self,
        chain: &[&ParagraphStyle],
        properties: Option<&Node>,
        level: Option<&Level>,
    ) -> ParagraphFormat {
        let mut format = ParagraphFormat::default();
        let mut apply = |read: &ParagraphStyle| {
            if let Some(value) = read.indent_left {
                format.indent_left = value;
            }
            if let Some(value) = read.indent_right {
                format.indent_right = value;
            }
            if let Some(value) = read.first_line {
                format.first_line = value;
            }
            if let Some(value) = read.hanging {
                format.first_line = -value;
            }
            if read.space_before.is_some() {
                format.space_before = read.space_before;
            }
            if read.space_after.is_some() {
                format.space_after = read.space_after;
            }
            if read.line_spacing.is_some() {
                format.line_spacing = read.line_spacing;
            }
            if read.page_break_before.is_some() {
                format.page_break_before = read.page_break_before.unwrap_or(false);
            }
            if !read.tabs.is_empty() {
                format.tabs.clone_from(&read.tabs);
            }
        };
        apply(&self.default_paragraph);
        for read in chain {
            apply(read);
        }
        if let Some(properties) = properties {
            apply(&read_paragraph_style(properties));
            format.alignment = alignment(properties);
            format.bidi = properties
                .child("w:bidi")
                .map(|bidi| on(bidi.attribute("w:val")).unwrap_or(true));
        }
        if let Some(level) = level {
            format.indent_left = level.indent_left;
            if format.first_line == 0.0 {
                format.first_line = -level.hanging;
            }
        }
        format
    }

    /// The look a paragraph's text is drawn in before its runs' own properties: the document's
    /// defaults and the paragraph style chain's run properties.
    fn paragraph_look(&self, chain: &[&ParagraphStyle]) -> Look {
        let mut look = Look::default();
        apply_run(&mut look, &self.default_run);
        for read in chain {
            apply_run(&mut look, &read.run);
        }
        look
    }

    /// A run's look: the paragraph's own, the character style it names, and its own properties.
    fn run_look(&self, base: &Look, properties: Option<&Node>) -> Look {
        let mut look = base.clone();
        if let Some(properties) = properties {
            if let Some(style) = properties
                .child("w:rStyle")
                .and_then(|style| style.attribute("w:val"))
                && let Some(read) = self.runs.get(style)
            {
                apply_run(&mut look, read);
            }
            apply_run(&mut look, &read_run_style(properties, &self.theme));
        }
        look
    }
}

/// What a run states about kerning: `w:kern` names the smallest size it kerns at, in half-points,
/// rather than a switch, so a run below that size is drawn unkerned however the attribute is set.
#[derive(Clone, Copy)]
enum Kern {
    /// `w:kern w:val="0"`: the run is not kerned at all, whatever the style it inherits states.
    Off,
    /// The smallest size it kerns at, in points.
    Above(f64),
}

impl Kern {
    /// The smallest size a run is kerned at, or `None` when it is never kerned.
    fn smallest(self) -> Option<f64> {
        match self {
            Self::Off => None,
            Self::Above(size) => Some(size),
        }
    }
}

/// The style and fill colour a run is drawn in: its size, weight and slant, the faces it names by
/// slot, its kerning and ligatures, and its colour.
#[derive(Clone)]
struct Look {
    font: Font,
    /// The faces the document states for this run, by slot: the theme's own names where it states a
    /// theme reference. A slot it states none for takes the run's Latin name, and a run that states
    /// none at all is asked for the stated default.
    named: Named,
    /// The smallest size this look kerns at, in points, or `None` when the document states no
    /// kerning for it: `w:kern` states a minimum rather than a switch, so a run below it is drawn
    /// unkerned however the attribute is set.
    kerning: Option<f64>,
    /// Whether it states its ligatures on.
    ligatures: bool,
    /// Its fill colour, each channel in `0.0..=1.0`.
    colour: page::Colour,
    /// How far above the line's baseline it stands, in points: a footnote's mark is raised.
    rise_pt: f64,
}

impl Default for Look {
    fn default() -> Self {
        Self {
            font: Font::default(),
            named: Named::default(),
            kerning: None,
            ligatures: false,
            colour: [0.0, 0.0, 0.0],
            rise_pt: 0.0,
        }
    }
}

impl Look {
    /// What a run of `text` in this look asks the set for, in a paragraph running `direction`.
    fn run<'a>(&'a self, text: &'a str, direction: Direction) -> Run<'a> {
        Run {
            text,
            named: &self.named,
            bold: self.font.bold,
            italic: self.font.italic,
            direction,
            kerning: self.kerns(self.font.size()),
            ligatures: self.ligatures,
        }
    }

    /// Whether a run drawn at `size` is kerned: the document states the smallest size it kerns at,
    /// and a run below that size is drawn unkerned.
    fn kerns(&self, size: f64) -> bool {
        self.kerning.is_some_and(|smallest| size >= smallest)
    }

    /// The width `text` is drawn at in this look, in points.
    fn measure(&self, page: &Page, faces: &Faces, text: &str, direction: Direction) -> f64 {
        page.measure(faces, &self.run(text, direction), self.font.size())
    }

    /// The advance of each prefix of `text` in this look, in points.
    fn measure_prefixes(
        &self,
        page: &Page,
        faces: &Faces,
        text: &str,
        direction: Direction,
    ) -> Vec<f64> {
        page.measure_prefixes(faces, &self.run(text, direction), self.font.size())
    }
}

/// Apply one run style's properties over a look.
fn apply_run(look: &mut Look, read: &RunStyle) {
    if read.named.latin.is_some() {
        look.named.latin.clone_from(&read.named.latin);
    }
    if read.named.east_asian.is_some() {
        look.named.east_asian.clone_from(&read.named.east_asian);
    }
    if read.named.complex.is_some() {
        look.named.complex.clone_from(&read.named.complex);
    }
    if let Some(kerning) = read.kerning {
        look.kerning = kerning.smallest();
    }
    if let Some(ligatures) = read.ligatures {
        look.ligatures = ligatures;
    }
    if let Some(size) = read.size {
        look.font.size = Some(size);
    }
    if let Some(bold) = read.bold {
        look.font.bold = bold;
    }
    if let Some(italic) = read.italic {
        look.font.italic = italic;
    }
    if let Some(colour) = read.colour {
        look.colour = colour;
    }
}

/// A run style's properties, from its `w:rPr`, with each face reference resolved through `theme`.
fn read_run_style(properties: &Node, theme: &Theme) -> RunStyle {
    let fonts = properties.child("w:rFonts");
    RunStyle {
        named: Named {
            latin: face(fonts, "w:ascii", "w:asciiTheme", theme)
                .or_else(|| face(fonts, "w:hAnsi", "w:hAnsiTheme", theme)),
            east_asian: face(fonts, "w:eastAsia", "w:eastAsiaTheme", theme),
            complex: face(fonts, "w:cs", "w:cstheme", theme),
            ..Named::default()
        },
        kerning: properties
            .child("w:kern")
            .and_then(|kern| kern.attribute("w:val"))
            .and_then(parsed)
            .map(|half_points| {
                if half_points == 0.0 {
                    Kern::Off
                } else {
                    // The attribute states half-points, so the size it names is half its value.
                    Kern::Above(half_points / 2.0)
                }
            }),
        ligatures: properties.child("w:ligatures").map(|ligatures| {
            !matches!(
                ligatures.attribute("w:val"),
                Some("none" | "0" | "false" | "off")
            )
        }),
        // A stated size is held to the largest page the vocabulary allows, as a stated row height
        // and column width are, so no size reaches the content stream that a page cannot hold.
        size: properties
            .child("w:sz")
            .and_then(|size| size.attribute("w:val"))
            .and_then(parsed)
            .map(|half_points| (half_points / 2.0).clamp(0.0, vocabulary().render.page_pt_max)),
        bold: properties
            .child("w:b")
            .map(|bold| on(bold.attribute("w:val")).unwrap_or(true)),
        italic: properties
            .child("w:i")
            .map(|italic| on(italic.attribute("w:val")).unwrap_or(true)),
        colour: page::colour(
            properties
                .child("w:color")
                .and_then(|colour| colour.attribute("w:val")),
        ),
    }
}

/// The face a run's `w:rFonts` states for one slot: the name it spells, or the theme's own typeface
/// where it names the theme — by `w:asciiTheme="minorHAnsi"` on the element, or by the `+mn-lt` form
/// a producer writes in the name itself. A reference the theme cannot resolve names no face.
fn face(fonts: Option<&Node>, name: &str, themed: &str, theme: &Theme) -> Option<String> {
    let fonts = fonts?;
    if let Some(value) = fonts.attribute(themed).filter(|value| !value.is_empty()) {
        return theme.resolve(value);
    }
    theme.resolve(fonts.attribute(name).filter(|value| !value.is_empty())?)
}

/// The part a Word package states its theme in: the font scheme its runs' references resolve through.
const THEME_PART: &str = "word/theme/theme1.xml";

/// The faces a run's text is drawn in: the run's own `w:rPr` resolved through the theme, with the
/// theme's face for the run's script filling the slot the run left to the theme.
///
/// A Word run states `w:eastAsiaTheme="minorEastAsia"` for its Chinese text, and the theme names that
/// face under `<a:font script="Hans" typeface="…"/>` rather than under `a:ea`, which a theme usually
/// leaves empty. Reading the script entry is what makes such a run draw in the face its document
/// names instead of in the Latin default.
fn scripted_look(styles: &Styles, base: &Look, node: &Node) -> Look {
    let mut look = styles.run_look(base, node.child("w:rPr"));
    let properties = node.child("w:rPr");
    let Some((slot, face)) = theme::scripted(&styles.theme, &run_text(node), |slot| {
        themed_reference(properties, slot)
    }) else {
        return look;
    };
    theme::set_slot(&mut look.named, slot, face);
    look
}

/// The characters a run states, which is what decides the script its theme's face is read for.
fn run_text(node: &Node) -> String {
    node.children
        .iter()
        .filter(|child| child.name == "w:t")
        .map(|child| child.text.as_str())
        .collect()
}

/// The theme set a run's `w:rFonts` names for `slot`, when it names the theme rather than a family:
/// the set the theme's script entry is read from.
fn themed_reference(properties: Option<&Node>, slot: Slot) -> Option<theme::Set> {
    let fonts = properties?.child("w:rFonts")?;
    let attributes: &[&str] = match slot {
        Slot::Latin => &["w:asciiTheme", "w:hAnsiTheme"],
        Slot::EastAsian => &["w:eastAsiaTheme"],
        Slot::Complex => &["w:cstheme"],
    };
    attributes
        .iter()
        .find_map(|name| fonts.attribute(name).filter(|value| !value.is_empty()))
        .map(theme::Set::of)
}

/// A paragraph style's properties, from its `w:pPr`.
fn read_paragraph_style(properties: &Node) -> ParagraphStyle {
    let mut read = ParagraphStyle::default();
    if let Some(indent) = properties.child("w:ind") {
        // A strict part states an indent's edges `w:start`/`w:end` where a transitional one states
        // `w:left`/`w:right`; both spell the same fact.
        read.indent_left = twips(attribute_any(indent, &crate::names::EDGE_START));
        read.indent_right = twips(attribute_any(indent, &crate::names::EDGE_END));
        read.first_line = twips(indent.attribute("w:firstLine"));
        read.hanging = twips(indent.attribute("w:hanging"));
    }
    if let Some(spacing) = properties.child("w:spacing") {
        read.space_before = twips(spacing.attribute("w:before"));
        read.space_after = twips(spacing.attribute("w:after"));
        read.line_spacing = line_spacing(spacing);
    }
    read.page_break_before = properties
        .child("w:pageBreakBefore")
        .and_then(|page| on(page.attribute("w:val")));
    if let Some(tabs) = properties.child("w:tabs") {
        // A paragraph states a handful of stops. A right-aligned tab measures what follows it
        // against them, so an unbounded list is work a few kilobytes of input can ask for.
        read.tabs = tabs
            .children_named("w:tab")
            .take(vocabulary().render.tabs_max)
            .filter_map(|tab| {
                let position = twips(tab.attribute("w:pos")).unwrap_or(0.0);
                let alignment = match tab.attribute("w:val") {
                    Some("right" | "end") => Some(TabAlignment::Right),
                    Some("center") => Some(TabAlignment::Center),
                    Some("bar" | "clear") => None,
                    _ => Some(TabAlignment::Left),
                }?;
                let leader = match tab.attribute("w:leader") {
                    Some("dot") => Leader::Dot,
                    _ => Leader::None,
                };
                Some(TabStop {
                    position,
                    alignment,
                    leader,
                })
            })
            .collect();
    }
    read
}

/// A paragraph's line spacing, as `w:spacing` states it.
fn line_spacing(spacing: &Node) -> Option<LineSpacing> {
    let line = twips(spacing.attribute("w:line"))?;
    match spacing.attribute("w:lineRule") {
        Some("exact") => Some(LineSpacing::Exact(line)),
        Some("atLeast") => Some(LineSpacing::AtLeast(line)),
        _ => Some(LineSpacing::Multiple(line / 12.0)),
    }
}

/// The alignment a paragraph's `w:jc` states.
fn alignment(properties: &Node) -> Alignment {
    match properties
        .child("w:jc")
        .and_then(|justify| justify.attribute("w:val"))
    {
        Some("center") => Alignment::Center,
        Some("right" | "end") => Alignment::Right,
        Some("both" | "distribute") => Alignment::Justified,
        _ => Alignment::Left,
    }
}

/// The room a `w:tblCellMar` element's sides state, each `None` where the element states none.
fn cell_margins(node: Option<&Node>) -> CellMargins {
    let side = |names: &[&str]| {
        node.and_then(|margins| names.iter().find_map(|name| margins.child(name)))
            .and_then(|side| twips(side.attribute("w:w")))
    };
    CellMargins {
        left: side(&crate::names::EDGE_START),
        right: side(&crate::names::EDGE_END),
        top: side(&["w:top"]),
        bottom: side(&["w:bottom"]),
    }
}

// ── numbering ──────────────────────────────────────────────────────────────────────────────────

/// The list levels a numbering part states.
#[derive(Default)]
struct Numbering {
    /// Each `num` instance's abstract definition, by the `numId` a paragraph refers to it by.
    instances: HashMap<String, String>,
    /// Each level, by its definition and its own number.
    levels: HashMap<(String, usize), Level>,
}

impl Numbering {
    /// Read the numbering a package states.
    fn read(package: &Package<'_>) -> Self {
        let Some(root) = package.tree("word/numbering.xml") else {
            return Self::default();
        };
        let mut numbering = Self::default();
        for abstract_number in root.children_named("w:abstractNum") {
            let Some(id) = abstract_number.attribute("w:abstractNumId") else {
                continue;
            };
            for level in abstract_number.children_named("w:lvl") {
                let at = level
                    .attribute("w:ilvl")
                    .and_then(|value| value.parse::<usize>().ok())
                    .unwrap_or(0);
                let indent = level
                    .child("w:pPr")
                    .and_then(|properties| properties.child("w:ind"));
                let read = Level {
                    definition: id.to_string(),
                    indent_left: indent
                        .and_then(|indent| twips(attribute_any(indent, &crate::names::EDGE_START)))
                        .unwrap_or(0.0),
                    hanging: indent
                        .and_then(|indent| twips(indent.attribute("w:hanging")))
                        .unwrap_or(0.0),
                    text: level
                        .child("w:lvlText")
                        .and_then(|text| text.attribute("w:val"))
                        .map(str::to_string),
                    format: level
                        .child("w:numFmt")
                        .and_then(|format| format.attribute("w:val"))
                        .map(str::to_string),
                    start: level
                        .child("w:start")
                        .and_then(|start| start.attribute("w:val"))
                        .and_then(parsed)
                        .unwrap_or(1.0),
                };
                numbering.levels.insert((id.to_string(), at), read);
            }
        }
        for number in root.children_named("w:num") {
            let Some(id) = number.attribute("w:numId") else {
                continue;
            };
            let Some(abstract_id) = number
                .child("w:abstractNumId")
                .and_then(|abstract_id| abstract_id.attribute("w:val"))
            else {
                continue;
            };
            numbering
                .instances
                .insert(id.to_string(), abstract_id.to_string());
        }
        numbering
    }

    /// The level a `numPr` names, falling back to the definition's first level when the paragraph
    /// names one the part does not state.
    fn level(&self, num_id: &str, at: usize) -> Option<Level> {
        let definition = self.instances.get(num_id)?;
        self.levels
            .get(&(definition.clone(), at))
            .or_else(|| self.levels.get(&(definition.clone(), 0)))
            .cloned()
    }
}

/// The level of a list a paragraph belongs to.
#[derive(Clone, Default)]
struct Level {
    /// The numbering definition the level belongs to: lists made from one definition count on from
    /// one another, as Word counts them.
    definition: String,
    indent_left: f64,
    hanging: f64,
    /// The level's text, with `%1` where the number goes.
    text: Option<String>,
    format: Option<String>,
    start: f64,
}

/// The number each list has counted to, by definition, for the document being read.
type Counters = HashMap<String, f64>;

/// The marker a list level draws: the level's own text with `%1` replaced by the number the list has
/// counted to, and the list moved on once per item. A number in a format this arm does not write is
/// replaced by nothing.
fn marker_text(level: &Level, counters: &mut Counters) -> String {
    let number = counters
        .entry(level.definition.clone())
        .or_insert(level.start - 1.0);
    *number += 1.0;
    let text = level.text.as_deref().unwrap_or_default();
    if !text.contains('%') {
        if text.is_empty() && level.format.as_deref() == Some("bullet") {
            return "•".to_string();
        }
        return text.to_string();
    }
    #[expect(
        clippy::cast_possible_truncation,
        clippy::cast_sign_loss,
        reason = "a list counts in whole numbers"
    )]
    let counted = *number as u64;
    let written = match level.format.as_deref() {
        Some("decimal") | None => counted.to_string(),
        _ => String::new(),
    };
    text.replace("%1", &written)
}

// ── the document ───────────────────────────────────────────────────────────────────────────────

/// A block of the body: a paragraph, or a table.
enum Block {
    Paragraph(Paragraph),
    Table(Table),
}

/// One paragraph: its pieces in order, its format, and the list level it belongs to.
struct Paragraph {
    items: Vec<Piece>,
    format: ParagraphFormat,
    /// Whether the paragraph's own properties end a section, which starts a page.
    section: bool,
    /// The font of the paragraph's mark: the style chain's run properties with the paragraph's own
    /// `w:pPr/w:rPr` over them, which is what an empty paragraph is measured with.
    mark: Look,
}

/// One piece of a paragraph.
enum Piece {
    Text(String, Look),
    Tab(Look),
    /// A line break within the paragraph, which starts a new line without starting a new page.
    LineBreak,
    /// A page break: the rest of the paragraph is laid out on the page after this one.
    PageBreak,
    /// An inline picture at its own size, or the size of a picture whose part could not be embedded.
    Picture(Drawing),
    /// A text box: its blocks, laid out in a box of its own on the page it stands on.
    Box(TextBox),
    /// A shape: its geometry and paint, its text and where it stands.
    Shape(ShapePiece),
    /// Something the renderer found and does not draw.
    Unshown(UnshownKind),
    /// The mark of a footnote: the number a reference names it by.
    Footnote(usize, Look),
    /// The number a footnote's own text opens with, which carries no reference.
    Mark(usize, Look),
    /// A field: the page it stands on, the document's page count, or the result the document caches.
    Field(Field, Look),
    /// An equation laid out where it stands, inline in the paragraph, or where the drawing that
    /// holds it states when that drawing is anchored.
    Math(super::math::MathBox, Option<Anchor>),
    /// A display equation: its boxes, each on a line of its own, with its own justification, and how
    /// many of the paragraph's equations drew no piece at all.
    MathPara(Vec<super::math::MathBox>, usize, Alignment, Option<Anchor>),
    /// An inline equation whose layout drew no piece: counted as an equation the page did not draw,
    /// and given no line.
    UndrawnEquation,
}

/// A field the renderer knows.
enum Field {
    /// The page the field stands on.
    Page,
    /// The document's own page count.
    PageCount,
}

/// An inline picture: its own size in points, and the part it was embedded from.
struct Drawing {
    width: f64,
    height: f64,
    /// Its turn about its own centre, in degrees clockwise.
    rotation_deg: f64,
    /// The part the drawing embeds, or `None` when the drawing names no picture this arm can embed.
    part: Option<String>,
    /// Where the drawing states it stands, when it is anchored rather than inline.
    anchor: Option<Anchor>,
}

/// Where an anchored picture states it stands, before the flow resolves it against the page.
#[derive(Clone)]
struct Anchor {
    horizontal: Option<Placement>,
    vertical: Option<Placement>,
}

/// One axis of an anchor: what it is measured from, and the offset or the alignment it states.
#[derive(Clone)]
struct Placement {
    relative: String,
    offset_pt: Option<f64>,
    align: Option<String>,
}

/// A paragraph's own format, in points.
#[derive(Clone)]
struct ParagraphFormat {
    indent_left: f64,
    indent_right: f64,
    first_line: f64,
    space_before: Option<f64>,
    space_after: Option<f64>,
    line_spacing: Option<LineSpacing>,
    page_break_before: bool,
    tabs: Vec<TabStop>,
    alignment: Alignment,
    /// What the document states about the paragraph's direction: `w:bidi` is `Some(true)` for a
    /// paragraph it states right-to-left and `Some(false)` for one it states left-to-right, which
    /// `w:bidi w:val="0"` is. A paragraph that states nothing is `None` and runs the way its first
    /// strong character does — the two are different statements, so an explicit left-to-right
    /// paragraph over Hebrew text is drawn left to right.
    bidi: Option<bool>,
}

impl Default for ParagraphFormat {
    fn default() -> Self {
        Self {
            indent_left: 0.0,
            indent_right: 0.0,
            first_line: 0.0,
            space_before: None,
            space_after: None,
            line_spacing: None,
            page_break_before: false,
            tabs: Vec::new(),
            alignment: Alignment::Left,
            bidi: None,
        }
    }
}

/// How a paragraph spaces its lines.
#[derive(Clone, Copy)]
enum LineSpacing {
    /// A multiple of the line's own height, in twentieths of a line.
    Multiple(f64),
    Exact(f64),
    AtLeast(f64),
}

/// How a paragraph lines its text up with the column.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Alignment {
    Left,
    Center,
    Right,
    /// Stretched to the column's right edge. This renderer draws it left-aligned and says so: a
    /// justified line's spaces are inside the runs the document states, and a page picture that
    /// stretched them would be a second layout of text the document already laid out.
    Justified,
}

/// The justification a display equation states, centred when it states none.
impl From<crate::math::Justification> for Alignment {
    fn from(justification: crate::math::Justification) -> Self {
        match justification {
            crate::math::Justification::Left => Self::Left,
            crate::math::Justification::Centre => Self::Center,
            crate::math::Justification::Right => Self::Right,
        }
    }
}

/// A tab stop: where it stands from the column's left edge, and how the text after a tab lines up
/// with it.
#[derive(Clone, Copy)]
struct TabStop {
    position: f64,
    alignment: TabAlignment,
    leader: Leader,
}

/// How a tab stop lines the text after a tab up with it.
#[derive(Clone, Copy, PartialEq, Eq)]
enum TabAlignment {
    Left,
    Center,
    Right,
}

/// What fills the room a tab leaves.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Leader {
    None,
    Dot,
}

/// A created table: its columns, its rows, the room its cells take and its borders.
struct Table {
    /// The width each column states, in points.
    columns: Vec<f64>,
    rows: Vec<Row>,
    margins: CellMargins,
    borders: Borders,
    /// The share of the column the table gives itself, or `None` when it states none.
    width: Option<f64>,
    indent: f64,
}

/// One row of a table: its cells, each holding blocks and the borders it states of its own.
struct Row {
    cells: Vec<Cell>,
}

/// One cell of a table.
struct Cell {
    blocks: Vec<Block>,
    /// How many of the table's grid columns it covers: a horizontally merged cell covers more than
    /// one, and the cell after it starts past the ones it covers.
    span: usize,
    /// The borders the cell states itself, each `None` where it takes the table's.
    top: Option<Edge>,
    bottom: Option<Edge>,
    left: Option<Edge>,
    right: Option<Edge>,
}

/// One side of a table's border: the line width it draws, and the colour it states.
#[derive(Clone, Copy, Default)]
struct Edge {
    width: f64,
    colour: page::Colour,
}

impl Edge {
    /// A side that draws nothing.
    const NONE: Self = Self {
        width: 0.0,
        colour: [0.0, 0.0, 0.0],
    };
}

/// The border each side of a table draws: no line where a side draws none.
#[derive(Clone, Copy, Default)]
struct Borders {
    top: Edge,
    bottom: Edge,
    left: Edge,
    right: Edge,
    inside_horizontal: Edge,
    inside_vertical: Edge,
}

// ── reading the body ───────────────────────────────────────────────────────────────────────────

/// One container's blocks: the body, a table cell, a content control, a header or a footnote.
///
/// An element this arm does not know is read as a container, the way the reading's own block walk
/// treats it: a block a producer wrapped in markup this arm has not met is drawn, not dropped. A
/// deletion and a move's source are not page text and are not read.
fn read_blocks(
    parent: &Node,
    styles: &Styles,
    counters: &mut Counters,
    fields: &mut Fields,
    default_style: Option<&str>,
    context: &Context<'_>,
) -> Vec<Block> {
    let mut blocks = Vec::new();
    for child in &parent.children {
        match child.name.as_str() {
            "w:p" => blocks.push(Block::Paragraph(read_paragraph(
                child,
                styles,
                counters,
                fields,
                default_style,
                context,
            ))),
            "w:tbl" => blocks.push(Block::Table(read_table(
                child, styles, counters, fields, context,
            ))),
            "w:sdt" => {
                if let Some(content) = child.child("w:sdtContent") {
                    blocks.extend(read_blocks(
                        content,
                        styles,
                        counters,
                        fields,
                        default_style,
                        context,
                    ));
                }
            }
            "w:del" | "w:moveFrom" | "w:pPr" | "w:sectPr" | "w:bookmarkStart" | "w:bookmarkEnd" => {
            }
            // A run, a link or a field a producer wrote where a block belongs is still page text: it
            // is drawn as a paragraph of its own rather than dropped.
            "w:r" | "w:hyperlink" | "w:fldSimple" | "w:ins" | "w:moveTo" | "w:smartTag" => {
                blocks.push(Block::Paragraph(stray_paragraph(
                    child,
                    styles,
                    fields,
                    default_style,
                    context,
                )));
            }
            // The newer markup and the older beside it: one branch is read, never both.
            "mc:AlternateContent" => {
                alternate(child, &mut blocks, |branch, drawn: &mut Vec<Block>| {
                    drawn.extend(read_blocks(
                        branch,
                        styles,
                        counters,
                        fields,
                        default_style,
                        context,
                    ));
                });
            }
            // The text a document marks as inserted or moved here is page text, and so is anything
            // a producer wrapped in a container this arm does not know.
            _ => blocks.extend(read_blocks(
                child,
                styles,
                counters,
                fields,
                default_style,
                context,
            )),
        }
    }
    blocks
}

/// A run or a field that stands where a block belongs, drawn as a paragraph of its own.
fn stray_paragraph(
    node: &Node,
    styles: &Styles,
    fields: &mut Fields,
    default_style: Option<&str>,
    context: &Context<'_>,
) -> Paragraph {
    let chain = styles.chain(default_style.or(styles.default_style.as_deref()));
    let look = styles.paragraph_look(&chain);
    let mark = styles.run_look(&look, None);
    let mut paragraph = Paragraph {
        items: Vec::new(),
        format: styles.format(&chain, None, None),
        section: false,
        mark,
    };
    read_inline(node, styles, &look, &mut paragraph, fields, context);
    paragraph
}

/// One paragraph, with the marker a numbered paragraph carries.
fn read_paragraph(
    node: &Node,
    styles: &Styles,
    counters: &mut Counters,
    fields: &mut Fields,
    default_style: Option<&str>,
    context: &Context<'_>,
) -> Paragraph {
    let properties = node.child("w:pPr");
    let level = properties
        .and_then(|properties| properties.child("w:numPr"))
        .and_then(|numbering| {
            let id = numbering
                .child("w:numId")
                .and_then(|number| number.attribute("w:val"))?;
            let at = numbering
                .child("w:ilvl")
                .and_then(|level| level.attribute("w:val"))
                .and_then(|value| value.trim().parse::<usize>().ok())
                .unwrap_or(0);
            styles.numbering.level(id, at)
        });
    let style = properties
        .and_then(|properties| properties.child("w:pStyle"))
        .and_then(|style| style.attribute("w:val"))
        .or(default_style)
        .or(styles.default_style.as_deref());
    let chain = styles.chain(style);
    let look = styles.paragraph_look(&chain);
    let mark = styles.run_look(
        &look,
        properties.and_then(|properties| properties.child("w:rPr")),
    );
    let mut paragraph = Paragraph {
        items: Vec::new(),
        format: styles.format(&chain, properties, level.as_ref()),
        section: properties.is_some_and(|properties| properties.child("w:sectPr").is_some()),
        mark: mark.clone(),
    };
    if let Some(level) = &level {
        let marker = marker_text(level, counters);
        paragraph.items.push(Piece::Text(marker, mark.clone()));
        paragraph.items.push(Piece::Tab(mark));
    }
    for child in &node.children {
        read_inline(child, styles, &look, &mut paragraph, fields, context);
    }
    paragraph
}

/// Read one child of a paragraph: its runs, its hyperlinks, and the fields they carry.
fn read_inline(
    node: &Node,
    styles: &Styles,
    look: &Look,
    paragraph: &mut Paragraph,
    fields: &mut Fields,
    context: &Context<'_>,
) {
    match node.name.as_str() {
        "w:r" => read_run(node, styles, look, paragraph, fields, context),
        // A drawing, a picture or an embedded object a producer put directly under the paragraph
        // rather than inside a run: Word accepts it and so does this walk. A drawing states its
        // picture in DrawingML and a `w:pict` in VML; both are read as the same thing, and a shape's
        // VML picture carries its own position and size. An object is read as the drawing it is, so
        // the census counts it from its part and its preview is recorded as the object's rather than
        // counted as a drawing of its own; when the document names no frame, or names one whose part
        // the census does not count, the preview is a part like any other.
        "w:drawing" | "w:pict" | "w:object" => {
            paragraph
                .items
                .extend(drawing_of(node, styles, look, context));
        }
        "m:oMath" => paragraph
            .items
            .extend(math_piece(node, look, context, false, None)),
        "m:oMathPara" => paragraph
            .items
            .extend(math_piece(node, look, context, true, None)),
        // An inline content control holds content of its own — text, a picture, a field — and is
        // read rather than dropped: a control the document wraps around a run does not change what
        // the page draws.
        "w:sdt" => {
            if let Some(content) = node.child("w:sdtContent") {
                for child in &content.children {
                    read_inline(child, styles, look, paragraph, fields, context);
                }
            }
        }
        // The newer markup and the older beside it: the branch this arm reads is drawn once, so the
        // text a producer wrote twice is not drawn twice.
        "mc:AlternateContent" => alternate(node, paragraph, |branch, paragraph| {
            for child in &branch.children {
                read_inline(child, styles, look, paragraph, fields, context);
            }
        }),
        // The text a document marks as inserted or moved here is part of the page; a deletion and a
        // move's source are not, and are not read.
        "w:hyperlink" | "w:smartTag" | "w:ins" | "w:moveTo" | "w:fldSimple" => {
            for child in &node.children {
                read_inline(child, styles, look, paragraph, fields, context);
            }
        }
        _ => {}
    }
}

/// The branch of an `mc:AlternateContent` this arm reads: the first `mc:Choice` — the markup a
/// newer producer writes — and, when that branch drew nothing, the `mc:Fallback` beside it. One
/// branch is drawn, never both, so the content a document states twice is drawn once, and a choice
/// this arm cannot render falls back to the markup an older reader would draw.
fn alternate<'a, A: Drawn>(node: &'a Node, into: &mut A, mut read: impl FnMut(&'a Node, &mut A)) {
    let Some(choice) = node.child("mc:Choice") else {
        if let Some(fallback) = node.child("mc:Fallback") {
            read(fallback, into);
        }
        return;
    };
    let before = into.drawn();
    read(choice, into);
    if into.drawn() == before
        && let Some(fallback) = node.child("mc:Fallback")
    {
        read(fallback, into);
    }
}

/// How much a walk has drawn into what it draws into, so an `mc:Choice` that drew nothing can be
/// told from one that drew something.
trait Drawn {
    fn drawn(&self) -> usize;
}

impl Drawn for Vec<Block> {
    fn drawn(&self) -> usize {
        self.len()
    }
}

impl Drawn for Paragraph {
    fn drawn(&self) -> usize {
        self.items.len()
    }
}

/// Read one run's pieces.
fn read_run(
    node: &Node,
    styles: &Styles,
    base: &Look,
    paragraph: &mut Paragraph,
    fields: &mut Fields,
    context: &Context<'_>,
) {
    let look = scripted_look(styles, base, node);
    for child in &node.children {
        if child.name == "mc:AlternateContent" {
            alternate(child, paragraph, |branch, paragraph| {
                for inner in &branch.children {
                    read_run_child(inner, styles, &look, paragraph, fields, context);
                }
            });
            continue;
        }
        read_run_child(child, styles, &look, paragraph, fields, context);
    }
}

/// Read one child of a run: its text, its breaks, its fields and its drawings.
fn read_run_child(
    child: &Node,
    styles: &Styles,
    look: &Look,
    paragraph: &mut Paragraph,
    fields: &mut Fields,
    context: &Context<'_>,
) {
    // A field's own characters come first: `begin` opens one, `separate` opens its result and
    // `end` closes it.
    if child.name == "w:fldChar" {
        match child.attribute("w:fldCharType") {
            Some("begin") => fields.open.push(Open::default()),
            Some("separate") => {
                let worked = fields.open.last_mut().and_then(|field| {
                    field.in_result = true;
                    worked_out(&field.instruction)
                });
                if let Some(field) = worked
                    && fields.shown()
                {
                    if let Some(open) = fields.open.last_mut() {
                        open.replaced = true;
                    }
                    paragraph.items.push(Piece::Field(field, look.clone()));
                }
            }
            Some("end") => {
                fields.open.pop();
            }
            _ => {}
        }
        return;
    }
    // An instruction is spelled before its field's `separate`, across as many elements as the
    // writer split it into.
    if child.name == "w:instrText" {
        if let Some(field) = fields.open.last_mut()
            && !field.in_result
        {
            field.instruction.push_str(&child.text);
        }
        return;
    }
    if !fields.shown() {
        return;
    }
    match child.name.as_str() {
        // A run's own text. A malformed part may nest another element inside it; the reading stops
        // that element's text at the nested tag, so the page draws what the reading reads.
        "w:t" => paragraph
            .items
            .push(Piece::Text(child.text.clone(), look.clone())),
        "w:tab" => paragraph.items.push(Piece::Tab(look.clone())),
        // A break that wraps text starts a line; a page's or a column's starts a page.
        "w:br" => match child.attribute("w:type") {
            None | Some("textWrapping") => paragraph.items.push(Piece::LineBreak),
            Some(_) => paragraph.items.push(Piece::PageBreak),
        },
        "w:footnoteRef" => {
            if let Some(id) = context.note {
                paragraph.items.push(Piece::Mark(id, small(look)));
            }
        }
        "w:footnoteReference" => {
            if let Some(id) = child
                .attribute("w:id")
                .and_then(|id| id.trim().parse::<usize>().ok())
                .filter(|id| *id > 0)
            {
                paragraph.items.push(Piece::Footnote(id, small(look)));
            }
        }
        "w:drawing" | "w:pict" | "w:object" => {
            paragraph
                .items
                .extend(drawing_of(child, styles, look, context));
        }
        // A simple field states its instruction as an attribute and its cached result as the runs
        // it holds, so its result is page text — the reading prints it beside the instruction.
        "w:fldSimple" => {
            for inner in &child.children {
                if inner.name == "w:r" {
                    read_run(inner, styles, look, paragraph, fields, context);
                } else {
                    read_run_child(inner, styles, look, paragraph, fields, context);
                }
            }
        }
        "m:oMath" => paragraph
            .items
            .extend(math_piece(child, look, context, false, None)),
        "m:oMathPara" => paragraph
            .items
            .extend(math_piece(child, look, context, true, None)),
        _ => {}
    }
}

/// The fraction of a run's size a footnote's mark is drawn at.
const SUPERSCRIPT: f64 = 0.65;

/// How far above the line's baseline the mark stands, as a fraction of the run's own size: the
/// typographic rise of a superscript. The rise stays inside the band [`lines_of`](super::lines_of)
/// groups a line by for a run up to 13.3 points — every size a created document states — and a
/// larger run's mark is grouped as its own line, exactly as the record's extractor groups it.
const SUPERSCRIPT_RISE: f64 = 0.3;

/// The look a footnote's mark is drawn in: the run's own, at a fraction of its size, raised above
/// the baseline.
fn small(look: &Look) -> Look {
    Look {
        font: Font {
            size: Some(look.font.size() * SUPERSCRIPT),
            ..look.font.clone()
        },
        colour: look.colour,
        rise_pt: look.font.size() * SUPERSCRIPT_RISE,
        ..look.clone()
    }
}

/// A text box: the blocks a `w:txbxContent` holds, the width the shape states (or `None` when it
/// states none, and the column's width stands), and where it states it stands.
struct TextBox {
    width: Option<f64>,
    blocks: Vec<Block>,
    anchor: Option<Anchor>,
}

/// A shape drawn on the page: its parts, any text they hold, and where it stands.
struct ShapePiece {
    /// The width the shape states, in points: how far an inline shape advances its line.
    width: f64,
    /// Its height, in points: how tall it makes its line.
    height: f64,
    /// Its parts, in drawing order, in points from the shape's own origin.
    parts: Vec<ShapePart>,
    /// Where it floats, when it is anchored; `None` when it stands inline.
    anchor: Option<Anchor>,
    /// Whether an anchored shape is drawn behind the page's text.
    behind: bool,
    /// Its order among anchored shapes on its side: `relativeHeight` or `z-index`.
    order: i64,
    /// The property kinds the shape could not draw, counted when it is placed.
    issues: Vec<Issue>,
}

/// One part of a shape: a whole shape, or one member of a group.
struct ShapePart {
    /// Its frame, in points from the outer shape's origin.
    frame: page::Frame,
    /// Its geometry and paint, whose transform centre is in the same coordinates.
    paint: ShapePaint,
    /// The blocks its `w:txbxContent` holds.
    text: Option<Vec<Block>>,
}

/// One equation as the paragraph draws it: laid out against the faces the set holds, inline or as a
/// display paragraph with its own justification, and placed where the drawing that holds it states
/// when that drawing is anchored.
fn math_piece(
    node: &Node,
    look: &Look,
    context: &Context<'_>,
    display: bool,
    anchor: Option<Anchor>,
) -> Option<Piece> {
    let element = super::math::element(node);
    let style = super::math::Style::of(look.font.size(), look.colour, look.font.bold);
    // An equation that states nothing is no equation, and one that draws no piece is the one kind a
    // page counts as an equation it did not draw: both are decided where the layout is, so a page
    // counts them the same way whichever family states them.
    let (boxes, undrawn) = super::math::drawn(&element, style, context.faces);
    if display {
        if boxes.is_empty() && undrawn == 0 {
            return None;
        }
        return Some(Piece::MathPara(
            boxes,
            undrawn,
            Alignment::from(element.justification()),
            anchor,
        ));
    }
    match boxes.into_iter().next() {
        Some(one) => Some(Piece::Math(one, anchor)),
        None if undrawn > 0 => Some(Piece::UndrawnEquation),
        None => None,
    }
}

/// What a drawing draws: the text box it holds, the picture it embeds at its own size, or the kind of
/// thing it is that this arm does not draw — and nothing at all for what the document's report counts
/// from the package. Two pieces for the one frame that holds two things: a video or an audio link,
/// named, beside the still picture the same frame carries.
fn drawing_of(node: &Node, styles: &Styles, look: &Look, context: &Context<'_>) -> Vec<Piece> {
    // Word's own shape markup: a DrawingML `wps:wsp`/`wpg:wgp`, or the older VML vector element.
    if let Some(shape) = word_shape_element(node)
        && let Some(piece) = word_shape_piece(node, shape, styles, context)
    {
        return vec![Piece::Shape(piece)];
    }
    if let Some(shape) = vml_shape_element(node) {
        return vec![Piece::Shape(vml_shape_piece(node, shape, styles, context))];
    }
    // A shape's own style states its box in points, and where an absolutely positioned one stands:
    // the older markup a `w:pict` carries places its shape this way rather than through `wp:extent`
    // and `wp:anchor`.
    let mut style_issues = Vec::new();
    let vml = node
        .find("v:shape")
        .and_then(|shape| shape.attribute("style"))
        .map(|style| vml_style(style, &mut style_issues));
    let with_style = |mut pieces: Vec<Piece>| {
        if !style_issues.is_empty() {
            pieces.push(Piece::Unshown(UnshownKind::ShapeProperty));
        }
        pieces
    };
    let vml_size = vml.as_ref().and_then(|style| style.size);
    let vml_anchor = vml.and_then(|style| style.anchor);
    // A text box is drawn as the box it is: its own paragraphs, laid out where the shape stands. A
    // shape with text is the same shape, so a `wps:txbx` and a `v:textbox` read alike.
    if let Some(content) = node.find("w:txbxContent") {
        return with_style(vec![Piece::Box(TextBox {
            width: node
                .find("wp:extent")
                .and_then(|extent| extent.attribute("cx"))
                .and_then(parsed)
                .map(|emu| emu / page::EMU_PER_POINT)
                .or(vml_size.map(|(width, _)| width)),
            blocks: read_blocks(
                content,
                styles,
                &mut Counters::new(),
                &mut Fields::default(),
                None,
                context,
            ),
            anchor: node.find("wp:anchor").and_then(anchor_of).or(vml_anchor),
        })]);
    }
    // An equation a drawing holds is the content the drawing draws: its markup states the construct,
    // so it is laid out rather than counted as a drawing this arm does not draw. A frame that states
    // where it stands places the equation there, as it places a picture.
    let anchor = node.find("wp:anchor").and_then(anchor_of).or(vml_anchor);
    if let Some(math) = node.find("m:oMathPara") {
        return with_style(
            math_piece(math, look, context, true, anchor)
                .into_iter()
                .collect(),
        );
    }
    if let Some(math) = node.find("m:oMath") {
        return with_style(
            math_piece(math, look, context, false, anchor)
                .into_iter()
                .collect(),
        );
    }
    let embed = node
        .find("a:blip")
        .and_then(|blip| blip.attribute("r:embed"))
        .or_else(|| {
            node.find("v:imagedata")
                .and_then(|data| data.attribute("r:id"))
        });
    let part = embed.and_then(|id| context.rels.get(id));
    let stated = Stated {
        content: super::frame::content_of(node),
        media: match (part, embed.is_some()) {
            (Some(part), _) => Media::Part(part),
            (None, true) => Media::Unresolved,
            (None, false) => Media::None,
        },
        object: node
            .find("o:OLEObject")
            .and_then(|object| object.attribute("r:id"))
            .map(|id| context.rels.get(id).map_or(id, String::as_str)),
    };
    with_style(match stated.holds(context.package, ROOT, context.rels) {
        // The document's report counts the frame — from the object's own part, or from the part the
        // frame names — so nothing of it is the page's.
        Holds::Counted | Holds::Object => Vec::new(),
        // A video or an audio link is not played, so the page names it; the still picture the same
        // frame carries is a part of its own, drawn as the picture it is.
        Holds::Link => vec![
            Piece::Unshown(UnshownKind::Link),
            placed_picture(node, vml_size, part),
        ],
        Holds::Unshown(kind) => vec![Piece::Unshown(kind)],
        Holds::Picture => vec![placed_picture(node, vml_size, part)],
    })
}

/// A drawing's picture at its own size, or the kind the page names when this arm cannot place it: a
/// part of no kind it draws, or a drawing stating no size to place it by.
fn placed_picture(node: &Node, vml_size: Option<(f64, f64)>, part: Option<&String>) -> Piece {
    let (Some((width, height)), Some(part)) = (size_of(node, vml_size), part) else {
        return Piece::Unshown(UnshownKind::Picture);
    };
    let raster = part
        .rsplit_once('.')
        .map(|(_, extension)| extension.to_ascii_lowercase());
    match raster.as_deref() {
        Some("png" | "webp" | "jpg" | "jpeg") => Piece::Picture(Drawing {
            width,
            height,
            rotation_deg: rotation_of(node),
            part: Some(part.clone()),
            anchor: node.find("wp:anchor").and_then(anchor_of),
        }),
        _ => Piece::Unshown(UnshownKind::Picture),
    }
}

/// The size a drawing states, in points: its `wp:extent`, or the box a `v:shape` states in its own
/// style.
fn size_of(node: &Node, vml_size: Option<(f64, f64)>) -> Option<(f64, f64)> {
    node.find("wp:extent")
        .and_then(|extent| {
            let length = |name: &str| {
                extent
                    .attribute(name)
                    .and_then(parsed)
                    .map(|emu| emu / page::EMU_PER_POINT)
            };
            Some((length("cx")?, length("cy")?))
        })
        .or(vml_size)
}

/// A drawing's turn about its own centre, in degrees clockwise.
fn rotation_of(node: &Node) -> f64 {
    node.find("a:xfrm")
        .and_then(|transform| transform.attribute("rot"))
        .and_then(parsed)
        .map_or(0.0, |value| value / ROTATION_UNITS)
}

/// Where a `wp:anchor` states its picture stands: the offset or alignment it states on each axis,
/// and what each is measured from. A `wp:simplePos` anchor states no axis of its own and answers
/// none, so the picture is drawn where it stands in the text and the report says why.
fn anchor_of(anchor: &Node) -> Option<Anchor> {
    let axis = |name: &str| {
        anchor.child(name).map(|axis| Placement {
            relative: axis
                .attribute("relativeFrom")
                .unwrap_or_default()
                .to_string(),
            offset_pt: axis
                .child("wp:posOffset")
                .and_then(|offset| parsed(&offset.text))
                .map(|emu| emu / page::EMU_PER_POINT),
            align: axis
                .child("wp:align")
                .map(|align| align.text.trim().to_string()),
        })
    };
    let horizontal = axis("wp:positionH");
    let vertical = axis("wp:positionV");
    if horizontal.is_none() && vertical.is_none() {
        return None;
    }
    Some(Anchor {
        horizontal,
        vertical,
    })
}

/// The local name of a WordprocessingML shape element, under the namespace Word binds `wps`/`wpg`
/// to or the conventional prefix when a vocabulary states it.
fn word_local(node: &Node) -> Option<&str> {
    if let Some(local) = node
        .name
        .strip_prefix("wps:")
        .or_else(|| node.name.strip_prefix("wpg:"))
    {
        return Some(local);
    }
    let inner = node.name.strip_prefix('{')?;
    let (uri, local) = inner.split_once('}')?;
    (uri == WPS_URI
        || uri == WPG_URI
        || uri.ends_with("/wordprocessingShape")
        || uri.ends_with("/wordprocessingGroup")
        || uri.ends_with("/wordprocessingCanvas"))
    .then_some(local)
}

/// The first child of a WordprocessingML shape element with the local name `local`.
fn word_child<'a>(node: &'a Node, local: &str) -> Option<&'a Node> {
    node.children
        .iter()
        .find(|child| word_local(child) == Some(local))
}

/// The first WordprocessingML shape or group a drawing holds, not descending into a text box's own
/// content.
fn word_shape_element(node: &Node) -> Option<&Node> {
    for child in &node.children {
        if child.name == "w:txbxContent" {
            continue;
        }
        if matches!(word_local(child), Some("wsp" | "wgp")) {
            return Some(child);
        }
        if let Some(found) = word_shape_element(child) {
            return Some(found);
        }
    }
    None
}

/// Whether a VML attribute states a false XML value.
fn xml_false(value: &str) -> bool {
    matches!(
        value.trim().to_ascii_lowercase().as_str(),
        "0" | "false" | "off" | "f" | "none"
    )
}

/// One coordinate length in points, from a node's attribute in EMU.
fn emu(node: &Node, name: &str) -> Option<f64> {
    node.attribute(name)
        .and_then(parsed)
        .map(|value| value / page::EMU_PER_POINT)
}

/// A shape's own frame from its properties' `a:xfrm`.
fn word_own_frame(shape: &Node) -> Option<page::Frame> {
    let properties = if word_local(shape) == Some("wgp") {
        word_child(shape, "grpSpPr")
    } else {
        word_child(shape, "spPr")
    };
    super::shape::shape_frame(properties?.child("a:xfrm")?)
        .ok()
        .flatten()
}

/// The width and height a drawing's `wp:extent` states, in points.
fn word_extent(node: &Node) -> Option<(f64, f64)> {
    let extent = node.find("wp:extent")?;
    Some((emu(extent, "cx")?, emu(extent, "cy")?))
}

/// The scheme slots a Word document's `w:clrSchemeMapping` applies, falling back to the default
/// logical map when the settings part states none.
fn word_scheme_map(settings: &Node) -> BTreeMap<String, String> {
    let mut map = paint::default_map();
    let Some(mapping) = settings.child("w:clrSchemeMapping") else {
        return map;
    };
    let slots = [
        ("bg1", "bg1"),
        ("t1", "tx1"),
        ("bg2", "bg2"),
        ("t2", "tx2"),
        ("accent1", "accent1"),
        ("accent2", "accent2"),
        ("accent3", "accent3"),
        ("accent4", "accent4"),
        ("accent5", "accent5"),
        ("accent6", "accent6"),
        ("hyperlink", "hlink"),
        ("followedHyperlink", "folHlink"),
    ];
    for (name, logical) in slots {
        let attribute = format!("w:{name}");
        if let Some(value) = mapping
            .attribute(&attribute)
            .or_else(|| mapping.attribute(name))
        {
            let target = match value.trim() {
                "dark1" | "dk1" => "dk1",
                "light1" | "lt1" => "lt1",
                "dark2" | "dk2" => "dk2",
                "light2" | "lt2" => "lt2",
                "hyperlink" => "hlink",
                "followedHyperlink" => "folHlink",
                other => other,
            };
            if target != logical {
                map.insert(logical.to_string(), target.to_string());
            }
        }
    }
    map
}

/// The theme, colour map, relationships and media a document's shapes read their paint against.
struct ShapePalette<'a> {
    theme: &'a paint::ThemeScheme,
    map: &'a BTreeMap<String, String>,
    rels: &'a BTreeMap<String, String>,
    fetch: &'a dyn Fn(&str) -> Option<crate::writing::image::Picture>,
}

/// Scale every text size, spacing and length a shape's blocks state, as an enclosing group scales
/// the shape's text, holding each to the largest page a render draws.
#[expect(
    clippy::too_many_lines,
    reason = "every scaled field of a shape's text blocks is held in one pass"
)]
fn scale_blocks(blocks: &mut [Block], scale: f64) {
    if (scale - 1.0).abs() <= f64::EPSILON {
        return;
    }
    let scaled = |value: f64| super::shape::held(value * scale);
    let scale_look = |look: &mut Look| {
        look.font.size = Some(scaled(look.font.size()));
        look.font.character_spacing = scaled(look.font.character_spacing);
        look.rise_pt = scaled(look.rise_pt);
        if let Some(kerning) = &mut look.kerning {
            *kerning = scaled(*kerning);
        }
    };
    for block in blocks {
        match block {
            Block::Paragraph(paragraph) => {
                scale_look(&mut paragraph.mark);
                let format = &mut paragraph.format;
                format.indent_left = scaled(format.indent_left);
                format.indent_right = scaled(format.indent_right);
                format.first_line = scaled(format.first_line);
                for space in [&mut format.space_before, &mut format.space_after]
                    .into_iter()
                    .flatten()
                {
                    *space = scaled(*space);
                }
                if let Some(spacing) = &mut format.line_spacing {
                    match spacing {
                        LineSpacing::Multiple(_) => {}
                        LineSpacing::Exact(value) | LineSpacing::AtLeast(value) => {
                            *value = scaled(*value);
                        }
                    }
                }
                for tab in &mut format.tabs {
                    tab.position = scaled(tab.position);
                }
                for piece in &mut paragraph.items {
                    match piece {
                        Piece::Text(_, look)
                        | Piece::Tab(look)
                        | Piece::Footnote(_, look)
                        | Piece::Mark(_, look)
                        | Piece::Field(_, look) => scale_look(look),
                        Piece::Picture(drawing) => {
                            drawing.width = scaled(drawing.width);
                            drawing.height = scaled(drawing.height);
                        }
                        Piece::Box(text_box) => {
                            if let Some(width) = &mut text_box.width {
                                *width = scaled(*width);
                            }
                            scale_blocks(&mut text_box.blocks, scale);
                        }
                        _ => {}
                    }
                }
            }
            Block::Table(table) => {
                for column in &mut table.columns {
                    *column = scaled(*column);
                }
                if let Some(width) = &mut table.width {
                    *width = scaled(*width);
                }
                table.indent = scaled(table.indent);
                for margin in [
                    &mut table.margins.left,
                    &mut table.margins.right,
                    &mut table.margins.top,
                    &mut table.margins.bottom,
                ]
                .into_iter()
                .flatten()
                {
                    *margin = scaled(*margin);
                }
                for edge in [
                    &mut table.borders.top,
                    &mut table.borders.bottom,
                    &mut table.borders.left,
                    &mut table.borders.right,
                    &mut table.borders.inside_horizontal,
                    &mut table.borders.inside_vertical,
                ] {
                    edge.width = scaled(edge.width);
                }
                for row in &mut table.rows {
                    for cell in &mut row.cells {
                        for edge in [
                            &mut cell.top,
                            &mut cell.bottom,
                            &mut cell.left,
                            &mut cell.right,
                        ]
                        .into_iter()
                        .flatten()
                        {
                            edge.width = scaled(edge.width);
                        }
                        scale_blocks(&mut cell.blocks, scale);
                    }
                }
            }
        }
    }
}

/// The blocks a shape's `w:txbxContent` holds, when it has one.
fn shape_text_blocks(node: &Node, styles: &Styles, context: &Context<'_>) -> Option<Vec<Block>> {
    let text = node.find("w:txbxContent")?;
    Some(read_blocks(
        text,
        styles,
        &mut Counters::new(),
        &mut Fields::default(),
        None,
        context,
    ))
}

/// Read a DrawingML Word shape or group into the parts it draws.
fn word_shape_piece(
    source: &Node,
    shape: &Node,
    styles: &Styles,
    context: &Context<'_>,
) -> Option<ShapePiece> {
    let local = word_local(shape)?;
    let anchor_node = source.find("wp:anchor");
    let anchor = anchor_node.and_then(anchor_of);
    let behind = anchor_node
        .and_then(|anchor| anchor.attribute("behindDoc"))
        .is_some_and(truthy);
    let order = anchor_node
        .and_then(|anchor| anchor.attribute("relativeHeight"))
        .and_then(|value| value.trim().parse::<i64>().ok())
        .unwrap_or(0);
    let fetch = |part: &str| context.package.picture(part);
    let palette = ShapePalette {
        theme: &styles.formats,
        map: &styles.scheme_map,
        rels: context.rels,
        fetch: &fetch,
    };
    let (width, height) = word_extent(source)
        .or_else(|| word_own_frame(shape).map(|frame| (frame.width, frame.height)))
        .map_or((0.0, 0.0), |(width, height)| {
            (super::shape::held(width), super::shape::held(height))
        });
    let mut issues = Vec::new();
    let mut parts = Vec::new();
    match local {
        "wsp" => {
            let frame = page::Frame {
                x: 0.0,
                y: 0.0,
                width,
                height,
            };
            let paint_context = paint::Context {
                theme: palette.theme,
                map: palette.map,
                rels: Some(palette.rels),
                pictures: Some(palette.fetch),
                group_fill: None,
            };
            let painted = paint::read(word_child(shape, "spPr"), None, frame, &paint_context);
            issues.extend(painted.issues);
            let text = shape_text_blocks(shape, styles, context);
            parts.push(ShapePart {
                frame,
                paint: painted.paint,
                text,
            });
        }
        "wgp" => {
            let xfrm =
                word_child(shape, "grpSpPr").and_then(|properties| properties.child("a:xfrm"));
            let placement = match xfrm.map(|xfrm| {
                super::shape::group_placement_into(
                    xfrm,
                    page::Frame {
                        x: 0.0,
                        y: 0.0,
                        width,
                        height,
                    },
                )
            }) {
                Some(Some(placement)) => placement,
                Some(None) => {
                    issues.push(Issue::Property);
                    GroupPlacement::identity()
                }
                None => GroupPlacement::identity(),
            };
            collect_word_group(
                shape,
                placement,
                0,
                &palette,
                styles,
                context,
                None,
                &mut parts,
                &mut issues,
            );
        }
        _ => return None,
    }
    Some(ShapePiece {
        width,
        height,
        parts,
        anchor,
        behind,
        order,
        issues,
    })
}

/// Expand a DrawingML group's children into parts under `placement`, carrying the fill a child
/// inherits from its group.
#[expect(
    clippy::too_many_arguments,
    reason = "one group: the palette, the document context, the fill its children inherit, the \
              parts gathered and the losses named, and how many groups enclose it"
)]
fn collect_word_group(
    group: &Node,
    placement: GroupPlacement,
    depth: usize,
    palette: &ShapePalette<'_>,
    styles: &Styles,
    context: &Context<'_>,
    inherited_fill: Option<&Fill>,
    parts: &mut Vec<ShapePart>,
    issues: &mut Vec<Issue>,
) {
    if depth >= vocabulary().render.shape_group_depth_max {
        issues.push(Issue::Shape);
        return;
    }
    let properties = word_child(group, "grpSpPr");
    let group_context = paint::Context {
        theme: palette.theme,
        map: palette.map,
        rels: Some(palette.rels),
        pictures: Some(palette.fetch),
        group_fill: inherited_fill,
    };
    let fill = properties.and_then(fill_child).map(|element| {
        let mut fill_issues = Vec::new();
        let fill = paint::fill_element(element, &group_context, &mut fill_issues);
        issues.extend(fill_issues);
        fill
    });
    let group_fill = fill.as_ref().or(inherited_fill);
    let child_context = paint::Context {
        theme: palette.theme,
        map: palette.map,
        rels: Some(palette.rels),
        pictures: Some(palette.fetch),
        group_fill,
    };
    for child in &group.children {
        match word_local(child) {
            Some("wsp") => {
                let Some(own) = word_own_frame(child) else {
                    issues.push(Issue::Shape);
                    continue;
                };
                let frame = placement.frame(own);
                let mut painted =
                    paint::read(word_child(child, "spPr"), None, frame, &child_context);
                apply_placement(&mut painted.paint, placement);
                issues.extend(painted.issues);
                let mut text = shape_text_blocks(child, styles, context);
                if let Some(blocks) = &mut text {
                    scale_blocks(blocks, placement.vertical_scale());
                }
                parts.push(ShapePart {
                    frame,
                    paint: painted.paint,
                    text,
                });
            }
            Some("wgp") => {
                let xfrm =
                    word_child(child, "grpSpPr").and_then(|properties| properties.child("a:xfrm"));
                let (combined, lost) = super::shape::compose_group_placement(placement, xfrm, None);
                if lost {
                    issues.push(Issue::Property);
                }
                collect_word_group(
                    child,
                    combined,
                    depth + 1,
                    palette,
                    styles,
                    context,
                    group_fill,
                    parts,
                    issues,
                );
            }
            Some("grpSpPr" | "cNvGrpSpPr" | "nvGrpSpPr") | None => {}
            Some(_) => issues.push(Issue::Shape),
        }
    }
}

/// The rotation a VML style states.
#[derive(Default, Clone, Copy)]
enum VmlRotation {
    #[default]
    Unstated,
    Degrees(f64),
    Malformed,
}

/// The declarations a VML element's `style` states that the renderer reads.
#[derive(Default, Clone)]
struct VmlStyle {
    size: Option<(f64, f64)>,
    left: Option<f64>,
    top: Option<f64>,
    anchor: Option<Anchor>,
    rotation: VmlRotation,
    flip_h: bool,
    flip_v: bool,
    behind: bool,
    order: i64,
}

/// A CSS-like length in points: `pt`, `in`, `cm`, `mm`, `px`, `pc`, `emu` or twips.
fn vml_length(value: &str) -> Option<f64> {
    let text = value.trim();
    let end = text
        .char_indices()
        .take_while(|(_, character)| {
            character.is_ascii_digit() || matches!(character, '.' | '-' | '+')
        })
        .last()
        .map_or(0, |(at, character)| at + character.len_utf8());
    if end == 0 {
        return None;
    }
    let number = parsed(&text[..end])?;
    let unit = text[end..].trim().to_ascii_lowercase();
    let factor = match unit.as_str() {
        "" | "pt" => 1.0,
        "in" => 72.0,
        "cm" => 72.0 / 2.54,
        "mm" => 72.0 / 25.4,
        "px" => page::POINTS_PER_PIXEL,
        "pc" => 12.0,
        "emu" => 1.0 / page::EMU_PER_POINT,
        "twip" | "twips" => 1.0 / 20.0,
        _ => return None,
    };
    let value = number * factor;
    value.is_finite().then_some(value)
}

/// A degree value in VML's `rotation` style, with an optional `deg` suffix.
fn vml_degrees(value: &str) -> Option<f64> {
    let text = value.trim().to_ascii_lowercase();
    let text = text.strip_suffix("deg").unwrap_or(&text);
    parsed(text.trim())
}

/// A pair of values separated by a comma or whitespace, each read by `read`.
fn vml_pair(text: &str, read: impl Fn(&str) -> Option<f64>) -> Option<(f64, f64)> {
    let mut values = text
        .split(|character: char| character == ',' || character.is_whitespace())
        .filter(|part| !part.trim().is_empty());
    let first = values.next()?;
    let second = values.next()?;
    if values.next().is_some() {
        return None;
    }
    Some((read(first)?, read(second)?))
}

/// A VML percentage or fraction as a share of one.
fn vml_opacity(value: &str) -> Option<f64> {
    let text = value.trim();
    let (number, percent) = match text.strip_suffix('%') {
        Some(number) => (parsed(number.trim())?, true),
        None => (parsed(text)?, false),
    };
    let share = if percent || number > 1.0 {
        number * 0.01
    } else {
        number
    };
    Some(share.clamp(0.0, 1.0))
}
/// Parse a document-stated VML value, naming the property when its spelling is malformed.
fn vml_parsed<T>(
    text: Option<&str>,
    parse: impl Fn(&str) -> Option<T>,
    issue: Issue,
    issues: &mut Vec<Issue>,
) -> Option<T> {
    let text = text?;
    if let Some(value) = parse(text) {
        Some(value)
    } else {
        issues.push(issue);
        None
    }
}

/// A VML colour, hexadecimal or a preset name, with its own alpha when stated.
fn vml_colour(value: &str) -> Option<Ink> {
    let text = value.trim();
    if text.is_empty() || text.eq_ignore_ascii_case("none") || text.eq_ignore_ascii_case("auto") {
        return None;
    }
    if let Some(hex) = text.strip_prefix('#') {
        let hex = hex.trim();
        if !hex.bytes().all(|byte| byte.is_ascii_hexdigit()) {
            return None;
        }
        let expanded = if hex.len() == 3 {
            hex.chars()
                .flat_map(|character| [character, character])
                .collect()
        } else {
            hex.to_string()
        };
        return page::rgba(Some(&expanded)).map(|(colour, alpha)| Ink { colour, alpha });
    }
    super::colour::preset(text).map(Ink::opaque)
}

/// An ink with a VML opacity applied to its alpha.
fn faded(mut ink: Ink, opacity: Option<f64>) -> Ink {
    if let Some(opacity) = opacity {
        ink.alpha *= opacity;
    }
    ink
}

/// An attribute a VML shape states, or the one its `v:shapetype` states when the shape does not.
fn vml_attribute<'a>(
    element: &'a Node,
    shapetype: Option<&'a Node>,
    name: &str,
) -> Option<&'a str> {
    element
        .attribute(name)
        .or_else(|| shapetype.and_then(|shapetype| shapetype.attribute(name)))
}

/// A child a VML shape states, or the one its `v:shapetype` states when the shape does not.
fn vml_child<'a>(element: &'a Node, shapetype: Option<&'a Node>, name: &str) -> Option<&'a Node> {
    element
        .child(name)
        .or_else(|| shapetype.and_then(|shapetype| shapetype.child(name)))
}

/// The fill a VML shape states, naming a form it cannot draw.
fn vml_fill(element: &Node, shapetype: Option<&Node>, issues: &mut Vec<Issue>) -> Fill {
    let own = element.child("v:fill");
    let inherited = shapetype.and_then(|shapetype| shapetype.child("v:fill"));
    let pick = |name: &str| {
        own.and_then(|fill| fill.attribute(name))
            .or_else(|| element.attribute(name))
            .or_else(|| inherited.and_then(|fill| fill.attribute(name)))
            .or_else(|| shapetype.and_then(|shapetype| shapetype.attribute(name)))
    };
    let own_colour = own
        .and_then(|fill| fill.attribute("color"))
        .or_else(|| element.attribute("fillcolor"));
    let inherited_colour = inherited
        .and_then(|fill| fill.attribute("color"))
        .or_else(|| shapetype.and_then(|shapetype| shapetype.attribute("fillcolor")));
    let is_none =
        |value: Option<&str>| value.is_some_and(|v| v.trim().eq_ignore_ascii_case("none"));
    let own_disable = element.attribute("filled").is_some_and(xml_false)
        || own
            .and_then(|fill| fill.attribute("on"))
            .is_some_and(xml_false)
        || is_none(own_colour);
    let inherited_disable = shapetype
        .and_then(|shapetype| shapetype.attribute("filled"))
        .is_some_and(xml_false)
        || inherited
            .and_then(|fill| fill.attribute("on"))
            .is_some_and(xml_false)
        || is_none(inherited_colour);
    let own_stated = own.is_some_and(|fill| fill.attributes().next().is_some())
        || element.attribute("filled").is_some()
        || element.attribute("fillcolor").is_some()
        || element.attribute("fillopacity").is_some()
        || element.attribute("opacity").is_some();
    if own_disable || (inherited_disable && !own_stated) {
        return Fill::None;
    }
    let colour = own_colour.or_else(|| inherited_colour.filter(|value| !is_none(Some(value))));
    let fill_type = own
        .and_then(|fill| fill.attribute("type"))
        .or_else(|| inherited.and_then(|fill| fill.attribute("type")))
        .unwrap_or("solid")
        .trim()
        .to_ascii_lowercase();
    let opacity = vml_parsed(
        own.and_then(|fill| {
            fill.attribute("opacity")
                .or_else(|| fill.attribute("fillopacity"))
        })
        .or_else(|| {
            element
                .attribute("fillopacity")
                .or_else(|| element.attribute("opacity"))
        })
        .or_else(|| {
            inherited.and_then(|fill| {
                fill.attribute("opacity")
                    .or_else(|| fill.attribute("fillopacity"))
            })
        })
        .or_else(|| {
            vml_attribute(element, shapetype, "fillopacity")
                .or_else(|| vml_attribute(element, shapetype, "opacity"))
        }),
        vml_opacity,
        Issue::Fill,
        issues,
    );
    let picture = pick("src").or_else(|| pick("o:relid"));
    if picture.is_some() || matches!(fill_type.as_str(), "pattern" | "tile" | "frame" | "image") {
        issues.push(Issue::Fill);
        return Fill::None;
    }
    if fill_type == "gradient" {
        let first = colour.and_then(vml_colour);
        let second = pick("color2").and_then(vml_colour);
        let (Some(first), Some(second)) = (first, second) else {
            issues.push(Issue::Fill);
            return first.map_or(Fill::None, |ink| Fill::Solid(faded(ink, opacity)));
        };
        let angle = vml_parsed(pick("angle"), vml_degrees, Issue::Fill, issues).unwrap_or(0.0);
        return Fill::Gradient(Gradient {
            kind: GradientKind::Linear { angle_deg: angle },
            stops: vec![(0.0, faded(first, opacity)), (1.0, faded(second, opacity))],
        });
    }
    if fill_type != "solid" {
        issues.push(Issue::Fill);
        return Fill::None;
    }
    match colour.and_then(vml_colour) {
        Some(ink) => Fill::Solid(faded(ink, opacity)),
        None if colour.is_some() => {
            issues.push(Issue::Fill);
            Fill::None
        }
        None => Fill::Solid(faded(Ink::opaque([1.0, 1.0, 1.0]), opacity)),
    }
}

/// A VML dash style as alternating on and off lengths in points.
fn vml_dash(style: &str, width: f64, issues: &mut Vec<Issue>) -> Option<Vec<(f64, f64)>> {
    let style = style.trim().to_ascii_lowercase();
    let name = match style.as_str() {
        "solid" => return None,
        "dot" | "rounddot" | "squaredot" => "dot",
        "dash" | "shortdash" => "dash",
        "longdash" => "lgDash",
        "dashdot" => "dashDot",
        "longdashdot" => "lgDashDot",
        "dashdotdot" | "longdashdotdot" => "lgDashDotDot",
        _ => {
            issues.push(Issue::Outline);
            return None;
        }
    };
    let pattern = super::shape::paint::dash_pattern(name)?;
    super::shape::paint::preset_dash(pattern, width)
}

/// A VML arrow size name as the neutral size.
fn vml_arrow_size(value: Option<&str>) -> Option<ArrowSize> {
    match value
        .map(|value| value.trim().to_ascii_lowercase())
        .as_deref()
    {
        None | Some("med" | "medium") => Some(ArrowSize::Medium),
        Some("narrow" | "sm" | "small") => Some(ArrowSize::Small),
        Some("wide" | "lg" | "large") => Some(ArrowSize::Large),
        Some(_) => None,
    }
}

/// One VML arrowhead from its kind, width and length attributes.
fn vml_arrow(
    kind: Option<&str>,
    width: Option<&str>,
    length: Option<&str>,
    issues: &mut Vec<Issue>,
) -> Arrow {
    let kind = match kind.map(|value| value.trim().to_ascii_lowercase()) {
        None => ArrowType::None,
        Some(value) if value.is_empty() || value == "none" => ArrowType::None,
        Some(value) => match value.as_str() {
            "block" | "triangle" => ArrowType::Triangle,
            "classic" | "stealth" => ArrowType::Stealth,
            "open" | "arrow" => ArrowType::Arrow,
            "diamond" => ArrowType::Diamond,
            "oval" => ArrowType::Oval,
            _ => {
                issues.push(Issue::Outline);
                ArrowType::None
            }
        },
    };
    if kind == ArrowType::None {
        return Arrow {
            kind,
            width: ArrowSize::Medium,
            length: ArrowSize::Medium,
        };
    }
    let width = vml_arrow_size(width);
    let length = vml_arrow_size(length);
    if width.is_none() || length.is_none() {
        issues.push(Issue::Outline);
    }
    Arrow {
        kind,
        width: width.unwrap_or(ArrowSize::Medium),
        length: length.unwrap_or(ArrowSize::Medium),
    }
}

/// The outline a VML shape states, naming a form it cannot draw.
#[expect(
    clippy::too_many_lines,
    reason = "one VML outline resolves every property it inherits from its type"
)]
fn vml_stroke(element: &Node, shapetype: Option<&Node>, issues: &mut Vec<Issue>) -> Option<Stroke> {
    let own = element.child("v:stroke");
    let inherited = shapetype.and_then(|shapetype| shapetype.child("v:stroke"));
    let child = |name: &str| {
        own.and_then(|stroke| stroke.attribute(name))
            .or_else(|| inherited.and_then(|stroke| stroke.attribute(name)))
    };
    let pick = |name: &str| {
        own.and_then(|stroke| stroke.attribute(name))
            .or_else(|| element.attribute(name))
            .or_else(|| inherited.and_then(|stroke| stroke.attribute(name)))
            .or_else(|| shapetype.and_then(|shapetype| shapetype.attribute(name)))
    };
    let own_colour = own
        .and_then(|stroke| stroke.attribute("color"))
        .or_else(|| element.attribute("strokecolor"));
    let inherited_colour = inherited
        .and_then(|stroke| stroke.attribute("color"))
        .or_else(|| shapetype.and_then(|shapetype| shapetype.attribute("strokecolor")));
    let is_none =
        |value: Option<&str>| value.is_some_and(|v| v.trim().eq_ignore_ascii_case("none"));
    let own_disable = element.attribute("stroked").is_some_and(xml_false)
        || own
            .and_then(|stroke| stroke.attribute("on"))
            .is_some_and(xml_false)
        || is_none(own_colour);
    let inherited_disable = shapetype
        .and_then(|shapetype| shapetype.attribute("stroked"))
        .is_some_and(xml_false)
        || inherited
            .and_then(|stroke| stroke.attribute("on"))
            .is_some_and(xml_false)
        || is_none(inherited_colour);
    let own_stated = own.is_some_and(|stroke| stroke.attributes().next().is_some())
        || element.attribute("stroked").is_some()
        || element.attribute("strokecolor").is_some()
        || element.attribute("strokeweight").is_some()
        || element.attribute("startarrow").is_some()
        || element.attribute("endarrow").is_some()
        || element.attribute("startarrowwidth").is_some()
        || element.attribute("startarrowlength").is_some()
        || element.attribute("endarrowwidth").is_some()
        || element.attribute("endarrowlength").is_some();
    if own_disable || (inherited_disable && !own_stated) {
        return None;
    }
    let colour = own_colour.or_else(|| inherited_colour.filter(|value| !is_none(Some(value))));
    let ink = match colour {
        Some(text) => {
            if let Some(ink) = vml_colour(text) {
                ink
            } else {
                issues.push(Issue::Outline);
                return None;
            }
        }
        None => Ink::opaque([0.0, 0.0, 0.0]),
    };
    let opacity = vml_parsed(pick("opacity"), vml_opacity, Issue::Outline, issues);
    let ink = faded(ink, opacity);
    let width = vml_parsed(
        own.and_then(|stroke| stroke.attribute("weight"))
            .or_else(|| element.attribute("strokeweight"))
            .or_else(|| inherited.and_then(|stroke| stroke.attribute("weight")))
            .or_else(|| shapetype.and_then(|shapetype| shapetype.attribute("strokeweight"))),
        vml_length,
        Issue::Outline,
        issues,
    )
    .unwrap_or(page::POINTS_PER_PIXEL)
    .max(0.0);
    let mut stroke = Stroke::solid(ink, width);
    if let Some(cap) = child("endcap") {
        let cap = cap.trim().to_ascii_lowercase();
        stroke.cap = if matches!(cap.as_str(), "flat" | "butt") {
            LineCap::Flat
        } else if cap == "round" {
            LineCap::Round
        } else if cap == "square" {
            LineCap::Square
        } else {
            issues.push(Issue::Outline);
            LineCap::Flat
        };
    }
    if let Some(join) = child("joinstyle") {
        stroke.join = match join.trim().to_ascii_lowercase().as_str() {
            "round" => LineJoin::Round,
            "bevel" => LineJoin::Bevel,
            "miter" => LineJoin::Miter,
            _ => {
                issues.push(Issue::Outline);
                LineJoin::Miter
            }
        };
    }
    if let Some(limit) = child("miterlimit") {
        match parsed(limit) {
            Some(limit) => stroke.miter = limit.max(1.0),
            None => issues.push(Issue::Outline),
        }
    }
    if let Some(style) = child("dashstyle") {
        stroke.dash = vml_dash(style, width, issues);
    }
    let kind = |name: &str| {
        own.and_then(|stroke| stroke.attribute(name))
            .or_else(|| element.attribute(name))
            .or_else(|| inherited.and_then(|stroke| stroke.attribute(name)))
            .or_else(|| shapetype.and_then(|shapetype| shapetype.attribute(name)))
    };
    stroke.head = vml_arrow(
        kind("startarrow"),
        kind("startarrowwidth"),
        kind("startarrowlength"),
        issues,
    );
    stroke.tail = vml_arrow(
        kind("endarrow"),
        kind("endarrowwidth"),
        kind("endarrowlength"),
        issues,
    );
    Some(stroke)
}

/// The effects a VML shape states, naming a form it cannot draw.
fn vml_effects(element: &Node, shapetype: Option<&Node>, issues: &mut Vec<Issue>) -> Vec<Effect> {
    let mut effects = Vec::new();
    if vml_child(element, shapetype, "v:extrusion").is_some()
        || vml_child(element, shapetype, "v:skew").is_some()
        || vml_child(element, shapetype, "v:3d").is_some()
    {
        issues.push(Issue::Property);
    }
    if vml_child(element, shapetype, "v:glow").is_some()
        || vml_child(element, shapetype, "v:softedge").is_some()
    {
        issues.push(Issue::Effect);
    }
    let Some(shadow) = vml_child(element, shapetype, "v:shadow") else {
        return effects;
    };
    if shadow.attribute("on").is_some_and(xml_false) {
        return effects;
    }
    let explicit = shadow
        .attribute("offset")
        .or_else(|| shadow.attribute("offset2"));
    let (dx, dy) = if explicit.is_some() {
        let Some(offset) = vml_parsed(
            explicit,
            |text| vml_pair(text, vml_length),
            Issue::Effect,
            issues,
        ) else {
            return effects;
        };
        offset
    } else {
        let across = vml_parsed(
            shadow.attribute("offsetx"),
            vml_length,
            Issue::Effect,
            issues,
        );
        let down = vml_parsed(
            shadow.attribute("offsety"),
            vml_length,
            Issue::Effect,
            issues,
        );
        (across.unwrap_or(2.0), down.unwrap_or(2.0))
    };
    let ink = match shadow.attribute("color") {
        Some(text) => {
            if let Some(ink) = vml_colour(text) {
                ink
            } else {
                issues.push(Issue::Effect);
                Ink::opaque([0.0, 0.0, 0.0])
            }
        }
        None => Ink::opaque([0.0, 0.0, 0.0]),
    };
    let opacity = vml_parsed(
        shadow.attribute("opacity"),
        vml_opacity,
        Issue::Effect,
        issues,
    );
    let ink = faded(ink, opacity);
    effects.push(Effect::Shadow {
        ink,
        offset_x_pt: dx,
        offset_y_pt: dy,
    });
    effects
}

/// Read one VML shape's geometry, fill, outline, effects and transform.
fn vml_shape_paint(
    element: &Node,
    shapetype: Option<&Node>,
    frame: page::Frame,
    style: &VmlStyle,
    issues: &mut Vec<Issue>,
) -> ShapePaint {
    let start = issues.len();
    let geometry = if let Ok(geometry) = geometry::vml(element, shapetype, frame) {
        geometry
    } else {
        issues.push(Issue::Geometry);
        geometry::rectangle_geometry(frame)
    };
    let fill = vml_fill(element, shapetype, issues);
    let stroke = vml_stroke(element, shapetype, issues);
    let effects = vml_effects(element, shapetype, issues);
    let unique = unique_issues(issues.drain(start..));
    issues.extend(unique);
    let centre = (frame.x + frame.width / 2.0, frame.y + frame.height / 2.0);
    let transform = Transform {
        rotation_deg: vml_orientation(style).rotation_deg,
        flip_h: style.flip_h,
        flip_v: style.flip_v,
        centre_x: centre.0,
        centre_y: centre.1,
    };
    ShapePaint {
        geometry,
        fill,
        stroke,
        effects,
        transform,
    }
}

/// The `v:shapetype` a VML shape's `type` attribute references within its containing element.
fn vml_shapetype<'a>(scope: &'a Node, shape: &Node) -> Option<&'a Node> {
    fn find<'a>(node: &'a Node, id: &str) -> Option<&'a Node> {
        for child in &node.children {
            if child.name == "v:shapetype" && child.attribute("id") == Some(id) {
                return Some(child);
            }
            if let Some(found) = find(child, id) {
                return Some(found);
            }
        }
        None
    }
    let id = shape.attribute("type")?.trim().strip_prefix('#')?;
    find(scope, id)
}

/// The first VML vector shape or group a `w:pict`/`w:object`/`w:drawing` holds.
fn vml_shape_element(node: &Node) -> Option<&Node> {
    for child in &node.children {
        if child.name == "v:group" || VML_VECTORS.contains(&child.name.as_str()) {
            return Some(child);
        }
        if child.name == "v:shape" && vml_vector_shape(child) {
            return Some(child);
        }
    }
    None
}

/// Whether a VML element is a vector shape rather than the older picture or text box form.
fn vml_vector_shape(element: &Node) -> bool {
    if element.name != "v:shape" {
        return true;
    }
    let marked = element.attribute("path").is_some()
        || element.attribute("coordsize").is_some()
        || element.attribute("filled").is_some()
        || element.attribute("stroked").is_some()
        || element.attribute("fillcolor").is_some()
        || element.attribute("strokecolor").is_some()
        || element.attribute("strokeweight").is_some()
        || [
            "v:fill",
            "v:stroke",
            "v:shadow",
            "v:extrusion",
            "v:skew",
            "v:glow",
            "v:softedge",
        ]
        .iter()
        .any(|name| element.child(name).is_some());
    marked
        || (element.child("v:imagedata").is_none()
            && element.child("v:textbox").is_none()
            && element.find("o:OLEObject").is_none())
}

/// The orientation a VML style states.
fn vml_orientation(style: &VmlStyle) -> Orientation {
    Orientation {
        rotation_deg: match style.rotation {
            VmlRotation::Degrees(degrees) => degrees,
            VmlRotation::Unstated | VmlRotation::Malformed => 0.0,
        },
        flip_h: style.flip_h,
        flip_v: style.flip_v,
    }
}

/// A VML group's mapping from its child coordinate space onto the outer shape's points.
fn vml_group_placement(
    group: &Node,
    frame: page::Frame,
    orientation: Orientation,
) -> Option<GroupPlacement> {
    let origin = match group.attribute("coordorigin") {
        None => (0.0, 0.0),
        Some(text) => vml_pair(text, |value| parsed(value.trim()))?,
    };
    let size = match group.attribute("coordsize") {
        None => None,
        Some(text) => Some(vml_pair(text, |value| parsed(value.trim()))?),
    };
    let (across, down) = match size {
        Some((width, height)) if width > 0.0 && height > 0.0 => (
            super::shape::ratio(frame.width, width),
            super::shape::ratio(frame.height, height),
        ),
        _ => (1.0, 1.0),
    };
    GroupPlacement::scale_translate(
        across,
        down,
        frame.x - origin.0 * across,
        frame.y - origin.1 * down,
    )
    .oriented(
        orientation,
        (frame.x + frame.width / 2.0, frame.y + frame.height / 2.0),
    )
}

/// A VML child's own frame in its parent's coordinates, in points.
fn vml_local_frame(style: &VmlStyle) -> page::Frame {
    page::Frame {
        x: super::shape::held(style.left.unwrap_or(0.0)),
        y: super::shape::held(style.top.unwrap_or(0.0)),
        width: super::shape::held(style.size.map_or(0.0, |size| size.0)),
        height: super::shape::held(style.size.map_or(0.0, |size| size.1)),
    }
}

/// Read a VML shape or group into the parts it draws.
fn vml_shape_piece(
    scope: &Node,
    element: &Node,
    styles: &Styles,
    context: &Context<'_>,
) -> ShapePiece {
    let mut issues = Vec::new();
    let style = element
        .attribute("style")
        .map_or_else(VmlStyle::default, |style| vml_style(style, &mut issues));
    let (width, height) = style.size.map_or((0.0, 0.0), |(width, height)| {
        (super::shape::held(width), super::shape::held(height))
    });
    let mut parts = Vec::new();
    let frame = page::Frame {
        x: 0.0,
        y: 0.0,
        width,
        height,
    };
    let shapetype = vml_shapetype(scope, element);
    if element.name == "v:group" {
        let placement = vml_group_placement(element, frame, vml_orientation(&style))
            .unwrap_or_else(|| {
                issues.push(Issue::Property);
                GroupPlacement::identity()
            });
        collect_vml_group(
            scope,
            element,
            shapetype,
            placement,
            0,
            styles,
            context,
            &mut parts,
            &mut issues,
        );
    } else {
        let paint = vml_shape_paint(element, shapetype, frame, &style, &mut issues);
        let text = shape_text_blocks(element, styles, context);
        parts.push(ShapePart { frame, paint, text });
    }
    ShapePiece {
        width,
        height,
        parts,
        anchor: style.anchor,
        behind: style.behind,
        order: style.order,
        issues,
    }
}

/// Expand a VML group's children into parts under `placement`.
#[expect(
    clippy::too_many_arguments,
    reason = "one group: its scope, inherited shapetype, placement, style, document context, parts and losses"
)]
fn collect_vml_group(
    scope: &Node,
    group: &Node,
    shapetype: Option<&Node>,
    placement: GroupPlacement,
    depth: usize,
    styles: &Styles,
    context: &Context<'_>,
    parts: &mut Vec<ShapePart>,
    issues: &mut Vec<Issue>,
) {
    if depth >= vocabulary().render.shape_group_depth_max {
        issues.push(Issue::Shape);
        return;
    }
    for child in &group.children {
        if child.name == "v:group" {
            let style = child
                .attribute("style")
                .map_or_else(VmlStyle::default, |style| vml_style(style, issues));
            let inner =
                vml_group_placement(child, vml_local_frame(&style), vml_orientation(&style));
            let combined = if let Some(combined) = inner.and_then(|inner| placement.then(inner)) {
                combined
            } else {
                issues.push(Issue::Property);
                placement
            };
            let inherited = vml_shapetype(scope, child).or(shapetype);
            collect_vml_group(
                scope,
                child,
                inherited,
                combined,
                depth + 1,
                styles,
                context,
                parts,
                issues,
            );
        } else if child.name == "v:shape" && vml_vector_shape(child)
            || VML_VECTORS.contains(&child.name.as_str())
        {
            let style = child
                .attribute("style")
                .map_or_else(VmlStyle::default, |style| vml_style(style, issues));
            let frame = placement.frame(vml_local_frame(&style));
            let inherited = vml_shapetype(scope, child).or(shapetype);
            let mut paint = vml_shape_paint(child, inherited, frame, &style, issues);
            apply_placement(&mut paint, placement);
            let mut text = shape_text_blocks(child, styles, context);
            if let Some(blocks) = &mut text {
                scale_blocks(blocks, placement.vertical_scale());
            }
            parts.push(ShapePart { frame, paint, text });
        } else if matches!(
            child.name.as_str(),
            "v:shapetype" | "v:fill" | "v:stroke" | "v:textbox" | "w:txbxContent"
        ) {
        } else if child.name.starts_with("v:") {
            issues.push(Issue::Shape);
        }
    }
}

/// The size a `v:shape`'s style states, in points: `width:72pt;height:36pt`, and where an
/// absolutely positioned one stands from the page's own edges, its rotation and flip, and its
/// `z-index`.
fn vml_style(style: &str, issues: &mut Vec<Issue>) -> VmlStyle {
    let mut parsed_style = VmlStyle::default();
    let mut positioned = false;
    let mut width = None;
    let mut height = None;
    let mut order = None;
    let mut malformed = false;
    for declaration in style.split(';') {
        let Some((key, value)) = declaration.split_once(':') else {
            continue;
        };
        let key = key.trim().to_ascii_lowercase();
        let value = value.trim();
        match key.as_str() {
            "width" => {
                width = vml_length(value);
                malformed |= width.is_none();
            }
            "height" => {
                height = vml_length(value);
                malformed |= height.is_none();
            }
            "margin-left" | "left" => parsed_style.left = vml_length(value),
            "margin-top" | "top" => parsed_style.top = vml_length(value),
            "position" => positioned = value.eq_ignore_ascii_case("absolute"),
            "mso-position-horizontal" | "mso-position-vertical" => {
                positioned |= value.eq_ignore_ascii_case("absolute");
            }
            "rotation" => {
                parsed_style.rotation = match vml_degrees(value) {
                    Some(degrees) => VmlRotation::Degrees(degrees),
                    None => VmlRotation::Malformed,
                };
            }
            "flip" => {
                let value = value.to_ascii_lowercase();
                parsed_style.flip_h = value.contains('x');
                parsed_style.flip_v = value.contains('y');
            }
            "z-index" => {
                if let Ok(parsed) = value.parse::<i64>() {
                    order = Some(parsed);
                } else {
                    malformed = true;
                }
            }
            _ => {}
        }
    }
    if malformed || matches!(parsed_style.rotation, VmlRotation::Malformed) {
        issues.push(Issue::Property);
    }
    parsed_style.size = width.zip(height);
    if let Some(order) = order {
        parsed_style.behind = order < 0;
        parsed_style.order = order;
    }
    if positioned {
        let axis = |offset_pt: Option<f64>| {
            offset_pt.map(|offset_pt| Placement {
                relative: "page".to_string(),
                offset_pt: Some(offset_pt),
                align: None,
            })
        };
        let horizontal = axis(parsed_style.left);
        let vertical = axis(parsed_style.top);
        if horizontal.is_some() || vertical.is_some() {
            parsed_style.anchor = Some(Anchor {
                horizontal,
                vertical,
            });
        }
    }
    parsed_style
}

/// The field the renderer works a number out for, from the instruction its `w:instrText` elements
/// spell. Every other field — a table of contents, a page reference — is drawn from its cached
/// result.
fn worked_out(instruction: &str) -> Option<Field> {
    let mut words = instruction.split_whitespace();
    let name = words.next()?;
    let rest = words.next();
    match name.to_ascii_uppercase().as_str() {
        "PAGE" if rest.is_none() => Some(Field::Page),
        "NUMPAGES" if rest.is_none() => Some(Field::PageCount),
        _ => None,
    }
}

/// The fields the reader is inside, as it walks a part.
#[derive(Default)]
struct Fields {
    open: Vec<Open>,
}

/// One field the reader is inside.
#[derive(Default)]
struct Open {
    /// The field's instruction, joined from however many `w:instrText` elements spell it.
    instruction: String,
    /// Whether the reader is past the field's `separate`, where its cached result stands.
    in_result: bool,
    /// Whether the renderer works this field's number out for itself, so the cached result beside it
    /// is stale and not drawn.
    replaced: bool,
}

impl Fields {
    /// Whether the text inside the fields as they stand is drawn: a field's instruction and the
    /// cache beside a number the renderer works out are not.
    fn shown(&self) -> bool {
        self.open
            .iter()
            .all(|field| field.in_result && !field.replaced)
    }
}

/// One table, with its rows' cells, its own margins and its borders.
fn read_table(
    node: &Node,
    styles: &Styles,
    counters: &mut Counters,
    fields: &mut Fields,
    context: &Context<'_>,
) -> Table {
    let properties = node.child("w:tblPr");
    let width = properties
        .and_then(|properties| properties.child("w:tblW"))
        .and_then(|width| {
            let value = width.attribute("w:w").and_then(parsed)?;
            match width.attribute("w:type").unwrap_or("dxa") {
                "pct" if value > 0.0 => Some(value * SHARE_OF_COLUMN),
                _ => None,
            }
        });
    let columns = node.child("w:tblGrid").map_or_default(|grid| {
        grid.children_named("w:gridCol")
            .filter_map(|column| twips(column.attribute("w:w")))
            .collect::<Vec<f64>>()
    });
    let own = cell_margins(properties.and_then(|properties| properties.child("w:tblCellMar")));
    let margin = |own: Option<f64>, style: Option<f64>| own.or(style).unwrap_or(0.0);
    let borders = properties.and_then(|properties| properties.child("w:tblBorders"));
    let side = |names: &[&str]| {
        names
            .iter()
            .find_map(|name| borders.and_then(|borders| borders.child(name)))
            .map_or(Edge::NONE, border)
    };
    let mut rows = Vec::new();
    for row in node.children_named("w:tr") {
        let mut cells = Vec::new();
        for cell in row.children_named("w:tc") {
            let own = cell
                .child("w:tcPr")
                .and_then(|properties| properties.child("w:tcBorders"));
            let stated = |names: &[&str]| {
                names
                    .iter()
                    .find_map(|name| own.and_then(|borders| borders.child(name)))
                    .map(border)
            };
            // A stated span is held to the columns the table states, so the column a cell stands in
            // cannot run past the grid however large a number the part states.
            let span = cell
                .child("w:tcPr")
                .and_then(|properties| properties.child("w:gridSpan"))
                .and_then(|span| span.attribute("w:val"))
                .and_then(|value| value.trim().parse::<usize>().ok())
                .unwrap_or(1)
                .clamp(1, columns.len().max(1));
            cells.push(Cell {
                blocks: read_blocks(cell, styles, counters, fields, None, context),
                span,
                top: stated(&["w:top"]),
                bottom: stated(&["w:bottom"]),
                left: stated(&crate::names::EDGE_START),
                right: stated(&crate::names::EDGE_END),
            });
        }
        rows.push(Row { cells });
    }
    Table {
        columns,
        rows,
        margins: CellMargins {
            left: Some(margin(own.left, styles.table_margins.left)),
            right: Some(margin(own.right, styles.table_margins.right)),
            top: Some(margin(own.top, styles.table_margins.top)),
            bottom: Some(margin(own.bottom, styles.table_margins.bottom)),
        },
        borders: Borders {
            top: side(&["w:top"]),
            bottom: side(&["w:bottom"]),
            left: side(&crate::names::EDGE_START),
            right: side(&crate::names::EDGE_END),
            inside_horizontal: side(&["w:insideH"]),
            inside_vertical: side(&["w:insideV"]),
        },
        width,
        indent: properties
            .and_then(|properties| properties.child("w:tblInd"))
            .and_then(|indent| twips(indent.attribute("w:w")))
            .unwrap_or(0.0),
    }
}

/// The width a border draws its line at, in points: its `w:sz` in eighths of a point, and nothing
/// for a style that draws no line at all.
fn border(border: &Node) -> Edge {
    let drawn = matches!(
        border.attribute("w:val"),
        Some(
            "single"
                | "thick"
                | "dotted"
                | "dashed"
                | "dotDash"
                | "dotDotDash"
                | "dashSmallGap"
                | "outset"
                | "inset"
        )
    );
    if !drawn {
        return Edge::NONE;
    }
    Edge {
        width: border
            .attribute("w:sz")
            .and_then(parsed)
            .map_or(0.0, |eighths| eighths * 0.125),
        colour: page::colour(border.attribute("w:color")).unwrap_or([0.0, 0.0, 0.0]),
    }
}

// ── the flow ──────────────────────────────────────────────────────────────────────────────────

/// One thing a paragraph's text is broken into: a word, the space after it, a tab, a picture, a
/// break, or a field whose text the flow works out as it places it.
enum Atom<'a> {
    Word(String, &'a Look),
    Space(&'a Look),
    Tab(&'a Look),
    Picture(&'a Drawing),
    Box(&'a TextBox),
    Shape(&'a ShapePiece),
    Unshown(UnshownKind),
    LineBreak,
    PageBreak,
    Footnote(usize, &'a Look),
    Mark(usize, &'a Look),
    Field(&'a Field, &'a Look),
    Math(&'a super::math::MathBox, Option<&'a Anchor>),
    MathPara(
        &'a [super::math::MathBox],
        usize,
        Alignment,
        Option<&'a Anchor>,
    ),
    UndrawnEquation,
}

/// The pieces of a paragraph as the atoms a line is filled from.
fn atoms_of(items: &[Piece]) -> Vec<Atom<'_>> {
    let mut atoms = Vec::new();
    for item in items {
        match item {
            Piece::Text(text, look) => {
                let mut word = String::new();
                for character in text.chars() {
                    if character.is_whitespace() {
                        if !word.is_empty() {
                            atoms.push(Atom::Word(std::mem::take(&mut word), look));
                        }
                        atoms.push(Atom::Space(look));
                    } else {
                        word.push(character);
                    }
                }
                if !word.is_empty() {
                    atoms.push(Atom::Word(word, look));
                }
            }
            Piece::Tab(look) => atoms.push(Atom::Tab(look)),
            Piece::LineBreak => atoms.push(Atom::LineBreak),
            Piece::PageBreak => atoms.push(Atom::PageBreak),
            Piece::Picture(drawing) => atoms.push(Atom::Picture(drawing)),
            Piece::Box(text_box) => atoms.push(Atom::Box(text_box)),
            Piece::Shape(shape) => atoms.push(Atom::Shape(shape)),
            Piece::Unshown(kind) => atoms.push(Atom::Unshown(*kind)),
            Piece::Footnote(id, look) => atoms.push(Atom::Footnote(*id, look)),
            Piece::Mark(id, look) => atoms.push(Atom::Mark(*id, look)),
            Piece::Field(field, look) => atoms.push(Atom::Field(field, look)),
            Piece::Math(math, anchor) => atoms.push(Atom::Math(math, anchor.as_ref())),
            Piece::MathPara(boxes, undrawn, align, anchor) => {
                atoms.push(Atom::MathPara(boxes, *undrawn, *align, anchor.as_ref()));
            }
            Piece::UndrawnEquation => atoms.push(Atom::UndrawnEquation),
        }
    }
    atoms
}

/// The advances a paragraph's atoms make, and where its tabs stand, measured once so a tab costs the
/// tab stops it passes rather than everything that follows it.
struct Measure {
    /// Each atom's advance, in points, a tab's own advance counted as nothing.
    advances: Vec<f64>,
    /// The sum of `advances[index..]`, with a final zero.
    rest: Vec<f64>,
    /// The index of the first tab at or after each index, or the atom count.
    next_tab: Vec<usize>,
}

/// One line being filled: what stands on it, where, and how tall it is.
struct Line<'a> {
    /// The top of the line, from the page's top edge.
    top: f64,
    /// The left edge a wrapped line starts at.
    start: f64,
    /// The text on it, each word at its own place.
    segments: Vec<(f64, String, Look, bool)>,
    /// The page counts standing on it, which are placed empty and filled in once the document's
    /// pages are settled: where each one stands, the look it is drawn in, and whether a space
    /// precedes it.
    counts: Vec<(f64, Look, bool)>,
    /// The pictures on it.
    pictures: Vec<(f64, &'a Drawing)>,
    /// The shapes on it.
    shapes: Vec<(f64, &'a ShapePiece)>,
    /// The tallest picture on it, in points.
    tallest: f64,
    /// The equations standing on it, each at its own left edge.
    maths: Vec<(f64, &'a super::math::MathBox)>,
    /// The tallest equation's reach above the baseline, and below it, in points.
    math_ascent: f64,
    math_descent: f64,
    /// The paragraph mark's own metrics: the face the mark is drawn in, which no line is shorter
    /// than.
    mark: Metrics,
    /// The line's estimated tallest ascent, deepest descent and gap between lines, in points: what
    /// the line's own runs would give it, measured before they are shaped.
    ascent: f64,
    descent: f64,
    gap: f64,
    /// The largest run's size, in points.
    size: f64,
    /// Where the last thing placed ends.
    end: f64,
    /// The faces the line's text is measured in.
    faces: &'a Faces,
    /// The direction the paragraph runs in, which every run on the line is drawn in.
    direction: Direction,
}

impl<'a> Line<'a> {
    /// A line that starts at `top` and `start`, measured with the paragraph's mark.
    fn new(top: f64, start: f64, mark: &Look, faces: &'a Faces, direction: Direction) -> Self {
        let metrics = faces.metrics(
            &mark.named,
            "",
            mark.font.bold,
            mark.font.italic,
            mark.font.size(),
        );
        Self {
            top,
            start,
            segments: Vec::new(),
            counts: Vec::new(),
            pictures: Vec::new(),
            shapes: Vec::new(),
            tallest: 0.0,
            maths: Vec::new(),
            math_ascent: 0.0,
            math_descent: 0.0,
            mark: metrics,
            ascent: metrics.ascent_pt,
            descent: metrics.descent_pt,
            gap: metrics.line_gap_pt,
            size: mark.font.size(),
            end: start,
            faces,
            direction,
        }
    }

    /// The width `text` is drawn at in `look`, in points.
    fn measure(&self, page: &Page, look: &Look, text: &str) -> f64 {
        look.measure(page, self.faces, text, self.direction)
    }

    /// The advance of each prefix of `text` in `look`, in points.
    fn measure_prefixes(&self, page: &Page, look: &Look, text: &str) -> Vec<f64> {
        look.measure_prefixes(page, self.faces, text, self.direction)
    }

    /// The line's own height, in points: the tallest ascent of the faces drawn on it, the deepest
    /// descent, and the gap the tallest of them states between lines — the height Word gives a line.
    fn natural(&self) -> f64 {
        self.ascent + self.descent + self.gap
    }

    /// Whether nothing stands on the line yet.
    fn empty(&self) -> bool {
        self.segments.is_empty()
            && self.pictures.is_empty()
            && self.shapes.is_empty()
            && self.maths.is_empty()
    }

    /// Place one run of text at `x`.
    fn text(&mut self, page: &Page, x: f64, text: &str, look: &Look, spaced: bool) {
        if !text.is_empty() {
            let width = self.measure(page, look, text);
            self.text_measured(x, text, look, spaced, width);
        }
    }

    /// Place one run of text at `x` that is `width` points wide: a line breaker measured it to decide
    /// where the line breaks, and measures it no second time to place it.
    fn text_measured(&mut self, x: f64, text: &str, look: &Look, spaced: bool, width: f64) {
        self.grow(look, text);
        self.end = self.end.max(x + width);
        self.segments
            .push((x, text.to_string(), look.clone(), spaced));
    }

    /// Place a page count at `x`: the run stands on the line empty, and the document fills it in once
    /// its own page count is settled.
    ///
    /// It is part of the line rather than a run of its own, so it is placed on the line's baseline and
    /// moves with the line, and the runs after it are the ones [`Page::restate`] moves when the count
    /// arrives.
    fn counted(&mut self, x: f64, look: &Look, spaced: bool) {
        self.grow(look, "");
        self.end = self.end.max(x);
        self.counts.push((x, look.clone(), spaced));
    }

    /// Place one equation at `x`: it stands on the line's baseline, and its own reach sets the
    /// line's height where it is taller than the text beside it.
    fn math(&mut self, x: f64, math: &'a super::math::MathBox) {
        self.math_ascent = self.math_ascent.max(math.ascent);
        self.math_descent = self.math_descent.max(math.descent);
        self.end = self.end.max(x + math.width);
        self.maths.push((x, math));
    }

    /// Place one picture at `x`.
    fn picture(&mut self, x: f64, drawing: &'a Drawing) {
        self.tallest = self.tallest.max(drawing.height);
        self.end = self.end.max(x + drawing.width);
        self.pictures.push((x, drawing));
    }

    /// Place one inline shape at `x`.
    fn shape(&mut self, x: f64, shape: &'a ShapePiece) {
        self.tallest = self.tallest.max(shape.height);
        self.end = self.end.max(x + shape.width);
        self.shapes.push((x, shape));
    }

    /// Note a run's size and face, so the line is as tall as the tallest of the faces its runs are
    /// drawn with: a run reaches the line higher when it is larger, and also when it is the same size
    /// in another face that reaches higher above the baseline or lower below it, which a baseline
    /// measured for the paragraph's own face would otherwise run through.
    fn grow(&mut self, look: &Look, text: &str) {
        let metrics = self.faces.metrics(
            &look.named,
            text,
            look.font.bold,
            look.font.italic,
            look.font.size(),
        );
        if metrics.ascent_pt > self.ascent {
            self.ascent = metrics.ascent_pt;
            // The gap is the tallest face's own, at the size it is drawn at: a smaller run's gap is
            // a smaller face's statement and does not grow the line.
            self.gap = metrics.line_gap_pt;
        }
        self.descent = self.descent.max(metrics.descent_pt);
        self.size = self.size.max(look.font.size());
    }
}

/// The flow that lays a document's blocks out as its pages.
#[expect(
    clippy::struct_excessive_bools,
    reason = "each states one thing about the flow that no other field can"
)]
struct Layout<'a> {
    styles: &'a Styles,
    /// The package the flow's pictures are embedded from.
    package: &'a Package<'a>,
    section: Section,
    /// The left edge of the column the flow is in.
    column_left: f64,
    /// The page being built: its things, its report and its faces. A flow over a box — a table cell,
    /// a header, a footer, a footnote — builds one of these too, and hands it to the page that
    /// carries it, so a bound and a de-duplication are the page's own rather than the flow's.
    page: Page,
    /// The footnotes the page being built carries, by the number their references name them with.
    footnotes: Vec<usize>,
    /// The top of the next line, from the page's top edge.
    y: f64,
    /// The lowest a line may reach before the flow moves on.
    bottom: f64,
    /// Whether the flow is at the top of a page, so a paragraph's space before is dropped.
    at_top: bool,
    /// Whether the flow starts a page of its own when it runs out of room.
    paginates: bool,
    /// Whether a page is open.
    open: bool,
    /// The pages closed so far.
    pages: Vec<Page>,
    /// The footnotes each closed page carries.
    carried: Vec<Vec<usize>>,
    /// The page-count fields placed in the body, by the page and the item they stand at.
    counted: Vec<(usize, usize)>,
    /// Whether the flow stopped because the pages bound was reached.
    stopped: bool,
    /// Whether a page past the bound would have been drawn.
    truncated: bool,
    /// The page the flow is drawing, for a `PAGE` field.
    number: usize,
    /// The document's page count, for a `NUMPAGES` field; `0` while it is not known yet.
    total: usize,
    /// The faces the flow measures and draws with.
    faces: &'a Faces,
    /// Whether the document breaks between Chinese and Japanese characters.
    ideographs: bool,
    /// Anchored shapes behind the current page's flow content, by order and encounter.
    behind: Vec<(i64, usize, Vec<Item>)>,
    /// Anchored shapes in front of the current page's flow content, by order and encounter.
    front: Vec<(i64, usize, Vec<Item>)>,
    /// How many anchored shapes the current page has met, so ties keep encounter order.
    shapes_seen: usize,
}

impl<'a> Layout<'a> {
    /// A flow over the body: it starts a page when it runs out of room.
    fn new(
        styles: &'a Styles,
        package: &'a Package<'a>,
        section: Section,
        faces: &'a Faces,
        ideographs: bool,
    ) -> Self {
        Self {
            styles,
            package,
            section,
            column_left: section.page.left,
            page: Page::new(section.page.width, section.page.height),
            footnotes: Vec::new(),
            y: section.page.top,
            bottom: section.body_bottom(),
            at_top: true,
            paginates: true,
            open: false,
            pages: Vec::new(),
            carried: Vec::new(),
            counted: Vec::new(),
            stopped: false,
            truncated: false,
            number: 1,
            total: 0,
            faces,
            ideographs,
            behind: Vec::new(),
            front: Vec::new(),
            shapes_seen: 0,
        }
    }

    /// A flow over one box of stated height — a table cell, a header, a footer, a footnote — which
    /// draws everything where it is asked to and starts no page of its own.
    #[expect(
        clippy::too_many_arguments,
        reason = "one box of text: what it holds, where it stands, the faces it is drawn with and \
                  the page it is carried onto"
    )]
    fn boxed(
        styles: &'a Styles,
        package: &'a Package<'a>,
        section: Section,
        left: f64,
        top: f64,
        faces: &'a Faces,
        ideographs: bool,
        onto: &Page,
    ) -> Self {
        Self {
            styles,
            package,
            section,
            column_left: left,
            page: Page::within(onto, section.page.width, section.page.height),
            footnotes: Vec::new(),
            y: top,
            bottom: f64::INFINITY,
            at_top: true,
            paginates: false,
            open: false,
            pages: Vec::new(),
            carried: Vec::new(),
            counted: Vec::new(),
            stopped: false,
            truncated: false,
            number: 1,
            total: 0,
            faces,
            ideographs,
            behind: Vec::new(),
            front: Vec::new(),
            shapes_seen: 0,
        }
    }

    /// Open the first page.
    fn open(&mut self) {
        self.open = true;
        self.y = self.section.page.top;
        self.at_top = true;
        self.number = 1;
    }

    /// Close the page being built and open the next one, or stop when the pages bound is reached.
    fn turn(&mut self) {
        self.close();
        if !self.paginates || self.stopped {
            return;
        }
        if self.pages.len() >= vocabulary().render.pages_max {
            self.truncated = true;
            self.stopped = true;
            return;
        }
        self.open = true;
        self.y = self.section.page.top;
        self.at_top = true;
        self.number = self.pages.len() + 1;
    }

    /// Close the page being built into the pages the answer carries.
    fn close(&mut self) {
        if !self.paginates || !self.open {
            return;
        }
        self.flush_anchored();
        let page = std::mem::replace(
            &mut self.page,
            Page::new(self.section.page.width, self.section.page.height),
        );
        self.carried.push(std::mem::take(&mut self.footnotes));
        self.pages.push(page);
        self.open = false;
    }

    /// Fold the current page's anchored shapes into its items: those behind the text first, the
    /// flow's own items, then those in front, each ordered by its height or z-index and encounter.
    fn flush_anchored(&mut self) {
        if self.behind.is_empty() && self.front.is_empty() {
            return;
        }
        let sorted = |mut entries: Vec<(i64, usize, Vec<Item>)>| {
            entries.sort_by_key(|(order, sequence, _)| (*order, *sequence));
            entries
                .into_iter()
                .flat_map(|(_, _, items)| items)
                .collect::<Vec<_>>()
        };
        let mut items = sorted(std::mem::take(&mut self.behind));
        items.append(&mut self.page.items);
        items.extend(sorted(std::mem::take(&mut self.front)));
        let max = vocabulary().render.items_max_per_page;
        if items.len() > max {
            self.page.dropped = self.page.dropped.saturating_add(items.len() - max);
            items.truncate(max);
        }
        self.page.items = items;
    }

    /// The items a shape draws at `(x, y)`: each part's shape before its text, with the shape's
    /// issues counted on the page.
    fn shape_items(&mut self, piece: &ShapePiece, x: f64, y: f64) -> Vec<Item> {
        super::shape::note_issues(&mut self.page, piece.issues.iter().copied());
        let mut items = Vec::new();
        for part in &piece.parts {
            let frame = page::Frame {
                x: x + part.frame.x,
                y: y + part.frame.y,
                width: part.frame.width,
                height: part.frame.height,
            };
            let (item, text_rect, transform) = paint::to_item_at(&part.paint, frame, x, y);
            if let Item::Shape(shape) = item
                && !shape.paths.is_empty()
            {
                items.push(Item::Shape(shape));
            }
            if let Some(blocks) = &part.text {
                let rect = text_rect.unwrap_or(frame);
                items.extend(self.shape_text(blocks, rect, transform));
            }
        }
        items
    }

    /// Lay a shape's own blocks in `rect`, applying the shape's transform to every run it draws.
    fn shape_text(
        &mut self,
        blocks: &[Block],
        rect: page::Frame,
        transform: Option<Transform>,
    ) -> Vec<Item> {
        let mut section = self.section;
        section.page.left = rect.x;
        section.page.right = (section.page.width - rect.x - rect.width.max(0.0)).max(0.0);
        let mut flow = Self::lay_boxed(
            self.styles,
            self.package,
            section,
            blocks,
            rect.y,
            self.number,
            self.total,
            self.faces,
            self.ideographs,
            &self.page,
        );
        flow.flush_anchored();
        self.footnotes.append(&mut flow.footnotes);
        let mut items = Vec::new();
        for mut item in std::mem::take(&mut flow.page.items) {
            if let Item::Text(text) = &mut item
                && transform.is_some()
            {
                text.transform = transform;
            }
            items.push(item);
        }
        self.page.absorb(self.faces, flow.page);
        items
    }

    /// Draw an anchored shape behind or in front of the page's flow according to its stated order;
    /// `false` when its anchor names something this flow cannot measure from.
    fn anchored_shape(&mut self, piece: &ShapePiece, line: &Line<'_>, paragraph_top: f64) -> bool {
        let Some(anchor) = &piece.anchor else {
            return false;
        };
        let Some((x, y)) = self.anchored(anchor, line, paragraph_top, piece.width, piece.height)
        else {
            self.page.note(
                vocabulary()
                    .marks
                    .get("render_anchor_unresolved")
                    .to_string(),
            );
            return false;
        };
        let items = self.shape_items(piece, x, y);
        let sequence = self.shapes_seen;
        self.shapes_seen += 1;
        if piece.behind {
            self.behind.push((piece.order, sequence, items));
        } else {
            self.front.push((piece.order, sequence, items));
        }
        true
    }

    /// Draw a text box: its blocks laid out in a box of its own, at the anchor it states or on its
    /// own line below the text it was met in. A text box floats, so it takes no room on the line it
    /// was met on; a box that states no anchor still reserves the room it needs, so the flow below it
    /// does not run through it.
    fn text_box(&mut self, text_box: &TextBox, line: &Line<'_>, paragraph_top: f64) {
        let width = text_box
            .width
            .map_or_else(|| self.section.column(), |width| width.max(0.0));
        let anchored = text_box
            .anchor
            .as_ref()
            .and_then(|anchor| self.anchored(anchor, line, paragraph_top, width, 0.0));
        if anchored.is_none() && text_box.anchor.is_some() {
            self.page.note(
                vocabulary()
                    .marks
                    .get("render_anchor_unresolved")
                    .to_string(),
            );
        }
        let (x, y) = anchored.unwrap_or((self.column_left, line.top + Self::line_height(line)));
        let mut section = self.section;
        section.page.left = x;
        section.page.right = (section.page.width - x - width).max(0.0);
        let mut flow = Self::lay_boxed(
            self.styles,
            self.package,
            section,
            &text_box.blocks,
            y,
            self.number,
            self.total,
            self.faces,
            self.ideographs,
            &self.page,
        );
        let bottom = flow.y;
        // A footnote a box's text references belongs to the page that carries the box.
        self.footnotes.append(&mut flow.footnotes);
        Self::carry(&mut self.page, self.faces, flow, 0.0);
        if anchored.is_none() {
            self.y = self.y.max(bottom);
        }
    }

    /// The note a document whose text is justified states, once: a justified paragraph is drawn
    /// flush left on every page, which is a fact about the whole document.
    fn justified_note(&self) -> Option<String> {
        self.pages
            .iter()
            .any(|page| page.justified)
            .then(|| vocabulary().marks.get("render_justified").to_string())
    }

    /// The height of the line being built, so a box that states no anchor starts below it.
    fn line_height(line: &Line<'_>) -> f64 {
        line.natural()
            .max(line.tallest)
            .max(line.math_ascent + line.math_descent)
    }

    /// Where an anchored drawing stands on the page, or `None` when its anchor names something this
    /// flow cannot measure it from.
    fn anchored(
        &self,
        anchor: &Anchor,
        line: &Line<'_>,
        paragraph_top: f64,
        width: f64,
        height: f64,
    ) -> Option<(f64, f64)> {
        let across =
            (self.section.page.width - self.section.page.left - self.section.page.right).max(0.0);
        let down =
            (self.section.page.height - self.section.page.top - self.section.page.bottom).max(0.0);
        let x = placement(
            anchor.horizontal.as_ref(),
            |relative| match relative {
                "page" => Some(0.0),
                "margin" | "leftMargin" | "rightMargin" | "insideMargin" | "outsideMargin" => {
                    Some(self.section.page.left)
                }
                "column" | "character" | "paragraph" => Some(self.column_left),
                _ => None,
            },
            |relative| match relative {
                "page" => Some(self.section.page.width),
                "margin" | "leftMargin" | "rightMargin" | "insideMargin" | "outsideMargin"
                | "column" | "character" | "paragraph" => Some(across),
                _ => None,
            },
            width,
        )?;
        let y = placement(
            anchor.vertical.as_ref(),
            |relative| match relative {
                "page" => Some(0.0),
                "margin" | "topMargin" | "bottomMargin" | "insideMargin" | "outsideMargin" => {
                    Some(self.section.page.top)
                }
                "paragraph" => Some(paragraph_top),
                "line" => Some(line.top),
                _ => None,
            },
            |relative| match relative {
                "page" => Some(self.section.page.height),
                "margin" | "topMargin" | "bottomMargin" | "insideMargin" | "outsideMargin" => {
                    Some(down)
                }
                "paragraph" | "line" => Some((self.bottom - paragraph_top).max(0.0)),
                _ => None,
            },
            height,
        )?;
        Some((super::shape::held(x), super::shape::held(y)))
    }

    /// Draw equations where the anchored drawing that holds them states: the box the anchor resolves
    /// to holds them, the first at its top and each later one a display gap below. `false` when the
    /// anchor names something this flow cannot measure it from, which the caller draws inline.
    #[expect(
        clippy::cast_precision_loss,
        reason = "an equation's own boxes are bounded by the elements one part may hold, far below 2^53"
    )]
    fn anchored_math(
        &mut self,
        anchor: &Anchor,
        boxes: &[super::math::MathBox],
        line: &Line<'_>,
        paragraph_top: f64,
    ) -> bool {
        let gap = super::math::DISPLAY_GAP * line.size;
        let width = boxes.iter().map(|boxed| boxed.width).fold(0.0, f64::max);
        let height = boxes
            .iter()
            .map(|boxed| boxed.ascent + boxed.descent)
            .sum::<f64>()
            + gap * boxes.len().saturating_sub(1) as f64;
        let Some((x_pt, y_pt)) = self.anchored(anchor, line, paragraph_top, width, height) else {
            self.page.note(
                vocabulary()
                    .marks
                    .get("render_anchor_unresolved")
                    .to_string(),
            );
            return false;
        };
        let mut top = y_pt;
        for (at, boxed) in boxes.iter().enumerate() {
            if at > 0 {
                top += gap;
            }
            boxed.place(&mut self.page, self.faces, x_pt, top + boxed.ascent, 1.0);
            top += boxed.ascent + boxed.descent;
        }
        true
    }

    /// Lay every block out, in order. A paragraph that ends a section starts the next page, unless
    /// it is the body's last block: the section the document ends with is the one its pages are
    /// drawn on, not one more page of its own.
    fn blocks(&mut self, blocks: &[Block], width: f64) {
        for (index, block) in blocks.iter().enumerate() {
            if self.stopped {
                return;
            }
            match block {
                Block::Paragraph(paragraph) => {
                    self.paragraph(paragraph, width);
                    if paragraph.section && index + 1 < blocks.len() {
                        self.turn();
                    }
                }
                Block::Table(table) => self.table(table, width),
            }
        }
    }

    /// Lay one paragraph out, breaking its text into lines at the column's own width.
    #[expect(
        clippy::too_many_lines,
        reason = "one paragraph's pieces, each placed where the one before it ends"
    )]
    fn paragraph(&mut self, paragraph: &Paragraph, width: f64) {
        let format = &paragraph.format;
        if format.page_break_before && !self.at_top {
            self.turn();
        }
        if !self.at_top {
            self.y += format.space_before.unwrap_or(0.0);
        }
        let left = self.column_left + format.indent_left;
        let right = self.column_left + width - format.indent_right;
        let paragraph_top = self.y;
        let direction = Self::direction(paragraph);
        let mut x = left + format.first_line;
        let mut line = Line::new(self.y, left, &paragraph.mark, self.faces, direction);
        let mut pending: Option<f64> = None;
        // Whether the paragraph's last atom has already drawn what it stands for, so its end draws
        // no line of its own: a display equation draws lines of its own, and a page break with
        // nothing after it puts nothing on the page it breaks to.
        let mut closed = false;
        let atoms = atoms_of(&paragraph.items);
        let measure = self.measure(&atoms, direction);
        let mut tabs = 0_usize;
        for (index, atom) in atoms.iter().enumerate() {
            if self.stopped {
                return;
            }
            match atom {
                Atom::Space(look) => {
                    pending = Some(line.measure(&self.page, look, " "));
                }
                Atom::Word(text, look) => {
                    closed = false;
                    let space = pending.take().unwrap_or(0.0);
                    x = self.place_word(
                        &mut line,
                        x,
                        text,
                        look,
                        space,
                        format,
                        &paragraph.mark,
                        left,
                        right,
                    );
                }
                Atom::Tab(look) => {
                    closed = false;
                    pending = None;
                    // A paragraph holds the stated number of tabs: a right-aligned tab measures
                    // what follows it, and a paragraph of tabs is work no document asks for. The
                    // tabs past the bound are not drawn, and the page says so rather than leaving
                    // the text after them shifted by an unnamed loss.
                    if tabs < vocabulary().render.tabs_max {
                        tabs += 1;
                        x = self.tab(&measure, index, x, format, &mut line, look);
                    } else {
                        self.page.state(vocabulary().marks.format(
                            "render_tabs_truncated",
                            &[("max", &vocabulary().render.tabs_max.to_string())],
                        ));
                    }
                }
                Atom::Picture(drawing) => {
                    closed = false;
                    if let Some(anchor) = &drawing.anchor {
                        if let Some((x_pt, y_pt)) = self.anchored(
                            anchor,
                            &line,
                            paragraph_top,
                            drawing.width,
                            drawing.height,
                        ) {
                            match drawing
                                .part
                                .as_deref()
                                .and_then(|part| self.package.picture(part))
                            {
                                Some(picture) => {
                                    self.page.push(Item::Image(super::page::Image {
                                        x_pt,
                                        y_pt,
                                        width_pt: drawing.width,
                                        height_pt: drawing.height,
                                        rotation_deg: drawing.rotation_deg,
                                        flip_h: false,
                                        flip_v: false,
                                        picture,
                                    }));
                                }
                                None => self.page.add_unshown(UnshownKind::Picture, 1),
                            }
                            continue;
                        }
                        self.page.note(
                            vocabulary()
                                .marks
                                .get("render_anchor_unresolved")
                                .to_string(),
                        );
                    }
                    let space = pending.take().unwrap_or(0.0);
                    if !line.empty() && x + space + drawing.width > right + page::FIT {
                        self.flush(&mut line, format, &paragraph.mark, left, right);
                        x = left;
                    } else {
                        x += space;
                    }
                    line.picture(x, drawing);
                    x += drawing.width;
                }
                Atom::Math(math, anchor) => {
                    closed = false;
                    if let Some(anchor) = anchor
                        && self.anchored_math(
                            anchor,
                            std::slice::from_ref(math),
                            &line,
                            paragraph_top,
                        )
                    {
                        continue;
                    }
                    let space = pending.take().unwrap_or(0.0);
                    if !line.empty() && x + space + math.width > right + page::FIT {
                        self.flush(&mut line, format, &paragraph.mark, left, right);
                        x = left;
                    } else {
                        x += space;
                    }
                    line.math(x, math);
                    x += math.width;
                }
                Atom::MathPara(boxes, undrawn, align, anchor) => {
                    pending = None;
                    // The equations of the paragraph that drew no piece at all are the ones the page
                    // did not draw; they take no line.
                    self.page.add_unshown(UnshownKind::Equation, *undrawn);
                    if let Some(anchor) = anchor
                        && self.anchored_math(anchor, boxes, &line, paragraph_top)
                    {
                        closed = true;
                        continue;
                    }
                    if !line.empty() {
                        self.flush(&mut line, format, &paragraph.mark, left, right);
                    }
                    // The flush has placed the text the equation follows, so the body's top is now
                    // behind it: an equation standing after text keeps the gap above itself, exactly
                    // as the deck's own wrap states it.
                    let at_top = self.at_top;
                    // A display equation stands on lines of its own, justified as its own markup
                    // states rather than as the paragraph does.
                    let mut display = format.clone();
                    display.alignment = Alignment::Left;
                    let gap = super::math::DISPLAY_GAP * paragraph.mark.font.size();
                    for (at, math) in boxes.iter().enumerate() {
                        if !at_top || at > 0 {
                            self.y += gap;
                            line.top = self.y;
                        }
                        let x = match align {
                            Alignment::Right => (right - math.width).max(left),
                            Alignment::Center => left + (right - left - math.width).max(0.0) / 2.0,
                            _ => left,
                        };
                        line.math(x, math);
                        self.flush(&mut line, &display, &paragraph.mark, left, right);
                    }
                    // Every equation has drawn its own line: the paragraph's end draws none.
                    closed = true;
                    x = left;
                }
                Atom::Box(text_box) => {
                    closed = false;
                    pending = None;
                    self.text_box(text_box, &line, paragraph_top);
                }
                Atom::Shape(shape) => {
                    closed = false;
                    if self.anchored_shape(shape, &line, paragraph_top) {
                        continue;
                    }
                    let space = pending.take().unwrap_or(0.0);
                    if !line.empty() && x + space + shape.width > right + page::FIT {
                        self.flush(&mut line, format, &paragraph.mark, left, right);
                        x = left;
                    } else {
                        x += space;
                    }
                    line.shape(x, shape);
                    x += shape.width;
                }
                Atom::Mark(id, look) => {
                    closed = false;
                    let space = pending.take().unwrap_or(0.0);
                    let text = id.to_string();
                    let advance = space + line.measure(&self.page, look, &text);
                    if !line.empty() && x + advance > right + page::FIT {
                        self.flush(&mut line, format, &paragraph.mark, left, right);
                        x = left;
                        line.text(&self.page, x, &text, look, false);
                    } else {
                        x += space;
                        line.text(&self.page, x, &text, look, space > 0.0);
                    }
                    x += advance - space;
                }
                Atom::Unshown(kind) => {
                    closed = false;
                    pending = None;
                    line.grow(&paragraph.mark, "");
                    self.page.add_unshown(*kind, 1);
                }
                // An equation that drew nothing is counted and given no line, as the deck gives it
                // none: there is nothing on the page to make a line of.
                Atom::UndrawnEquation => self.page.add_unshown(UnshownKind::Equation, 1),
                Atom::Footnote(id, look) => {
                    closed = false;
                    let space = pending.take().unwrap_or(0.0);
                    let text = id.to_string();
                    let advance = space + line.measure(&self.page, look, &text);
                    // A mark belongs to its word but is not part of it: the line the report states
                    // separates it by a space, as it separates any two runs that do not touch.
                    if !line.empty() && x + advance > right + page::FIT {
                        self.flush(&mut line, format, &paragraph.mark, left, right);
                        x = left;
                        line.text(&self.page, x, &text, look, true);
                    } else {
                        x += space;
                        line.text(&self.page, x, &text, look, true);
                    }
                    x += advance - space;
                    if !self.footnotes.contains(id) {
                        self.footnotes.push(*id);
                    }
                }
                Atom::Field(field, look) => {
                    closed = false;
                    let space = pending.take().unwrap_or(0.0);
                    let text = self.field_text(field);
                    let advance = space + line.measure(&self.page, look, &text);
                    let mut spaced = space > 0.0;
                    if !line.empty() && x + advance > right + page::FIT {
                        self.flush(&mut line, format, &paragraph.mark, left, right);
                        x = left;
                        spaced = false;
                    } else {
                        x += space;
                    }
                    if text.is_empty() && matches!(field, Field::PageCount) {
                        // A page count the body's own pass cannot know yet stands where the field
                        // is, and is filled in once the document's pages are settled. It joins the
                        // line it stands on, so it is placed with the line's own baseline and the
                        // runs after it can be moved when its own width arrives.
                        line.counted(x, look, spaced);
                    } else {
                        line.text(&self.page, x, &text, look, spaced);
                    }
                    x += advance - space;
                }
                Atom::LineBreak => {
                    closed = false;
                    pending = None;
                    self.flush(&mut line, format, &paragraph.mark, left, right);
                    x = left;
                }
                Atom::PageBreak => {
                    pending = None;
                    closed = true;
                    // Only what stands before the break is drawn on the page it breaks from: an
                    // empty line is the paragraph's own mark, and that mark lands after the break.
                    if !line.empty() {
                        self.flush(&mut line, format, &paragraph.mark, left, right);
                    }
                    self.turn();
                    x = left;
                    line.top = self.y;
                    line.start = left;
                }
            }
        }
        if !line.empty() || !closed {
            self.flush(&mut line, format, &paragraph.mark, left, right);
        }
        if !self.at_top {
            self.y += format.space_after.unwrap_or(0.0);
        }
    }

    /// The text a field draws: the page it stands on, the document's page count when it is known, or
    /// the result the document caches.
    fn field_text(&self, field: &Field) -> String {
        match field {
            Field::Page => self.number.to_string(),
            Field::PageCount if self.total > 0 => self.total.to_string(),
            Field::PageCount => String::new(),
        }
    }

    /// Measure a paragraph's atoms once: what each advances by, where the tabs stand, and the
    /// running total the rest of the paragraph takes from any point.
    fn measure(&self, atoms: &[Atom<'_>], direction: Direction) -> Measure {
        let advances: Vec<f64> = atoms
            .iter()
            .map(|atom| self.advance(atom, direction))
            .collect();
        let mut rest = vec![0.0; advances.len() + 1];
        for (index, advance) in advances.iter().enumerate().rev() {
            rest[index] = rest[index + 1] + advance;
        }
        let mut next_tab = vec![atoms.len(); atoms.len() + 1];
        for index in (0..atoms.len()).rev() {
            next_tab[index] = if matches!(atoms[index], Atom::Tab(_)) {
                index
            } else {
                next_tab[index + 1]
            };
        }
        Measure {
            advances,
            rest,
            next_tab,
        }
    }

    /// The points one atom advances a line by. A tab advances to a stop rather than by a width, so
    /// its own advance is nothing here.
    fn advance(&self, atom: &Atom<'_>, direction: Direction) -> f64 {
        let page = &self.page;
        match atom {
            Atom::Word(text, look) => look.measure(page, self.faces, text, direction),
            Atom::Space(look) => look.measure(page, self.faces, " ", direction),
            Atom::Picture(drawing) => drawing.width,
            Atom::Shape(shape) => shape.width,
            Atom::Math(math, _) => math.width,
            Atom::Footnote(id, look) | Atom::Mark(id, look) => {
                look.measure(page, self.faces, &id.to_string(), direction)
            }
            Atom::Field(field, look) => {
                look.measure(page, self.faces, &self.field_text(field), direction)
            }
            Atom::MathPara(_, _, _, _)
            | Atom::Tab(_)
            | Atom::LineBreak
            | Atom::PageBreak
            | Atom::Unshown(_)
            | Atom::UndrawnEquation
            | Atom::Box(_) => 0.0,
        }
    }

    /// The direction a paragraph runs in: what its own properties state with `w:bidi` — including
    /// the explicit `w:val="0"`, which is a paragraph stated left-to-right and not one that states
    /// nothing — else the direction of its first strong character.
    fn direction(paragraph: &Paragraph) -> Direction {
        if let Some(stated) = paragraph.format.bidi {
            return if stated {
                Direction::Rtl
            } else {
                Direction::Ltr
            };
        }
        let characters: Vec<char> = paragraph
            .items
            .iter()
            .filter_map(|piece| match piece {
                Piece::Text(text, _) => Some(text.chars()),
                _ => None,
            })
            .flatten()
            .collect();
        order::base(&characters, None)
    }

    /// Place one word at `x`, breaking it at its own opportunities when it does not fit where it
    /// stands, and answer where the pen ends.
    ///
    /// A word that does not fit on the line it stands on is broken at the last opportunity that
    /// fits, and the rest of it is carried to the next line: a Chinese sentence has no spaces in it,
    /// so without this a page of Chinese is one line running off the page. The break is
    /// [`page::last_break`]'s, which states what a line costs. A word whose script needs a dictionary
    /// this engine has not, and which does not fit even alone on its line, is drawn as it stands and
    /// the page says so once.
    #[expect(
        clippy::too_many_arguments,
        reason = "one word of one paragraph: the line it stands on, the pen, the word and its look, \
                  the space before it, and the column it is laid out in"
    )]
    fn place_word(
        &mut self,
        line: &mut Line<'_>,
        mut x: f64,
        text: &str,
        look: &Look,
        space: f64,
        format: &ParagraphFormat,
        mark: &Look,
        left: f64,
        right: f64,
    ) -> f64 {
        let mut rest = text;
        let mut space = space;
        loop {
            let widths = line.measure_prefixes(&self.page, look, rest);
            let width = widths[widths.len() - 1];
            let advance = space + width;
            if x + advance <= right + page::FIT {
                x += space;
                line.text_measured(x, rest, look, space > 0.0, width);
                return x + advance - space;
            }
            let characters: Vec<char> = rest.chars().collect();
            let opportunities = crate::font::r#break::opportunities(&characters, self.ideographs);
            let measure = |at: usize| {
                let prefix: String = characters[..at].iter().collect();
                let width = line.measure(&self.page, look, &prefix);
                (width, x + space + width <= right + page::FIT)
            };
            let room = right + page::FIT - x - space;
            if let Some((at, width)) = page::last_break(&opportunities, &widths, room, measure) {
                let prefix: String = characters[..at].iter().collect();
                x += space;
                line.text_measured(x, &prefix, look, space > 0.0, width);
                self.flush(line, format, mark, left, right);
                rest = &rest[prefix.len()..];
                space = 0.0;
                x = left;
                continue;
            }
            if !line.empty() {
                self.flush(line, format, mark, left, right);
                x = left;
                space = 0.0;
                continue;
            }
            // The word stands alone on its line and is still too wide: it is drawn as it stands, and
            // a script whose words this engine cannot find the boundaries of is named.
            if let Some(script) = crate::font::r#break::unsegmented(&characters) {
                self.page.state(
                    vocabulary()
                        .marks
                        .format("render_script_unsegmented", &[("script", script)]),
                );
            }
            x += space;
            line.text_measured(x, rest, look, space > 0.0, width);
            return x + advance - space;
        }
    }

    /// The next tab stop after `x`: the paragraph's own stops first, then the automatic grid.
    fn stop(&self, tabs: &[TabStop], x: f64) -> TabStop {
        for tab in tabs {
            if self.column_left + tab.position > x + page::FIT {
                return *tab;
            }
        }
        let grid = tab_stop();
        let reached = ((x - self.column_left) / grid).floor() + 1.0;
        TabStop {
            position: reached * grid,
            alignment: TabAlignment::Left,
            leader: Leader::None,
        }
    }

    /// Advance `x` to the next tab stop, filling the room a dot leader takes.
    fn tab(
        &mut self,
        measure: &Measure,
        index: usize,
        x: f64,
        format: &ParagraphFormat,
        line: &mut Line<'_>,
        look: &Look,
    ) -> f64 {
        let stop = self.stop(&format.tabs, x);
        let target = self.column_left + stop.position;
        let rest = self.rest_width(measure, index + 1, x, &format.tabs);
        let reach = match stop.alignment {
            TabAlignment::Left => target,
            TabAlignment::Right => target - rest,
            TabAlignment::Center => target - rest / 2.0,
        }
        .max(x);
        // A tab stop cannot reach past the column's right edge, and the dots that fill it are
        // bounded by the page's stated size rather than by what the document asks for.
        let right = self.column_left
            + (self.section.page.width - self.section.page.left - self.section.page.right);
        let reach = reach.min(right.max(x));
        if stop.leader == Leader::Dot {
            let dot = line.measure(&self.page, look, ".");
            let mut dots = String::new();
            let mut at = x;
            while dot > 0.0 && at + dot <= reach + page::FIT {
                dots.push('.');
                at += dot;
            }
            line.text(&self.page, x, &dots, look, false);
        }
        reach
    }

    /// How wide everything from atom `from` to the end of the paragraph is, from `x`: the atoms'
    /// own widths in one step per run of them, and one step per tab, so a paragraph of tabs costs
    /// the tabs it passes rather than the square of them.
    fn rest_width(&self, measure: &Measure, from: usize, x: f64, tabs: &[TabStop]) -> f64 {
        let mut at = x;
        let mut index = from;
        // Past twice the column's own width the rest cannot move the tab's reach off the line's
        // left edge, so the walk stops there however many atoms remain.
        let right = self.column_left
            + (self.section.page.width - self.section.page.left - self.section.page.right);
        let limit = 2.0 * (right - x).max(0.0);
        loop {
            let tab = measure.next_tab[index];
            at += measure.rest[index] - measure.rest[tab];
            if tab >= measure.advances.len() || at - x >= limit {
                return at - x;
            }
            at = at.max(self.column_left + self.stop(tabs, at).position);
            index = tab + 1;
        }
    }

    /// Place the page counts the line carries, before its runs: each stands empty on the line's own
    /// baseline and is filled in once the document's pages are settled.
    fn place_counts(
        &mut self,
        line: &mut Line<'_>,
        baseline: f64,
        shift: f64,
        left: f64,
        right: f64,
    ) {
        let right_to_left = line.direction == Direction::Rtl;
        for (x, look, spaced) in std::mem::take(&mut line.counts) {
            let x = if right_to_left { left + right - x } else { x };
            let size = look.font.size().min(self.page.height_pt);
            self.page.push_text(
                self.faces,
                Text {
                    text: String::new(),
                    x_pt: x + shift,
                    baseline_pt: baseline - look.rise_pt,
                    size_pt: size,
                    bold: look.font.bold,
                    italic: look.font.italic,
                    colour: look.colour,
                    width_pt: None,
                    spaced,
                    named: look.named.clone(),
                    direction: line.direction,
                    kerning: look.kerns(size),
                    ligatures: look.ligatures,
                    drawn: None,
                    ascent_pt: 0.0,
                    descent_pt: 0.0,
                    transform: None,
                },
            );
            self.counted.push((self.number, self.page.items.len() - 1));
        }
    }

    /// Draw one line, and move the flow below it.
    #[expect(
        clippy::too_many_lines,
        reason = "one line's placement — its height, break, runs, equations and pictures — in one pass"
    )]
    fn flush(
        &mut self,
        line: &mut Line<'_>,
        format: &ParagraphFormat,
        mark: &Look,
        left: f64,
        right: f64,
    ) {
        let right_to_left = line.direction == Direction::Rtl;
        let alignment = match format.alignment {
            Alignment::Left | Alignment::Justified => 0.0,
            Alignment::Right => right - line.end,
            Alignment::Center => (left + right - line.start - line.end) / 2.0,
        };
        // The line's runs are shaped before its height and break are decided: the line is as tall
        // as the faces its runs are actually drawn in, and the break must know that height.
        let mut runs: Vec<(Text, f64)> = Vec::new();
        let mut clamped: Vec<String> = Vec::new();
        for (x, text, look, spaced) in std::mem::take(&mut line.segments) {
            let x = if right_to_left {
                left + right - (x + line.measure(&self.page, &look, &text))
            } else {
                x
            };
            // A run taller than the page it stands on is drawn at the page's height: the text stays
            // on the page, and the size the document states is named rather than drawn off it.
            let size = look.font.size().min(self.page.height_pt);
            if size < look.font.size() {
                clamped.push(
                    vocabulary()
                        .marks
                        .format("render_size_clamped", &[("pt", &super::mark_value(size))]),
                );
            }
            let mut item = Text {
                text,
                x_pt: x + alignment,
                baseline_pt: 0.0,
                size_pt: size,
                bold: look.font.bold,
                italic: look.font.italic,
                colour: look.colour,
                width_pt: None,
                spaced,
                named: look.named.clone(),
                direction: line.direction,
                kerning: look.kerns(size),
                ligatures: look.ligatures,
                drawn: None,
                ascent_pt: 0.0,
                descent_pt: 0.0,
                transform: None,
            };
            self.page.shape_text(self.faces, &mut item);
            runs.push((item, look.rise_pt));
        }
        // The page counts stand on the line empty and are restated once the document's pages are
        // settled: the faces their looks draw in are part of the line's height as any run's is.
        let counts: Vec<(Metrics, Option<String>)> = line
            .counts
            .iter()
            .map(|(_, look, _)| {
                let size = look.font.size().min(self.page.height_pt);
                let (metrics, family) = self.faces.metrics_face(
                    &look.named,
                    "",
                    look.font.bold,
                    look.font.italic,
                    size,
                );
                (metrics, family.map(str::to_owned))
            })
            .collect();
        // The line's height is the union of the faces drawn on it — the paragraph mark's face, the
        // page counts' faces and every face the runs were drawn in — and the break must know that
        // height. The face that raised it, when it is one the run that drew it does not name, is the
        // one the page says the line stands on.
        let mark_metrics = line.mark;
        let (ascent, descent, standing) =
            line_reach(self.faces, &runs, &counts, mark_metrics, line, format);
        if self.paginates && !self.at_top && self.y + ascent + descent > self.bottom {
            self.turn();
            line.top = self.y;
        }
        let height = ascent + descent;
        let baseline = line.top + ascent;
        // A justified paragraph is drawn flush left, which is a fact about the whole document: its
        // note is the document's, stated once, rather than on every page that draws a justified
        // line.
        if format.alignment == Alignment::Justified {
            self.page.justified = true;
        }
        // A line whose height comes from a face the run does not name says so: the page is taller
        // than the document's own face would make it, and the face that set it is named rather than
        // left as an unexplained gap.
        if let Some(face) = standing.as_deref() {
            self.page.note(vocabulary().marks.format(
                "render_line_face",
                &[("face", &crate::support::sentence_value(face.to_owned()))],
            ));
        }
        for note in clamped {
            self.page.note(note);
        }
        // A right-to-left paragraph reads from the column's right edge: every run's place is
        // mirrored across the column, and each run's own characters are ordered by the face that
        // shaped them.
        self.place_counts(line, baseline, alignment, left, right);
        for (mut item, rise) in runs {
            item.baseline_pt = baseline - rise;
            self.page.push_text(self.faces, item);
        }
        for (x, math) in std::mem::take(&mut line.maths) {
            let x = if right_to_left {
                left + right - (x + math.width)
            } else {
                x
            };
            math.place(&mut self.page, self.faces, x + alignment, baseline, 1.0);
        }
        for (x, drawing) in std::mem::take(&mut line.pictures) {
            match drawing
                .part
                .as_deref()
                .and_then(|part| self.package.picture(part))
            {
                Some(picture) => {
                    self.page.push(Item::Image(super::page::Image {
                        x_pt: x + alignment,
                        y_pt: line.top,
                        width_pt: drawing.width,
                        height_pt: drawing.height,
                        rotation_deg: drawing.rotation_deg,
                        flip_h: false,
                        flip_v: false,
                        picture,
                    }));
                }
                None => self.page.add_unshown(UnshownKind::Picture, 1),
            }
        }
        for (x, shape) in std::mem::take(&mut line.shapes) {
            let items = self.shape_items(shape, x + alignment, line.top);
            for item in items {
                self.page.push(item);
            }
        }
        // A box drawn while the line was being built may already have moved the flow past itself.
        self.y = self.y.max(line.top + height);
        self.at_top = false;
        let (faces, direction) = (line.faces, line.direction);
        *line = Line::new(self.y, left, mark, faces, direction);
    }

    /// Lay one table out: its rows' cells, then the borders each row draws.
    fn table(&mut self, table: &Table, width: f64) {
        let styles = self.styles;
        let columns = table.columns(width);
        let left = self.column_left + table.indent;
        let margin_left = table.margins.left.unwrap_or(0.0);
        let margin_right = table.margins.right.unwrap_or(0.0);
        let margin_top = table.margins.top.unwrap_or(0.0);
        let margin_bottom = table.margins.bottom.unwrap_or(0.0);
        let rows = table.rows.len();
        for (index, row) in table.rows.iter().enumerate() {
            if self.stopped {
                return;
            }
            let above = if index == 0 {
                table.borders.top
            } else {
                table.borders.inside_horizontal
            };
            let below = if index + 1 == rows {
                table.borders.bottom
            } else {
                table.borders.inside_horizontal
            };
            // Each cell covers as many of the grid's columns as its span states, so a merged cell
            // is as wide as the columns it covers and the next one starts past them.
            let mut placed: Vec<(f64, &Cell)> = Vec::new();
            let mut at = 0_usize;
            for cell in &row.cells {
                // A cell covers as many of the grid's columns as its span states, and never more
                // than the columns the row has left.
                let span = cell.span.min(columns.len().saturating_sub(at)).max(1);
                let column: f64 = columns.iter().skip(at).take(span).sum();
                at += span;
                placed.push((column, cell));
            }
            let mut cells: Vec<Layout<'_>> = Vec::new();
            let mut content = 0.0_f64;
            let mut x = left;
            // The cells are laid out before the row's height is known, so a row that starts a new page
            // has already spent its choosing on the page it leaves. Only a page at its bound can tell.
            for (column, cell) in &placed {
                let column = *column;
                let room = (column - margin_left - margin_right).max(page::FIT);
                let mut inside = Layout::boxed(
                    styles,
                    self.package,
                    self.section,
                    x + margin_left,
                    0.0,
                    self.faces,
                    self.ideographs,
                    &self.page,
                );
                inside.blocks(&cell.blocks, room);
                content = content.max(inside.y);
                cells.push(inside);
                x += column;
            }
            let height =
                content + margin_top + margin_bottom + above.width / 2.0 + below.width / 2.0;
            if self.paginates && !self.at_top && self.y + height > self.bottom {
                self.turn();
            }
            let top = self.y;
            let shift = top + above.width / 2.0 + margin_top;
            for mut inside in cells {
                // A cell is a value of its own: the report separates its first run from the cell
                // beside it by a space however narrow the gap between them, as a spreadsheet's
                // adjacent cells are separated.
                let mut first = true;
                inside.flush_anchored();
                for item in std::mem::take(&mut inside.page.items) {
                    let mut item = moved(item, shift);
                    if first && let Item::Text(text) = &mut item {
                        text.spaced = true;
                        first = false;
                    }
                    self.page.push(item);
                }
                self.page.absorb(self.faces, inside.page);
            }
            // Each cell draws its own four sides, taking the table's where it states none: the top
            // line above it, the bottom line under the table's last row, and the vertical at its
            // left edge, with the table's right edge closing the last column.
            let reach = height - above.width / 2.0 - below.width / 2.0;
            let mut x = left;
            for (at, (column, cell)) in placed.iter().enumerate() {
                let column = *column;
                self.horizontal(x, top, cell.top.unwrap_or(above), column);
                if index + 1 == rows {
                    self.horizontal(
                        x,
                        top + height - below.width,
                        cell.bottom.unwrap_or(below),
                        column,
                    );
                }
                let left_border = cell.left.unwrap_or(if at == 0 {
                    table.borders.left
                } else {
                    table.borders.inside_vertical
                });
                self.vertical(x, top + above.width / 2.0, left_border, reach);
                if at + 1 == placed.len() {
                    let right = cell.right.unwrap_or(table.borders.right);
                    self.vertical(x + column, top + above.width / 2.0, right, reach);
                }
                x += column;
            }
            self.y = top + height;
            self.at_top = false;
        }
    }

    /// Draw one horizontal border, of the edge's line width and colour, centred on `y`.
    fn horizontal(&mut self, x: f64, y: f64, edge: Edge, width: f64) {
        if edge.width <= 0.0 {
            return;
        }
        self.page.push(Item::Rule(Rule {
            x_pt: x,
            y_pt: y - edge.width / 2.0,
            width_pt: width,
            height_pt: edge.width,
            colour: edge.colour,
        }));
    }

    /// Draw one vertical border, of the edge's line width and colour, centred on `x`.
    fn vertical(&mut self, x: f64, y: f64, edge: Edge, length: f64) {
        if edge.width <= 0.0 {
            return;
        }
        self.page.push(Item::Rule(Rule {
            x_pt: x - edge.width / 2.0,
            y_pt: y,
            width_pt: edge.width,
            height_pt: length,
            colour: edge.colour,
        }));
    }

    /// Fill in the page counts the body placed, now that the document's own page count is known.
    fn settle(&mut self) {
        let total = self.pages.len().to_string();
        for (page, at) in std::mem::take(&mut self.counted) {
            if let Some(page) = self.pages.get_mut(page.saturating_sub(1)) {
                // The run is shaped again in the faces it is drawn in: the field's cached result was
                // the width it was placed with, and the count is a different number of digits.
                page.restate(self.faces, at, total.clone());
            }
        }
    }

    /// Lay `blocks` in a box of their own at `top`, with the page's own number and count.
    #[expect(
        clippy::too_many_arguments,
        reason = "one box of blocks: what it holds, where it stands, the page it belongs to and the \
                  faces it is drawn with"
    )]
    fn lay_boxed(
        styles: &'a Styles,
        package: &'a Package<'a>,
        section: Section,
        blocks: &[Block],
        top: f64,
        number: usize,
        total: usize,
        faces: &'a Faces,
        ideographs: bool,
        onto: &Page,
    ) -> Self {
        let mut flow = Self::boxed(
            styles,
            package,
            section,
            section.page.left,
            top,
            faces,
            ideographs,
            onto,
        );
        flow.number = number;
        flow.total = total;
        flow.blocks(blocks, section.column());
        flow
    }

    /// Move a box's own items onto `page`, shifted by `shift`, and fold its report into the page's.
    fn carry(page: &mut Page, faces: &Faces, mut flow: Layout<'_>, shift: f64) {
        flow.flush_anchored();
        for item in std::mem::take(&mut flow.page.items) {
            page.push(moved(item, shift));
        }
        page.absorb(faces, flow.page);
    }

    /// Draw the header and the footer each page belongs to, and its footnotes below its body.
    fn furnish(&mut self, furniture: &Furniture, notes: &[(usize, Vec<Block>)]) {
        let styles = self.styles;
        let package = self.package;
        let section = self.section;
        let total = self.pages.len();
        let column = section.column();
        let faces = self.faces;
        let ideographs = self.ideographs;
        for (index, page) in self.pages.iter_mut().enumerate() {
            let number = index + 1;
            let (header, footer) = furniture.of(number);
            if !header.is_empty() {
                let flow = Self::lay_boxed(
                    styles,
                    package,
                    section,
                    header,
                    section.page.header,
                    number,
                    total,
                    faces,
                    ideographs,
                    page,
                );
                Self::carry(page, faces, flow, 0.0);
            }
            if !footer.is_empty() {
                let flow = Self::lay_boxed(
                    styles, package, section, footer, 0.0, number, total, faces, ideographs, page,
                );
                let shift = (section.page.height - section.page.footer) - flow.y;
                Self::carry(page, faces, flow, shift);
            }
            let carried = self.carried.get(index).cloned().unwrap_or_default();
            if carried.is_empty() {
                continue;
            }
            let mut items = Vec::new();
            let mut top = 0.0;
            for id in carried {
                let Some((_, blocks)) = notes.iter().find(|(note, _)| *note == id) else {
                    continue;
                };
                let mut flow = Self::lay_boxed(
                    styles, package, section, blocks, top, number, total, faces, ideographs, page,
                );
                top = flow.y;
                flow.flush_anchored();
                items.extend(std::mem::take(&mut flow.page.items));
                page.absorb(faces, flow.page);
            }
            let shift = (section.page.height - section.page.bottom) - top;
            let rule = shift - NOTE_GAP;
            for item in items {
                page.push(moved(item, shift));
            }
            page.push(Item::Rule(Rule {
                x_pt: section.page.left,
                y_pt: rule,
                width_pt: column * 0.25,
                height_pt: NOTE_RULE,
                colour: [0.0, 0.0, 0.0],
            }));
        }
    }
}

/// How far above a page's footnotes the separator rule stands, in points.
const NOTE_GAP: f64 = 5.0;

/// The thickness of a page's footnote separator rule, in points.
const NOTE_RULE: f64 = 0.5;

/// The faces one line stands on, as each face drawn on it joins: the tallest ascent, the deepest
/// descent and the gap the face that set the ascent states between lines. Each component records
/// the family that set it only when the run that drew that face does not name it; `None` means the
/// component was set by a named face or by the paragraph mark, so no note is owed for it.
struct Union {
    ascent: f64,
    descent: f64,
    gap: f64,
    /// The family that set the ascent, when the run that drew it does not name it.
    ascent_face: Option<String>,
    /// The family that set the gap, when the run that drew it does not name it.
    gap_face: Option<String>,
    /// The family that set the descent, when the run that drew it does not name it.
    descent_face: Option<String>,
}

impl Union {
    fn new(mark: Metrics) -> Self {
        Self {
            ascent: mark.ascent_pt,
            descent: mark.descent_pt,
            gap: mark.line_gap_pt,
            ascent_face: None,
            gap_face: None,
            descent_face: None,
        }
    }

    /// Whether a face of these metrics makes the line taller than the faces already on it.
    fn raises(&self, ascent_pt: f64, descent_pt: f64, gap_pt: f64) -> bool {
        ascent_pt > self.ascent
            || descent_pt > self.descent
            || (ascent_pt >= self.ascent && gap_pt > self.gap)
    }

    /// Join a face to the union; `family` is its family when the run that drew it does not name it.
    fn raise<'a>(
        &mut self,
        ascent_pt: f64,
        descent_pt: f64,
        gap_pt: f64,
        family: impl FnOnce() -> Option<&'a str>,
    ) {
        if !self.raises(ascent_pt, descent_pt, gap_pt) {
            return;
        }
        let family = family().map(str::to_owned);
        if ascent_pt > self.ascent {
            self.ascent = ascent_pt;
            self.ascent_face.clone_from(&family);
            self.gap = gap_pt;
            self.gap_face.clone_from(&family);
        } else if ascent_pt >= self.ascent && gap_pt > self.gap {
            self.gap = gap_pt;
            self.gap_face.clone_from(&family);
        }
        if descent_pt > self.descent {
            self.descent = descent_pt;
            self.descent_face = family;
        }
    }

    /// The family the line's height stands on when the run that drew it does not name it: the face
    /// that set the gap, else the one that set the ascent, else the one that set the descent. A
    /// component's family is `None` when a named face or the mark set it, so the fall-through never
    /// names a face that does not contribute to the height: an unnamed face that set the ascent is
    /// still named when a named face ties that ascent and widens the gap.
    fn standing(&self) -> Option<String> {
        self.gap_face
            .clone()
            .or_else(|| self.ascent_face.clone())
            .or_else(|| self.descent_face.clone())
    }
}

/// The faces a line is drawn in — the mark's, every face its shaped runs draw in and every face a
/// page count on it stands in — as a union, with the family that raised it when a run does not name
/// it.
fn union_faces(
    faces: &Faces,
    runs: &[(Text, f64)],
    counts: &[(Metrics, Option<String>)],
    mark: Metrics,
) -> (f64, f64, f64, Option<String>) {
    let mut union = Union::new(mark);
    for (item, _) in runs {
        for segment in item.drawn.iter().flat_map(|drawn| &drawn.segments) {
            union.raise(
                segment.ascent_pt,
                segment.descent_pt,
                segment.line_gap_pt,
                || faces.unnamed(&item.named, item.bold, item.italic, segment.face),
            );
        }
    }
    for (metrics, family) in counts {
        union.raise(
            metrics.ascent_pt,
            metrics.descent_pt,
            metrics.line_gap_pt,
            || family.as_deref(),
        );
    }
    (union.ascent, union.descent, union.gap, union.standing())
}

/// How tall a line is: the height its faces give it under the paragraph's line rule — never less than
/// the text, the tallest picture or the tallest equation on it.
fn line_height(natural: f64, line: &Line<'_>, format: &ParagraphFormat) -> f64 {
    let rule = match format.line_spacing {
        Some(LineSpacing::Exact(points)) => points,
        Some(LineSpacing::AtLeast(points)) => natural.max(points),
        Some(LineSpacing::Multiple(times)) => natural * times,
        None => natural,
    };
    rule.max(line.tallest)
        .max(line.math_ascent + line.math_descent)
}

/// A line's ascent and descent under the paragraph's spacing rule, from the union of the faces it
/// stands on, and the family that raised the union when a run does not name it.
fn line_reach(
    faces: &Faces,
    runs: &[(Text, f64)],
    counts: &[(Metrics, Option<String>)],
    mark: Metrics,
    line: &Line<'_>,
    format: &ParagraphFormat,
) -> (f64, f64, Option<String>) {
    let (ascent, descent, gap, standing) = union_faces(faces, runs, counts, mark);
    let (ascent, descent) = super::math::reach(
        line_height(ascent + descent + gap, line, format),
        (ascent, descent),
        (line.math_ascent, line.math_descent),
    );
    (ascent, descent, standing)
}

/// One thing drawn, moved down the page by `shift`.
fn moved(mut item: Item, shift: f64) -> Item {
    shifted(&mut item, shift);
    item
}

/// Move one placed thing down the page by `drop`.
fn shifted(item: &mut Item, drop: f64) {
    match item {
        Item::Text(text) => {
            text.baseline_pt += drop;
            if let Some(transform) = &mut text.transform {
                transform.centre_y += drop;
            }
        }
        Item::Rule(rule) => rule.y_pt += drop,
        Item::Path(path) => path.y_pt += drop,
        Item::Image(image) => image.y_pt += drop,
        Item::Shape(shape) => shape.move_by(0.0, drop),
    }
}

impl Table {
    /// The width each column is drawn at, in points: the grid the table states, or — when it states
    /// none — the share of the column it gives itself, divided evenly between its cells. A stated
    /// grid is drawn as stated, whatever width the table also gives beside it.
    fn columns(&self, width: f64) -> Vec<f64> {
        let stated: f64 = self.columns.iter().sum();
        if stated > 0.0 {
            return self.columns.clone();
        }
        let columns = self
            .rows
            .iter()
            .map(|row| row.cells.len())
            .max()
            .unwrap_or(0);
        if columns == 0 {
            return Vec::new();
        }
        let table = self.width.map_or(width, |share| width * share);
        #[expect(
            clippy::cast_precision_loss,
            reason = "a column count is a small whole number, exactly representable"
        )]
        let each = table / columns as f64;
        vec![each; columns]
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::font::set::Metrics;
    use crate::render::{lines_of, pictures_of};
    use std::fmt::Write as _;

    /// [`super::render`] with the default formula input: a Word document holds no formula.
    fn laid_out(parts: &[(String, Vec<u8>)], faces: &Faces) -> Result<Laid, Failure> {
        super::render(parts, faces, &crate::FormulaInput::default())
    }

    /// The section a test document is drawn on: A4 with an inch of margin on every side.
    const SECTION: &str = concat!(
        r#"<w:sectPr><w:pgSz w:w="11906" w:h="16838"/>"#,
        r#"<w:pgMar w:top="1440" w:right="1440" w:bottom="1440" w:left="1440""#,
        r#" w:header="708" w:footer="708"/></w:sectPr>"#,
    );

    /// The declarations every test part states, so each part is namespace-well-formed and a name is
    /// read by the namespace it is in rather than by the prefix the fixture happens to spell.
    const NS: &[(&str, &str)] = &[
        (
            "w",
            "http://schemas.openxmlformats.org/wordprocessingml/2006/main",
        ),
        (
            "r",
            "http://schemas.openxmlformats.org/officeDocument/2006/relationships",
        ),
        ("a", "http://schemas.openxmlformats.org/drawingml/2006/main"),
        (
            "c",
            "http://schemas.openxmlformats.org/drawingml/2006/chart",
        ),
        (
            "m",
            "http://schemas.openxmlformats.org/officeDocument/2006/math",
        ),
        (
            "wp",
            "http://schemas.openxmlformats.org/drawingml/2006/wordprocessingDrawing",
        ),
        (
            "pic",
            "http://schemas.openxmlformats.org/drawingml/2006/picture",
        ),
        (
            "wps",
            "http://schemas.microsoft.com/office/word/2010/wordprocessingShape",
        ),
        (
            "wpg",
            "http://schemas.microsoft.com/office/word/2010/wordprocessingGroup",
        ),
        ("v", "urn:schemas-microsoft-com:vml"),
        ("o", "urn:schemas-microsoft-com:office:office"),
        (
            "mc",
            "http://schemas.openxmlformats.org/markup-compatibility/2006",
        ),
    ];

    /// The [`NS`] declarations the tag text `tag` does not state itself, each with the space before
    /// it.
    fn missing(tag: &str) -> String {
        let mut out = String::new();
        for (prefix, uri) in NS {
            if !tag.contains(&format!("xmlns:{prefix}=")) {
                write!(out, r#" xmlns:{prefix}="{uri}""#).expect("a string is always writable");
            }
        }
        out
    }

    /// A body part holding `blocks`, on the section above, and the rest of the section a test states.
    fn body(blocks: &str, section: &str) -> String {
        format!(
            "<w:document{}><w:body>{blocks}{section}</w:body></w:document>",
            missing("")
        )
    }

    /// A package of the parts a test names. An XML part whose root states no declaration of its own
    /// is given [`NS`], so a fixture states the namespaces its names are read by.
    fn package(parts: &[(&str, &[u8])]) -> Vec<(String, Vec<u8>)> {
        parts
            .iter()
            .map(|(name, bytes)| {
                let bytes = if std::path::Path::new(name)
                    .extension()
                    .is_some_and(|ext| ext.eq_ignore_ascii_case("xml"))
                {
                    declared(bytes)
                } else {
                    bytes.to_vec()
                };
                ((*name).to_string(), bytes)
            })
            .collect()
    }

    /// `bytes` with the [`NS`] declarations its root tag does not state itself, inserted into it.
    fn declared(bytes: &[u8]) -> Vec<u8> {
        let Ok(text) = std::str::from_utf8(bytes) else {
            return bytes.to_vec();
        };
        let Some(at) = text.find('>') else {
            return bytes.to_vec();
        };
        // A root that closes itself states its declarations before the `/`, or the inserted ones
        // would stand after it and the part would be no XML at all.
        let at = if text[..at].ends_with('/') {
            at - 1
        } else {
            at
        };
        format!("{}{}{}", &text[..at], missing(&text[..at]), &text[at..]).into_bytes()
    }

    /// A body part alone, on the standard section.
    fn alone(blocks: &str) -> Vec<(String, Vec<u8>)> {
        package(&[("word/document.xml", body(blocks, SECTION).as_bytes())])
    }

    #[test]
    fn a_page_of_unspaced_text_measures_each_line_a_handful_of_times() {
        // A Chinese paragraph is one word with a break opportunity at every character. A line
        // measures what is left of the paragraph, the break it takes and the opportunity above it
        // that does not fit (page::last_break): three, so the page spends three per line.
        let text = "中华人民共和国成立了这是一个很长的中文段落用于测试断行".repeat(20);
        let laid = laid_out(
            &alone(&format!("<w:p><w:r><w:t>{text}</w:t></w:r></w:p>")),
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
    fn a_table_cell_spends_the_face_choice_of_the_page_it_is_carried_onto() {
        // A cell lays its text out on a page of its own and carries the runs onto the real page, so
        // the work it spent is the real page's: a page of many cells is one page's worth of choosing
        // faces, not a fresh bound for each.
        let table = concat!(
            r#"<w:tbl><w:tblGrid><w:gridCol w:w="4000"/></w:tblGrid>"#,
            r#"<w:tr><w:tc><w:p><w:r><w:t>Alpha</w:t></w:r></w:p></w:tc></w:tr>"#,
            r#"</w:tbl>"#,
        );
        let laid = laid_out(&alone(table), Faces::carried()).expect("it renders");
        assert!(
            laid.pages[0].face_choice_left() < vocabulary().render.items_max_per_page,
            "the cell's text spends the page's own face-choice bound"
        );
    }

    #[test]
    fn a_page_size_that_is_no_finite_number_is_named() {
        // The section states a size this arm cannot draw: the default page is drawn, and the report
        // says which size it stood in for rather than letting the substitution pass in silence.
        let section = concat!(
            r#"<w:sectPr><w:pgSz w:w="1e400" w:h="16838"/>"#,
            r#"<w:pgMar w:top="1440" w:right="1440" w:bottom="1440" w:left="1440"/></w:sectPr>"#,
        );
        let parts = package(&[(
            "word/document.xml",
            body("<w:p><w:r><w:t>Alpha</w:t></w:r></w:p>", section).as_bytes(),
        )]);
        let laid = laid_out(&parts, Faces::carried()).expect("it renders");
        assert!(
            laid.notes
                .iter()
                .any(|line| line.contains("no finite number of points")),
            "{:?}",
            laid.notes
        );
        assert!(laid.unshown.is_empty(), "{:?}", laid.unshown);
    }

    /// The baseline a line at the top of a page's text column has, measured with the face the
    /// document naming no face is drawn in at the size it is drawn at.
    fn first_baseline() -> f64 {
        let size = Font::default().size();
        let metrics = Faces::carried().metrics(&Named::default(), "Alpha", false, false, size);
        let top = 72.0;
        top + metrics.ascent_pt
    }

    /// The height a Word line stands on: the face's own height plus the gap it states.
    fn word_line_height(metrics: Metrics) -> f64 {
        metrics.ascent_pt + metrics.descent_pt + metrics.line_gap_pt
    }

    /// A style table holding the default table style a created document carries, whose cells take
    /// 108 twips of room on each side.
    const STYLES: &str = concat!(
        r"<w:styles><w:docDefaults><w:rPrDefault/><w:pPrDefault/></w:docDefaults>",
        r#"<w:style w:type="table" w:styleId="TableNormal" w:default="true">"#,
        r#"<w:tblPr><w:tblCellMar><w:top w:w="0"/><w:left w:w="108"/>"#,
        r#"<w:bottom w:w="0"/><w:right w:w="108"/></w:tblCellMar></w:tblPr>"#,
        r"</w:style></w:styles>",
    );

    #[test]
    fn a_line_is_as_tall_as_the_tallest_face_drawn_on_it() {
        // The second run is smaller but drawn in a face that reaches higher and lower: the line
        // stands on that face's ascent and descent, not on the largest run's.
        let faces = Faces::of(vec![
            crate::test_support::font::face("Latin Test", "abc")
                .metrics(800, -200, 0)
                .build(),
            crate::test_support::font::face("Arabic Test", "ابت")
                .metrics(2000, -600, 0)
                .build(),
        ]);
        let laid = laid_out(
            &alone(concat!(
                r#"<w:p><w:pPr><w:rPr><w:rFonts w:ascii="Latin Test" w:hAnsi="Latin Test"/>"#,
                r#"<w:sz w:val="40"/></w:rPr></w:pPr>"#,
                r#"<w:r><w:rPr><w:rFonts w:ascii="Latin Test" w:hAnsi="Latin Test"/>"#,
                r#"<w:sz w:val="40"/></w:rPr><w:t>abc</w:t></w:r>"#,
                r#"<w:r><w:rPr><w:rFonts w:cs="Arabic Test"/><w:sz w:val="20"/></w:rPr>"#,
                r#"<w:t>ابت</w:t></w:r></w:p>"#,
                r#"<w:p><w:pPr><w:rPr><w:rFonts w:ascii="Latin Test" w:hAnsi="Latin Test"/>"#,
                r#"<w:sz w:val="40"/></w:rPr></w:pPr>"#,
                r#"<w:r><w:rPr><w:rFonts w:ascii="Latin Test" w:hAnsi="Latin Test"/>"#,
                r#"<w:sz w:val="40"/></w:rPr><w:t>abc</w:t></w:r></w:p>"#,
            )),
            &faces,
        )
        .expect("it renders");
        let lines = lines_of(&laid.pages[0].items);
        assert_eq!(lines.len(), 2, "{lines:?}");
        // At twenty points the Latin face's ascent is sixteen and its descent four; at ten the
        // Arabic face's are twenty and six. The line takes the taller of each, so its baseline stands
        // twenty points below the margin and the line below starts twenty-six lower, at 114. Each run
        // is drawn in the face it names, so the page says nothing about the line.
        assert_eq!(lines[0].y_pt, 92.0);
        assert_eq!(lines[1].y_pt, 114.0);
        assert!(laid.pages[0].notes.is_empty(), "{:?}", laid.pages[0].notes);
    }

    #[test]
    fn a_run_holding_two_scripts_stands_on_the_taller_of_their_faces() {
        // One run, Latin and Han: the text is drawn in two faces, and the line is as tall as the
        // taller of them rather than as the face of its first character.
        let faces = Faces::of(vec![
            crate::test_support::font::face("Latin Test", "abc")
                .metrics(800, -200, 0)
                .build(),
            crate::test_support::font::face("Han Test", "中")
                .metrics(2000, -600, 0)
                .build(),
        ]);
        let laid = laid_out(
            &alone(concat!(
                r#"<w:p><w:pPr><w:rPr><w:rFonts w:ascii="Latin Test" w:hAnsi="Latin Test"/>"#,
                r#"<w:sz w:val="20"/></w:rPr></w:pPr>"#,
                r#"<w:r><w:rPr><w:rFonts w:ascii="Latin Test" w:hAnsi="Latin Test" "#,
                r#"w:eastAsia="Han Test"/><w:sz w:val="20"/></w:rPr><w:t>abc中</w:t></w:r></w:p>"#,
            )),
            &faces,
        )
        .expect("it renders");
        let lines = lines_of(&laid.pages[0].items);
        assert_eq!(lines.len(), 1, "{lines:?}");
        // At ten points the Latin face reaches eight points above the baseline and the Han face
        // twenty, so the line's baseline stands twenty below the top margin.
        assert_eq!(lines[0].y_pt, 92.0);
    }

    #[test]
    fn a_line_that_moves_off_a_full_page_is_measured_in_the_faces_it_draws_in() {
        // A page that holds its item bound shapes its lines all the same: the paragraph mark alone
        // would fit below the break, and the faces the run is drawn in take the line onto the next
        // page, where it is drawn at their height.
        let faces = Faces::of(vec![
            crate::test_support::font::face("Mark Face", "x")
                .metrics(800, -200, 0)
                .build(),
            crate::test_support::font::face("Run Face", "x")
                .metrics(2000, -600, 0)
                .build(),
        ]);
        let styles = Styles::default();
        let parts: Vec<(String, Vec<u8>)> = Vec::new();
        let package = Package::new(&parts);
        let section = Section::of(None);
        let mut layout = Layout::new(&styles, &package, section, &faces, false);
        layout.open();
        for _ in 0..vocabulary().render.items_max_per_page {
            layout.page.push(Item::Rule(Rule {
                x_pt: 0.0,
                y_pt: 0.0,
                width_pt: 1.0,
                height_pt: 1.0,
                colour: [0.0, 0.0, 0.0],
            }));
        }
        layout.at_top = false;
        layout.y = layout.bottom - 10.0;
        let mark = Look {
            font: Font {
                size: Some(10.0),
                ..Font::default()
            },
            named: Named {
                latin: Some("Mark Face".to_owned()),
                ..Named::default()
            },
            ..Look::default()
        };
        let run = Look {
            named: Named {
                latin: Some("Run Face".to_owned()),
                ..Named::default()
            },
            ..mark.clone()
        };
        let left = section.page.left;
        let right = section.page.width - section.page.right;
        let mut line = Line::new(layout.y, left, &mark, &faces, Direction::Ltr);
        line.segments.push((left, "x".to_owned(), run, false));
        layout.flush(&mut line, &ParagraphFormat::default(), &mark, left, right);
        assert_eq!(layout.pages.len(), 1, "the page that was full is closed");
        let Some(Item::Text(text)) = layout.page.items.first() else {
            panic!("the line is drawn on the fresh page");
        };
        // At ten points the run's face reaches twenty points above the baseline and the mark's face
        // eight: the line stands on the face the run is drawn in, from the top of the new page.
        assert_eq!(text.baseline_pt, section.page.top + 20.0);
        assert!(
            layout.page.notes.is_empty(),
            "the run is drawn in the face it names: {:?}",
            layout.page.notes
        );
    }

    #[test]
    fn a_display_equation_leaves_no_empty_line_after_it() {
        // A display paragraph draws its equation on a line of its own; the paragraph after it starts
        // on the next line, one line below the equation rather than two.
        let laid = laid_out(
            &alone(concat!(
                r"<w:p><m:oMathPara><m:oMath><m:r><m:t>a</m:t></m:r></m:oMath></m:oMathPara></w:p>",
                r"<w:p><w:r><w:t>after</w:t></w:r></w:p>",
            )),
            Faces::carried(),
        )
        .expect("it renders");
        let lines = lines_of(&laid.pages[0].items);
        let equation = lines
            .iter()
            .find(|line| line.text.trim() == "a")
            .expect("the equation");
        let after = lines
            .iter()
            .find(|line| line.text.trim() == "after")
            .expect("the word");
        let metrics = Faces::carried().metrics(&Named::default(), "after", false, false, 10.0);
        let line_height = word_line_height(metrics);
        let gap = after.y_pt - equation.y_pt;
        assert!(
            gap >= 0.9 * line_height && gap < 1.5 * line_height,
            "the word follows one line below the equation: {gap} pt against a line of \
             {line_height} pt"
        );
    }

    #[test]
    fn a_display_equation_after_text_keeps_the_gap_above_itself() {
        // A display equation stands at the body's top only when the body's first paragraph states it
        // first: one the paragraph states after its own text keeps the gap the markup puts between an
        // equation and what stands above it, exactly as a deck's own wrap keeps it.
        let laid = laid_out(
            &alone(concat!(
                r"<w:p><w:r><w:t>before</w:t></w:r>",
                r"<m:oMathPara><m:oMath><m:r><m:t>a</m:t></m:r></m:oMath></m:oMathPara></w:p>",
            )),
            Faces::carried(),
        )
        .expect("it renders");
        let lines = lines_of(&laid.pages[0].items);
        let text = lines
            .iter()
            .find(|line| line.text.trim() == "before")
            .expect("the text");
        let equation = lines
            .iter()
            .find(|line| line.text.trim() == "a")
            .expect("the equation");
        let metrics = Faces::carried().metrics(&Named::default(), "before", false, false, 10.0);
        let line_height = word_line_height(metrics);
        let gap = crate::render::math::DISPLAY_GAP * 10.0;
        let below = equation.y_pt - text.y_pt;
        assert!(
            below >= line_height + 0.9 * gap,
            "the equation stands a line and the display gap below the text: {below} pt against a \
             line of {line_height} pt and a gap of {gap} pt"
        );
    }

    #[test]
    fn an_equation_that_draws_nothing_is_counted_and_one_that_states_nothing_is_not() {
        // A phantom is drawn as the space it takes and as nothing else, so an equation holding only
        // one is the one kind a page counts as undrawn. An equation that states nothing at all — an
        // empty `m:oMath`, inline or inside a display paragraph — is no equation: nothing is drawn
        // for it and nothing is named, exactly as an inline one that states nothing is drawn as
        // nothing. Neither takes a line, so a display paragraph holding one beside a real equation
        // draws the page it would draw without it.
        let phantom = concat!(
            r"<m:oMath><m:phant><m:e><m:r><m:t>x</m:t></m:r></m:e></m:phant></m:oMath>",
            r"<m:oMath><m:r><m:t>a</m:t></m:r></m:oMath>",
        );
        let laid = laid_out(
            &alone(&format!(
                concat!(
                    r"<w:p><m:oMathPara>{phantom}</m:oMathPara></w:p>",
                    r"<w:p><m:oMathPara><m:oMath/><m:oMath><m:r><m:t>b</m:t></m:r></m:oMath></m:oMathPara></w:p>",
                ),
                phantom = phantom,
            )),
            Faces::carried(),
        )
        .expect("it renders");
        let alone_laid = laid_out(
            &alone(concat!(
                r"<w:p><m:oMathPara><m:oMath><m:r><m:t>a</m:t></m:r></m:oMath></m:oMathPara></w:p>",
                r"<w:p><m:oMathPara><m:oMath><m:r><m:t>b</m:t></m:r></m:oMath></m:oMathPara></w:p>",
            )),
            Faces::carried(),
        )
        .expect("it renders");
        let page = &laid.pages[0];
        assert_eq!(
            page.unshown.count(UnshownKind::Equation),
            1,
            "the equation that draws nothing is counted, and the one that states nothing is not: {:?}",
            page.unshown.drawn()
        );
        assert_eq!(
            lines_of(&page.items),
            lines_of(&alone_laid.pages[0].items),
            "the equations that draw nothing take no line"
        );
    }

    #[test]
    fn a_paragraph_is_one_line_at_the_page_s_own_margin() {
        let laid = laid_out(
            &alone(r"<w:p><w:r><w:t>Hello</w:t></w:r></w:p>"),
            Faces::carried(),
        )
        .expect("it renders");
        assert_eq!(laid.pages.len(), 1);
        let page = &laid.pages[0];
        assert!((page.width_pt - 595.3).abs() < 0.01, "{}", page.width_pt);
        assert!((page.height_pt - 841.9).abs() < 0.01, "{}", page.height_pt);
        let lines = lines_of(&page.items);
        assert_eq!(lines.len(), 1, "{lines:?}");
        assert_eq!(lines[0].text, "Hello");
        assert!((lines[0].x_pt - 72.0).abs() < 0.01, "{}", lines[0].x_pt);
        assert!((lines[0].size_pt - 10.0).abs() < 0.01);
        let baseline = first_baseline();
        assert!(
            (lines[0].y_pt - baseline).abs() < 0.01,
            "{} is not {baseline}",
            lines[0].y_pt
        );
        assert!(!page.items.is_empty());
    }

    /// The first run on a page, which every test below that reads one places first.
    fn first_run(page: &Page) -> &Text {
        page.items
            .iter()
            .find_map(|item| match item {
                Item::Text(text) => Some(text),
                _ => None,
            })
            .expect("the page holds a run")
    }

    /// The shapes drawn in `items`, in order.
    fn shapes_of(items: &[Item]) -> Vec<&page::Shape> {
        items
            .iter()
            .filter_map(|item| match item {
                Item::Shape(shape) => Some(shape),
                _ => None,
            })
            .collect()
    }

    #[test]
    fn a_paragraph_stating_bidi_zero_is_drawn_left_to_right_over_hebrew_text() {
        // `w:bidi w:val="0"` states a left-to-right paragraph, which is not the same as stating
        // nothing: a paragraph that states nothing runs the way its first strong character does, and
        // this one's is Hebrew. A left-to-right paragraph is placed from the column's left edge; a
        // right-to-left one is mirrored across it, so the two stand at opposite ends of the page.
        let stated = laid_out(
            &alone(concat!(
                r#"<w:p><w:pPr><w:bidi w:val="0"/></w:pPr>"#,
                r"<w:r><w:t>שלום</w:t></w:r></w:p>",
            )),
            Faces::carried(),
        )
        .expect("it renders");
        let lines = lines_of(&stated.pages[0].items);
        assert_eq!(lines.len(), 1, "{lines:?}");
        assert!(
            (lines[0].x_pt - 72.0).abs() < 0.01,
            "the line stands at the column's left edge: {}",
            lines[0].x_pt
        );

        // The same paragraph stating nothing runs the way its characters do, which is what makes the
        // statement above the thing that placed it.
        let silent = laid_out(
            &alone(r"<w:p><w:r><w:t>שלום</w:t></w:r></w:p>"),
            Faces::carried(),
        )
        .expect("it renders");
        let lines = lines_of(&silent.pages[0].items);
        assert!(
            lines[0].x_pt > 300.0,
            "a paragraph that states nothing is mirrored: {}",
            lines[0].x_pt
        );
    }

    /// A theme part stating the two faces a test's font scheme names.
    const THEME: &str = concat!(
        r#"<a:theme xmlns:a="http://schemas.openxmlformats.org/drawingml/2006/main">"#,
        r#"<a:themeElements><a:fontScheme name="Test">"#,
        r#"<a:majorFont><a:latin typeface="Noto Sans Georgian"/></a:majorFont>"#,
        r#"<a:minorFont><a:latin typeface="DejaVu Sans"/></a:minorFont>"#,
        r"</a:fontScheme></a:themeElements></a:theme>",
    );

    #[test]
    fn a_theme_reference_is_read_from_the_theme_s_font_scheme() {
        // The theme's two font sets stand inside its font scheme, which is where the format puts
        // them: a document whose default face is the theme's minor Latin one is drawn in the face the
        // theme states, not in the engine's own default.
        let styles = concat!(
            r"<w:styles><w:docDefaults><w:rPrDefault><w:rPr>",
            r#"<w:rFonts w:asciiTheme="minorHAnsi" w:hAnsiTheme="minorHAnsi"/>"#,
            r"</w:rPr></w:rPrDefault></w:docDefaults></w:styles>",
        );
        let parts = package(&[
            (
                "word/document.xml",
                body(r"<w:p><w:r><w:t>Alpha</w:t></w:r></w:p>", SECTION).as_bytes(),
            ),
            ("word/styles.xml", styles.as_bytes()),
            ("word/theme/theme1.xml", THEME.as_bytes()),
        ]);
        let laid = laid_out(&parts, Faces::carried()).expect("it renders");
        assert_eq!(laid.pages[0].faces, vec!["DejaVu Sans".to_string()]);
    }

    #[test]
    fn an_east_asian_theme_reference_takes_the_theme_s_face_for_the_script() {
        // A Word run states its Chinese face by reference — `w:eastAsiaTheme="minorEastAsia"` — and
        // the theme names that face under `a:font script="Hans"` rather than under `a:ea`, which it
        // leaves empty. Reading the script entry is what draws the run in the face the document
        // names instead of in the Latin default.
        let theme = concat!(
            r#"<a:theme xmlns:a="http://schemas.openxmlformats.org/drawingml/2006/main">"#,
            r#"<a:themeElements><a:fontScheme name="Test">"#,
            r#"<a:majorFont><a:latin typeface="Noto Sans Georgian"/></a:majorFont>"#,
            r#"<a:minorFont><a:ea typeface=""/><a:font script="Hans" typeface="Fixture Han"/>"#,
            r#"</a:minorFont></a:fontScheme></a:themeElements></a:theme>"#,
        );
        let blocks = concat!(
            r#"<w:p><w:r><w:rPr><w:rFonts w:eastAsiaTheme="minorEastAsia"/></w:rPr>"#,
            r"<w:t>漢</w:t></w:r></w:p>",
        );
        let parts = package(&[
            ("word/document.xml", body(blocks, SECTION).as_bytes()),
            ("word/theme/theme1.xml", theme.as_bytes()),
        ]);
        // The face the theme names draws the character, so the page's own list says which face the
        // run was drawn in: the script's, not the theme's empty East Asian slot.
        let faces = Faces::of(vec![
            crate::test_support::font::Builder::new("Fixture Han")
                .glyph(1, 500, &crate::test_support::font::SQUARE_OUTLINE)
                .map('漢', 1)
                .build(),
        ]);
        let laid = laid_out(&parts, &faces).expect("it renders");
        assert_eq!(laid.pages[0].faces, vec!["Fixture Han".to_string()]);
    }

    #[test]
    fn a_kerning_size_is_a_threshold_rather_than_a_switch() {
        // `w:kern` names the smallest size a run is kerned at, in half-points: `w:val="24"` is twelve
        // points, so a ten-point run is drawn unkerned and a sixteen-point one is kerned. The words
        // are a pair the carried face kerns, so the two widths differ by more than rounding.
        let width = |size: &str, kern: &str| {
            let blocks = format!(
                r#"<w:p><w:r><w:rPr><w:sz w:val="{size}"/>{kern}</w:rPr><w:t>AVATAR</w:t></w:r></w:p>"#
            );
            let laid = laid_out(&alone(&blocks), Faces::carried()).expect("it renders");
            first_run(&laid.pages[0])
                .width_pt
                .expect("the run is shaped")
        };
        let small = width("20", r#"<w:kern w:val="24"/>"#);
        let small_plain = width("20", "");
        assert!(
            (small - small_plain).abs() < 1e-9,
            "a run below the stated size is not kerned: {small} against {small_plain}"
        );
        let large = width("32", r#"<w:kern w:val="24"/>"#);
        let large_plain = width("32", "");
        assert!(
            large < large_plain - 0.01,
            "a run at or above the stated size is kerned: {large} against {large_plain}"
        );

        // `w:val="0"` states no kerning at all, at any size.
        let off = width("32", r#"<w:kern w:val="0"/>"#);
        assert!(
            (off - large_plain).abs() < 1e-9,
            "a stated zero is no kerning: {off} against {large_plain}"
        );
    }

    /// The style table a test states the paragraph mark's face in: the document's own default face,
    /// which every paragraph's mark is drawn in when its runs state nothing else.
    const MARK_STYLES: &str = concat!(
        r"<w:styles><w:docDefaults><w:rPrDefault><w:rPr>",
        r#"<w:rFonts w:ascii="Noto Sans" w:hAnsi="Noto Sans"/>"#,
        r"</w:rPr></w:rPrDefault></w:docDefaults></w:styles>",
    );

    #[test]
    fn a_same_size_run_in_another_face_grows_the_line() {
        // The line's height and descent are the tallest of the faces its runs are drawn with, not the
        // paragraph mark's: the Arabic face reaches further above and below the baseline than the
        // mark's does, so a run stating it at the mark's own size still lifts the line's baseline
        // below it. The run below states the Arabic face for the complex slot and nothing else, so
        // the mark's own face is what the line would be measured at without the run's statement.
        let blocks = concat!(
            r#"<w:p><w:r><w:rPr><w:rFonts w:cs="Noto Sans Arabic"/></w:rPr>"#,
            r"<w:t>مرحبا</w:t></w:r></w:p>",
        );
        let parts = package(&[
            ("word/document.xml", body(blocks, SECTION).as_bytes()),
            ("word/styles.xml", MARK_STYLES.as_bytes()),
        ]);
        let laid = laid_out(&parts, Faces::carried()).expect("it renders");
        let lines = lines_of(&laid.pages[0].items);
        assert_eq!(lines.len(), 1, "{lines:?}");
        let arabic = Faces::carried().metrics(
            &Named {
                complex: Some("Noto Sans Arabic".to_string()),
                ..Named::default()
            },
            "مرحبا",
            false,
            false,
            10.0,
        );
        let top = 72.0;
        let baseline = top + arabic.ascent_pt;
        assert!(
            (lines[0].y_pt - baseline).abs() < 0.01,
            "the line's baseline is the taller face's: {} is not {baseline}",
            lines[0].y_pt
        );
    }

    #[test]
    fn a_line_set_by_a_face_the_run_does_not_name_says_so() {
        // The paragraph mark names the Latin face, which cannot draw Arabic, and the run names that
        // same face for the complex slot at a size that makes it the tallest thing on the line. The
        // line's height is the Arabic face's — taller than the mark's — so the page says which face
        // it stands on instead of leaving the extra height unexplained. A paragraph whose run and
        // mark name one face that draws its text stands on its own face and says nothing.
        let blocks = concat!(
            r#"<w:p><w:r><w:rPr><w:rFonts w:cs="Noto Sans"/><w:sz w:val="28"/></w:rPr>"#,
            r"<w:t>مرحبا</w:t></w:r></w:p>",
        );
        let parts = package(&[
            ("word/document.xml", body(blocks, SECTION).as_bytes()),
            ("word/styles.xml", MARK_STYLES.as_bytes()),
        ]);
        let laid = laid_out(&parts, Faces::carried()).expect("it renders");
        let arabic = Faces::carried().metrics(
            &Named {
                complex: Some("Noto Sans Arabic".to_string()),
                ..Named::default()
            },
            "مرحبا",
            false,
            false,
            14.0,
        );
        let mark = Faces::carried().metrics(
            &Named {
                latin: Some("Noto Sans".to_string()),
                ..Named::default()
            },
            "Alpha",
            false,
            false,
            14.0,
        );
        assert!(
            arabic.text_height_pt > mark.text_height_pt,
            "the face the line stands on is the taller one: {arabic:?} against {mark:?}"
        );
        assert_eq!(
            laid.pages[0].notes,
            ["a line stands on Noto Sans Arabic's height, which the run does not name"]
        );
        let lines = lines_of(&laid.pages[0].items);
        assert_eq!(lines.len(), 1, "{lines:?}");
        let baseline = 72.0 + arabic.text_height_pt - arabic.descent_pt;
        assert!(
            (lines[0].y_pt - baseline).abs() < 0.01,
            "the line's baseline is the face it stands on: {} is not {baseline}",
            lines[0].y_pt
        );

        // The same paragraph with the run naming the face that draws it: the line stands on the face
        // its text names, so there is nothing to say.
        let own = package(&[
            (
                "word/document.xml",
                body(
                    r#"<w:p><w:r><w:rPr><w:rFonts w:cs="Noto Sans Arabic"/><w:sz w:val="28"/></w:rPr><w:t>مرحبا</w:t></w:r></w:p>"#,
                    SECTION,
                )
                .as_bytes(),
            ),
            ("word/styles.xml", MARK_STYLES.as_bytes()),
        ]);
        let laid = laid_out(&own, Faces::carried()).expect("it renders");
        assert!(laid.pages[0].notes.is_empty(), "{:?}", laid.pages[0].notes);
    }

    #[test]
    fn a_line_set_by_a_deeper_descent_or_a_wider_gap_says_which_face_it_stands_on() {
        // The run names the face it asks for, which cannot draw its character, and the face that
        // draws it reaches no higher — the same ascent — but lower below the baseline or wider
        // between lines. The line stands on that face and the page says so.
        let faces = Faces::of(vec![
            crate::test_support::font::face("Named Test", "a")
                .metrics(800, -200, 0)
                .build(),
            crate::test_support::font::face("Deep Test", "b")
                .metrics(800, -400, 0)
                .build(),
            crate::test_support::font::face("Gap Test", "c")
                .metrics(800, -200, 200)
                .build(),
        ]);
        for (character, height) in [("b", "Deep Test"), ("c", "Gap Test")] {
            let blocks = format!(
                concat!(
                    r#"<w:p><w:pPr><w:rPr><w:rFonts w:ascii="Named Test" w:hAnsi="Named Test"/>"#,
                    r#"<w:sz w:val="20"/></w:rPr></w:pPr>"#,
                    r#"<w:r><w:rPr><w:rFonts w:ascii="Named Test" w:hAnsi="Named Test"/>"#,
                    r#"<w:sz w:val="20"/></w:rPr><w:t>{character}</w:t></w:r></w:p>"#,
                ),
                character = character
            );
            let laid = laid_out(&alone(&blocks), &faces).expect("it renders");
            assert_eq!(
                laid.pages[0].notes,
                [format!(
                    "a line stands on {height}'s height, which the run does not name"
                )],
                "the face that raised the line is named: {:?}",
                laid.pages[0].notes
            );
        }
    }

    #[test]
    fn a_line_whose_tallest_face_is_named_does_not_name_the_face_it_superseded() {
        // The line first draws in a face its run does not name, then a later run draws it in a face
        // it names whose ascent and descent both exceed it: the unnamed face no longer contributes
        // to the line's height, so the page does not say the line stands on it.
        let faces = Faces::of(vec![
            crate::test_support::font::face("Named Test", "a")
                .metrics(800, -200, 0)
                .build(),
            crate::test_support::font::face("Fallback Face", "b")
                .metrics(1000, -300, 0)
                .build(),
            crate::test_support::font::face("Tall Face", "c")
                .metrics(1500, -600, 0)
                .build(),
        ]);
        let blocks = concat!(
            r#"<w:p><w:pPr><w:rPr><w:rFonts w:ascii="Named Test" w:hAnsi="Named Test"/>"#,
            r#"<w:sz w:val="20"/></w:rPr></w:pPr>"#,
            r#"<w:r><w:rPr><w:rFonts w:ascii="Named Test" w:hAnsi="Named Test"/>"#,
            r#"<w:sz w:val="20"/></w:rPr><w:t>b</w:t></w:r>"#,
            r#"<w:r><w:rPr><w:rFonts w:ascii="Tall Face" w:hAnsi="Tall Face"/>"#,
            r#"<w:sz w:val="20"/></w:rPr><w:t>c</w:t></w:r></w:p>"#,
        );
        let laid = laid_out(&alone(blocks), &faces).expect("it renders");
        assert!(
            laid.pages[0].notes.is_empty(),
            "no face the run does not name sets the line's height: {:?}",
            laid.pages[0].notes
        );
        let lines = lines_of(&laid.pages[0].items);
        assert_eq!(lines.len(), 1, "{lines:?}");
        assert!(
            (lines[0].y_pt - (72.0 + 15.0)).abs() < 0.01,
            "the line stands on Tall Face's ascent: {:?}",
            lines[0]
        );
    }

    #[test]
    fn a_tied_ascent_whose_wider_gap_raises_the_line_names_the_wider_face() {
        // Two faces the runs do not name reach the same ascent; the second states the wider gap and
        // is what raised the line, so the page names it rather than the face that set the ascent.
        let faces = Faces::of(vec![
            crate::test_support::font::face("Named Test", "a")
                .metrics(800, -200, 0)
                .build(),
            crate::test_support::font::face("First Face", "b")
                .metrics(1000, -200, 0)
                .build(),
            crate::test_support::font::face("Wide Face", "c")
                .metrics(1000, -200, 200)
                .build(),
        ]);
        let blocks = concat!(
            r#"<w:p><w:pPr><w:rPr><w:rFonts w:ascii="Named Test" w:hAnsi="Named Test"/>"#,
            r#"<w:sz w:val="20"/></w:rPr></w:pPr>"#,
            r#"<w:r><w:rPr><w:rFonts w:ascii="Named Test" w:hAnsi="Named Test"/>"#,
            r#"<w:sz w:val="20"/></w:rPr><w:t>b</w:t></w:r>"#,
            r#"<w:r><w:rPr><w:rFonts w:ascii="Named Test" w:hAnsi="Named Test"/>"#,
            r#"<w:sz w:val="20"/></w:rPr><w:t>c</w:t></w:r></w:p>"#,
        );
        let laid = laid_out(&alone(blocks), &faces).expect("it renders");
        assert_eq!(
            laid.pages[0].notes,
            ["a line stands on Wide Face's height, which the run does not name"],
            "the face whose gap raised the line is named: {:?}",
            laid.pages[0].notes
        );
    }

    #[test]
    fn a_named_face_widening_the_gap_leaves_the_unnamed_ascent_face_named() {
        // An unnamed fallback sets the line's ascent, then a named face ties that ascent and widens
        // the gap: the line's ascent is still the unnamed face's, so the page names it.
        let faces = Faces::of(vec![
            crate::test_support::font::face("Named Test", "a")
                .metrics(800, -200, 0)
                .build(),
            crate::test_support::font::face("Fallback Face", "b")
                .metrics(1000, -200, 0)
                .build(),
            crate::test_support::font::face("Wide Named", "c")
                .metrics(1000, -200, 200)
                .build(),
        ]);
        let blocks = concat!(
            r#"<w:p><w:pPr><w:rPr><w:rFonts w:ascii="Named Test" w:hAnsi="Named Test"/>"#,
            r#"<w:sz w:val="20"/></w:rPr></w:pPr>"#,
            r#"<w:r><w:rPr><w:rFonts w:ascii="Named Test" w:hAnsi="Named Test"/>"#,
            r#"<w:sz w:val="20"/></w:rPr><w:t>b</w:t></w:r>"#,
            r#"<w:r><w:rPr><w:rFonts w:ascii="Wide Named" w:hAnsi="Wide Named"/>"#,
            r#"<w:sz w:val="20"/></w:rPr><w:t>c</w:t></w:r></w:p>"#,
        );
        let laid = laid_out(&alone(blocks), &faces).expect("it renders");
        assert_eq!(
            laid.pages[0].notes,
            ["a line stands on Fallback Face's height, which the run does not name"],
            "the unnamed face setting the ascent is still named: {:?}",
            laid.pages[0].notes
        );
    }

    #[test]
    fn a_line_holding_a_page_count_is_as_tall_as_the_counts_face() {
        // A `NUMPAGES` field stands on its line empty and is restated once the pages are settled:
        // the line's height counts the face the count draws in as any run's is counted.
        let blocks = concat!(
            r#"<w:p><w:r><w:t xml:space="preserve">Page </w:t></w:r>"#,
            r#"<w:r><w:fldChar w:fldCharType="begin"/></w:r>"#,
            r"<w:r><w:instrText>NUMPAGES</w:instrText></w:r>",
            r#"<w:r><w:rPr><w:sz w:val="48"/></w:rPr><w:fldChar w:fldCharType="separate"/></w:r>"#,
            r#"<w:r><w:fldChar w:fldCharType="end"/></w:r></w:p>"#,
        );
        let laid = laid_out(&alone(blocks), Faces::carried()).expect("it renders");
        let lines = lines_of(&laid.pages[0].items);
        assert_eq!(lines.len(), 1, "{lines:?}");
        let counted = Faces::carried().metrics(&Named::default(), "", false, false, 24.0);
        let baseline = 72.0 + counted.ascent_pt;
        assert!(
            (lines[0].y_pt - baseline).abs() < 0.01,
            "the line's baseline is the count's face's: {} is not {baseline}",
            lines[0].y_pt
        );
    }

    #[test]
    fn a_page_count_filled_in_after_its_line_moves_what_follows_it() {
        // A body `NUMPAGES` field is placed empty, because the page count is not known while the body
        // is being laid out, and filled in once the pages are settled. The runs after it were placed
        // against the empty width, so they move by the count's own width and the count stands between
        // them on the line's own baseline rather than over the word beside it.
        let blocks = concat!(
            r"<w:p><w:r><w:t>Page </w:t></w:r>",
            r#"<w:r><w:fldChar w:fldCharType="begin"/></w:r>"#,
            r"<w:r><w:instrText>NUMPAGES</w:instrText></w:r>",
            r#"<w:r><w:fldChar w:fldCharType="separate"/></w:r>"#,
            r#"<w:r><w:fldChar w:fldCharType="end"/></w:r>"#,
            r#"<w:r><w:t xml:space="preserve"> of all</w:t></w:r></w:p>"#,
        );
        let laid = laid_out(&alone(blocks), Faces::carried()).expect("it renders");
        let runs: Vec<&Text> = laid.pages[0]
            .items
            .iter()
            .filter_map(|item| match item {
                Item::Text(text) => Some(text),
                _ => None,
            })
            .collect();
        let count = runs
            .iter()
            .find(|text| text.text == "1")
            .expect("the count is filled in");
        let after = runs
            .iter()
            .find(|text| text.text.contains("of"))
            .unwrap_or_else(|| panic!("the word after the count is drawn: {runs:?}"));
        let width = count.width_pt.expect("the count is shaped");
        assert!(
            after.x_pt >= count.x_pt + width - 1e-9,
            "the word after the count starts past it: {} against {}",
            after.x_pt,
            count.x_pt + width
        );
        assert!(
            (count.baseline_pt - after.baseline_pt).abs() < 1e-9,
            "the count stands on the line's own baseline: {} against {}",
            count.baseline_pt,
            after.baseline_pt
        );
    }

    #[test]
    fn a_page_break_in_a_paragraph_starts_the_next_page() {
        let laid = laid_out(
            &alone(concat!(
                r"<w:p><w:r><w:t>First</w:t></w:r></w:p>",
                r#"<w:p><w:r><w:br w:type="page"/></w:r></w:p>"#,
                r"<w:p><w:r><w:t>Second</w:t></w:r></w:p>",
            )),
            Faces::carried(),
        )
        .expect("it renders");
        assert_eq!(laid.pages.len(), 2);
        assert_eq!(lines_of(&laid.pages[0].items)[0].text, "First");
        assert_eq!(lines_of(&laid.pages[1].items)[0].text, "Second");
    }

    #[test]
    fn a_table_draws_its_cells_and_its_borders() {
        let table = concat!(
            r#"<w:tbl><w:tblPr><w:tblW w:type="pct" w:w="5000"/><w:tblBorders>"#,
            r#"<w:top w:val="single" w:sz="4"/><w:left w:val="single" w:sz="4"/>"#,
            r#"<w:bottom w:val="single" w:sz="4"/><w:right w:val="single" w:sz="4"/>"#,
            r#"<w:insideH w:val="single" w:sz="4"/><w:insideV w:val="single" w:sz="4"/>"#,
            r"</w:tblBorders></w:tblPr><w:tblGrid>",
            r#"<w:gridCol w:w="4513"/><w:gridCol w:w="4513"/></w:tblGrid>"#,
            r"<w:tr><w:tc><w:p><w:r><w:t>Left</w:t></w:r></w:p></w:tc>",
            r"<w:tc><w:p><w:r><w:t>Right</w:t></w:r></w:p></w:tc></w:tr></w:tbl>",
        );
        let parts = package(&[
            ("word/document.xml", body(table, SECTION).as_bytes()),
            ("word/styles.xml", STYLES.as_bytes()),
        ]);
        let laid = laid_out(&parts, Faces::carried()).expect("it renders");
        let page = &laid.pages[0];
        let lines = lines_of(&page.items);
        assert_eq!(lines.len(), 1, "{lines:?}");
        assert_eq!(lines[0].text, "Left Right");
        // The cells start at the table's own left edge plus the default style's 108-twip margin.
        assert!((lines[0].x_pt - 77.4).abs() < 0.01, "{}", lines[0].x_pt);
        let rules: Vec<&Rule> = page
            .items
            .iter()
            .filter_map(|item| match item {
                Item::Rule(rule) => Some(rule),
                _ => None,
            })
            .collect();
        assert!(
            rules
                .iter()
                .any(|rule| (rule.height_pt - 0.5).abs() < 0.001 && rule.width_pt > 200.0),
            "a horizontal border of half a point across the cells"
        );
        assert!(
            rules
                .iter()
                .any(|rule| (rule.width_pt - 0.5).abs() < 0.001 && rule.height_pt > 5.0),
            "a vertical border of half a point down the row"
        );
    }

    #[test]
    fn a_merged_cell_spans_the_columns_it_covers() {
        let table = concat!(
            r#"<w:tbl><w:tblPr><w:tblW w:type="pct" w:w="5000"/></w:tblPr><w:tblGrid>"#,
            r#"<w:gridCol w:w="2000"/><w:gridCol w:w="2000"/><w:gridCol w:w="2000"/>"#,
            r"</w:tblGrid><w:tr>",
            r#"<w:tc><w:tcPr><w:gridSpan w:val="2"/></w:tcPr><w:p><w:r><w:t>Wide</w:t></w:r></w:p></w:tc>"#,
            r"<w:tc><w:p><w:r><w:t>Third</w:t></w:r></w:p></w:tc>",
            r"</w:tr></w:tbl>",
        );
        let parts = package(&[
            ("word/document.xml", body(table, SECTION).as_bytes()),
            ("word/styles.xml", STYLES.as_bytes()),
        ]);
        let laid = laid_out(&parts, Faces::carried()).expect("it renders");
        let page = &laid.pages[0];
        assert_eq!(lines_of(&page.items).len(), 1);
        let third = page
            .items
            .iter()
            .find_map(|item| match item {
                Item::Text(text) if text.text == "Third" => Some(text.x_pt),
                _ => None,
            })
            .expect("the third cell's word is drawn");
        // The cell after a two-column merge starts at the third column's own left edge, not the
        // second's: two 2000-twip columns plus the default style's 108-twip cell margin.
        let expected = 72.0 + 2000.0 / 20.0 * 2.0 + 108.0 / 20.0;
        assert!(
            (third - expected).abs() < 0.01,
            "the third cell starts at {third} rather than {expected}"
        );
    }

    /// A drawing that embeds the picture `embed` at the stated EMUs.
    fn drawing(cx: &str, cy: &str, embed: &str) -> String {
        format!(
            concat!(
                r#"<w:drawing><wp:inline><wp:extent cx="{}" cy="{}"/><a:graphic>"#,
                r#"<a:graphicData uri="http://schemas.openxmlformats.org/drawingml/2006/picture">"#,
                r#"<pic:pic><pic:blipFill><a:blip r:embed="{}"/></pic:blipFill></pic:pic>"#,
                r"</a:graphicData></a:graphic></wp:inline></w:drawing>",
            ),
            cx, cy, embed
        )
    }

    /// A paragraph holding a drawing that anchors the chart part `embed` names.
    fn chart(embed: &str) -> String {
        format!(
            concat!(
                r#"<w:p><w:r><w:drawing><wp:inline>"#,
                r#"<wp:extent cx="914400" cy="457200"/><a:graphic><a:graphicData "#,
                r#"uri="http://schemas.openxmlformats.org/drawingml/2006/chart">"#,
                r#"<c:chart r:id="{}"/></a:graphicData></a:graphic>"#,
                r"</wp:inline></w:drawing></w:r></w:p>",
            ),
            embed
        )
    }

    /// A relationship list of the targets a test names, each under its own id.
    fn relationships(pairs: &[(&str, &str)]) -> String {
        use std::fmt::Write as _;
        let mut entries = String::new();
        for (id, target) in pairs {
            write!(
                entries,
                concat!(
                    r#"<Relationship Id="{id}" "#,
                    r#"Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/image" "#,
                    r#"Target="{target}"/>"#,
                ),
                id = id,
                target = target
            )
            .expect("a string is always writable");
        }
        format!(
            r#"<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships">{entries}</Relationships>"#
        )
    }

    #[test]
    fn an_inline_picture_is_drawn_at_its_stated_size() {
        let picture = crate::test_support::build::png();
        let blocks = format!(
            r"<w:p><w:r>{}</w:r></w:p>",
            drawing("914400", "457200", "rIdMedia0")
        );
        let parts = package(&[
            ("word/document.xml", body(&blocks, SECTION).as_bytes()),
            (
                "word/_rels/document.xml.rels",
                relationships(&[("rIdMedia0", "media/picture.png")]).as_bytes(),
            ),
            ("word/media/picture.png", &picture),
        ]);
        let laid = laid_out(&parts, Faces::carried()).expect("it renders");
        let page = &laid.pages[0];
        let pictures = pictures_of(&page.items);
        assert_eq!(pictures.len(), 1);
        assert!((pictures[0].x_pt - 72.0).abs() < 0.01);
        assert!((pictures[0].y_pt - 72.0).abs() < 0.01);
        assert!(
            (pictures[0].width_pt - 72.0).abs() < 0.01,
            "{}",
            pictures[0].width_pt
        );
        assert!(
            (pictures[0].height_pt - 36.0).abs() < 0.01,
            "{}",
            pictures[0].height_pt
        );
        assert_eq!(lines_of(&page.items), Vec::new());
        assert_eq!(page.unshown.drawn(), Vec::<String>::new());
    }

    /// A drawing anchored at `horizontal` and `vertical` EMU from the stated reference.
    fn anchored(cx: &str, cy: &str, embed: &str, relative: &str, x: &str, y: &str) -> String {
        format!(
            concat!(
                r#"<w:drawing><wp:anchor><wp:simplePos x="0" y="0"/>"#,
                r#"<wp:positionH relativeFrom="{relative}"><wp:posOffset>{x}</wp:posOffset></wp:positionH>"#,
                r#"<wp:positionV relativeFrom="{relative}"><wp:posOffset>{y}</wp:posOffset></wp:positionV>"#,
                r#"<wp:extent cx="{cx}" cy="{cy}"/><a:graphic>"#,
                r#"<a:graphicData uri="http://schemas.openxmlformats.org/drawingml/2006/picture">"#,
                r#"<pic:pic><pic:blipFill><a:blip r:embed="{embed}"/></pic:blipFill></pic:pic>"#,
                r"</a:graphicData></a:graphic></wp:anchor></w:drawing>",
            ),
            relative = relative,
            x = x,
            y = y,
            cx = cx,
            cy = cy,
            embed = embed,
        )
    }

    /// A DrawingML WordprocessingShape drawing anchored at `x`/`y` EMU from the page, with `attrs`
    /// on `wp:anchor`.
    fn anchored_wps(attrs: &str, cx: &str, cy: &str, x: &str, y: &str, shape: &str) -> String {
        let open = if attrs.is_empty() {
            "<wp:anchor>".to_string()
        } else {
            format!("<wp:anchor {attrs}>")
        };
        format!(
            concat!(
                r#"<w:drawing>{open}<wp:simplePos x="0" y="0"/>"#,
                r#"<wp:positionH relativeFrom="page"><wp:posOffset>{x}</wp:posOffset></wp:positionH>"#,
                r#"<wp:positionV relativeFrom="page"><wp:posOffset>{y}</wp:posOffset></wp:positionV>"#,
                r#"<wp:extent cx="{cx}" cy="{cy}"/><a:graphic>"#,
                r#"<a:graphicData uri="http://schemas.microsoft.com/office/word/2010/wordprocessingShape">"#,
                r#"{shape}</a:graphicData></a:graphic></wp:anchor></w:drawing>"#,
            ),
            open = open,
            x = x,
            y = y,
            cx = cx,
            cy = cy,
            shape = shape,
        )
    }

    /// An inline DrawingML WordprocessingShape drawing of the stated EMUs.
    fn inline_wps(cx: &str, cy: &str, shape: &str) -> String {
        format!(
            concat!(
                r#"<w:drawing><wp:inline><wp:extent cx="{cx}" cy="{cy}"/><a:graphic>"#,
                r#"<a:graphicData uri="http://schemas.microsoft.com/office/word/2010/wordprocessingShape">"#,
                r#"{shape}</a:graphicData></a:graphic></wp:inline></w:drawing>"#,
            ),
            cx = cx,
            cy = cy,
            shape = shape,
        )
    }

    #[test]
    fn an_anchored_picture_is_drawn_at_its_anchor() {
        let picture = crate::test_support::build::png();
        let blocks = format!(
            r"<w:p><w:r><w:t>Before</w:t></w:r></w:p><w:p><w:r>{}</w:r></w:p>",
            anchored("914400", "457200", "rIdMedia0", "page", "3600000", "720000")
        );
        let parts = package(&[
            ("word/document.xml", body(&blocks, SECTION).as_bytes()),
            (
                "word/_rels/document.xml.rels",
                relationships(&[("rIdMedia0", "media/picture.png")]).as_bytes(),
            ),
            ("word/media/picture.png", &picture),
        ]);
        let laid = laid_out(&parts, Faces::carried()).expect("it renders");
        let pictures = pictures_of(&laid.pages[0].items);
        assert_eq!(pictures.len(), 1, "{pictures:?}");
        assert!(
            (pictures[0].x_pt - 283.46).abs() < 0.01,
            "{}",
            pictures[0].x_pt
        );
        assert!(
            (pictures[0].y_pt - 56.69).abs() < 0.01,
            "{}",
            pictures[0].y_pt
        );
        assert!(
            laid.pages[0].stated.is_empty(),
            "{:?}",
            laid.pages[0].stated
        );
    }

    #[test]
    fn an_anchored_equation_is_drawn_at_its_anchor() {
        // An equation a floating drawing holds is drawn where the anchor puts it, not inline in the
        // paragraph the drawing stands in: the frame's own position is what the page states.
        let drawing = concat!(
            r#"<w:drawing><wp:anchor><wp:simplePos x="0" y="0"/>"#,
            r#"<wp:positionH relativeFrom="page"><wp:posOffset>3600000</wp:posOffset></wp:positionH>"#,
            r#"<wp:positionV relativeFrom="page"><wp:posOffset>720000</wp:posOffset></wp:positionV>"#,
            r#"<wp:extent cx="914400" cy="457200"/><a:graphic><a:graphicData"#,
            r#" uri="http://schemas.openxmlformats.org/officeDocument/2006/math">"#,
            r#"<m:oMathPara><m:oMath><m:r><m:t>x</m:t></m:r></m:oMath></m:oMathPara>"#,
            r#"</a:graphicData></a:graphic></wp:anchor></w:drawing>"#,
        );
        let blocks =
            format!(r"<w:p><w:r><w:t>Before</w:t></w:r></w:p><w:p><w:r>{drawing}</w:r></w:p>");
        let laid = laid_out(&alone(&blocks), Faces::carried()).expect("it renders");
        let lines = lines_of(&laid.pages[0].items);
        let equation = lines
            .iter()
            .find(|line| line.text.trim() == "x")
            .expect("the equation is drawn");
        assert!(
            (equation.x_pt - 283.46).abs() < 0.01,
            "the equation stands where the anchor puts it: {}",
            equation.x_pt
        );
        assert!(
            equation.y_pt > 56.69 && equation.y_pt < 56.69 + 20.0,
            "its baseline is inside the box the anchor states: {}",
            equation.y_pt
        );
    }

    #[test]
    fn an_anchor_this_flow_cannot_measure_is_named_and_drawn_inline() {
        let picture = crate::test_support::build::png();
        let blocks = format!(
            r"<w:p><w:r>{}</w:r></w:p>",
            anchored("914400", "457200", "rIdMedia0", "elsewhere", "0", "0")
        );
        let parts = package(&[
            ("word/document.xml", body(&blocks, SECTION).as_bytes()),
            (
                "word/_rels/document.xml.rels",
                relationships(&[("rIdMedia0", "media/picture.png")]).as_bytes(),
            ),
            ("word/media/picture.png", &picture),
        ]);
        let laid = laid_out(&parts, Faces::carried()).expect("it renders");
        assert_eq!(pictures_of(&laid.pages[0].items).len(), 1);
        // The picture is drawn, so the line states what was done rather than what was lost: it is a
        // note, and the page's report of what was not drawn stays empty.
        assert!(
            laid.pages[0]
                .notes
                .iter()
                .any(|line| line.contains("anchor")),
            "{:?}",
            laid.pages[0].notes
        );
        assert_eq!(laid.pages[0].unshown.drawn(), Vec::<String>::new());
    }

    #[test]
    fn a_section_stating_two_columns_is_drawn_as_one_and_reported() {
        let section = SECTION.replace("</w:sectPr>", r#"<w:cols w:num="2"/></w:sectPr>"#);
        let parts = package(&[(
            "word/document.xml",
            body(r"<w:p><w:r><w:t>Column text</w:t></w:r></w:p>", &section).as_bytes(),
        )]);
        let laid = laid_out(&parts, Faces::carried()).expect("it renders");
        assert_eq!(lines_of(&laid.pages[0].items)[0].text, "Column text");
        assert!(
            laid.notes.iter().any(|line| line.contains("2 columns")),
            "{:?}",
            laid.notes
        );
        assert!(laid.unshown.is_empty(), "{:?}", laid.unshown);
    }

    #[test]
    fn a_second_section_is_drawn_on_the_last_one_and_named() {
        // The body ends with a landscape section of its own; the paragraph before it ends a
        // section of its own. The pages are drawn on the last section, and the document says so
        // rather than pretending it states one.
        let landscape = SECTION.replace(r#"w:w="11906" w:h="16838""#, r#"w:w="16838" w:h="11906""#);
        let blocks = concat!(
            r#"<w:p><w:pPr><w:sectPr><w:pgSz w:w="11906" w:h="16838"/></w:sectPr></w:pPr>"#,
            r"<w:r><w:t>Portrait page</w:t></w:r></w:p>",
            r"<w:p><w:r><w:t>Landscape page</w:t></w:r></w:p>"
        );
        let parts = package(&[("word/document.xml", body(blocks, &landscape).as_bytes())]);
        let laid = laid_out(&parts, Faces::carried()).expect("it renders");
        assert_eq!(laid.pages.len(), 2, "the section break starts a page");
        // Both pages are drawn on the last section's page: the document's own first section states
        // a portrait page, and the report says the document states two rather than drawing it.
        assert!(
            (laid.pages[0].width_pt - 841.9).abs() < 0.01,
            "{}",
            laid.pages[0].width_pt
        );
        assert!(
            laid.notes.iter().any(|line| line.contains("2 sections")),
            "{:?}",
            laid.notes
        );
        assert!(laid.unshown.is_empty(), "{:?}", laid.unshown);
    }

    #[test]
    fn a_picture_whose_part_is_not_whole_is_counted_rather_than_drawn() {
        let blocks = format!(
            r"<w:p><w:r>{}</w:r></w:p>",
            drawing("914400", "457200", "rIdMedia0")
        );
        let parts = package(&[
            ("word/document.xml", body(&blocks, SECTION).as_bytes()),
            (
                "word/_rels/document.xml.rels",
                relationships(&[("rIdMedia0", "media/picture.png")]).as_bytes(),
            ),
            ("word/media/picture.png", b"not a picture"),
        ]);
        let laid = laid_out(&parts, Faces::carried()).expect("it renders");
        let page = &laid.pages[0];
        assert_eq!(pictures_of(&page.items), Vec::new());
        assert_eq!(
            page.unshown.drawn(),
            vec!["1 picture not drawn".to_string()]
        );
    }

    #[test]
    fn a_vml_shape_whose_geometry_is_missing_is_drawn_as_its_frame() {
        // A VML shape stating no path cannot have its geometry constructed: its frame is drawn and
        // the page names the geometry loss rather than an unsupported shape.
        let laid = laid_out(
            &alone(concat!(
                r#"<w:p><w:r><w:pict><v:shape style="width:10pt;height:10pt">"#,
                r"<v:fill/></v:shape></w:pict></w:r></w:p>",
            )),
            Faces::carried(),
        )
        .expect("it renders");
        assert_eq!(laid.pages[0].unshown.count(UnshownKind::ShapeGeometry), 1);
        assert_eq!(laid.pages[0].unshown.count(UnshownKind::Shape), 0);
        assert_eq!(laid.pages[0].unshown.count(UnshownKind::Picture), 0);
    }

    #[test]
    fn an_anchored_ellipse_shape_draws_its_curve_and_lays_its_text_in_the_preset_rect() {
        let shape = concat!(
            r"<wps:wsp><wps:spPr>",
            r#"<a:prstGeom prst="ellipse"><a:avLst/></a:prstGeom>"#,
            r#"<a:solidFill><a:srgbClr val="FF0000"/></a:solidFill>"#,
            r#"<a:ln w="25400"><a:solidFill><a:srgbClr val="0000FF"/></a:solidFill></a:ln>"#,
            r"</wps:spPr><wps:txbx><w:txbxContent>",
            r"<w:p><w:r><w:t>Inside</w:t></w:r></w:p>",
            r"</w:txbxContent></wps:txbx></wps:wsp>",
        );
        let drawing = anchored_wps("", "914400", "457200", "914400", "914400", shape);
        let blocks = format!(r"<w:p><w:r>{drawing}</w:r></w:p>");
        let laid = laid_out(&alone(&blocks), Faces::carried()).expect("it renders");
        let page = &laid.pages[0];
        let shapes = shapes_of(&page.items);
        assert_eq!(shapes.len(), 1, "{shapes:?}");
        let drawn = shapes[0];
        assert_eq!(drawn.paths.len(), 1);
        assert!(
            drawn.paths[0]
                .segments
                .iter()
                .any(|segment| matches!(segment, page::PathSegment::Curve(..))),
            "an ellipse is drawn with curves: {:?}",
            drawn.paths[0].segments
        );
        assert!(matches!(drawn.paths[0].fill, Fill::Solid(_)));
        assert!(drawn.paths[0].stroke.is_some());
        let lines = lines_of(&page.items);
        assert_eq!(lines.len(), 1);
        assert_eq!(lines[0].text, "Inside");
        let expected_x = 72.0 + 36.0 - 36.0 * std::f64::consts::FRAC_1_SQRT_2;
        assert!(
            (lines[0].x_pt - expected_x).abs() < 0.01,
            "the text stands in the ellipse's preset rectangle: {} is not {expected_x}",
            lines[0].x_pt
        );
        assert!(
            lines[0].y_pt > 72.0 + 5.0 && lines[0].y_pt < 100.0,
            "the text stands below the rectangle's top: {}",
            lines[0].y_pt
        );
    }

    #[test]
    fn a_rotated_and_flipped_shape_transforms_its_geometry_and_text() {
        let shape = concat!(
            r#"<wps:wsp><wps:spPr><a:xfrm rot="-5400000" flipH="1"/>"#,
            r#"<a:prstGeom prst="rect"><a:avLst/></a:prstGeom>"#,
            r#"<a:solidFill><a:srgbClr val="00FF00"/></a:solidFill>"#,
            r"</wps:spPr><wps:txbx><w:txbxContent>",
            r"<w:p><w:r><w:t>Turned</w:t></w:r></w:p>",
            r"</w:txbxContent></wps:txbx></wps:wsp>",
        );
        let drawing = anchored_wps("", "914400", "457200", "914400", "914400", shape);
        let blocks = format!(r"<w:p><w:r>{drawing}</w:r></w:p>");
        let laid = laid_out(&alone(&blocks), Faces::carried()).expect("it renders");
        let page = &laid.pages[0];
        let shapes = shapes_of(&page.items);
        assert_eq!(shapes.len(), 1);
        let first = match shapes[0].paths[0].segments[0] {
            page::PathSegment::Move(x, y) => (x, y),
            ref other => panic!("a rectangle starts with a move: {other:?}"),
        };
        assert!(
            (first.0 - 90.0).abs() < 0.01 && (first.1 - 54.0).abs() < 0.01,
            "the geometry turns about the shape's centre: {first:?}"
        );
        let text = page
            .items
            .iter()
            .find_map(|item| match item {
                Item::Text(text) if text.text == "Turned" => Some(text),
                _ => None,
            })
            .expect("the shape's text is drawn");
        let transform = text
            .transform
            .expect("the text carries the shape's transform");
        assert!(
            (transform.rotation_deg + 90.0).abs() < 0.01,
            "{}",
            transform.rotation_deg
        );
        assert!(transform.flip_h && !transform.flip_v);
    }

    #[test]
    fn a_word_shape_in_a_group_is_scaled_by_the_group_s_frame() {
        let group = concat!(
            r#"<wpg:wgp><wpg:grpSpPr><a:xfrm>"#,
            r#"<a:off x="0" y="0"/><a:ext cx="2540000" cy="1270000"/>"#,
            r#"<a:chOff x="0" y="0"/><a:chExt cx="1270000" cy="635000"/>"#,
            r#"</a:xfrm></wpg:grpSpPr>"#,
            r#"<wps:wsp><wps:spPr>"#,
            r#"<a:xfrm><a:off x="127000" y="127000"/><a:ext cx="254000" cy="127000"/></a:xfrm>"#,
            r#"<a:prstGeom prst="rect"><a:avLst/></a:prstGeom>"#,
            r#"<a:solidFill><a:srgbClr val="00FF00"/></a:solidFill>"#,
            r"</wps:spPr><wps:txbx><w:txbxContent><w:p><w:r><w:t>Scaled</w:t></w:r></w:p>",
            r"</w:txbxContent></wps:txbx></wps:wsp></wpg:wgp>",
        );
        let drawing = format!(
            concat!(
                r#"<w:drawing><wp:inline><wp:extent cx="2540000" cy="1270000"/><a:graphic>"#,
                r#"<a:graphicData uri="http://schemas.microsoft.com/office/word/2010/wordprocessingGroup">"#,
                r#"{group}</a:graphicData></a:graphic></wp:inline></w:drawing>"#,
            ),
            group = group
        );
        let blocks = format!(r"<w:p><w:r>{drawing}</w:r></w:p>");
        let laid = laid_out(&alone(&blocks), Faces::carried()).expect("it renders");
        let page = &laid.pages[0];
        let shapes = shapes_of(&page.items);
        assert_eq!(shapes.len(), 1, "{shapes:?}");
        let segments = &shapes[0].paths[0].segments;
        let move_point = match segments[0] {
            page::PathSegment::Move(x, y) => (x, y),
            ref other => panic!("a rectangle starts with a move: {other:?}"),
        };
        assert!(
            (move_point.0 - 92.0).abs() < 0.01 && (move_point.1 - 92.0).abs() < 0.01,
            "the child is scaled and offset by the group: {move_point:?}"
        );
        let line_point = match segments[1] {
            page::PathSegment::Line(x, y) => (x, y),
            ref other => panic!("a rectangle's second point is a line: {other:?}"),
        };
        assert!(
            (line_point.0 - 132.0).abs() < 0.01 && (line_point.1 - 92.0).abs() < 0.01,
            "the child's width is scaled by the group: {line_point:?}"
        );
        let text = page
            .items
            .iter()
            .find_map(|item| match item {
                Item::Text(text) if text.text == "Scaled" => Some(text),
                _ => None,
            })
            .expect("the shape's text is drawn");
        assert!(
            (text.size_pt - 20.0).abs() < 0.01,
            "the group scales the shape's text: {}",
            text.size_pt
        );
    }
    #[test]
    fn a_rotated_word_group_turns_its_child() {
        let group = concat!(
            r#"<wpg:wgp><wpg:grpSpPr><a:xfrm rot="5400000">"#,
            r#"<a:off x="0" y="0"/><a:ext cx="2540000" cy="1270000"/>"#,
            r#"<a:chOff x="0" y="0"/><a:chExt cx="1270000" cy="635000"/>"#,
            r#"</a:xfrm></wpg:grpSpPr>"#,
            r#"<wps:wsp><wps:spPr>"#,
            r#"<a:xfrm><a:off x="127000" y="127000"/><a:ext cx="254000" cy="127000"/></a:xfrm>"#,
            r#"<a:prstGeom prst="rect"><a:avLst/></a:prstGeom>"#,
            r#"<a:solidFill><a:srgbClr val="00FF00"/></a:solidFill>"#,
            r"</wps:spPr></wps:wsp></wpg:wgp>",
        );
        let drawing = format!(
            concat!(
                r#"<w:drawing><wp:inline><wp:extent cx="2540000" cy="1270000"/><a:graphic>"#,
                r#"<a:graphicData uri="http://schemas.microsoft.com/office/word/2010/wordprocessingGroup">"#,
                r#"{group}</a:graphicData></a:graphic></wp:inline></w:drawing>"#,
            ),
            group = group
        );
        let blocks = format!(r"<w:p><w:r>{drawing}</w:r></w:p>");
        let laid = laid_out(&alone(&blocks), Faces::carried()).expect("it renders");
        let page = &laid.pages[0];
        assert_eq!(page.unshown.count(UnshownKind::ShapeProperty), 0);
        let shapes = shapes_of(&page.items);
        assert_eq!(shapes.len(), 1, "{shapes:?}");
        let segments = &shapes[0].paths[0].segments;
        let (x0, y0) = match segments[0] {
            page::PathSegment::Move(x, y) => (x, y),
            ref other => panic!("a rectangle starts with a move: {other:?}"),
        };
        let (x1, y1) = match segments[1] {
            page::PathSegment::Line(x, y) => (x, y),
            ref other => panic!("a rectangle's second point is a line: {other:?}"),
        };
        assert!(
            (x1 - x0).abs() < 0.01 && (y1 - y0).abs() - 40.0 < 0.01,
            "the child's width turns vertical under a quarter turn: ({x0}, {y0}) -> ({x1}, {y1})"
        );
    }

    #[test]
    fn a_vml_shape_path_draws_its_geometry_with_its_fill_and_stroke() {
        let vml = concat!(
            r#"<w:p><w:r><w:pict><v:shape style="width:100pt;height:50pt" "#,
            r#"path="m 0,0 l 100,0 l 100,50 l 0,50 x e" "#,
            r##"fillcolor="#ff0000" strokecolor="#0000ff" strokeweight="2pt">"##,
            r##"<v:fill type="solid" color="#ff0000"/><v:stroke/></v:shape></w:pict></w:r></w:p>"##,
        );
        let laid = laid_out(&alone(vml), Faces::carried()).expect("it renders");
        let page = &laid.pages[0];
        let shapes = shapes_of(&page.items);
        assert_eq!(shapes.len(), 1, "{shapes:?}");
        let drawn = &shapes[0].paths[0];
        assert_eq!(drawn.segments.len(), 5, "{:?}", drawn.segments);
        let move_point = match drawn.segments[0] {
            page::PathSegment::Move(x, y) => (x, y),
            ref other => panic!("the path starts with a move: {other:?}"),
        };
        assert!((move_point.0 - 72.0).abs() < 0.01 && (move_point.1 - 72.0).abs() < 0.01);
        let line_point = match drawn.segments[1] {
            page::PathSegment::Line(x, y) => (x, y),
            ref other => panic!("the path continues with a line: {other:?}"),
        };
        assert!((line_point.0 - 172.0).abs() < 0.01 && (line_point.1 - 72.0).abs() < 0.01);
        let Fill::Solid(ink) = &drawn.fill else {
            panic!("the fill is solid: {:?}", drawn.fill);
        };
        assert!((ink.colour[0] - 1.0).abs() < 0.01 && ink.colour[1].abs() < 0.01);
        let stroke = drawn.stroke.as_ref().expect("the shape is stroked");
        assert!((stroke.width_pt - 2.0).abs() < 0.01, "{}", stroke.width_pt);
        assert!((stroke.ink.colour[2] - 1.0).abs() < 0.01 && stroke.ink.colour[0].abs() < 0.01);
    }

    #[test]
    fn a_vml_oval_and_round_rectangle_draw_their_own_paths() {
        let blocks = concat!(
            r#"<w:p><w:r><w:pict><v:oval style="width:80pt;height:40pt" "#,
            r##"fillcolor="#00ff00" stroked="f"/></w:pict></w:r></w:p>"##,
            r#"<w:p><w:r><w:pict><v:roundrect style="width:80pt;height:40pt" "#,
            r##"arcsize="20%" fillcolor="#0000ff" stroked="f"/></w:pict></w:r></w:p>"##,
        );
        let laid = laid_out(&alone(blocks), Faces::carried()).expect("it renders");
        let page = &laid.pages[0];
        let shapes = shapes_of(&page.items);
        assert_eq!(shapes.len(), 2, "{shapes:?}");
        let oval = &shapes[0].paths[0];
        assert!(
            oval.segments
                .iter()
                .any(|segment| matches!(segment, page::PathSegment::Curve(..))),
            "an oval is drawn with curves: {:?}",
            oval.segments
        );
        assert!(
            oval.segments
                .iter()
                .filter(|segment| matches!(segment, page::PathSegment::Curve(..)))
                .count()
                > 2,
            "an oval is curved on four sides: {:?}",
            oval.segments
        );
        let round = &shapes[1].paths[0];
        assert!(
            round
                .segments
                .iter()
                .any(|segment| matches!(segment, page::PathSegment::Curve(..))),
            "a rounded rectangle has corner curves: {:?}",
            round.segments
        );
        assert!(
            round
                .segments
                .iter()
                .any(|segment| matches!(segment, page::PathSegment::Line(..)))
        );
    }

    #[test]
    fn a_vml_group_scales_its_children_into_its_own_frame() {
        let blocks = concat!(
            r#"<w:p><w:r><w:pict><v:group style="width:200pt;height:100pt" "#,
            r##"coordorigin="0,0" coordsize="100,50">"##,
            r#"<v:rect style="left:10pt;top:10pt;width:20pt;height:10pt" "#,
            r##"fillcolor="#ff0000" stroked="f"/>"##,
            r"</v:group></w:pict></w:r></w:p>",
        );
        let laid = laid_out(&alone(blocks), Faces::carried()).expect("it renders");
        let page = &laid.pages[0];
        let shapes = shapes_of(&page.items);
        assert_eq!(shapes.len(), 1, "{shapes:?}");
        let segments = &shapes[0].paths[0].segments;
        let move_point = match segments[0] {
            page::PathSegment::Move(x, y) => (x, y),
            ref other => panic!("a rectangle starts with a move: {other:?}"),
        };
        assert!(
            (move_point.0 - 92.0).abs() < 0.01 && (move_point.1 - 92.0).abs() < 0.01,
            "the child is scaled and offset by the group: {move_point:?}"
        );
        let line_point = match segments[1] {
            page::PathSegment::Line(x, y) => (x, y),
            ref other => panic!("a rectangle's second point is a line: {other:?}"),
        };
        assert!(
            (line_point.0 - 132.0).abs() < 0.01 && (line_point.1 - 92.0).abs() < 0.01,
            "the child's width is scaled by the group: {line_point:?}"
        );
    }

    #[test]
    fn a_rotated_vml_group_turns_its_child() {
        let blocks = concat!(
            r#"<w:p><w:r><w:pict><v:group style="width:200pt;height:100pt;rotation:90deg" "#,
            r##"coordorigin="0,0" coordsize="100,50">"##,
            r#"<v:rect style="left:10pt;top:10pt;width:20pt;height:10pt" "#,
            r##"fillcolor="#ff0000" stroked="f"/>"##,
            r"</v:group></w:pict></w:r></w:p>",
        );
        let laid = laid_out(&alone(blocks), Faces::carried()).expect("it renders");
        let page = &laid.pages[0];
        assert_eq!(page.unshown.count(UnshownKind::ShapeProperty), 0);
        let shapes = shapes_of(&page.items);
        assert_eq!(shapes.len(), 1, "{shapes:?}");
        let segments = &shapes[0].paths[0].segments;
        let (x0, y0) = match segments[0] {
            page::PathSegment::Move(x, y) => (x, y),
            ref other => panic!("a rectangle starts with a move: {other:?}"),
        };
        let (x1, y1) = match segments[1] {
            page::PathSegment::Line(x, y) => (x, y),
            ref other => panic!("a rectangle's second point is a line: {other:?}"),
        };
        assert!(
            (x1 - x0).abs() < 0.01 && (y1 - y0).abs() - 40.0 < 0.01,
            "the child's width turns vertical under a quarter turn: ({x0}, {y0}) -> ({x1}, {y1})"
        );
    }

    #[test]
    fn a_vml_shape_referencing_a_shapetype_draws_the_type_s_path() {
        let blocks = concat!(
            r#"<w:p><w:r><w:pict>"#,
            r##"<v:shapetype id="_x0000_t5" coordsize="100,50" path="m 0,0 l 100,0 l 50,50 x e" "##,
            r##"fillcolor="#ff0000" stroked="f"/>"##,
            r##"<v:shape type="#_x0000_t5" style="width:100pt;height:50pt"/>"##,
            r"</w:pict></w:r></w:p>",
        );
        let laid = laid_out(&alone(blocks), Faces::carried()).expect("it renders");
        let page = &laid.pages[0];
        assert_eq!(page.unshown.count(UnshownKind::ShapeGeometry), 0);
        let shapes = shapes_of(&page.items);
        assert_eq!(shapes.len(), 1, "{shapes:?}");
        let segments = &shapes[0].paths[0].segments;
        let (x0, y0) = match segments[0] {
            page::PathSegment::Move(x, y) => (x, y),
            ref other => panic!("the type's first point is a move: {other:?}"),
        };
        let (x1, y1) = match segments[1] {
            page::PathSegment::Line(x, y) => (x, y),
            ref other => panic!("the type's second point is a line: {other:?}"),
        };
        assert!(
            (x1 - x0 - 100.0).abs() < 0.01 && (y1 - y0).abs() < 0.01,
            "the type's path is drawn at the shape's frame: ({x0}, {y0}) -> ({x1}, {y1})"
        );
        assert!(
            segments.iter().any(|segment| matches!(
                segment,
                page::PathSegment::Line(x, y)
                    if (x - x0 - 50.0).abs() < 0.01 && (y - y0 - 50.0).abs() < 0.01
            )),
            "the type's path has its apex at the middle of the frame: {segments:?}"
        );
        assert!(
            matches!(&shapes[0].paths[0].fill, Fill::Solid(ink)
                if ink.colour[0] > 0.99 && ink.colour[1] < 0.01 && ink.colour[2] < 0.01),
            "the type's red fill is drawn: {:?}",
            shapes[0].paths[0].fill
        );
    }

    #[test]
    fn a_vml_shape_inside_a_group_finds_a_sibling_shapetype() {
        let blocks = concat!(
            r#"<w:p><w:r><w:pict>"#,
            r#"<v:shapetype id="_x0000_t5" coordsize="100,50" path="m 0,0 l 100,0 l 50,50 x e"/>"#,
            r##"<v:group style="width:100pt;height:50pt" coordsize="100,50" coordorigin="0,0">"##,
            r##"<v:shape type="#_x0000_t5" style="width:100pt;height:50pt" stroked="f"/>"##,
            r"</v:group></w:pict></w:r></w:p>",
        );
        let laid = laid_out(&alone(blocks), Faces::carried()).expect("it renders");
        let page = &laid.pages[0];
        assert_eq!(page.unshown.count(UnshownKind::ShapeGeometry), 0);
        let shapes = shapes_of(&page.items);
        assert_eq!(shapes.len(), 1, "{shapes:?}");
        let mut previous: Option<(f64, f64)> = None;
        let mut diagonal = false;
        for segment in &shapes[0].paths[0].segments {
            let point = match *segment {
                crate::render::page::PathSegment::Move(x, y)
                | crate::render::page::PathSegment::Line(x, y)
                | crate::render::page::PathSegment::Curve(_, _, _, _, x, y) => (x, y),
            };
            if let Some((x0, y0)) = previous {
                diagonal |= (point.0 - x0).abs() > 0.01 && (point.1 - y0).abs() > 0.01;
            }
            previous = Some(point);
        }
        assert!(diagonal, "the type's triangle has a diagonal edge");
    }

    #[test]
    fn vml_shapetype_paint_is_inherited_per_property() {
        let blocks = concat!(
            r#"<w:p><w:r><w:pict>"#,
            r#"<v:shapetype id="_x0000_t5" coordsize="100,50" path="m 0,0 l 100,0 x e"><v:stroke dashstyle="dash" endcap="round" joinstyle="round"/></v:shapetype>"#,
            r##"<v:shape type="#_x0000_t5" style="width:100pt;height:50pt" filled="f"><v:stroke color="#ff0000" weight="1pt"/></v:shape>"##,
            r"</w:pict></w:r></w:p>",
        );
        let laid = laid_out(&alone(blocks), Faces::carried()).expect("it renders");
        let page = &laid.pages[0];
        assert_eq!(page.unshown.count(UnshownKind::ShapeOutline), 0);
        let shapes = shapes_of(&page.items);
        let stroke = shapes[0].paths[0].stroke.as_ref().expect("a stroke");
        assert!(stroke.dash.is_some());
        assert_eq!(stroke.cap, page::LineCap::Round);
        assert_eq!(stroke.join, page::LineJoin::Round);
        assert!(stroke.ink.colour[0] > 0.99 && stroke.ink.colour[1] < 0.01);
    }

    #[test]
    fn vml_inherited_disabled_paint_is_not_a_loss() {
        let blocks = concat!(
            r#"<w:p><w:r><w:pict>"#,
            r#"<v:shapetype id="_x0000_t5" coordsize="100,50" path="m 0,0 l 100,0 x e"><v:fill on="f"/><v:stroke color="none"/></v:shapetype>"#,
            r##"<v:shape type="#_x0000_t5" style="width:100pt;height:50pt"/>"##,
            r"</w:pict></w:r></w:p>",
        );
        let laid = laid_out(&alone(blocks), Faces::carried()).expect("it renders");
        let page = &laid.pages[0];
        assert_eq!(page.unshown.count(UnshownKind::ShapeFill), 0);
        assert_eq!(page.unshown.count(UnshownKind::ShapeOutline), 0);
        assert!(shapes_of(&page.items).is_empty());
    }

    #[test]
    fn vml_own_paint_overrides_an_inherited_disabled_type() {
        let blocks = concat!(
            r#"<w:p><w:r><w:pict>"#,
            r#"<v:shapetype id="_x0000_t5" coordsize="100,50" path="m 0,0 l 100,0 x e"><v:fill on="f"/><v:stroke color="none"/></v:shapetype>"#,
            r##"<v:shape type="#_x0000_t5" style="width:100pt;height:50pt"><v:fill color="#00ff00"/><v:stroke color="#0000ff"/></v:shape>"##,
            r"</w:pict></w:r></w:p>",
        );
        let laid = laid_out(&alone(blocks), Faces::carried()).expect("it renders");
        let page = &laid.pages[0];
        assert_eq!(page.unshown.count(UnshownKind::ShapeFill), 0);
        assert_eq!(page.unshown.count(UnshownKind::ShapeOutline), 0);
        let shapes = shapes_of(&page.items);
        assert!(
            matches!(&shapes[0].paths[0].fill, Fill::Solid(ink)
                if ink.colour[1] > 0.99 && ink.colour[0] < 0.01),
            "the shape's own fill overrides the type's disabled fill"
        );
        let stroke = shapes[0].paths[0].stroke.as_ref().expect("a stroke");
        assert!(stroke.ink.colour[2] > 0.99 && stroke.ink.colour[0] < 0.01);
    }

    #[test]
    fn an_empty_own_vml_paint_keeps_the_type_s_disabled_paint() {
        let blocks = concat!(
            r#"<w:p><w:r><w:pict>"#,
            r#"<v:shapetype id="_x0000_t6" coordsize="100,50" path="m 0,0 l 100,0 x e"><v:fill on="f"/><v:stroke color="none"/></v:shapetype>"#,
            r##"<v:shape type="#_x0000_t6" style="width:100pt;height:50pt"><v:fill/><v:stroke/></v:shape>"##,
            r"</w:pict></w:r></w:p>",
        );
        let laid = laid_out(&alone(blocks), Faces::carried()).expect("it renders");
        let page = &laid.pages[0];
        assert_eq!(page.unshown.count(UnshownKind::ShapeFill), 0);
        assert_eq!(page.unshown.count(UnshownKind::ShapeOutline), 0);
        assert!(shapes_of(&page.items).is_empty());
    }

    #[test]
    fn malformed_vml_paint_values_are_named() {
        let blocks = concat!(
            r#"<w:p><w:r><w:pict>"#,
            r##"<v:shape style="width:100pt;height:50pt"><v:fill type="gradient" color="#ff0000" color2="#0000ff" angle="bogus" opacity="bogus"/><v:stroke color="#000000" weight="bogus" opacity="bogus"/></v:shape>"##,
            r"</w:pict></w:r></w:p>",
        );
        let laid = laid_out(&alone(blocks), Faces::carried()).expect("it renders");
        let page = &laid.pages[0];
        assert_eq!(page.unshown.count(UnshownKind::ShapeFill), 1);
        assert_eq!(page.unshown.count(UnshownKind::ShapeOutline), 1);
    }

    #[test]
    fn a_malformed_vml_rotation_is_named() {
        let blocks = concat!(
            r#"<w:p><w:r><w:pict>"#,
            r##"<v:shape style="width:100pt;height:50pt;rotation:bogus" stroked="f"><v:fill color="#ff0000"/></v:shape>"##,
            r"</w:pict></w:r></w:p>",
        );
        let laid = laid_out(&alone(blocks), Faces::carried()).expect("it renders");
        let page = &laid.pages[0];
        assert_eq!(page.unshown.count(UnshownKind::ShapeProperty), 1);
        assert_eq!(page.unshown.count(UnshownKind::ShapeFill), 0);
        assert!(!shapes_of(&page.items).is_empty());
    }

    #[test]
    fn a_malformed_vml_style_size_or_order_is_named_once() {
        let blocks = concat!(
            r#"<w:p><w:r><w:pict>"#,
            r##"<v:shape style="width:bogus;height:50pt;z-index:oops" stroked="f"><v:fill color="#ff0000"/></v:shape>"##,
            r"</w:pict></w:r></w:p>",
        );
        let laid = laid_out(&alone(blocks), Faces::carried()).expect("it renders");
        let page = &laid.pages[0];
        assert_eq!(page.unshown.count(UnshownKind::ShapeProperty), 1);
        assert_eq!(page.unshown.count(UnshownKind::ShapeFill), 0);
        assert!(!shapes_of(&page.items).is_empty());
    }

    #[test]
    fn a_vml_arrow_with_no_type_raises_nothing_for_its_size() {
        let blocks = concat!(
            r#"<w:p><w:r><w:pict>"#,
            r##"<v:shape style="width:100pt;height:50pt" stroked="t"><v:stroke color="#000000" endarrow="none" endarrowwidth="bogus" endarrowlength="bogus"/></v:shape>"##,
            r"</w:pict></w:r></w:p>",
        );
        let laid = laid_out(&alone(blocks), Faces::carried()).expect("it renders");
        let page = &laid.pages[0];
        assert_eq!(page.unshown.count(UnshownKind::ShapeOutline), 0);
    }

    #[test]
    fn vml_named_colours_come_from_the_preset_table() {
        let silver = vml_colour("silver").expect("silver is a preset");
        assert!(
            (silver.colour[0] - 0.75).abs() < 0.01,
            "{:?}",
            silver.colour
        );
        assert!(vml_colour("cornflowerblue").is_some());
        assert!(vml_colour("darkblue").is_some());
    }

    #[test]
    fn an_effect_list_written_as_an_effect_dag_draws_its_shadow() {
        let shape = concat!(
            r#"<wps:wsp><wps:spPr><a:prstGeom prst="rect"><a:avLst/></a:prstGeom>"#,
            r#"<a:solidFill><a:srgbClr val="00FF00"/></a:solidFill>"#,
            r#"<a:effectDag><a:outerShdw dist="127000" dir="5400000" rotWithShape="0">"#,
            r#"<a:srgbClr val="000000"><a:alpha val="50000"/></a:srgbClr>"#,
            r"</a:outerShdw></a:effectDag></wps:spPr></wps:wsp>",
        );
        let drawing = anchored_wps("", "914400", "457200", "0", "0", shape);
        let laid = laid_out(
            &alone(&format!("<w:p><w:r>{drawing}</w:r></w:p>")),
            Faces::carried(),
        )
        .expect("it renders");
        let page = &laid.pages[0];
        assert_eq!(page.unshown.count(UnshownKind::ShapeEffect), 0);
        let shapes = shapes_of(&page.items);
        assert_eq!(shapes.len(), 1, "{shapes:?}");
        assert!(matches!(
            shapes[0].effects.as_slice(),
            [Effect::Shadow { .. }]
        ));
    }

    #[test]
    fn a_solid_preset_dash_and_unknown_line_values_are_handled() {
        let solid = concat!(
            r#"<wps:wsp><wps:spPr><a:prstGeom prst="rect"><a:avLst/></a:prstGeom>"#,
            r#"<a:solidFill><a:srgbClr val="00FF00"/></a:solidFill>"#,
            r#"<a:ln w="12700"><a:solidFill><a:srgbClr val="000000"/></a:solidFill>"#,
            r#"<a:prstDash val="solid"/></a:ln></wps:spPr></wps:wsp>"#,
        );
        let drawing = anchored_wps("", "914400", "457200", "0", "0", solid);
        let laid = laid_out(
            &alone(&format!("<w:p><w:r>{drawing}</w:r></w:p>")),
            Faces::carried(),
        )
        .expect("it renders");
        let page = &laid.pages[0];
        assert_eq!(page.unshown.count(UnshownKind::ShapeOutline), 0);
        let shapes = shapes_of(&page.items);
        assert!(
            shapes[0].paths[0]
                .stroke
                .as_ref()
                .expect("outlined")
                .dash
                .is_none()
        );

        let unknown = concat!(
            r#"<wps:wsp><wps:spPr><a:prstGeom prst="rect"><a:avLst/></a:prstGeom>"#,
            r#"<a:solidFill><a:srgbClr val="00FF00"/></a:solidFill>"#,
            r#"<a:ln w="12700" cap="bogus"><a:solidFill><a:srgbClr val="000000"/></a:solidFill>"#,
            r#"<a:headEnd type="triangle" w="bogus"/></a:ln></wps:spPr></wps:wsp>"#,
        );
        let drawing = anchored_wps("", "914400", "457200", "0", "0", unknown);
        let laid = laid_out(
            &alone(&format!("<w:p><w:r>{drawing}</w:r></w:p>")),
            Faces::carried(),
        )
        .expect("it renders");
        assert!(laid.pages[0].unshown.count(UnshownKind::ShapeOutline) > 0);
    }

    #[test]
    fn a_word_document_s_clr_scheme_mapping_overrides_the_default_slots() {
        let theme = concat!(
            r#"<a:theme xmlns:a="http://schemas.openxmlformats.org/drawingml/2006/main">"#,
            r#"<a:themeElements><a:clrScheme name="Test">"#,
            r#"<a:dk1><a:srgbClr val="000000"/></a:dk1>"#,
            r#"<a:lt1><a:srgbClr val="FFFFFF"/></a:lt1>"#,
            r#"<a:accent1><a:srgbClr val="FF0000"/></a:accent1>"#,
            r"</a:clrScheme></a:themeElements></a:theme>",
        );
        let settings = concat!(
            r#"<w:settings><w:clrSchemeMapping w:bg1="light1" w:t1="light1" "#,
            r#"w:bg2="dark2" w:t2="dark1" w:hyperlink="accent1"/></w:settings>"#,
        );
        let shape = concat!(
            r#"<wps:wsp><wps:spPr><a:prstGeom prst="rect"><a:avLst/></a:prstGeom>"#,
            r#"<a:solidFill><a:schemeClr val="tx1"/></a:solidFill></wps:spPr></wps:wsp>"#,
        );
        let hyperlink_shape = concat!(
            r#"<wps:wsp><wps:spPr><a:prstGeom prst="rect"><a:avLst/></a:prstGeom>"#,
            r#"<a:solidFill><a:schemeClr val="hlink"/></a:solidFill></wps:spPr></wps:wsp>"#,
        );
        let drawing = anchored_wps("", "914400", "457200", "0", "0", shape);
        let inline = inline_wps("914400", "457200", hyperlink_shape);
        let parts = package(&[
            (
                "word/document.xml",
                body(
                    &format!("<w:p><w:r>{drawing}</w:r></w:p><w:p><w:r>{inline}</w:r></w:p>"),
                    SECTION,
                )
                .as_bytes(),
            ),
            ("word/settings.xml", settings.as_bytes()),
            ("word/theme/theme1.xml", theme.as_bytes()),
        ]);
        let laid = laid_out(&parts, Faces::carried()).expect("it renders");
        let shapes = shapes_of(&laid.pages[0].items);
        assert_eq!(shapes.len(), 2, "{shapes:?}");
        assert!(
            shapes
                .iter()
                .any(|shape| matches!(&shape.paths[0].fill, Fill::Solid(ink)
                if ink.colour.iter().all(|channel| (*channel - 1.0).abs() < 0.001))),
            "tx1 maps to light1 and draws white: {shapes:?}"
        );
        assert!(
            shapes
                .iter()
                .any(|shape| matches!(&shape.paths[0].fill, Fill::Solid(ink)
                if ink.colour[0] > 0.99 && ink.colour[1] < 0.01 && ink.colour[2] < 0.01)),
            "hyperlink maps to accent1 and draws red: {shapes:?}"
        );
    }

    #[test]
    fn a_nested_word_group_without_a_complete_xfrm_still_draws_its_child() {
        let group = concat!(
            r#"<wpg:wgp><wpg:grpSpPr><a:xfrm>"#,
            r#"<a:off x="0" y="0"/><a:ext cx="1270000" cy="635000"/>"#,
            r"</a:xfrm></wpg:grpSpPr>",
            r#"<wpg:wgp><wpg:grpSpPr/><wps:wsp><wps:spPr>"#,
            r#"<a:xfrm><a:off x="0" y="0"/><a:ext cx="1270000" cy="635000"/></a:xfrm>"#,
            r#"<a:prstGeom prst="rect"><a:avLst/></a:prstGeom>"#,
            r#"<a:solidFill><a:srgbClr val="00FF00"/></a:solidFill></wps:spPr></wps:wsp>"#,
            r"</wpg:wgp></wpg:wgp>",
        );
        let drawing = format!(
            concat!(
                r#"<w:drawing><wp:inline><wp:extent cx="1270000" cy="635000"/><a:graphic>"#,
                r#"<a:graphicData uri="http://schemas.microsoft.com/office/word/2010/wordprocessingGroup">"#,
                r#"{group}</a:graphicData></a:graphic></wp:inline></w:drawing>"#,
            ),
            group = group
        );
        let laid = laid_out(
            &alone(&format!("<w:p><w:r>{drawing}</w:r></w:p>")),
            Faces::carried(),
        )
        .expect("it renders");
        let page = &laid.pages[0];
        assert_eq!(page.unshown.count(UnshownKind::ShapeProperty), 0);
        assert_eq!(shapes_of(&page.items).len(), 1);
    }

    #[test]
    fn a_vml_shape_without_paint_uses_the_format_defaults() {
        let blocks = concat!(
            r#"<w:p><w:r><w:pict><v:shape style="width:120pt;height:40pt" "#,
            r#"path="m 0,0 l 120,0 l 120,40 l 0,40 x e"></v:shape>"#,
            r"</w:pict></w:r></w:p>",
        );
        let laid = laid_out(&alone(blocks), Faces::carried()).expect("it renders");
        let shapes = shapes_of(&laid.pages[0].items);
        assert_eq!(shapes.len(), 1, "{shapes:?}");
        let shape = shapes[0];
        assert!(
            matches!(shape.paths[0].fill, Fill::Solid(ink)
                if ink.colour.iter().all(|channel| (*channel - 1.0).abs() < 0.001)),
            "VML's default fill is white: {:?}",
            shape.paths[0].fill
        );
        let stroke = shape.paths[0]
            .stroke
            .as_ref()
            .expect("VML's default outline is drawn");
        assert!(stroke.ink.colour.iter().all(|channel| *channel == 0.0));
        assert!((stroke.width_pt - 0.75).abs() < 0.001);
    }

    #[test]
    fn a_vml_shape_carries_its_dash_arrows_and_shadow() {
        let blocks = concat!(
            r#"<w:p><w:r><w:pict><v:shape style="width:120pt;height:40pt" "#,
            r##"path="m 0,20 l 120,20 e" stroked="t" strokecolor="#112233" strokeweight="2pt" "##,
            r##"fillcolor="#ffffff">"##,
            r#"<v:stroke dashstyle="longdashdot" startarrow="block" endarrow="classic" "#,
            r#"startarrowwidth="wide" endarrowlength="narrow" opacity="50%"/>"#,
            r##"<v:shadow on="t" offset="4pt,3pt" color="#112233" opacity="0.5"/>"##,
            r"</v:shape></w:pict></w:r></w:p>",
        );
        let laid = laid_out(&alone(blocks), Faces::carried()).expect("it renders");
        let page = &laid.pages[0];
        let shapes = shapes_of(&page.items);
        assert_eq!(shapes.len(), 1, "{shapes:?}");
        let shape = shapes[0];
        let stroke = shape.paths[0]
            .stroke
            .as_ref()
            .expect("the shape is stroked");
        assert!(stroke.dash.is_some(), "the stroke is dashed");
        assert_eq!(stroke.head.kind, ArrowType::Triangle);
        assert_eq!(stroke.head.width, ArrowSize::Large);
        assert_eq!(stroke.tail.kind, ArrowType::Stealth);
        assert_eq!(stroke.tail.length, ArrowSize::Small);
        assert!(
            (stroke.ink.alpha - 0.5).abs() < 0.01,
            "{}",
            stroke.ink.alpha
        );
        assert_eq!(shape.effects.len(), 1, "{:?}", shape.effects);
        let Effect::Shadow {
            ink,
            offset_x_pt,
            offset_y_pt,
        } = &shape.effects[0]
        else {
            panic!("the shadow is a shadow");
        };
        assert!((offset_x_pt - 4.0).abs() < 0.01 && (offset_y_pt - 3.0).abs() < 0.01);
        assert!((ink.alpha - 0.5).abs() < 0.01, "{}", ink.alpha);
    }

    #[test]
    fn a_vml_shadow_stating_one_axis_keeps_it() {
        let blocks = concat!(
            r#"<w:p><w:r><w:pict>"#,
            r##"<v:shape style="width:120pt;height:40pt" "##,
            r##"path="m 0,20 l 120,20 e" stroked="t" strokecolor="#112233" "##,
            r##"fillcolor="#ffffff"><v:shadow on="t" offsetx="5pt"/></v:shape></w:pict></w:r></w:p>"##,
        );
        let laid = laid_out(&alone(blocks), Faces::carried()).expect("it renders");
        let page = &laid.pages[0];
        assert_eq!(page.unshown.count(UnshownKind::ShapeEffect), 0);
        let shapes = shapes_of(&page.items);
        let Effect::Shadow {
            offset_x_pt,
            offset_y_pt,
            ..
        } = &shapes[0].effects[0]
        else {
            panic!("the shadow is a shadow");
        };
        assert!(
            (*offset_x_pt - 5.0).abs() < 0.01 && (*offset_y_pt - 2.0).abs() < 0.01,
            "{offset_x_pt} {offset_y_pt}"
        );
    }

    #[test]
    fn a_malformed_vml_shadow_offset_is_named() {
        for (shadow, expected) in [
            (
                r#"<v:shadow on="t" offsetx="bad" offsety="3pt"/>"#,
                (2.0, 3.0),
            ),
            (
                r#"<v:shadow on="t" offsetx="4pt" offsety="bad"/>"#,
                (4.0, 2.0),
            ),
        ] {
            let blocks = format!(
                concat!(
                    r##"<w:p><w:r><w:pict><v:shape style="width:120pt;height:40pt" "##,
                    r##"path="m 0,20 l 120,20 e" stroked="t" strokecolor="#112233" "##,
                    r##"fillcolor="#ffffff">{shadow}</v:shape></w:pict></w:r></w:p>"##,
                ),
                shadow = shadow
            );
            let laid = laid_out(&alone(&blocks), Faces::carried()).expect("it renders");
            let page = &laid.pages[0];
            assert_eq!(
                page.unshown.count(UnshownKind::ShapeEffect),
                1,
                "{shadow}: {:?}",
                page.unshown
            );
            let shapes = shapes_of(&page.items);
            let Effect::Shadow {
                offset_x_pt,
                offset_y_pt,
                ..
            } = &shapes[0].effects[0]
            else {
                panic!("the shadow falls back to its default offset");
            };
            assert!(
                (*offset_x_pt - expected.0).abs() < 0.01
                    && (*offset_y_pt - expected.1).abs() < 0.01,
                "{offset_x_pt} {offset_y_pt}"
            );
        }
    }

    #[test]
    fn anchored_shapes_paint_behind_or_in_front_of_the_flow_by_their_order() {
        let shape = |colour: &str, text: &str| {
            format!(
                concat!(
                    r#"<wps:wsp><wps:spPr>"#,
                    r#"<a:prstGeom prst="rect"><a:avLst/></a:prstGeom>"#,
                    r#"<a:solidFill><a:srgbClr val="{}"/></a:solidFill>"#,
                    r"</wps:spPr><wps:txbx><w:txbxContent>",
                    r"<w:p><w:r><w:t>{}</w:t></w:r></w:p>",
                    r"</w:txbxContent></wps:txbx></wps:wsp>",
                ),
                colour, text
            )
        };
        let blocks = format!(
            concat!(
                r"<w:p><w:r><w:t>Middle</w:t></w:r></w:p>",
                r"<w:p><w:r>{two}</w:r></w:p>",
                r"<w:p><w:r>{one}</w:r></w:p>",
                r"<w:p><w:r>{front}</w:r></w:p>",
            ),
            two = anchored_wps(
                r#"behindDoc="1" relativeHeight="2""#,
                "914400",
                "457200",
                "914400",
                "914400",
                &shape("00FF00", "BehindTwo"),
            ),
            one = anchored_wps(
                r#"behindDoc="1" relativeHeight="1""#,
                "914400",
                "457200",
                "914400",
                "914400",
                &shape("00FFFF", "BehindOne"),
            ),
            front = anchored_wps(
                r#"behindDoc="0" relativeHeight="5""#,
                "914400",
                "457200",
                "914400",
                "914400",
                &shape("FF00FF", "Front"),
            ),
        );
        let laid = laid_out(&alone(&blocks), Faces::carried()).expect("it renders");
        let page = &laid.pages[0];
        let labels: Vec<&str> = page
            .items
            .iter()
            .filter_map(|item| match item {
                Item::Text(text) => Some(text.text.as_str()),
                _ => None,
            })
            .collect();
        assert_eq!(
            labels,
            vec!["BehindOne", "BehindTwo", "Middle", "Front"],
            "{labels:?}"
        );
        let shapes_at: Vec<usize> = page
            .items
            .iter()
            .enumerate()
            .filter_map(|(at, item)| matches!(item, Item::Shape(_)).then_some(at))
            .collect();
        let texts_at: Vec<usize> = page
            .items
            .iter()
            .enumerate()
            .filter_map(|(at, item)| matches!(item, Item::Text(_)).then_some(at))
            .collect();
        assert_eq!(shapes_at.len(), 3, "{shapes_at:?}");
        assert!(
            shapes_at[0] < texts_at[0],
            "the behind shape precedes its text"
        );
        assert!(
            shapes_at[1] < texts_at[1],
            "the second shape precedes its text"
        );
        assert!(
            shapes_at[2] < texts_at[3],
            "the front shape precedes its text"
        );
    }

    #[test]
    fn an_unknown_shape_geometry_draws_the_shape_s_frame_and_names_the_geometry() {
        let shape = concat!(
            r#"<wps:wsp><wps:spPr><a:prstGeom prst="notARealPreset"><a:avLst/></a:prstGeom>"#,
            r#"<a:solidFill><a:srgbClr val="FF0000"/></a:solidFill></wps:spPr></wps:wsp>"#,
        );
        let drawing = inline_wps("914400", "457200", shape);
        let blocks = format!(r"<w:p><w:r>{drawing}</w:r></w:p>");
        let laid = laid_out(&alone(&blocks), Faces::carried()).expect("it renders");
        let page = &laid.pages[0];
        assert_eq!(page.unshown.count(UnshownKind::ShapeGeometry), 1);
        let shapes = shapes_of(&page.items);
        assert_eq!(shapes.len(), 1, "{shapes:?}");
        let move_point = match shapes[0].paths[0].segments[0] {
            page::PathSegment::Move(x, y) => (x, y),
            ref other => panic!("the fallback is a rectangle: {other:?}"),
        };
        assert!((move_point.0 - 72.0).abs() < 0.01 && (move_point.1 - 72.0).abs() < 0.01);
    }

    #[test]
    fn a_vml_shape_with_an_unreadable_path_draws_its_frame_and_names_the_geometry() {
        let blocks = concat!(
            r#"<w:p><w:r><w:pict><v:shape style="width:10pt;height:10pt" "#,
            r##"path="not a path" fillcolor="#ff0000"/></w:pict></w:r></w:p>"##,
        );
        let laid = laid_out(&alone(blocks), Faces::carried()).expect("it renders");
        let page = &laid.pages[0];
        assert_eq!(page.unshown.count(UnshownKind::ShapeGeometry), 1);
        assert_eq!(shapes_of(&page.items).len(), 1);
    }

    #[test]
    fn a_vml_extrusion_and_an_unsupported_fill_name_their_own_properties() {
        let blocks = concat!(
            r#"<w:p><w:r><w:pict><v:shape style="width:80pt;height:40pt" "#,
            r##"path="m 0,0 l 80,0 l 80,40 x e" fillcolor="#ff0000">"##,
            r#"<v:extrusion on="t"/></v:shape></w:pict></w:r></w:p>"#,
            r#"<w:p><w:r><w:pict><v:shape style="width:80pt;height:40pt" "#,
            r#"path="m 0,0 l 80,0 l 80,40 x e"><v:fill type="pattern"/></v:shape>"#,
            r"</w:pict></w:r></w:p>",
        );
        let laid = laid_out(&alone(blocks), Faces::carried()).expect("it renders");
        let page = &laid.pages[0];
        assert_eq!(page.unshown.count(UnshownKind::ShapeProperty), 1);
        assert_eq!(page.unshown.count(UnshownKind::ShapeFill), 1);
        assert_eq!(page.unshown.count(UnshownKind::ShapeGeometry), 0);
    }

    #[test]
    fn a_shape_s_text_is_drawn_past_its_frame_without_clipping() {
        let shape = concat!(
            r#"<wps:wsp><wps:spPr>"#,
            r#"<a:prstGeom prst="rect"><a:avLst/></a:prstGeom>"#,
            r#"<a:solidFill><a:srgbClr val="FF0000"/></a:solidFill>"#,
            r"</wps:spPr><wps:txbx><w:txbxContent><w:p><w:r><w:t>",
            r"One two three four five six seven eight nine ten eleven twelve",
            r"</w:t></w:r></w:p></w:txbxContent></wps:txbx></wps:wsp>",
        );
        let drawing = inline_wps("1270000", "254000", shape);
        let blocks = format!(r"<w:p><w:r>{drawing}</w:r></w:p>");
        let laid = laid_out(&alone(&blocks), Faces::carried()).expect("it renders");
        let page = &laid.pages[0];
        let lines = lines_of(&page.items);
        assert!(lines.len() > 1, "the text wraps: {lines:?}");
        let last = lines.last().expect("a line");
        assert!(
            last.y_pt > 72.0 + 20.0,
            "the last line is drawn below the shape's frame: {}",
            last.y_pt
        );
    }

    #[test]
    fn a_vml_shape_applies_its_rotation_flip_and_behind_z_index() {
        let drawing = concat!(
            r#"<w:p><w:r><w:pict><v:shape style="position:absolute;margin-left:72pt;"#,
            r#"margin-top:72pt;width:80pt;height:40pt;rotation:90;flip:x;z-index:-1" "#,
            r##"path="m 0,0 l 80,0 l 80,40 l 0,40 x e" fillcolor="#ff0000"/>"##,
            r"</w:pict></w:r></w:p>",
            r"<w:p><w:r><w:t>Flow</w:t></w:r></w:p>",
        );
        let laid = laid_out(&alone(drawing), Faces::carried()).expect("it renders");
        let page = &laid.pages[0];
        let shape_at = page
            .items
            .iter()
            .position(|item| matches!(item, Item::Shape(_)))
            .expect("the shape is drawn");
        let text_at = page
            .items
            .iter()
            .position(|item| matches!(item, Item::Text(text) if text.text == "Flow"))
            .expect("the flow text is drawn");
        assert!(shape_at < text_at, "a negative z-index paints behind text");
        let Item::Shape(shape) = &page.items[shape_at] else {
            unreachable!();
        };
        let move_point = match shape.paths[0].segments[0] {
            page::PathSegment::Move(x, y) => (x, y),
            ref other => panic!("the path starts with a move: {other:?}"),
        };
        assert!(
            (move_point.0 - 132.0).abs() < 0.01 && (move_point.1 - 132.0).abs() < 0.01,
            "the VML transform rotates and flips the geometry: {move_point:?}"
        );
    }

    /// The body's relationship list, with one chart relationship naming `target`.
    fn chart_rels(target: &str) -> (String, Vec<u8>) {
        (
            "word/_rels/document.xml.rels".to_string(),
            format!(
                "<Relationships xmlns=\"http://schemas.openxmlformats.org/package/2006/relationships\"><Relationship Id=\"rIdChart\" Type=\"\
                 http://schemas.openxmlformats.org/officeDocument/2006/relationships/chart\" \
                 Target=\"{target}\"/></Relationships>"
            )
            .into_bytes(),
        )
    }

    #[test]
    fn a_chart_is_counted_at_document_level_rather_than_on_its_page() {
        // The chart part is the loss, counted once by the document census: the page that names it
        // reports nothing of its own.
        let mut parts = alone(&chart("rIdChart"));
        parts.push(chart_rels("charts/chart1.xml"));
        parts.push((
            "word/charts/chart1.xml".to_string(),
            b"<c:chartSpace/>".to_vec(),
        ));
        let laid = laid_out(&parts, Faces::carried()).expect("it renders");
        let page = &laid.pages[0];
        assert_eq!(page.unshown.drawn(), Vec::<String>::new());
        assert_eq!(
            laid.unshown,
            vec![
                vocabulary()
                    .marks
                    .format("render_unshown_chart", &[("count", "1"), ("s", "")])
            ]
        );
        assert_eq!(pictures_of(&page.items), Vec::new());
    }

    #[test]
    fn a_chart_part_the_package_does_not_hold_is_named_on_its_page() {
        // The drawing names a chart the package does not hold: there is no part for the census to
        // count, so the frame itself is the page's loss.
        let mut parts = alone(&chart("rIdChart"));
        parts.push(chart_rels("charts/gone.xml"));
        let laid = laid_out(&parts, Faces::carried()).expect("it renders");
        assert_eq!(laid.pages[0].unshown.count(UnshownKind::MissingPart), 1);
        assert!(laid.unshown.is_empty(), "{:?}", laid.unshown);
    }

    #[test]
    fn a_chart_named_by_two_drawings_is_one_document_level_loss() {
        // Two drawings name the same chart part, and the part is what the report counts: one chart,
        // at document level, and no page names it a second time.
        let blocks = format!("{}{}", chart("rIdChart"), chart("rIdChart"));
        let mut parts = alone(&blocks);
        parts.push(chart_rels("charts/chart1.xml"));
        parts.push((
            "word/charts/chart1.xml".to_string(),
            b"<c:chartSpace/>".to_vec(),
        ));
        let laid = laid_out(&parts, Faces::carried()).expect("it renders");
        assert_eq!(laid.pages[0].unshown.drawn(), Vec::<String>::new());
        assert_eq!(
            laid.unshown,
            vec![
                vocabulary()
                    .marks
                    .format("render_unshown_chart", &[("count", "1"), ("s", "")])
            ]
        );
    }

    #[test]
    fn a_header_and_a_footer_stand_on_every_page_with_their_own_numbers() {
        let section = concat!(
            r#"<w:sectPr><w:headerReference w:type="default" r:id="rIdHeader"/>"#,
            r#"<w:footerReference w:type="default" r:id="rIdFooter"/>"#,
            r#"<w:pgSz w:w="11906" w:h="16838"/>"#,
            r#"<w:pgMar w:top="1440" w:right="1440" w:bottom="1440" w:left="1440""#,
            r#" w:header="708" w:footer="708"/></w:sectPr>"#,
        );
        let blocks = concat!(
            r"<w:p><w:r><w:t>One</w:t></w:r></w:p>",
            r#"<w:p><w:r><w:br w:type="page"/></w:r></w:p>"#,
            r"<w:p><w:r><w:t>Two</w:t></w:r></w:p>",
        );
        let header = r"<w:hdr><w:p><w:r><w:t>Title</w:t></w:r></w:p></w:hdr>";
        let footer = concat!(
            r"<w:ftr><w:p><w:r><w:t>Page </w:t></w:r>",
            r#"<w:r><w:fldChar w:fldCharType="begin"/></w:r>"#,
            r"<w:r><w:instrText>PAGE</w:instrText></w:r>",
            r#"<w:r><w:fldChar w:fldCharType="separate"/></w:r>"#,
            r#"<w:r><w:fldChar w:fldCharType="end"/></w:r>"#,
            r#"<w:r><w:t xml:space="preserve"> of </w:t></w:r>"#,
            r#"<w:r><w:fldChar w:fldCharType="begin"/></w:r>"#,
            r"<w:r><w:instrText>NUMPAGES</w:instrText></w:r>",
            r#"<w:r><w:fldChar w:fldCharType="separate"/></w:r>"#,
            r#"<w:r><w:fldChar w:fldCharType="end"/></w:r>"#,
            r"</w:p></w:ftr>",
        );
        let parts = package(&[
            ("word/document.xml", body(blocks, section).as_bytes()),
            (
                "word/_rels/document.xml.rels",
                relationships(&[("rIdHeader", "header1.xml"), ("rIdFooter", "footer1.xml")])
                    .as_bytes(),
            ),
            ("word/header1.xml", header.as_bytes()),
            ("word/footer1.xml", footer.as_bytes()),
        ]);
        let laid = laid_out(&parts, Faces::carried()).expect("it renders");
        assert_eq!(laid.pages.len(), 2);
        for (index, page) in laid.pages.iter().enumerate() {
            let lines = lines_of(&page.items);
            assert_eq!(lines[0].text, "Title", "page {}", index + 1);
            assert_eq!(
                lines.last().expect("a footer line").text,
                format!("Page {} of 2", index + 1)
            );
            assert!(!page.items.is_empty());
        }
        assert_eq!(lines_of(&laid.pages[0].items)[1].text, "One");
        assert_eq!(lines_of(&laid.pages[1].items)[1].text, "Two");
    }

    #[test]
    fn a_section_stating_no_margins_draws_its_header_above_its_body() {
        // The header distance is the canvas's own default, not the top margin: a section stating no
        // margins at all must not put its header on top of its first line.
        let section = concat!(
            r#"<w:sectPr><w:headerReference w:type="default" r:id="rIdHeader"/>"#,
            r#"<w:pgSz w:w="11906" w:h="16838"/></w:sectPr>"#,
        );
        let blocks = r"<w:p><w:r><w:t>Body line</w:t></w:r></w:p>";
        let header = concat!(
            r"<w:hdr>",
            r"<w:p><w:r><w:t>Header text</w:t></w:r></w:p>",
            r"</w:hdr>",
        );
        let parts = package(&[
            ("word/document.xml", body(blocks, section).as_bytes()),
            (
                "word/_rels/document.xml.rels",
                relationships(&[("rIdHeader", "header1.xml")]).as_bytes(),
            ),
            ("word/header1.xml", header.as_bytes()),
        ]);
        let laid = laid_out(&parts, Faces::carried()).expect("it renders");
        let lines = lines_of(&laid.pages[0].items);
        let header = lines
            .iter()
            .find(|line| line.text == "Header text")
            .expect("the header is drawn");
        let body = lines
            .iter()
            .find(|line| line.text == "Body line")
            .expect("the body is drawn");
        assert!(
            header.y_pt + header.size_pt <= body.y_pt,
            "the header ends before the body starts: {} and {}",
            header.y_pt,
            body.y_pt
        );
    }

    #[test]
    fn a_stated_first_page_without_a_first_header_draws_none() {
        // The section states a different first page and references only the body's header: the first
        // page draws no header rather than the body's, and the second page draws the body's.
        let section = concat!(
            r#"<w:sectPr><w:titlePg/>"#,
            r#"<w:headerReference w:type="default" r:id="rIdHeader"/>"#,
            r#"<w:pgSz w:w="11906" w:h="16838"/>"#,
            r#"<w:pgMar w:top="1440" w:right="1440" w:bottom="1440" w:left="1440""#,
            r#" w:header="708" w:footer="708"/></w:sectPr>"#,
        );
        let blocks = concat!(
            r"<w:p><w:r><w:t>One</w:t></w:r></w:p>",
            r#"<w:p><w:r><w:br w:type="page"/></w:r></w:p>"#,
            r"<w:p><w:r><w:t>Two</w:t></w:r></w:p>",
        );
        let header = r"<w:hdr><w:p><w:r><w:t>Body header</w:t></w:r></w:p></w:hdr>";
        let parts = package(&[
            ("word/document.xml", body(blocks, section).as_bytes()),
            (
                "word/_rels/document.xml.rels",
                relationships(&[("rIdHeader", "header1.xml")]).as_bytes(),
            ),
            ("word/header1.xml", header.as_bytes()),
        ]);
        let laid = laid_out(&parts, Faces::carried()).expect("it renders");
        assert_eq!(laid.pages.len(), 2);
        let texts = |page: &Page| -> Vec<String> {
            lines_of(&page.items)
                .into_iter()
                .map(|line| line.text)
                .collect()
        };
        assert_eq!(texts(&laid.pages[0]), vec!["One".to_string()]);
        assert_eq!(
            texts(&laid.pages[1]),
            vec!["Body header".to_string(), "Two".to_string()]
        );
    }

    #[test]
    fn a_document_drawing_even_pages_differently_without_an_even_header_draws_none() {
        // The document states that its even pages differ and references no even header: the second
        // page draws no header rather than the body's.
        let section = concat!(
            r#"<w:sectPr><w:headerReference w:type="default" r:id="rIdHeader"/>"#,
            r#"<w:pgSz w:w="11906" w:h="16838"/>"#,
            r#"<w:pgMar w:top="1440" w:right="1440" w:bottom="1440" w:left="1440""#,
            r#" w:header="708" w:footer="708"/></w:sectPr>"#,
        );
        let blocks = concat!(
            r"<w:p><w:r><w:t>One</w:t></w:r></w:p>",
            r#"<w:p><w:r><w:br w:type="page"/></w:r></w:p>"#,
            r"<w:p><w:r><w:t>Two</w:t></w:r></w:p>",
        );
        let header = r"<w:hdr><w:p><w:r><w:t>Body header</w:t></w:r></w:p></w:hdr>";
        let settings = r"<w:settings><w:evenAndOddHeaders/></w:settings>";
        let parts = package(&[
            ("word/document.xml", body(blocks, section).as_bytes()),
            (
                "word/_rels/document.xml.rels",
                relationships(&[("rIdHeader", "header1.xml")]).as_bytes(),
            ),
            ("word/header1.xml", header.as_bytes()),
            ("word/settings.xml", settings.as_bytes()),
        ]);
        let laid = laid_out(&parts, Faces::carried()).expect("it renders");
        assert_eq!(laid.pages.len(), 2);
        let texts = |page: &Page| -> Vec<String> {
            lines_of(&page.items)
                .into_iter()
                .map(|line| line.text)
                .collect()
        };
        assert_eq!(
            texts(&laid.pages[0]),
            vec!["Body header".to_string(), "One".to_string()]
        );
        assert_eq!(texts(&laid.pages[1]), vec!["Two".to_string()]);
    }

    #[test]
    fn a_header_kind_the_document_states_as_not_differing_draws_the_body_s() {
        // The flag's own value is the document's statement: `w:val="false"` states that the kind of
        // page does not differ, so the header that kind references is not drawn and every page draws
        // the body's — the first page's `w:titlePg` in the section, and the even pages'
        // `w:evenAndOddHeaders` in the settings.
        let blocks = concat!(
            r"<w:p><w:r><w:t>One</w:t></w:r></w:p>",
            r#"<w:p><w:r><w:br w:type="page"/></w:r></w:p>"#,
            r"<w:p><w:r><w:t>Two</w:t></w:r></w:p>",
        );
        let header = r"<w:hdr><w:p><w:r><w:t>Body header</w:t></w:r></w:p></w:hdr>";
        let other = r"<w:hdr><w:p><w:r><w:t>Other header</w:t></w:r></w:p></w:hdr>";
        let geometry = concat!(
            r#"<w:pgSz w:w="11906" w:h="16838"/>"#,
            r#"<w:pgMar w:top="1440" w:right="1440" w:bottom="1440" w:left="1440""#,
            r#" w:header="708" w:footer="708"/>"#,
        );
        let cases = [
            (
                r#"<w:titlePg w:val="false"/><w:headerReference w:type="first" r:id="rIdOther"/>"#,
                "",
            ),
            (
                r#"<w:headerReference w:type="even" r:id="rIdOther"/>"#,
                r#"<w:settings><w:evenAndOddHeaders w:val="false"/></w:settings>"#,
            ),
        ];
        for (stated, settings) in cases {
            let section = format!(
                r#"<w:sectPr>{stated}<w:headerReference w:type="default" r:id="rIdHeader"/>{geometry}</w:sectPr>"#
            );
            let mut parts = package(&[
                ("word/document.xml", body(blocks, &section).as_bytes()),
                (
                    "word/_rels/document.xml.rels",
                    relationships(&[("rIdHeader", "header1.xml"), ("rIdOther", "header2.xml")])
                        .as_bytes(),
                ),
                ("word/header1.xml", header.as_bytes()),
                ("word/header2.xml", other.as_bytes()),
            ]);
            if !settings.is_empty() {
                parts.push((
                    "word/settings.xml".to_string(),
                    settings.as_bytes().to_vec(),
                ));
            }
            let laid = laid_out(&parts, Faces::carried()).expect("it renders");
            assert_eq!(laid.pages.len(), 2);
            let texts = |page: &Page| -> Vec<String> {
                lines_of(&page.items)
                    .into_iter()
                    .map(|line| line.text)
                    .collect()
            };
            assert_eq!(
                texts(&laid.pages[0]),
                vec!["Body header".to_string(), "One".to_string()],
                "{stated}"
            );
            assert_eq!(
                texts(&laid.pages[1]),
                vec!["Body header".to_string(), "Two".to_string()],
                "{stated}"
            );
        }
    }

    #[test]
    fn an_element_in_another_namespace_is_no_object_of_this_one() {
        // The census reads the same elements the arm does, by namespace and local name together: an
        // `OLEObject` in a namespace the engine does not know names no object, so the preview beside
        // it stays a drawing of its own rather than vanishing from the report as the object's.
        let blocks = concat!(
            r#"<w:p><w:r><w:object>"#,
            r#"<v:shape style="width:72pt;height:72pt"><v:imagedata r:id="rIdPreview"/></v:shape>"#,
            r#"<q:OLEObject xmlns:q="urn:example:not-office" r:id="rIdObject"/>"#,
            r"</w:object></w:r></w:p>",
        );
        let parts = package(&[
            ("word/document.xml", body(blocks, SECTION).as_bytes()),
            (
                "word/_rels/document.xml.rels",
                relationships(&[
                    ("rIdPreview", "media/image1.emf"),
                    ("rIdObject", "embeddings/oleObject1.bin"),
                ])
                .as_bytes(),
            ),
            ("word/media/image1.emf", b"x"),
            ("word/embeddings/oleObject1.bin", b"x"),
        ]);
        let laid = laid_out(&parts, Faces::carried()).expect("it renders");
        let lines: Vec<&str> = laid.unshown.iter().map(String::as_str).collect();
        assert!(
            lines.iter().any(|line| line.contains("embedded drawing")),
            "the preview is a drawing, not the object's: {lines:?}"
        );
    }

    #[test]
    fn an_object_in_a_header_no_page_draws_is_still_one_object_loss() {
        // The body ends with a section that references no header of its own, and the section before it
        // references one holding an embedded object. No page draws that header, and the package still
        // holds the object: it is one document-level object, never an object and a drawing of its
        // preview.
        let earlier = concat!(
            r"<w:p><w:pPr><w:sectPr>",
            r#"<w:headerReference w:type="default" r:id="rIdEarlier"/>"#,
            r#"<w:pgSz w:w="11906" w:h="16838"/>"#,
            r"</w:sectPr></w:pPr><w:r><w:t>One</w:t></w:r></w:p>",
        );
        let last = concat!(
            r#"<w:sectPr><w:pgSz w:w="11906" w:h="16838"/>"#,
            r#"<w:pgMar w:top="1440" w:right="1440" w:bottom="1440" w:left="1440""#,
            r#" w:header="708" w:footer="708"/></w:sectPr>"#,
        );
        let header = concat!(
            r"<w:hdr><w:p><w:r><w:object>",
            r#"<v:shape style="width:72pt;height:72pt"><v:imagedata r:id="rIdPreview"/></v:shape>"#,
            r#"<o:OLEObject r:id="rIdObject"/>"#,
            r"</w:object></w:r></w:p></w:hdr>",
        );
        let header_rels = concat!(
            r#"<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships">",
            r#"<Relationship Id="rIdPreview" Type="http://schemas.openxmlformats.org/officeDocument/"#,
            r#"2006/relationships/image" Target="media/image1.emf"/>"#,
            r#"<Relationship Id="rIdObject" Type="http://schemas.openxmlformats.org/officeDocument/"#,
            r#"2006/relationships/oleObject" Target="embeddings/oleObject1.bin"/>"#,
            r"</Relationships>",
        );
        let parts = package(&[
            ("word/document.xml", body(earlier, last).as_bytes()),
            (
                "word/_rels/document.xml.rels",
                relationships(&[("rIdEarlier", "header1.xml")]).as_bytes(),
            ),
            ("word/header1.xml", header.as_bytes()),
            ("word/_rels/header1.xml.rels", header_rels.as_bytes()),
            ("word/media/image1.emf", b"x"),
            ("word/embeddings/oleObject1.bin", b"x"),
        ]);
        let laid = laid_out(&parts, Faces::carried()).expect("it renders");
        let lines: Vec<&str> = laid.unshown.iter().map(String::as_str).collect();
        assert!(
            lines
                .iter()
                .any(|line| line.contains("1 embedded object part not drawn")),
            "{lines:?}"
        );
        assert!(
            !lines.iter().any(|line| line.contains("embedded drawing")),
            "the object's preview is not a drawing of its own: {lines:?}"
        );
    }

    #[test]
    fn an_object_whose_own_part_is_absent_is_no_object_and_its_preview_is_drawn() {
        // The document names the frame as an object's, but the package holds no object part: there is
        // no object to count, so the preview is a picture like any other and the page draws it.
        let blocks = concat!(
            r"<w:p><w:r><w:object>",
            r#"<v:shape style="width:72pt;height:72pt"><v:imagedata r:id="rIdPreview"/></v:shape>"#,
            r#"<o:OLEObject r:id="rIdObject"/>"#,
            r"</w:object></w:r></w:p>",
        );
        let rels = concat!(
            r#"<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships">",
            r#"<Relationship Id="rIdPreview" Type="http://schemas.openxmlformats.org/officeDocument/"#,
            r#"2006/relationships/image" Target="media/preview.png"/>"#,
            r#"<Relationship Id="rIdObject" Type="http://schemas.openxmlformats.org/officeDocument/"#,
            r#"2006/relationships/oleObject" Target="embeddings/oleObject1.bin"/>"#,
            r"</Relationships>",
        );
        let parts = package(&[
            ("word/document.xml", body(blocks, SECTION).as_bytes()),
            ("word/_rels/document.xml.rels", rels.as_bytes()),
            ("word/media/preview.png", &crate::test_support::build::png()),
        ]);
        let laid = laid_out(&parts, Faces::carried()).expect("it renders");
        assert_eq!(
            pictures_of(&laid.pages[0].items).len(),
            1,
            "the preview is drawn"
        );
        assert!(laid.unshown.is_empty(), "{:?}", laid.unshown);
        assert_eq!(laid.pages[0].unshown.drawn(), Vec::<String>::new());
    }

    #[test]
    fn an_object_reference_that_resolves_nowhere_is_the_missing_part() {
        // The document names the frame as an object's and the reference it names resolves to no part
        // at all: the frame holds nothing, so the page names the missing part rather than an
        // unsupported shape.
        let blocks = concat!(
            r#"<w:p><w:r><w:object><v:shape style="width:72pt;height:72pt">"#,
            r#"<o:OLEObject r:id="rIdNowhere"/>"#,
            r"</v:shape></w:object></w:r></w:p>",
        );
        let parts = package(&[
            ("word/document.xml", body(blocks, SECTION).as_bytes()),
            (
                "word/_rels/document.xml.rels",
                b"<Relationships xmlns=\"http://schemas.openxmlformats.org/package/2006/relationships\"></Relationships>",
            ),
        ]);
        let laid = laid_out(&parts, Faces::carried()).expect("it renders");
        assert_eq!(laid.pages[0].unshown.count(UnshownKind::MissingPart), 1);
        assert_eq!(laid.pages[0].unshown.count(UnshownKind::Shape), 0);
        assert!(laid.unshown.is_empty(), "{:?}", laid.unshown);
    }

    /// An object's frame whose text box holds a picture of its own, rendered: `preview` is the part
    /// the object's preview names and `inner` the nested frame's picture, each with its own bytes.
    fn nested_frames(preview: (&str, &[u8]), inner: (&str, &[u8])) -> Laid {
        let blocks = concat!(
            r#"<w:p><w:r><w:object>"#,
            r#"<v:shape style="width:72pt;height:72pt"><v:imagedata r:id="rIdPreview"/>"#,
            r#"<v:textbox><w:txbxContent><w:p><w:r><w:pict>"#,
            r#"<v:shape style="width:72pt;height:72pt"><v:imagedata r:id="rIdInner"/></v:shape>"#,
            r"</w:pict></w:r></w:p></w:txbxContent></v:textbox>",
            r#"</v:shape><o:OLEObject r:id="rIdObject"/></w:object></w:r></w:p>"#,
        );
        let rels = format!(
            concat!(
                r#"<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships">",
                r#"<Relationship Id="rIdPreview" Type="http://schemas.openxmlformats.org/officeDocument/"#,
                r#"2006/relationships/image" Target="media/{preview}"/>"#,
                r#"<Relationship Id="rIdInner" Type="http://schemas.openxmlformats.org/officeDocument/"#,
                r#"2006/relationships/image" Target="media/{inner}"/>"#,
                r#"<Relationship Id="rIdObject" Type="http://schemas.openxmlformats.org/officeDocument/"#,
                r#"2006/relationships/oleObject" Target="embeddings/oleObject1.bin"/>"#,
                r"</Relationships>",
            ),
            preview = preview.0,
            inner = inner.0
        );
        let mut parts = package(&[
            ("word/document.xml", body(blocks, SECTION).as_bytes()),
            ("word/_rels/document.xml.rels", rels.as_bytes()),
            ("word/embeddings/oleObject1.bin", b"OLE bytes"),
        ]);
        for (name, bytes) in [preview, inner] {
            parts.push((format!("word/media/{name}"), bytes.to_vec()));
        }
        laid_out(&parts, Faces::carried()).expect("it renders")
    }

    #[test]
    fn a_nested_frame_neither_is_dropped_nor_takes_the_enclosing_preview_from_the_census() {
        // Each frame keeps its own state. The object's preview is the object's, and the nested frame's
        // picture is a part like any other — a vector, it is counted as the drawing it is. The object
        // states its own part after its picture, as the format does, so only a census holding one
        // state for the outermost owner can drop that picture: it records the last preview read, the
        // nested frame's, against the object's part.
        let raster = crate::test_support::build::png();
        let dropped = nested_frames(("preview.png", &raster), ("inner.emf", b"EMF bytes"));
        let lines: Vec<&str> = dropped.unshown.iter().map(String::as_str).collect();
        assert!(
            lines
                .iter()
                .any(|line| line.contains("1 embedded object part not drawn")),
            "{lines:?}"
        );
        assert!(
            lines
                .iter()
                .any(|line| line.contains("1 embedded drawing not drawn")),
            "the nested frame's picture is counted: {lines:?}"
        );
        assert_eq!(dropped.pages[0].unshown.count(UnshownKind::Drawing), 0);

        // The same frame with the object's preview a vector: the enclosing preview is the object's and
        // is skipped, and the nested raster is no part of the census. A census that clears its state
        // when it leaves an owner rather than when it enters one loses the enclosing preview to the
        // nested owner and counts it as a drawing.
        let taken = nested_frames(("preview.emf", b"EMF bytes"), ("inner.png", &raster));
        let lines: Vec<&str> = taken.unshown.iter().map(String::as_str).collect();
        assert!(
            lines
                .iter()
                .any(|line| line.contains("1 embedded object part not drawn")),
            "{lines:?}"
        );
        assert!(
            !lines
                .iter()
                .any(|line| line.contains("embedded drawing not drawn")),
            "the enclosing preview is the object's: {lines:?}"
        );
        assert_eq!(taken.pages[0].unshown.count(UnshownKind::Drawing), 0);
    }

    #[test]
    fn a_run_below_the_page_is_named_as_a_gap() {
        // A box anchored below the page's own edge draws its text where the document puts it, and the
        // page names the run the picture cannot show: the crossing is vertical, so it is the finishing
        // pass's to name rather than a column's.
        let drawing = format!(
            concat!(
                r#"<w:drawing><wp:anchor><wp:simplePos x="0" y="0"/>"#,
                r#"<wp:positionH relativeFrom="page"><wp:posOffset>0</wp:posOffset></wp:positionH>"#,
                r#"<wp:positionV relativeFrom="page"><wp:posOffset>{below}</wp:posOffset></wp:positionV>"#,
                r#"<wp:extent cx="1828800" cy="457200"/><a:graphic>"#,
                r#"<a:graphicData uri="http://schemas.openxmlformats.org/drawingml/2006/wordprocessingDrawing">"#,
                r"<wps:wsp><wps:txbx><w:txbxContent><w:p><w:r><w:t>Below</w:t></w:r></w:p>",
                r"</w:txbxContent></wps:txbx></wps:wsp></a:graphicData></a:graphic></wp:anchor></w:drawing>",
            ),
            below = 25_400_000_i64,
        );
        let blocks = format!(r"<w:p><w:r>{drawing}</w:r></w:p>");
        let parts = package(&[("word/document.xml", body(&blocks, SECTION).as_bytes())]);
        let laid = laid_out(&parts, Faces::carried()).expect("it renders");
        assert_eq!(
            lines_of(&laid.pages[0].items)[0].text,
            "Below",
            "the run is drawn"
        );
        // The run is only named by the finishing pass every family shares, so the arm's own layout is
        // handed to it with the producer the Office arms use.
        let rendered =
            crate::render::finish::finish(crate::vocabulary::Family::Docx, laid, |pages, fit| {
                crate::render::draw::draw_pages(
                    pages,
                    fit,
                    vocabulary().reading.raster_long_side_px,
                    vocabulary().reading.raster_max_scale,
                    Faces::carried(),
                )
            });
        let crate::render::Rendered::Pages { pages, .. } = rendered else {
            panic!("the document renders");
        };
        assert!(
            pages[0]
                .unshown
                .iter()
                .any(|line| line.contains("past the page's edge")),
            "{:?}",
            pages[0].unshown
        );
    }

    #[test]
    fn a_body_cut_before_its_own_element_is_named_with_the_part() {
        // The part states no page, so the document is refused — and the refusal names the part and
        // the cut, as the reading of the same bytes names it, rather than as a document with no page.
        let parts = package(&[(
            "word/document.xml",
            b"<w:document xmlns:w=\"http://schemas.openxmlformats.org/wordprocessingml/2006/main\"",
        )]);
        let Err(failure) = laid_out(&parts, Faces::carried()) else {
            panic!("the document is refused");
        };
        assert_eq!(failure.class, "usage");
        assert_eq!(
            failure.reason,
            crate::support::part_cut_note("word/document.xml")
        );
    }

    #[test]
    fn a_package_with_no_document_part_is_refused() {
        let parts = package(&[("word/styles.xml", b"<w:styles/>")]);
        let Err(failure) = laid_out(&parts, Faces::carried()) else {
            panic!("the package is refused");
        };
        assert_eq!(failure.class, "usage");
        assert_eq!(failure.reason, vocabulary().marks.get("render_unreadable"));
    }

    #[test]
    fn a_body_nested_past_the_bound_is_read_down_to_it_and_named() {
        // A part this deep is read down to the bound rather than answered as a document it could
        // not read: the text above the bound is drawn and the bound is named.
        let bound = vocabulary().limits.xml_element_depth_max;
        let mut deep = String::from("<w:document><w:body><w:p><w:r><w:t>shallow</w:t></w:r></w:p>");
        for _ in 0..bound {
            deep.push_str("<w:p>");
        }
        deep.push_str("<w:r><w:t>deep</w:t></w:r>");
        for _ in 0..bound {
            deep.push_str("</w:p>");
        }
        deep.push_str("</w:body></w:document>");
        let parts = package(&[("word/document.xml", deep.as_bytes())]);
        let laid = laid_out(&parts, Faces::carried()).expect("the body is read");
        let drawn: String = laid
            .pages
            .iter()
            .flat_map(|page| lines_of(&page.items))
            .map(|line| line.text)
            .collect();
        assert!(
            drawn.contains("shallow"),
            "the text above the bound is drawn"
        );
        assert!(!drawn.contains("deep"), "the text below it is left out");
        let named = laid
            .unshown
            .iter()
            .find(|line| line.contains("nests past the"))
            .expect("the bound is named");
        assert!(
            named.contains(&bound.to_string()),
            "the bound's own value is stated: {named}"
        );
    }

    #[test]
    fn a_document_with_no_body_is_empty_not_unreadable() {
        let parts = package(&[("word/document.xml", b"<w:document/>")]);
        let laid = laid_out(&parts, Faces::carried()).expect("it reads");
        assert!(laid.pages.is_empty(), "there is no page to draw");
    }

    #[test]
    fn a_drawing_the_body_names_twice_is_one_loss() {
        // Two drawings name the same vector part, and the part is what the report counts: a loss is
        // the part the package holds, not the reference that draws it. The page names nothing, since
        // the document census already counts the part.
        let picture = concat!(
            r"<w:p><w:r><w:drawing><wp:inline>",
            r#"<wp:extent cx="914400" cy="914400"/>"#,
            r#"<a:graphic><a:graphicData><a:blip r:embed="rIdDrawing"/></a:graphicData></a:graphic>"#,
            r"</wp:inline></w:drawing></w:r></w:p>",
        );
        let document = body(&format!("{picture}{picture}"), SECTION);
        let mut parts = package(&[
            ("word/document.xml", document.as_bytes()),
            (
                "word/_rels/document.xml.rels",
                relationships(&[("rIdDrawing", "media/drawing.emf")]).as_bytes(),
            ),
        ]);
        parts.push(("word/media/drawing.emf".to_string(), b"EMF bytes".to_vec()));
        let laid = laid_out(&parts, Faces::carried()).expect("it renders");
        assert_eq!(
            laid.pages[0].unshown.drawn(),
            Vec::<String>::new(),
            "the page names no part the census counts"
        );
        assert_eq!(
            laid.unshown,
            vec![
                vocabulary()
                    .marks
                    .format("render_unshown_drawing", &[("count", "1"), ("s", "")])
            ],
            "one part is one loss"
        );
    }

    #[test]
    fn a_vector_drawing_named_by_two_anchors_is_one_document_level_loss() {
        // Both anchors name the same vector part the package holds: one drawing at document level,
        // and no page loss.
        let blocks = format!(
            r"<w:p><w:r>{}{}</w:r></w:p>",
            anchored("914400", "914400", "rIdDrawing", "page", "0", "0"),
            anchored("914400", "914400", "rIdDrawing", "page", "0", "0"),
        );
        let mut parts = package(&[
            ("word/document.xml", body(&blocks, SECTION).as_bytes()),
            (
                "word/_rels/document.xml.rels",
                relationships(&[("rIdDrawing", "media/drawing.emf")]).as_bytes(),
            ),
        ]);
        parts.push(("word/media/drawing.emf".to_string(), b"EMF bytes".to_vec()));
        let laid = laid_out(&parts, Faces::carried()).expect("it renders");
        assert_eq!(laid.pages[0].unshown.drawn(), Vec::<String>::new());
        assert_eq!(
            laid.unshown,
            vec![
                vocabulary()
                    .marks
                    .format("render_unshown_drawing", &[("count", "1"), ("s", "")])
            ]
        );
    }

    #[test]
    fn a_vector_drawing_the_package_does_not_hold_is_named_on_its_page() {
        // The frame names a vector part the package lacks: there is no part for the census to count,
        // so the frame itself is the page's loss.
        let blocks = format!(
            r"<w:p><w:r>{}</w:r></w:p>",
            drawing("914400", "457200", "rIdDrawing")
        );
        let parts = package(&[
            ("word/document.xml", body(&blocks, SECTION).as_bytes()),
            (
                "word/_rels/document.xml.rels",
                relationships(&[("rIdDrawing", "media/drawing.emf")]).as_bytes(),
            ),
        ]);
        let laid = laid_out(&parts, Faces::carried()).expect("it renders");
        assert_eq!(
            laid.pages[0].unshown.drawn(),
            vec![
                vocabulary()
                    .marks
                    .format("render_unshown_missing_part", &[("count", "1"), ("s", "")])
            ]
        );
        assert_eq!(
            laid.unshown,
            Vec::<String>::new(),
            "the package holds no part to count"
        );
    }

    #[test]
    fn a_video_the_package_holds_is_counted_at_document_level() {
        // A video part the package holds is a part no page draws, so the document's report counts it
        // from the part itself: one part is one loss however many drawings name it.
        let parts = package(&[
            (
                "word/document.xml",
                body(
                    "<w:p><w:r><w:t>Media beside the text</w:t></w:r></w:p>",
                    SECTION,
                )
                .as_bytes(),
            ),
            ("word/media/movie.mp4", b"video"),
        ]);
        let laid = laid_out(&parts, Faces::carried()).expect("it renders");
        assert_eq!(
            laid.unshown,
            vec![
                vocabulary()
                    .marks
                    .format("render_unshown_video", &[("count", "1"), ("s", "")])
            ]
        );
        assert_eq!(laid.pages[0].unshown.drawn(), Vec::<String>::new());
    }

    #[test]
    fn a_linked_video_is_named_on_its_page() {
        // The drawing links to a video rather than embedding one: the link names a file outside the
        // package, so nothing counts it and the page that states it names it.
        let drawing = concat!(
            r"<w:p><w:r><w:drawing><wp:inline>",
            r#"<wp:extent cx="914400" cy="914400"/>"#,
            r#"<a:graphic><a:graphicData><a:videoFile r:link="rIdVideo"/></a:graphicData>"#,
            r"</a:graphic></wp:inline></w:drawing></w:r></w:p>",
        );
        let rels = concat!(
            r#"<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships">",
            r#"<Relationship Id="rIdVideo" Type="http://schemas.openxmlformats.org/"#,
            r#"officeDocument/2006/relationships/video" Target="file:///movie.mp4" "#,
            r#"TargetMode="External"/></Relationships>"#,
        );
        let parts = package(&[
            ("word/document.xml", body(drawing, SECTION).as_bytes()),
            ("word/_rels/document.xml.rels", rels.as_bytes()),
        ]);
        let laid = laid_out(&parts, Faces::carried()).expect("it renders");
        assert_eq!(laid.pages[0].unshown.count(UnshownKind::Link), 1);
        assert!(laid.unshown.is_empty(), "{:?}", laid.unshown);
    }

    #[test]
    fn an_object_written_in_the_older_markup_is_still_one_object_loss() {
        // A `w:pict` states the object as a `w:object` does: the census reads the same elements the
        // arm classifies its frames by, so the object is one loss and its EMF preview is not also a
        // drawing of its own.
        let blocks = concat!(
            r#"<w:p><w:r><w:pict><v:shape style="width:72pt;height:72pt">"#,
            r#"<v:imagedata r:id="rIdPreview"/><o:OLEObject r:id="rIdObject"/>"#,
            r"</v:shape></w:pict></w:r></w:p>",
        );
        let rels = concat!(
            r#"<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships">",
            r#"<Relationship Id="rIdPreview" Type="http://schemas.openxmlformats.org/"#,
            r#"officeDocument/2006/relationships/image" Target="media/preview.emf"/>"#,
            r#"<Relationship Id="rIdObject" Type="http://schemas.openxmlformats.org/"#,
            r#"officeDocument/2006/relationships/oleObject" Target="embeddings/oleObject1.bin"/>"#,
            r"</Relationships>",
        );
        let parts = package(&[
            ("word/document.xml", body(blocks, SECTION).as_bytes()),
            ("word/_rels/document.xml.rels", rels.as_bytes()),
            ("word/media/preview.emf", b"EMF bytes"),
            ("word/embeddings/oleObject1.bin", b"OLE bytes"),
        ]);
        let laid = laid_out(&parts, Faces::carried()).expect("it renders");
        assert_eq!(
            laid.unshown,
            vec![
                vocabulary()
                    .marks
                    .format("render_unshown_object", &[("count", "1"), ("s", "")])
            ],
            "one object, and its preview is not a drawing of its own"
        );
        assert_eq!(laid.pages[0].unshown.drawn(), Vec::<String>::new());
    }

    #[test]
    fn a_picture_stating_no_size_is_named_as_the_picture_it_is() {
        // The drawing embeds a picture and states no extent to place it by: it cannot be drawn, and
        // it is named as a picture — the kind of thing the frame holds — not as a shape.
        let blocks = concat!(
            r"<w:p><w:r><w:drawing><wp:inline><a:graphic><a:graphicData ",
            r#"uri="http://schemas.openxmlformats.org/drawingml/2006/picture">"#,
            r#"<pic:pic><pic:nvPicPr><pic:cNvPr id="1" name="Picture 1"/></pic:nvPicPr>"#,
            r#"<pic:blipFill><a:blip r:embed="rId6"/></pic:blipFill></pic:pic>"#,
            r"</a:graphicData></a:graphic></wp:inline></w:drawing></w:r></w:p>",
        );
        let rels = concat!(
            r#"<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships">",
            r#"<Relationship Id="rId6" Type="http://schemas.openxmlformats.org/"#,
            r#"officeDocument/2006/relationships/image" Target="media/image1.png"/>"#,
            r"</Relationships>",
        );
        let parts = package(&[
            ("word/document.xml", body(blocks, SECTION).as_bytes()),
            ("word/_rels/document.xml.rels", rels.as_bytes()),
            ("word/media/image1.png", &crate::test_support::build::png()),
        ]);
        let laid = laid_out(&parts, Faces::carried()).expect("it renders");
        assert_eq!(laid.pages[0].unshown.count(UnshownKind::Picture), 1);
        assert_eq!(laid.pages[0].unshown.count(UnshownKind::Shape), 0);
    }

    #[test]
    fn a_linked_video_s_still_is_drawn_beside_the_link_it_names() {
        // The frame states a video it plays and the still it shows: the link names a file outside
        // the package, so the page names it, and the still is a raster part of its own, so the page
        // draws it rather than leaving the one part neither drawn nor named.
        let blocks = concat!(
            r"<w:p><w:r><w:drawing><wp:inline>",
            r#"<wp:extent cx="914400" cy="914400"/>"#,
            r#"<a:graphic><a:graphicData><a:videoFile r:link="rIdVideo"/>"#,
            r#"<a:blip r:embed="rIdStill"/></a:graphicData></a:graphic>"#,
            r"</wp:inline></w:drawing></w:r></w:p>",
        );
        let rels = concat!(
            r#"<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships">",
            r#"<Relationship Id="rIdStill" Type="http://schemas.openxmlformats.org/"#,
            r#"officeDocument/2006/relationships/image" Target="media/image1.png"/>"#,
            r#"<Relationship Id="rIdVideo" Type="http://schemas.openxmlformats.org/"#,
            r#"officeDocument/2006/relationships/video" Target="file:///movie.mp4" "#,
            r#"TargetMode="External"/></Relationships>"#,
        );
        let parts = package(&[
            ("word/document.xml", body(blocks, SECTION).as_bytes()),
            ("word/_rels/document.xml.rels", rels.as_bytes()),
            ("word/media/image1.png", &crate::test_support::build::png()),
        ]);
        let laid = laid_out(&parts, Faces::carried()).expect("it renders");
        assert_eq!(laid.pages[0].unshown.count(UnshownKind::Link), 1);
        assert_eq!(pictures_of(&laid.pages[0].items).len(), 1);
        assert!(laid.unshown.is_empty(), "{:?}", laid.unshown);
    }

    #[test]
    fn a_linked_video_the_package_holds_leaves_its_still_the_page_s() {
        // The link resolves to a video part the package holds, so the document's report counts it and
        // the page names nothing for it. The still the same frame carries is a raster part the census
        // does not count, so the page still draws it rather than leaving it neither drawn nor named.
        let blocks = concat!(
            r"<w:p><w:r><w:drawing><wp:inline>",
            r#"<wp:extent cx="914400" cy="914400"/>"#,
            r#"<a:graphic><a:graphicData><a:videoFile r:link="rIdVideo"/>"#,
            r#"<a:blip r:embed="rIdStill"/></a:graphicData></a:graphic>"#,
            r"</wp:inline></w:drawing></w:r></w:p>",
        );
        let rels = concat!(
            r#"<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships">",
            r#"<Relationship Id="rIdStill" Type="http://schemas.openxmlformats.org/"#,
            r#"officeDocument/2006/relationships/image" Target="media/image1.png"/>"#,
            r#"<Relationship Id="rIdVideo" Type="http://schemas.openxmlformats.org/"#,
            r#"officeDocument/2006/relationships/video" Target="media/movie.mp4"/>"#,
            r"</Relationships>",
        );
        let parts = package(&[
            ("word/document.xml", body(blocks, SECTION).as_bytes()),
            ("word/_rels/document.xml.rels", rels.as_bytes()),
            ("word/media/image1.png", &crate::test_support::build::png()),
            ("word/media/movie.mp4", b"MP4 bytes"),
        ]);
        let laid = laid_out(&parts, Faces::carried()).expect("it renders");
        assert_eq!(laid.pages[0].unshown.count(UnshownKind::Link), 0);
        assert_eq!(pictures_of(&laid.pages[0].items).len(), 1);
        assert_eq!(laid.unshown.len(), 1, "{:?}", laid.unshown);
    }

    #[test]
    fn a_vml_video_is_named_as_the_link_it_is() {
        // The older markup states the video as a `v:video` beside the picture it shows, and names no
        // id of its own: it is a link like any other, named on its page, and its still is drawn.
        let blocks = concat!(
            r#"<w:p><w:r><w:pict><v:shape style="width:72pt;height:72pt">"#,
            r#"<v:imagedata r:id="rIdStill"/><v:video/></v:shape></w:pict></w:r></w:p>"#,
        );
        let rels = concat!(
            r#"<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships">",
            r#"<Relationship Id="rIdStill" Type="http://schemas.openxmlformats.org/"#,
            r#"officeDocument/2006/relationships/image" Target="media/image1.png"/>"#,
            r"</Relationships>",
        );
        let parts = package(&[
            ("word/document.xml", body(blocks, SECTION).as_bytes()),
            ("word/_rels/document.xml.rels", rels.as_bytes()),
            ("word/media/image1.png", &crate::test_support::build::png()),
        ]);
        let laid = laid_out(&parts, Faces::carried()).expect("it renders");
        assert_eq!(laid.pages[0].unshown.count(UnshownKind::Link), 1);
        assert_eq!(pictures_of(&laid.pages[0].items).len(), 1);
    }
}
