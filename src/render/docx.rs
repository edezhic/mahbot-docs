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
//! Each section the body states — its page, margins, columns, start type, page numbering and header
//! and footer — the body's paragraphs and tables in order, each paragraph's own properties and its
//! style chain's, the numbering a list level states, the tables' styles, grids, fills, borders,
//! merges, row heights and cell alignment, the header and the footer each page draws with its
//! `PAGE`, `NUMPAGES` and `SECTIONPAGES` fields
//! filled in, the footnotes at the bottom of the page their reference starts on, and pictures at
//! their stated size, inline or anchored where the document places them, the content of an inline
//! content control, a text box's own blocks drawn in the box its shape states, an equation's own
//! construct — its fractions, scripts, radicals, limits, matrices and delimiters, laid out as its
//! markup states them — and the branch an `mc:AlternateContent` selects — one branch, never both,
//! so the text a producer wrote twice is drawn once. A page whose kind the document states draws the
//! part the section references for that kind rather than the body's, so a stated first page with no
//! first-page header draws none. The document's `w:background` is drawn as a full-page fill behind
//! every page when the document displays it, and named where it is not displayed or cannot be
//! drawn. The body starts below the header each page draws when that header is taller than the top
//! margin, and the header's page-count inputs settle over bounded passes before the body is
//! paginated. A frame it cannot draw is named on its page, and a part of the package no page draws
//! in the document's report; [`crate::render`] states which loss belongs to which level.
//!
//! # Where it deliberately differs
//!
//! * A footnote's mark — the superscript number at its reference and the number before the note's
//!   own text — is drawn in a smaller size and raised by [`text::SUPERSCRIPT_RISE`] of the run's size. It
//!   belongs to its line while that rise is inside the band [`lines_of`](super::lines_of) groups by,
//!   which it is for a run up to about thirteen points — every size a created document states. A
//!   larger run's mark is grouped as its own line, by the same rule the record's extractor applies.
//! * A run is drawn in the face the document embeds for it, else the face it names for the run's
//!   slot — or its metric-compatible counterpart — else a face of that family's class that can draw
//!   it, else a face the set holds that can. `src/font/set.rs` states the order, what each step
//!   leaves undrawn, and which of them the notes name. Where that moves a line break compared with
//!   the outside suite, the comparison names the divergence rather than this arm borrowing another
//!   face's metrics.
//! * A word that does not fit on the line it stands on is broken at the last opportunity the break
//!   rule finds that fits ([`crate::font::break`]) — so a sentence with no spaces in it is laid out
//!   rather than left running off the page. A non-breaking space never breaks, a soft hyphen is a
//!   break opportunity whose hyphen is drawn from the run's own face, and a word too wide for its
//!   column is clipped at the column's edge while the line keeps its whole text. A word of a script
//!   whose boundaries need a dictionary this engine has not is drawn as it stands and the page says
//!   so once.
//! * A justified line stretches its inter-word spaces to the column's right edge — every line but
//!   the last, which a distributed paragraph stretches too. Line spacing, space before and after,
//!   indentation precedence, keep-with-next, keep-lines, widow and orphan control follow the
//!   document's own statements, and a run's superscript, subscript, underline, strikethrough,
//!   highlight, capitals, small capitals and letter spacing are drawn.
//! * A section's columns are laid out with their gaps, unequal widths and separators; a column break
//!   starts the next column; a continuous section break keeps the page unless the page geometry
//!   changes; and a multi-column section balances its last page. A section's page numbers restart
//!   and format as it states, and a header or footer it does not reference is linked to the previous
//!   section's.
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
//! * A table resolves its style from the package's style table — its base style, look flags and
//!   conditional regions — applying the package's default table style where it names none; a style
//!   the package does not carry is named and the table draws its own direct formatting. A border
//!   resolves as the format resolves it: a cell's own edge over the table's, the heavier of two
//!   adjacent edges, and the left or above edge on a tie; it is drawn in the stated weight, colour,
//!   dash, double or compound form, and a wave is drawn as a dash and named. A pattern shading is
//!   named and not drawn. A row splits across a page at its lines unless it states it may not; a row
//!   that may not split and is taller than a page splits anyway and the page names it. A heading row
//!   repeats on every page the table spans, and a merged cell crossing a page break is drawn in
//!   parts and named. A row whose exact height clips content names the lines it hid.
//! * A `PAGEREF` and a `TOC` field are drawn from the cached result the document carries, not
//!   worked out again: the writer filled them from its own layout pass rather than this arm's, and a
//!   document that states no result shows nothing where the field stands.
//! * A run stating a size taller than its page is drawn at the page's height, and the notes say so;
//!   the tabs past the tabs a paragraph may hold are not drawn, and the page names them.
//!
//! The bounds it enforces are the vocabulary's: the pages one call may produce, the largest page a
//! document may state, the things one page may hold ([`Page::push`]), and the tabs one paragraph may
//! state.

use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::rc::Rc;

use crate::font::order::{self, Direction};
use crate::font::set::{Embedded, Faces, Metrics, Named, Run};
use crate::font::unicode::Slot;
use crate::operation::Failure;
use crate::package::family::{
    DOCX_BASE, DOCX_BODY_PART, DOCX_FONT_TABLE_PART, DOCX_FOOTNOTES_PART, DOCX_NUMBERING_PART,
    DOCX_SETTINGS_PART, DOCX_STYLES_PART, DOCX_THEME_PART,
};
use crate::unshown::UnshownKind;
use crate::vocabulary::vocabulary;
use crate::writing::docx::layout::read::{self, attribute_any, on, twips};
use crate::writing::docx::layout::text::{Font, tab_stop};

use self::word::Count;
use super::frame::{Holds, Media, Stated};
use super::package::Package;
use super::page;
use super::shape::{
    Arrow, ArrowSize, ArrowType, Effect, Fill, Gradient, GradientKind, Ink, Issue, LineCap,
    LineJoin, Orientation, Placement as GroupPlacement, ShapePaint, Stroke, Transform,
    apply_placement, fill_child, geometry, paint, truthy, unique_issues,
};
use super::table::{
    self as shared_table, BorderForm, Edge, FallbackForm, HeightRule, VerticalAlign,
};
use super::text::{self, Case, Rendered};
use super::theme::{self, Theme};
use super::xml::Node;
use super::{Item, Laid, Page, Rule, Text, parsed};

mod numbering;
mod sections;
pub(crate) mod word;

/// Lay a docx document out as its pages.
///
/// The file name and formula input are unused: a Word document holds no formula and the arm names
/// no output file. The arm takes them because the dispatcher hands every Office arm the same
/// arguments — the package, the file name, the faces and the workbook's formula input — so a
/// family's arm has one signature.
///
/// # Errors
///
/// The package holds no readable `word/document.xml`. That is the caller's to fix and is refused with
/// the vocabulary's own sentence; a page past the size bound is refused by the finishing pass every
/// family shares.
#[expect(
    clippy::too_many_lines,
    reason = "reading the package and settling the header's page counts before furnishing its pages"
)]
pub(crate) fn render(
    parts: &[(String, Vec<u8>)],
    _file_name: &str,
    faces: &Faces,
    _formula: &crate::FormulaInput,
) -> Result<Laid, Failure> {
    let package = Package::new(parts);
    // The body part read as its tree. One that reaches a bound is named as that bound — malformed
    // XML names the part and the fault, too many elements names the element bound — rather than as
    // a file that could not be read; only a package holding no such part is unreadable. A body that
    // nests past the depth bound is read down to it, and the block that names a part a render could
    // not read whole states the bound.
    let Some(document) = package.tree(DOCX_BODY_PART) else {
        return Err(match package.refused() {
            Some((part, bound)) => bound.failure(&part),
            None => super::refusal("render_unreadable"),
        });
    };
    // A body part that reads but states no body holds no block to draw: the document is empty, not
    // unreadable, so it answers the sentence a document with no page answers — unless the part was
    // cut before its own element, which the reading of the same bytes names with the part too.
    let Some(body) = document.child("w:body") else {
        return match package.refused_for(DOCX_BODY_PART) {
            Some(bound @ super::PartBound::CutShort) => Err(bound.failure(DOCX_BODY_PART)),
            _ => Ok(Laid::default()),
        };
    };
    let settings = read_settings(&package);
    let styles = Styles::read(&package, &settings);
    let background = read_background(&document, &styles, settings.display_background);
    // The faces the document embeds outrank everything the caller's set holds. The pages' glyphs and
    // face ids are recorded against this set, so it is the one the drawing half is handed.
    let faces = &faces.with_document(embedded(&package));
    let ideographs = settings.ideographs;
    // The media parts an object's preview names, from the package's own statement before any page is
    // laid out: an object is one loss where the census counts the object's own part, so its preview
    // is not also a drawing, whether or not a page draws the part that holds it. An object states
    // that the `v:imagedata` or `a:blip` inside it is its preview, in any of the three elements this
    // arm classifies frames by (`w:drawing`, `w:pict` and `w:object` alike).
    let previews = super::package::object_previews(&package, DOCX_BASE, &OBJECTS);
    let body_rels = package.targets(DOCX_BODY_PART);
    let context = Context {
        rels: &body_rels,
        package: &package,
        faces,
        note: None,
        table_depth: 0,
    };
    let blocks = read_blocks(
        body,
        &styles,
        &mut Counters::new(),
        &mut Fields::default(),
        None,
        None,
        &context,
    );
    let (chunks, section_nodes) = section_chunks(blocks, body);
    let specs: Vec<Section> = section_nodes
        .iter()
        .map(|node| Section::of(node.as_ref()))
        .collect();
    let furniture = furnitures(
        &package,
        &styles,
        faces,
        &body_rels,
        &specs,
        &section_nodes,
        settings.even_and_odd,
    );
    let footnotes = read_footnotes(&package, &styles, faces);

    let header_counts = furniture.iter().any(|furniture| {
        blocks_hold_count(furniture.body.0.as_slice())
            || blocks_hold_count(furniture.first.0.as_slice())
            || blocks_hold_count(furniture.even.0.as_slice())
    });
    let mut notes = Vec::new();
    let mut total = 0_usize;
    let mut section_counts = vec![0_usize; specs.len()];
    let mut settled = !header_counts;
    let mut remaining = if header_counts {
        vocabulary().engine.docx_header_passes_max
    } else {
        1
    };
    let mut layout = loop {
        let mut layout = Layout::new(&styles, &package, specs[0].clone(), faces, ideographs);
        layout.furniture = &furniture;
        layout.background = background;
        layout.estimated_total = total;
        layout.estimated_section_pages.clone_from(&section_counts);
        layout.open();
        for (index, chunk) in chunks.iter().enumerate() {
            if index > 0 {
                layout.start_section(index, specs[index].clone());
            }
            layout.set_balance(chunk, &specs[index]);
            layout.blocks(chunk, specs[index].column());
        }
        layout.close();
        let next_total = layout.pages.len();
        let next_counts = layout.section_page_counts(specs.len());
        let agrees = !header_counts || (next_total == total && next_counts == section_counts);
        total = next_total;
        section_counts = next_counts;
        remaining -= 1;
        if agrees {
            settled = true;
            break layout;
        }
        if remaining == 0 {
            break layout;
        }
    };
    if !settled {
        notes.push(
            vocabulary()
                .marks
                .get("render_page_count_unsettled")
                .to_string(),
        );
    }
    layout.settle();
    layout.furnish(&specs, &furniture, &footnotes);

    let mut unshown = Vec::new();
    if layout.truncated {
        unshown.push(super::finish::truncated_mark());
    }
    // A page size a section states and this arm cannot draw is stated in a note, not silently
    // replaced by the default page.
    if section_nodes
        .iter()
        .any(|node| page_size_ignored(node.as_ref()))
    {
        let ignored = vocabulary().marks.get("render_page_size_ignored");
        notes.push(ignored.to_string());
    }
    // An auxiliary part — a header, a style table, a footnote list — refused for reaching one of its
    // bounds is named rather than passed off as absent, each one the reading half names too.
    unshown.extend(package.refused_lines());
    // The media, diagram and embedded-object parts the package holds and no page draws are counted
    // from the parts themselves, as a reading counts them, rather than from where the body references
    // them: one part is one loss however many drawings name it, and an object's preview is skipped
    // where the census counts the object's own part.
    for line in super::package::unopened(&package, DOCX_BASE, &previews).drawn() {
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
    let Some(table) = package.tree(DOCX_FONT_TABLE_PART) else {
        return Vec::new();
    };
    let relationships = package.targets(DOCX_FONT_TABLE_PART);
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
#[expect(
    clippy::struct_excessive_bools,
    reason = "each states one setting the renderer reads from the settings part"
)]
struct Settings {
    /// Whether the document breaks between Chinese and Japanese characters: its compatibility mode
    /// is at or past Word 2010's, the default when it states none.
    ideographs: bool,
    /// Whether it draws its even pages differently.
    even_and_odd: bool,
    /// Whether the document states Word's simplified table-border conflict rules.
    simplified_borders: bool,
    /// The scheme slots its own `w:clrSchemeMapping` applies.
    scheme_map: BTreeMap<String, String>,
    /// Whether the document states that its background is displayed.
    display_background: bool,
}

/// Read the settings part once for every setting the renderer reads from it.
fn read_settings(package: &Package<'_>) -> Settings {
    let Some(settings) = package.tree(DOCX_SETTINGS_PART) else {
        return Settings {
            ideographs: true,
            even_and_odd: false,
            simplified_borders: false,
            scheme_map: paint::default_map(),
            display_background: false,
        };
    };
    let compat = settings.child("w:compat");
    let ideographs = compat
        .into_iter()
        .flat_map(|compat| compat.children_named("w:compatSetting"))
        .find(|setting| setting.attribute("w:name") == Some("compatibilityMode"))
        .and_then(|setting| setting.attribute("w:val"))
        .and_then(|value| value.trim().parse::<u32>().ok())
        .is_none_or(|mode| mode >= 14);
    let simplified_borders = compat
        .and_then(|compat| compat.child("w:useSingleBorderforContiguousCells"))
        .is_some_and(|flag| on(flag.attribute("w:val")).unwrap_or(true));
    let even_and_odd = settings
        .child("w:evenAndOddHeaders")
        .is_some_and(|even| on(even.attribute("w:val")).unwrap_or(true));
    let display_background = settings
        .child("w:displayBackgroundShape")
        .is_some_and(|shape| on(shape.attribute("w:val")).unwrap_or(true));
    Settings {
        ideographs,
        even_and_odd,
        simplified_borders,
        scheme_map: word_scheme_map(&settings),
        display_background,
    }
}

/// A document's `w:background` as the renderer can draw or name it.
#[derive(Clone, Copy)]
struct Background {
    /// The full-page fill the background states, when it states a colour this arm can draw.
    fill: Option<page::Colour>,
    /// Whether the background is not drawn and must be named on every page.
    unshown: bool,
    /// Whether the stated colour is drawn and a form the arm cannot draw is not.
    form_unshown: bool,
}

/// Read `w:background` from the document, resolving its colour through the document's theme.
fn read_background(document: &Node, styles: &Styles, displayed: bool) -> Option<Background> {
    let node = document.child("w:background")?;
    let colour = word_colour(
        node.attribute("w:color"),
        node.attribute("w:themeColor"),
        node.attribute("w:themeTint"),
        node.attribute("w:themeShade"),
        &styles.formats.colours,
        &styles.scheme_map,
    );
    let form = !node.children.is_empty();
    if colour.is_none() && !form && node.attributes().next().is_none() {
        return None;
    }
    Some(if displayed {
        Background {
            fill: colour,
            unshown: colour.is_none(),
            form_unshown: colour.is_some() && form,
        }
    } else {
        Background {
            fill: None,
            unshown: true,
            form_unshown: false,
        }
    })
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
    body: (Rc<Vec<Block>>, Rc<Vec<Block>>),
    /// What the section's first page draws, when it states a different one.
    first: (Rc<Vec<Block>>, Rc<Vec<Block>>),
    /// What its even pages draw, when the document states those.
    even: (Rc<Vec<Block>>, Rc<Vec<Block>>),
    /// Whether the section states a first page of its own.
    title_pg: bool,
    /// Whether the document draws its even pages differently.
    even_and_odd: bool,
}

impl Furniture {
    /// The header and footer page `printed` draws: the section's first page's when it states a
    /// different one, an even page's when the document states those, and the body's otherwise.
    ///
    /// A section that states a kind of page draws that kind's own parts even when it references
    /// none for it: a first page stated through `w:titlePg` with no first-page header draws no
    /// header there rather than the body's, because the document states which pages differ, not
    /// that a differing page repeats the body's.
    fn of(&self, first: bool, printed: u64) -> (&[Block], &[Block]) {
        if first && self.title_pg {
            (self.first.0.as_slice(), self.first.1.as_slice())
        } else if self.even_and_odd && printed.is_multiple_of(2) {
            (self.even.0.as_slice(), self.even.1.as_slice())
        } else {
            (self.body.0.as_slice(), self.body.1.as_slice())
        }
    }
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
        table_depth: 0,
    };
    read_blocks(
        &root,
        styles,
        &mut Counters::new(),
        &mut Fields::default(),
        None,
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
    let Some(root) = package.tree(DOCX_FOOTNOTES_PART) else {
        return Vec::new();
    };
    let rels = package.targets(DOCX_FOOTNOTES_PART);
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
            table_depth: 0,
        };
        let blocks = read_blocks(
            note,
            styles,
            &mut Counters::new(),
            &mut Fields::default(),
            Some("FootnoteText"),
            None,
            &context,
        );
        notes.push((id, blocks));
    }
    notes
}

/// The blocks each section ends with, and the section properties that end each chunk: the `w:sectPr`
/// of the paragraph ending it, or the body's own direct one for the final chunk.
fn section_chunks(blocks: Vec<Block>, body: &Node) -> (Vec<Vec<Block>>, Vec<Option<Node>>) {
    let mut chunks = Vec::new();
    let mut nodes = Vec::new();
    let mut current = Vec::new();
    for block in blocks {
        let ends = match &block {
            Block::Paragraph(paragraph) => paragraph.section.clone(),
            Block::Table(_) => None,
        };
        current.push(block);
        if let Some(node) = ends {
            chunks.push(std::mem::take(&mut current));
            nodes.push(Some(node));
        }
    }
    if chunks.is_empty() || !current.is_empty() {
        chunks.push(current);
        nodes.push(body.children_named("w:sectPr").last().cloned());
    }
    (chunks, nodes)
}

/// The header and footer furniture each section's pages draw, carrying an unstated kind from the
/// section before it.
fn furnitures(
    package: &Package<'_>,
    styles: &Styles,
    faces: &Faces,
    body_rels: &BTreeMap<String, String>,
    specs: &[Section],
    section_nodes: &[Option<Node>],
    even_and_odd: bool,
) -> Vec<Furniture> {
    let mut furniture: Vec<Furniture> = Vec::with_capacity(specs.len());
    let mut parts_cache: BTreeMap<String, Rc<Vec<Block>>> = BTreeMap::new();
    let empty = Rc::new(Vec::new());
    let mut read = |name: Option<String>| -> Rc<Vec<Block>> {
        let Some(name) = name else {
            return Rc::clone(&empty);
        };
        if let Some(blocks) = parts_cache.get(&name) {
            return Rc::clone(blocks);
        }
        let blocks = Rc::new(read_part(package, styles, faces, Some(name.clone())));
        parts_cache.insert(name, Rc::clone(&blocks));
        blocks
    };
    let mut previous: ([Option<String>; 3], [Option<String>; 3]) =
        ([None, None, None], [None, None, None]);
    for (index, spec) in specs.iter().enumerate() {
        let node = section_nodes.get(index).and_then(Option::as_ref);
        let mut headers = sections::parts(body_rels, node, "w:headerReference");
        let mut footers = sections::parts(body_rels, node, "w:footerReference");
        for slot in 0..3 {
            if headers[slot].is_none() {
                headers[slot].clone_from(&previous.0[slot]);
            }
            if footers[slot].is_none() {
                footers[slot].clone_from(&previous.1[slot]);
            }
        }
        previous = (headers.clone(), footers.clone());
        furniture.push(Furniture {
            body: (read(headers[0].clone()), read(footers[0].clone())),
            first: (read(headers[1].clone()), read(footers[1].clone())),
            even: (read(headers[2].clone()), read(footers[2].clone())),
            title_pg: spec.title_pg,
            even_and_odd,
        });
    }
    furniture
}

/// Whether any of `blocks` draws a page-count field the header's height could depend on.
fn blocks_hold_count(blocks: &[Block]) -> bool {
    blocks.iter().any(|block| match block {
        Block::Paragraph(paragraph) => paragraph.items.iter().any(|piece| match piece {
            Piece::Field(Field::PageCount | Field::SectionPageCount, _) => true,
            Piece::Box(text_box) => blocks_hold_count(&text_box.blocks),
            Piece::Shape(shape) => shape
                .parts
                .iter()
                .any(|part| part.text.as_deref().is_some_and(blocks_hold_count)),
            _ => false,
        }),
        Block::Table(table) => table
            .rows
            .iter()
            .any(|row| row.cells.iter().any(|cell| blocks_hold_count(&cell.blocks))),
    })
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
    /// How deeply tables nest around the block being read.
    table_depth: usize,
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
/// A line's height when a floating picture wraps around it, as a multiple of its font size.
const WRAP_LINE_HEIGHT: f64 = 1.2;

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

/// One Word section's page: its own size, its margins, where its header and footer stand, the
/// columns it states, the page numbers it prints and how it starts.
#[derive(Clone)]
struct Section {
    page: read::Page,
    columns: sections::Columns,
    numbering: sections::Numbering,
    title_pg: bool,
    start: sections::Start,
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
        let page = sections::page_of(stated, default);
        let width = (page.width - page.left - page.right).max(0.0);
        Self {
            page,
            columns: sections::columns(stated, page.left, width),
            numbering: sections::numbering(stated),
            title_pg: sections::title_page(stated),
            start: sections::start(stated),
        }
    }

    /// The width of the text column the margins leave.
    fn column(&self) -> f64 {
        (self.page.width - self.page.left - self.page.right).max(0.0)
    }

    /// The lowest a body line may reach before the flow moves to the next page.
    fn body_bottom(&self) -> f64 {
        self.page.height - self.page.bottom
    }

    /// Whether `other` states another page size from this one.
    fn geometry_changed(&self, other: &Self) -> bool {
        sections::geometry_differs(self.page, other.page)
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
    /// The vertical position a run states, where it states one.
    vertical: Option<Vertical>,
    /// The underline a run states, with the note when the stated style cannot be drawn.
    underline: Option<UnderlineSpec>,
    /// Whether a run states a single or double strikethrough, or states none.
    strike: Option<page::StrikeStyle>,
    /// The fill behind a run, when it states one; `Some(None)` clears an inherited fill.
    #[expect(
        clippy::option_option,
        reason = "a stated fill can clear an inherited one, which `None` does not state"
    )]
    highlight: Option<Option<page::Colour>>,
    caps: Option<bool>,
    small_caps: Option<bool>,
    /// Letter spacing in points, as `w:spacing` states it in twips.
    character_spacing: Option<f64>,
}

/// How a run states its vertical position.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
enum Vertical {
    #[default]
    Baseline,
    Superscript,
    Subscript,
}

/// An underline a run states: its drawn style, its colour when stated, and the stated style when
/// this renderer cannot draw it and draws a single underline instead.
#[derive(Clone)]
struct UnderlineSpec {
    style: page::UnderlineStyle,
    colour: Option<page::Colour>,
    fallback: Option<String>,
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
    keep_next: Option<bool>,
    keep_lines: Option<bool>,
    widow_control: Option<bool>,
    num_id: Option<String>,
    num_level: Option<usize>,
    alignment: Option<Alignment>,
    bidi: Option<bool>,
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

impl CellMargins {
    /// Lay `other` over this set: each side `other` states wins.
    fn over(&mut self, other: &Self) {
        for (mine, theirs) in [
            (&mut self.left, other.left),
            (&mut self.right, other.right),
            (&mut self.top, other.top),
            (&mut self.bottom, other.bottom),
        ] {
            if theirs.is_some() {
                *mine = theirs;
            }
        }
    }
}

/// One set of side borders before resolution, each side `None` where nothing states it and an
/// explicit `Some(Edge::none())` where the part states that side draws nothing.
#[derive(Clone, Default)]
struct Borders {
    top: Option<Edge>,
    bottom: Option<Edge>,
    left: Option<Edge>,
    right: Option<Edge>,
    inside_horizontal: Option<Edge>,
    inside_vertical: Option<Edge>,
    tl2br: Option<Edge>,
    tr2bl: Option<Edge>,
}

/// Which border layer a side is read from: a cell's own borders, a row exception, or the table's.
#[derive(Clone, Copy)]
enum BorderPlacement {
    Cell,
    Row,
    Table,
}

impl Borders {
    /// Lay `other` over this set, side by side.
    fn over(&mut self, other: &Self) {
        for (mine, theirs) in [
            (&mut self.top, &other.top),
            (&mut self.bottom, &other.bottom),
            (&mut self.left, &other.left),
            (&mut self.right, &other.right),
            (&mut self.inside_horizontal, &other.inside_horizontal),
            (&mut self.inside_vertical, &other.inside_vertical),
            (&mut self.tl2br, &other.tl2br),
            (&mut self.tr2bl, &other.tr2bl),
        ] {
            if theirs.is_some() {
                mine.clone_from(theirs);
            }
        }
    }

    /// The edge stated for `which`, read from the cell's own side name or the table's positional
    /// name; a row exception's top and bottom fall back to the positional inside border when it
    /// states no direct side.
    fn side(
        &self,
        which: BorderSide,
        placement: BorderPlacement,
        cell: &PlacedCell<'_>,
        rows: usize,
        columns: usize,
    ) -> Option<Edge> {
        let direct = |side: BorderSide| match side {
            BorderSide::Top => self.top.clone(),
            BorderSide::Bottom => self.bottom.clone(),
            BorderSide::Left => self.left.clone(),
            BorderSide::Right => self.right.clone(),
        };
        let positional = |side: BorderSide| match side {
            BorderSide::Top if cell.row > 0 => self.inside_horizontal.clone(),
            BorderSide::Top => self.top.clone(),
            BorderSide::Bottom if cell.row + cell.row_span < rows => self.inside_horizontal.clone(),
            BorderSide::Bottom => self.bottom.clone(),
            BorderSide::Left if cell.column > 0 => self.inside_vertical.clone(),
            BorderSide::Left => self.left.clone(),
            BorderSide::Right if cell.column + cell.span < columns => self.inside_vertical.clone(),
            BorderSide::Right => self.right.clone(),
        };
        match placement {
            BorderPlacement::Cell => direct(which),
            BorderPlacement::Row => match which {
                BorderSide::Top | BorderSide::Bottom => direct(which).or_else(|| positional(which)),
                BorderSide::Left | BorderSide::Right => positional(which),
            },
            BorderPlacement::Table => positional(which),
        }
    }
}

/// One `w:shd`: a solid fill colour, or a pattern this renderer names and does not draw.
#[derive(Clone, Default)]
struct Shading {
    fill: Option<page::Colour>,
    /// The stated pattern value when it is not a plain fill.
    pattern: Option<String>,
}

/// The table properties a table style, a conditional region or a table states.
#[derive(Clone, Default)]
struct TableProperties {
    borders: Borders,
    margins: CellMargins,
    indent: Option<f64>,
    alignment: Option<Alignment>,
    row_band: Option<usize>,
    col_band: Option<usize>,
}

impl TableProperties {
    /// Lay `other` over this set.
    fn over(&mut self, other: &Self) {
        self.borders.over(&other.borders);
        self.margins.over(&other.margins);
        if other.indent.is_some() {
            self.indent = other.indent;
        }
        if other.alignment.is_some() {
            self.alignment = other.alignment;
        }
        if other.row_band.is_some() {
            self.row_band = other.row_band;
        }
        if other.col_band.is_some() {
            self.col_band = other.col_band;
        }
    }
}

/// The cell properties a cell style, a conditional region or a cell states.
#[derive(Clone, Default)]
struct CellProperties {
    shading: Option<Shading>,
    borders: Borders,
    margins: CellMargins,
    valign: Option<VerticalAlign>,
}

impl CellProperties {
    /// Lay `other` over this set.
    fn over(&mut self, other: &Self) {
        if other.shading.is_some() {
            self.shading.clone_from(&other.shading);
        }
        self.borders.over(&other.borders);
        self.margins.over(&other.margins);
        if other.valign.is_some() {
            self.valign = other.valign;
        }
    }
}

/// The row properties a row style, a conditional region or a row states.
#[derive(Clone, Default)]
struct RowProperties {
    cant_split: Option<bool>,
    header: Option<bool>,
    height: Option<HeightRule>,
}

impl RowProperties {
    /// Lay `other` over this set.
    fn over(&mut self, other: &Self) {
        if other.cant_split.is_some() {
            self.cant_split = other.cant_split;
        }
        if other.header.is_some() {
            self.header = other.header;
        }
        if other.height.is_some() {
            self.height = other.height;
        }
    }
}

/// One conditional table-style region's properties.
#[derive(Clone, Default)]
struct TableRegionStyle {
    table: TableProperties,
    cell: CellProperties,
    row: RowProperties,
    paragraph: ParagraphStyle,
    run: RunStyle,
}

impl TableRegionStyle {
    /// Lay `other` over this region.
    fn over(&mut self, other: &Self) {
        self.table.over(&other.table);
        self.cell.over(&other.cell);
        self.row.over(&other.row);
        merge_paragraph_style(&mut self.paragraph, &other.paragraph);
        merge_run_style(&mut self.run, &other.run);
    }
}

/// One `w:style[@w:type='table']`.
#[derive(Clone, Default)]
struct TableStyle {
    based_on: Option<String>,
    table: TableProperties,
    cell: CellProperties,
    row: RowProperties,
    paragraph: ParagraphStyle,
    run: RunStyle,
    regions: HashMap<String, TableRegionStyle>,
}

/// Lay a paragraph style's stated fields over `target`.
fn merge_paragraph_style(target: &mut ParagraphStyle, source: &ParagraphStyle) {
    if source.indent_left.is_some() {
        target.indent_left = source.indent_left;
    }
    if source.indent_right.is_some() {
        target.indent_right = source.indent_right;
    }
    if source.first_line.is_some() {
        target.first_line = source.first_line;
    }
    if source.hanging.is_some() {
        target.hanging = source.hanging;
    }
    if source.space_before.is_some() {
        target.space_before = source.space_before;
    }
    if source.space_after.is_some() {
        target.space_after = source.space_after;
    }
    if source.line_spacing.is_some() {
        target.line_spacing = source.line_spacing;
    }
    if source.page_break_before.is_some() {
        target.page_break_before = source.page_break_before;
    }
    if source.keep_next.is_some() {
        target.keep_next = source.keep_next;
    }
    if source.keep_lines.is_some() {
        target.keep_lines = source.keep_lines;
    }
    if source.widow_control.is_some() {
        target.widow_control = source.widow_control;
    }
    if source.num_id.is_some() {
        target.num_id.clone_from(&source.num_id);
    }
    if source.num_level.is_some() {
        target.num_level = source.num_level;
    }
    if source.alignment.is_some() {
        target.alignment = source.alignment;
    }
    if source.bidi.is_some() {
        target.bidi = source.bidi;
    }
    if !source.tabs.is_empty() {
        target.tabs.clone_from(&source.tabs);
    }
    merge_run_style(&mut target.run, &source.run);
}

/// Lay a run style's stated fields over `target`.
fn merge_run_style(target: &mut RunStyle, source: &RunStyle) {
    if source.named.latin.is_some() {
        target.named.latin.clone_from(&source.named.latin);
    }
    if source.named.east_asian.is_some() {
        target.named.east_asian.clone_from(&source.named.east_asian);
    }
    if source.named.complex.is_some() {
        target.named.complex.clone_from(&source.named.complex);
    }
    if source.size.is_some() {
        target.size = source.size;
    }
    if source.bold.is_some() {
        target.bold = source.bold;
    }
    if source.italic.is_some() {
        target.italic = source.italic;
    }
    if source.colour.is_some() {
        target.colour = source.colour;
    }
    if source.kerning.is_some() {
        target.kerning = source.kerning;
    }
    if source.ligatures.is_some() {
        target.ligatures = source.ligatures;
    }
    if source.vertical.is_some() {
        target.vertical = source.vertical;
    }
    if source.strike.is_some() {
        target.strike = source.strike;
    }
    if source.caps.is_some() {
        target.caps = source.caps;
    }
    if source.small_caps.is_some() {
        target.small_caps = source.small_caps;
    }
    if source.character_spacing.is_some() {
        target.character_spacing = source.character_spacing;
    }
    if source.underline.is_some() {
        target.underline.clone_from(&source.underline);
    }
    if source.highlight.is_some() {
        target.highlight = source.highlight;
    }
}

/// The paragraph and run properties a cell's table style gives the paragraphs it holds.
#[derive(Clone, Default)]
struct CellTextStyle {
    paragraph: ParagraphStyle,
    run: RunStyle,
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
    /// The table styles the package states, by style id.
    table_defs: HashMap<String, TableStyle>,
    /// The id of the table style a table that names none is drawn in.
    default_table_style: Option<String>,
    /// Whether the document states the simplified table-border conflict rules.
    simplified_borders: bool,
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
    fn read(package: &Package<'_>, settings: &Settings) -> Self {
        let (theme, formats) = match package.tree(DOCX_THEME_PART) {
            Some(root) => (Theme::from_root(&root), paint::ThemeScheme::read(&root)),
            None => (Theme::default(), paint::ThemeScheme::default()),
        };
        let mut table = Self {
            theme,
            formats,
            simplified_borders: settings.simplified_borders,
            scheme_map: settings.scheme_map.clone(),
            ..Self::default()
        };
        let formats = table.formats.clone();
        let scheme_map = table.scheme_map.clone();
        if let Some(root) = package.tree(DOCX_STYLES_PART) {
            if let Some(defaults) = root.child("w:docDefaults") {
                if let Some(run) = defaults
                    .child("w:rPrDefault")
                    .and_then(|node| node.child("w:rPr"))
                {
                    table.default_run =
                        read_run_style_coloured(run, &table.theme, &formats.colours, &scheme_map);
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
                        read.run = style.child("w:rPr").map_or_default(|run| {
                            read_run_style_coloured(
                                run,
                                &table.theme,
                                &formats.colours,
                                &scheme_map,
                            )
                        });
                        table.paragraphs.insert(id.to_string(), read);
                    }
                    Some("character") => {
                        let read = style.child("w:rPr").map_or_default(|run| {
                            read_run_style_coloured(
                                run,
                                &table.theme,
                                &formats.colours,
                                &scheme_map,
                            )
                        });
                        table.runs.insert(id.to_string(), read);
                    }
                    Some("table") => {
                        if matches!(style.attribute("w:default"), Some("1" | "true")) {
                            table.default_table_style = Some(id.to_string());
                        }
                        let read =
                            read_table_style(style, &table.theme, &formats.colours, &scheme_map);
                        table.table_defs.insert(id.to_string(), read);
                    }
                    _ => {}
                }
            }
        }
        table.numbering = Numbering::read(package, &table.theme);
        table
    }

    /// A paragraph style's chain, from the one it is based on to its own. A style that is based on
    /// itself, or on one of its own descendants, ends the chain where it repeats rather than
    /// running on.
    fn chain(&self, style: Option<&str>) -> Vec<&ParagraphStyle> {
        let mut chain: Vec<&ParagraphStyle> = Vec::new();
        let mut visited: BTreeSet<&str> = BTreeSet::new();
        let mut current = style;
        while let Some(id) = current {
            if chain.len() >= vocabulary().limits.docx_style_chain_max {
                break;
            }
            let Some(read) = self.paragraphs.get(id) else {
                break;
            };
            if !visited.insert(id) {
                break;
            }
            chain.push(read);
            current = read.based_on.as_deref();
        }
        chain.reverse();
        chain
    }

    /// The table style chain for `style`, from the one it is based on to its own, stopping where a
    /// cycle would repeat. `None` when the package does not state the style.
    fn table_chain(&self, style: Option<&str>) -> Option<Vec<&TableStyle>> {
        let id = style?;
        let mut chain: Vec<&TableStyle> = Vec::new();
        let mut visited: BTreeSet<&str> = BTreeSet::new();
        let mut current = Some(id);
        while let Some(id) = current {
            if chain.len() >= vocabulary().limits.docx_style_chain_max {
                break;
            }
            let Some(read) = self.table_defs.get(id) else {
                break;
            };
            if !visited.insert(id) {
                break;
            }
            chain.push(read);
            current = read.based_on.as_deref();
        }
        if chain.is_empty() {
            return None;
        }
        chain.reverse();
        Some(chain)
    }

    /// The whole-table properties a resolved table style chain states.
    fn table_base(chain: &[&TableStyle]) -> TableRegionStyle {
        let mut base = TableRegionStyle::default();
        for style in chain {
            base.table.over(&style.table);
            base.cell.over(&style.cell);
            base.row.over(&style.row);
            merge_paragraph_style(&mut base.paragraph, &style.paragraph);
            merge_run_style(&mut base.run, &style.run);
            if let Some(region) = style.regions.get("wholeTable") {
                base.over(region);
            }
        }
        base
    }

    /// The conditional region `region` of every style in `chain`, merged from base to derived.
    fn table_region(chain: &[&TableStyle], region: &str) -> TableRegionStyle {
        let mut resolved = TableRegionStyle::default();
        for style in chain {
            if let Some(read) = style.regions.get(region) {
                resolved.over(read);
            }
        }
        resolved
    }

    /// A paragraph's resolved format: the document's defaults, the cell's table style, its style
    /// chain's properties, its numbering level's own indent, and its own, in that order.
    fn format(
        &self,
        chain: &[&ParagraphStyle],
        cell_style: Option<&ParagraphStyle>,
        properties: Option<&Node>,
        level: Option<&Level>,
    ) -> ParagraphFormat {
        fn apply(format: &mut ParagraphFormat, read: &ParagraphStyle) {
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
            if let Some(value) = read.keep_next {
                format.keep_next = value;
            }
            if let Some(value) = read.keep_lines {
                format.keep_lines = value;
            }
            if let Some(value) = read.widow_control {
                format.widow_control = value;
            }
            if let Some(value) = read.alignment {
                format.alignment = value;
            }
            if let Some(value) = read.bidi {
                format.bidi = Some(value);
            }
            if !read.tabs.is_empty() {
                format.tabs.clone_from(&read.tabs);
            }
        }
        let mut format = ParagraphFormat::default();
        apply(&mut format, &self.default_paragraph);
        if let Some(read) = cell_style {
            apply(&mut format, read);
        }
        for read in chain {
            apply(&mut format, read);
        }
        if let Some(level) = level {
            if let Some(value) = level.indent_left {
                format.indent_left = value;
            }
            if let Some(value) = level.indent_right {
                format.indent_right = value;
            }
            if let Some(value) = level.first_line {
                format.first_line = value;
            }
            if let Some(value) = level.hanging {
                format.first_line = -value;
            }
            if let Some(value) = level.bidi {
                format.bidi = Some(value);
            }
        }
        if let Some(properties) = properties {
            apply(&mut format, &read_paragraph_style(properties));
        }
        format
    }

    /// The numbering a paragraph belongs to, from its own `w:numPr` over its style chain and the
    /// document's defaults. A `w:numId` of zero cancels inherited numbering.
    fn numbering_of(
        &self,
        chain: &[&ParagraphStyle],
        properties: Option<&Node>,
    ) -> Option<(String, usize)> {
        let mut num_id: Option<String> = None;
        let mut level = 0_usize;
        let mut apply = |read: &ParagraphStyle| {
            if let Some(id) = &read.num_id {
                num_id = (id != "0").then(|| id.clone());
            }
            if let Some(at) = read.num_level {
                level = at;
            }
        };
        apply(&self.default_paragraph);
        for read in chain {
            apply(read);
        }
        if let Some(num_pr) = properties.and_then(|properties| properties.child("w:numPr")) {
            if let Some(id) = num_pr
                .child("w:numId")
                .and_then(|num| num.attribute("w:val"))
            {
                num_id = (id != "0").then(|| id.to_string());
            }
            if let Some(at) = num_pr
                .child("w:ilvl")
                .and_then(|level| level.attribute("w:val"))
                .and_then(|value| value.trim().parse::<usize>().ok())
            {
                level = at;
            }
        }
        num_id.map(|id| (id, level))
    }

    /// The look a paragraph's text is drawn in before its runs' own properties: the document's
    /// defaults and the paragraph style chain's run properties.
    fn paragraph_look(&self, chain: &[&ParagraphStyle], cell_style: Option<&RunStyle>) -> Look {
        let mut look = Look::default();
        apply_run(&mut look, &self.default_run);
        if let Some(read) = cell_style {
            apply_run(&mut look, read);
        }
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
            apply_run(
                &mut look,
                &read_run_style_coloured(
                    properties,
                    &self.theme,
                    &self.formats.colours,
                    &self.scheme_map,
                ),
            );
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
#[derive(Clone, PartialEq)]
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
    /// The run's vertical position.
    vertical: Vertical,
    /// The underline a run draws.
    underline: page::UnderlineStyle,
    /// The colour the underline draws in, when it differs from the run's colour.
    underline_colour: Option<page::Colour>,
    /// The stated underline style when it is drawn as single and named on the page.
    underline_fallback: Option<String>,
    /// The strikethrough a run draws.
    strike: page::StrikeStyle,
    /// The fill rectangle drawn behind a run.
    highlight: Option<page::Colour>,
    /// Whether the run draws its text in capitals.
    caps: bool,
    /// Whether the run draws its lowercase letters as capitals at a smaller size.
    small_caps: bool,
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
            vertical: Vertical::Baseline,
            underline: page::UnderlineStyle::None,
            underline_colour: None,
            underline_fallback: None,
            strike: page::StrikeStyle::None,
            highlight: None,
            caps: false,
            small_caps: false,
        }
    }
}

/// The character a native no-break hyphen is held as until it is drawn: U+2011 suppresses a break
/// beside it, and the face draws it as the ordinary hyphen-minus the reading reports.
const NO_BREAK_HYPHEN: char = '\u{2011}';

/// `text` with no-break hyphens drawn as ordinary hyphens.
fn drawn_text(text: &str) -> std::borrow::Cow<'_, str> {
    if text.contains(NO_BREAK_HYPHEN) {
        std::borrow::Cow::Owned(text.replace(NO_BREAK_HYPHEN, "-"))
    } else {
        std::borrow::Cow::Borrowed(text)
    }
}

/// Whether two colours are equal within the page's tolerance.
fn same_colour(one: page::Colour, other: page::Colour) -> bool {
    one.iter()
        .zip(other)
        .all(|(first, second)| (first - second).abs() <= page::FIT)
}

impl Look {
    /// The size a run of this look is drawn at: the stated size, scaled down when it is superscript
    /// or subscript.
    fn size(&self) -> f64 {
        match self.vertical {
            Vertical::Baseline => self.font.size(),
            Vertical::Superscript | Vertical::Subscript => {
                self.font.size() * text::SUPERSCRIPT_SCALE
            }
        }
    }

    /// How far above the line's baseline the run stands, in points.
    fn rise(&self) -> f64 {
        self.rise_pt
            + match self.vertical {
                Vertical::Baseline => 0.0,
                Vertical::Superscript => self.font.size() * text::SUPERSCRIPT_RISE,
                Vertical::Subscript => -self.font.size() * text::SUBSCRIPT_DROP,
            }
    }

    /// A copy of this look for a piece drawn at `scale` of its size, with no case mapping of its own.
    fn plain(&self, scale: f64) -> Self {
        Self {
            font: Font {
                size: Some(self.font.size() * scale),
                ..self.font.clone()
            },
            caps: false,
            small_caps: false,
            ..self.clone()
        }
    }

    /// The pieces `text` is drawn as, each with the source it reports and the scale its size is
    /// drawn at.
    fn drawn<'a>(&self, text: &'a str) -> Rendered<'a> {
        Case::of(self.caps, self.small_caps).render(text)
    }

    /// Whether this look maps the characters it draws.
    fn maps_case(&self) -> bool {
        self.caps || self.small_caps
    }

    /// What a run of `text` in this look asks the set for, in a paragraph running `direction`.
    fn run<'a>(&'a self, text: &'a str, direction: Direction) -> Run<'a> {
        Run {
            text,
            named: &self.named,
            bold: self.font.bold,
            italic: self.font.italic,
            direction,
            kerning: self.kerns(self.size()),
            ligatures: self.ligatures,
            letter_spacing_pt: self.font.character_spacing,
        }
    }

    /// Whether a run drawn at `size` is kerned: the document states the smallest size it kerns at,
    /// and a run below that size is drawn unkerned.
    fn kerns(&self, size: f64) -> bool {
        self.kerning.is_some_and(|smallest| size >= smallest)
    }

    /// The width `text` is drawn at in this look, in points.
    fn measure(&self, page: &Page, faces: &Faces, text: &str, direction: Direction) -> f64 {
        let displayed = drawn_text(text);
        let text = displayed.as_ref();
        if !self.maps_case() {
            return page.measure(faces, &self.run(text, direction), self.size());
        }
        self.drawn(text)
            .views()
            .map(|piece| {
                let look = self.plain(piece.scale);
                page.measure(faces, &look.run(piece.text, direction), look.size())
            })
            .sum()
    }

    /// The advance of each prefix of `text` in this look, in points.
    fn measure_prefixes(
        &self,
        page: &Page,
        faces: &Faces,
        text: &str,
        direction: Direction,
    ) -> Vec<f64> {
        let displayed = drawn_text(text);
        let text = displayed.as_ref();
        if !self.maps_case() {
            return page.measure_prefixes(faces, &self.run(text, direction), self.size());
        }
        let pieces = self.drawn(text).into_pieces();
        text::piece_prefixes(text, &pieces, |piece| {
            let look = self.plain(piece.scale);
            page.measure_prefixes(faces, &look.run(&piece.text, direction), look.size())
        })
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
    if let Some(vertical) = read.vertical {
        look.vertical = vertical;
    }
    if let Some(underline) = &read.underline {
        look.underline = underline.style;
        look.underline_colour = underline.colour;
        look.underline_fallback.clone_from(&underline.fallback);
    }
    if let Some(strike) = read.strike {
        look.strike = strike;
    }
    if let Some(highlight) = read.highlight {
        look.highlight = highlight;
    }
    if let Some(caps) = read.caps {
        look.caps = caps;
    }
    if let Some(small_caps) = read.small_caps {
        look.small_caps = small_caps;
    }
    if let Some(spacing) = read.character_spacing {
        look.font.character_spacing = spacing;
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
        vertical: properties
            .child("w:vertAlign")
            .and_then(|vertical| vertical.attribute("w:val"))
            .map(|value| match value {
                "superscript" => Vertical::Superscript,
                "subscript" => Vertical::Subscript,
                _ => Vertical::Baseline,
            }),
        underline: properties.child("w:u").map(|underline| {
            let stated = underline.attribute("w:val").unwrap_or("single");
            let (style, fallback) = match stated {
                "none" | "nil" => (page::UnderlineStyle::None, None),
                "single" => (page::UnderlineStyle::Single, None),
                "double" => (page::UnderlineStyle::Double, None),
                "thick" => (page::UnderlineStyle::Thick, None),
                "dotted" => (page::UnderlineStyle::Dotted, None),
                "dashed" | "dash" => (page::UnderlineStyle::Dashed, None),
                _ => (page::UnderlineStyle::Single, Some(stated.to_string())),
            };
            UnderlineSpec {
                style,
                colour: page::colour(underline.attribute("w:color")),
                fallback,
            }
        }),
        strike: if let Some(strike) = properties.child("w:dstrike") {
            Some(if on(strike.attribute("w:val")).unwrap_or(true) {
                page::StrikeStyle::Double
            } else {
                page::StrikeStyle::None
            })
        } else {
            properties.child("w:strike").map(|strike| {
                if on(strike.attribute("w:val")).unwrap_or(true) {
                    page::StrikeStyle::Single
                } else {
                    page::StrikeStyle::None
                }
            })
        },
        highlight: highlight_fill(properties),
        caps: properties
            .child("w:caps")
            .map(|caps| on(caps.attribute("w:val")).unwrap_or(true)),
        small_caps: properties
            .child("w:smallCaps")
            .map(|small| on(small.attribute("w:val")).unwrap_or(true)),
        character_spacing: properties
            .child("w:spacing")
            .and_then(|spacing| spacing.attribute("w:val"))
            .and_then(parsed)
            .map(|twips| twips / 20.0),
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

/// The colour a run's `w:highlight` or `w:shd` states, where it states a fill.
#[expect(
    clippy::option_option,
    reason = "a stated fill can clear an inherited one, which `None` does not state"
)]
fn highlight_fill(properties: &Node) -> Option<Option<page::Colour>> {
    if let Some(highlight) = properties.child("w:highlight") {
        let colour = highlight.attribute("w:val").and_then(highlight_named);
        return Some(colour);
    }
    let fill = properties
        .child("w:shd")
        .and_then(|shading| shading.attribute("w:fill"))?;
    if fill.eq_ignore_ascii_case("auto") || fill.eq_ignore_ascii_case("none") {
        return Some(None);
    }
    Some(page::colour(Some(fill)))
}

/// The colour a Word highlight preset names.
fn highlight_named(value: &str) -> Option<page::Colour> {
    let hex = match value.to_ascii_lowercase().as_str() {
        "black" => "000000",
        "blue" => "0000FF",
        "cyan" => "00FFFF",
        "green" => "00FF00",
        "magenta" => "FF00FF",
        "red" => "FF0000",
        "yellow" => "FFFF00",
        "white" => "FFFFFF",
        "darkblue" => "000080",
        "darkcyan" => "008080",
        "darkgreen" => "008000",
        "darkmagenta" => "800080",
        "darkred" => "800000",
        "darkyellow" => "808000",
        "darkgray" => "808080",
        "lightgray" => "C0C0C0",
        _ => return None,
    };
    page::colour(Some(hex))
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
        .map(|page| on(page.attribute("w:val")).unwrap_or(true));
    read.keep_next = properties
        .child("w:keepNext")
        .map(|keep| on(keep.attribute("w:val")).unwrap_or(true));
    read.keep_lines = properties
        .child("w:keepLines")
        .map(|keep| on(keep.attribute("w:val")).unwrap_or(true));
    read.widow_control = properties
        .child("w:widowControl")
        .map(|widow| on(widow.attribute("w:val")).unwrap_or(true));
    read.alignment = alignment(properties);
    read.bidi = properties
        .child("w:bidi")
        .map(|bidi| on(bidi.attribute("w:val")).unwrap_or(true));
    if let Some(numbering) = properties.child("w:numPr") {
        read.num_id = numbering
            .child("w:numId")
            .and_then(|number| number.attribute("w:val"))
            .map(str::to_string);
        read.num_level = numbering
            .child("w:ilvl")
            .and_then(|level| level.attribute("w:val"))
            .and_then(|value| value.trim().parse::<usize>().ok())
            .map(|at| {
                let max = usize::try_from(*crate::vocabulary::paragraph_level_max()).unwrap_or(at);
                at.min(max)
            });
    }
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

/// The alignment a paragraph's `w:jc` states, or `None` when it states none.
fn alignment(properties: &Node) -> Option<Alignment> {
    properties
        .child("w:jc")
        .map(|justify| match justify.attribute("w:val") {
            Some("center") => Alignment::Center,
            Some("right" | "end") => Alignment::Right,
            Some("both") => Alignment::Justified,
            Some("distribute") => Alignment::Distributed,
            _ => Alignment::Left,
        })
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

/// One hex byte of a theme tint or shade, read as Word states it.
fn theme_byte(value: &str) -> Option<u8> {
    let text = value.trim().trim_end_matches('%');
    let text = text.strip_prefix("0x").unwrap_or(text);
    u8::from_str_radix(text, 16).ok()
}

/// Apply a theme tint to `colour`: each channel moves towards white by the byte's share.
fn tinted(colour: page::Colour, byte: u8) -> page::Colour {
    let share = f64::from(byte) / 255.0;
    [
        colour[0] * share + (1.0 - share),
        colour[1] * share + (1.0 - share),
        colour[2] * share + (1.0 - share),
    ]
}

/// Apply a theme shade to `colour`: each channel darkens by the byte's share.
fn shaded(colour: page::Colour, byte: u8) -> page::Colour {
    let share = f64::from(byte) / 255.0;
    [colour[0] * share, colour[1] * share, colour[2] * share]
}

/// The colour a Word theme reference names, through the document's scheme map and theme scheme.
fn theme_colour(
    name: &str,
    palette: &super::theme::Palette,
    map: &BTreeMap<String, String>,
) -> Option<page::Colour> {
    let (logical, default_slot) = match name {
        "dark1" | "dk1" => ("dk1", "dk1"),
        "light1" | "lt1" => ("lt1", "lt1"),
        "dark2" | "dk2" => ("dk2", "dk2"),
        "light2" | "lt2" => ("lt2", "lt2"),
        "accent1" => ("accent1", "accent1"),
        "accent2" => ("accent2", "accent2"),
        "accent3" => ("accent3", "accent3"),
        "accent4" => ("accent4", "accent4"),
        "accent5" => ("accent5", "accent5"),
        "accent6" => ("accent6", "accent6"),
        "hyperlink" | "hlink" => ("hyperlink", "hlink"),
        "followedHyperlink" | "folHlink" => ("followedHyperlink", "folHlink"),
        "background1" | "bg1" => ("bg1", "lt1"),
        "text1" | "tx1" => ("tx1", "dk1"),
        "background2" | "bg2" => ("bg2", "lt2"),
        "text2" | "tx2" => ("tx2", "dk2"),
        _ => return None,
    };
    let mapped = map
        .get(logical)
        .or_else(|| match logical {
            "hyperlink" => map.get("hlink"),
            "followedHyperlink" => map.get("folHlink"),
            _ => None,
        })
        .map_or(default_slot, String::as_str);
    palette
        .get(mapped)
        .or_else(|| palette.get(logical))
        .or_else(|| palette.get(default_slot))
}

/// A Word colour choice: its theme reference when it names one, else its hex value, with the stated
/// tint and shade applied.
fn word_colour(
    value: Option<&str>,
    theme: Option<&str>,
    tint: Option<&str>,
    shade: Option<&str>,
    palette: &super::theme::Palette,
    map: &BTreeMap<String, String>,
) -> Option<page::Colour> {
    if let Some(name) = theme
        && let Some(mut colour) = theme_colour(name, palette, map)
    {
        if let Some(byte) = tint.and_then(theme_byte) {
            colour = tinted(colour, byte);
        }
        if let Some(byte) = shade.and_then(theme_byte) {
            colour = shaded(colour, byte);
        }
        return Some(colour);
    }
    page::colour(value)
}

/// The colour a border's `w:color` and theme attributes state, black when none is stated.
fn border_colour(
    node: &Node,
    palette: &super::theme::Palette,
    map: &BTreeMap<String, String>,
) -> page::Colour {
    word_colour(
        node.attribute("w:color"),
        node.attribute("w:themeColor"),
        node.attribute("w:themeTint"),
        node.attribute("w:themeShade"),
        palette,
        map,
    )
    .unwrap_or([0.0, 0.0, 0.0])
}

/// One Word border element as the edge this renderer draws, naming any form it could not draw.
fn read_border(
    node: &Node,
    palette: &super::theme::Palette,
    map: &BTreeMap<String, String>,
) -> Edge {
    let form = node.attribute("w:val").unwrap_or("single");
    let kind = BorderForm::word(form);
    if kind == BorderForm::Nil {
        return Edge::nil();
    }
    if form == "none" || kind == BorderForm::None {
        return Edge::none();
    }
    let width = node
        .attribute("w:sz")
        .and_then(parsed)
        .map_or(0.5, |eighths| eighths * 0.125);
    if width <= 0.0 {
        return Edge::none();
    }
    let ink = page::Ink::opaque(border_colour(node, palette, map));
    let dash = |pattern: &[f64]| shared_table::scaled_dash(pattern, width);
    let (compound, dash, fallback) = match form {
        "single" | "thick" | "outset" | "inset" | "threeDEmboss" | "threeDEngrave" => {
            (page::Compound::Single, None, None)
        }
        "double" => (page::Compound::Double, None, None),
        "triple" => (page::Compound::Triple, None, None),
        "thinThickSmallGap" | "thinThickMediumGap" | "thinThickLargeGap" => {
            (page::Compound::ThinThick, None, None)
        }
        "thickThinSmallGap" | "thickThinMediumGap" | "thickThinLargeGap" => {
            (page::Compound::ThickThin, None, None)
        }
        "thinThickThinSmallGap" | "thinThickThinMediumGap" | "thinThickThinLargeGap" => {
            (page::Compound::Triple, None, None)
        }
        "dotted" => (page::Compound::Single, dash(&[1.0, 1.0]), None),
        "dashed" => (page::Compound::Single, dash(&[4.0, 3.0]), None),
        "dashSmallGap" => (page::Compound::Single, dash(&[4.0, 1.0]), None),
        "dotDash" | "dashDotStroked" => (page::Compound::Single, dash(&[4.0, 3.0, 1.0, 3.0]), None),
        "dotDotDash" => (
            page::Compound::Single,
            dash(&[4.0, 3.0, 1.0, 3.0, 1.0, 3.0]),
            None,
        ),
        "wave" => (
            page::Compound::Single,
            dash(&[4.0, 3.0]),
            Some(FallbackForm::Wave),
        ),
        "doubleWave" => (
            page::Compound::Double,
            dash(&[4.0, 3.0]),
            Some(FallbackForm::DoubleWave),
        ),
        _ => return Edge::none(),
    };
    shared_table::stroke(ink, width, dash, compound, fallback, kind)
}

/// One `w:tblBorders` or `w:tcBorders` element.
fn read_borders(
    node: &Node,
    palette: &super::theme::Palette,
    map: &BTreeMap<String, String>,
) -> Borders {
    let read = |names: &[&str]| {
        names
            .iter()
            .find_map(|name| node.child(name))
            .map(|border| read_border(border, palette, map))
    };
    Borders {
        top: read(&["w:top"]),
        bottom: read(&["w:bottom"]),
        left: read(&crate::names::EDGE_START),
        right: read(&crate::names::EDGE_END),
        inside_horizontal: read(&["w:insideH"]),
        inside_vertical: read(&["w:insideV"]),
        tl2br: read(&["w:tl2br"]),
        tr2bl: read(&["w:tr2bl"]),
    }
}

/// The shading a `w:shd` element states: a plain fill, or a pattern named and not drawn.
fn read_shading(
    node: &Node,
    palette: &super::theme::Palette,
    map: &BTreeMap<String, String>,
) -> Shading {
    let form = node.attribute("w:val").unwrap_or("clear");
    let fill = word_colour(
        node.attribute("w:fill"),
        node.attribute("w:themeFill"),
        node.attribute("w:themeFillTint"),
        node.attribute("w:themeFillShade"),
        palette,
        map,
    );
    match form {
        "clear" => Shading {
            fill,
            pattern: None,
        },
        "solid" => Shading {
            fill: fill.or_else(|| {
                word_colour(
                    node.attribute("w:color"),
                    node.attribute("w:themeColor"),
                    node.attribute("w:themeTint"),
                    node.attribute("w:themeShade"),
                    palette,
                    map,
                )
            }),
            pattern: None,
        },
        "nil" | "none" => Shading::default(),
        other => Shading {
            fill: None,
            pattern: Some(other.to_string()),
        },
    }
}

/// The vertical alignment a `w:vAlign` element states; Word's `both` distributes the lines.
fn read_valign(node: &Node) -> Option<VerticalAlign> {
    node.child("w:vAlign")
        .map(|align| match align.attribute("w:val") {
            Some("center") => VerticalAlign::Center,
            Some("both") => VerticalAlign::Distributed,
            Some("bottom") => VerticalAlign::Bottom,
            _ => VerticalAlign::Top,
        })
}

/// The table properties a `w:tblPr` or `w:tblPrEx` states.
fn read_table_properties(
    node: Option<&Node>,
    palette: &super::theme::Palette,
    map: &BTreeMap<String, String>,
) -> TableProperties {
    let Some(node) = node else {
        return TableProperties::default();
    };
    let borders = node
        .child("w:tblBorders")
        .map(|borders| read_borders(borders, palette, map))
        .unwrap_or_default();
    let row_band = node
        .child("w:tblStyleRowBandSize")
        .and_then(|band| band.attribute("w:val"))
        .and_then(|value| value.trim().parse::<usize>().ok())
        .filter(|value| *value > 0);
    let col_band = node
        .child("w:tblStyleColBandSize")
        .and_then(|band| band.attribute("w:val"))
        .and_then(|value| value.trim().parse::<usize>().ok())
        .filter(|value| *value > 0);
    TableProperties {
        borders,
        margins: cell_margins(node.child("w:tblCellMar")),
        indent: node
            .child("w:tblInd")
            .and_then(|indent| twips(indent.attribute("w:w"))),
        alignment: node
            .child("w:jc")
            .map(|justify| match justify.attribute("w:val") {
                Some("center") => Alignment::Center,
                Some("right" | "end") => Alignment::Right,
                _ => Alignment::Left,
            }),
        row_band,
        col_band,
    }
}

/// The cell properties a `w:tcPr` states.
fn read_cell_properties(
    node: Option<&Node>,
    palette: &super::theme::Palette,
    map: &BTreeMap<String, String>,
) -> CellProperties {
    let Some(node) = node else {
        return CellProperties::default();
    };
    let borders = node
        .child("w:tcBorders")
        .map(|borders| read_borders(borders, palette, map))
        .unwrap_or_default();
    CellProperties {
        shading: node
            .child("w:shd")
            .map(|shading| read_shading(shading, palette, map)),
        borders,
        margins: cell_margins(node.child("w:tcMar")),
        valign: read_valign(node),
    }
}

/// The row properties a `w:trPr` states.
fn read_row_properties(node: Option<&Node>) -> RowProperties {
    let Some(node) = node else {
        return RowProperties::default();
    };
    let height = node.child("w:trHeight").and_then(|height| {
        let value = twips(height.attribute("w:val"))?.max(0.0);
        Some(match height.attribute("w:hRule") {
            Some("auto") => HeightRule::Auto,
            Some("exact") => HeightRule::Exact(value),
            _ => HeightRule::AtLeast(value),
        })
    });
    RowProperties {
        cant_split: node
            .child("w:cantSplit")
            .map(|split| on(split.attribute("w:val")).unwrap_or(true)),
        header: node
            .child("w:tblHeader")
            .map(|header| on(header.attribute("w:val")).unwrap_or(true)),
        height,
    }
}

/// A run style with its `w:color` theme reference resolved through the document's theme.
fn read_run_style_coloured(
    properties: &Node,
    theme: &Theme,
    palette: &super::theme::Palette,
    map: &BTreeMap<String, String>,
) -> RunStyle {
    let mut read = read_run_style(properties, theme);
    if let Some(colour) = properties.child("w:color").and_then(|colour| {
        word_colour(
            colour.attribute("w:val"),
            colour.attribute("w:themeColor"),
            colour.attribute("w:themeTint"),
            colour.attribute("w:themeShade"),
            palette,
            map,
        )
    }) {
        read.colour = Some(colour);
    }
    read
}

/// One table style and its conditional regions.
fn read_table_style(
    style: &Node,
    theme: &Theme,
    palette: &super::theme::Palette,
    map: &BTreeMap<String, String>,
) -> TableStyle {
    let paragraph = style.child("w:pPr").map_or_default(read_paragraph_style);
    let run = style
        .child("w:rPr")
        .map_or_default(|run| read_run_style_coloured(run, theme, palette, map));
    let regions = style
        .children_named("w:tblStylePr")
        .filter_map(|region| {
            let kind = match region.attribute("w:type")? {
                "wholeTbl" => "wholeTable",
                other => other,
            };
            let read = TableRegionStyle {
                table: read_table_properties(region.child("w:tblPr"), palette, map),
                cell: read_cell_properties(region.child("w:tcPr"), palette, map),
                row: read_row_properties(region.child("w:trPr")),
                paragraph: region.child("w:pPr").map_or_default(read_paragraph_style),
                run: region
                    .child("w:rPr")
                    .map_or_default(|run| read_run_style_coloured(run, theme, palette, map)),
            };
            Some((kind.to_string(), read))
        })
        .collect::<HashMap<_, _>>();
    TableStyle {
        based_on: style
            .child("w:basedOn")
            .and_then(|base| base.attribute("w:val"))
            .map(str::to_string),
        table: read_table_properties(style.child("w:tblPr"), palette, map),
        cell: read_cell_properties(style.child("w:tcPr"), palette, map),
        row: read_row_properties(style.child("w:trPr")),
        paragraph,
        run,
        regions,
    }
}

// ── numbering ──────────────────────────────────────────────────────────────────────────────────

/// The list levels a numbering part states.
#[derive(Default)]
struct Numbering {
    /// Each `num` instance's abstract definition and its level overrides, by the `numId` a paragraph
    /// refers to it by.
    instances: HashMap<String, Instance>,
    /// Each abstract level, by its abstract definition and its own number.
    levels: HashMap<(String, usize), Level>,
}

/// One `num` instance: its abstract definition and the levels it overrides.
#[derive(Default, Clone)]
struct Instance {
    abstract_id: String,
    overrides: HashMap<usize, LevelOverride>,
}

/// One `w:lvlOverride`: a replacement level and the start it restarts at.
#[derive(Default, Clone)]
struct LevelOverride {
    start: Option<f64>,
    level: Option<Level>,
}

impl Numbering {
    /// Read the numbering a package states.
    fn read(package: &Package<'_>, theme: &Theme) -> Self {
        let Some(root) = package.tree(DOCX_NUMBERING_PART) else {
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
                numbering
                    .levels
                    .insert((id.to_string(), at), read_level(level, theme));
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
            let mut instance = Instance {
                abstract_id: abstract_id.to_string(),
                ..Instance::default()
            };
            for override_level in number.children_named("w:lvlOverride") {
                let at = override_level
                    .attribute("w:ilvl")
                    .and_then(|value| value.parse::<usize>().ok())
                    .unwrap_or(0);
                let read = LevelOverride {
                    start: override_level
                        .child("w:startOverride")
                        .and_then(|start| start.attribute("w:val"))
                        .and_then(parsed),
                    level: override_level
                        .child("w:lvl")
                        .map(|level| read_level(level, theme)),
                };
                instance.overrides.insert(at, read);
            }
            numbering.instances.insert(id.to_string(), instance);
        }
        numbering
    }

    /// The exact level a `numPr` names, with its instance's override and start applied.
    fn exact_level(&self, num_id: &str, at: usize) -> Option<Level> {
        let instance = self.instances.get(num_id)?;
        let over = instance.overrides.get(&at);
        let mut level = over.and_then(|over| over.level.clone()).or_else(|| {
            self.levels
                .get(&(instance.abstract_id.clone(), at))
                .cloned()
        })?;
        if let Some(start) = over.and_then(|over| over.start) {
            level.start = start;
        }
        Some(level)
    }

    /// The level a `numPr` names, falling back to the definition's first level when the paragraph
    /// names one the part does not state.
    fn level(&self, num_id: &str, at: usize) -> Option<Level> {
        self.exact_level(num_id, at)
            .or_else(|| self.exact_level(num_id, 0))
    }

    /// The marker a list level draws: the level's own text with each placeholder replaced by its
    /// level's counter, and the list moved on once per item. Any format the engine cannot write from
    /// its counter is drawn as decimal and named.
    fn marker(&self, num_id: &str, at: usize, counters: &mut Counters) -> (String, Vec<String>) {
        let max_level = usize::try_from(*crate::vocabulary::paragraph_level_max()).unwrap_or(at);
        let at = at.min(max_level);
        let Some(level) = self.level(num_id, at) else {
            return (String::new(), Vec::new());
        };
        let key = (num_id.to_string(), at);
        let current = counters.get(&key).map_or(level.start, |value| value + 1.0);
        counters.insert(key, current);
        for deeper in (at + 1)..=max_level {
            counters.remove(&(num_id.to_string(), deeper));
        }
        let text = level.text.as_deref().unwrap_or_default();
        if level.format.as_deref() == Some("bullet") {
            let marker = if text.is_empty() {
                "•".to_string()
            } else {
                text.to_string()
            };
            return (marker, Vec::new());
        }
        if level.format.as_deref() == Some("none") {
            return (String::new(), Vec::new());
        }
        if !text.contains('%') {
            return (text.to_string(), Vec::new());
        }
        let characters: Vec<char> = text.chars().collect();
        let mut out = String::new();
        let mut fallbacks: Vec<String> = Vec::new();
        let mut index = 0;
        while index < characters.len() {
            if characters[index] == '%'
                && index + 1 < characters.len()
                && let Some(digit) = characters[index + 1].to_digit(10)
                && (1..=9).contains(&digit)
            {
                let slot = (digit - 1) as usize;
                let slot_level = self.exact_level(num_id, slot);
                let format = slot_level
                    .as_ref()
                    .and_then(|level| level.format.as_deref())
                    .unwrap_or("decimal");
                let value = if slot == at {
                    current
                } else {
                    counters
                        .get(&(num_id.to_string(), slot))
                        .copied()
                        .or_else(|| slot_level.as_ref().map(|level| level.start))
                        .unwrap_or(1.0)
                };
                #[expect(
                    clippy::cast_possible_truncation,
                    reason = "a list counts in whole numbers"
                )]
                let (written, fallback) = numbering::format_counter(value as i64, format);
                out.push_str(&written);
                if let Some(format) = fallback
                    && !fallbacks.contains(&format)
                {
                    fallbacks.push(format);
                }
                index += 2;
                continue;
            }
            out.push(characters[index]);
            index += 1;
        }
        (out, fallbacks)
    }
}

/// The level of a list a paragraph belongs to.
#[derive(Clone, Default)]
struct Level {
    indent_left: Option<f64>,
    indent_right: Option<f64>,
    first_line: Option<f64>,
    hanging: Option<f64>,
    /// The level's text, with `%1`..`%9` where the numbers go.
    text: Option<String>,
    format: Option<String>,
    start: f64,
    suffix: Suffix,
    jc: MarkerJustification,
    bidi: Option<bool>,
    /// The run properties the marker is drawn in, over the paragraph mark.
    run: RunStyle,
}

/// Read one `w:lvl` definition.
fn read_level(level: &Node, theme: &Theme) -> Level {
    let indent = level
        .child("w:pPr")
        .and_then(|properties| properties.child("w:ind"));
    Level {
        indent_left: indent
            .and_then(|indent| twips(attribute_any(indent, &crate::names::EDGE_START))),
        indent_right: indent
            .and_then(|indent| twips(attribute_any(indent, &crate::names::EDGE_END))),
        first_line: indent.and_then(|indent| twips(indent.attribute("w:firstLine"))),
        hanging: indent.and_then(|indent| twips(indent.attribute("w:hanging"))),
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
        suffix: match level
            .child("w:suff")
            .and_then(|suffix| suffix.attribute("w:val"))
        {
            Some("space") => Suffix::Space,
            Some("nothing") => Suffix::Nothing,
            _ => Suffix::Tab,
        },
        jc: match level
            .child("w:lvlJc")
            .and_then(|justify| justify.attribute("w:val"))
        {
            Some("center") => MarkerJustification::Center,
            Some("right" | "end") => MarkerJustification::Right,
            _ => MarkerJustification::Left,
        },
        bidi: level
            .child("w:pPr")
            .and_then(|properties| properties.child("w:bidi"))
            .map(|bidi| on(bidi.attribute("w:val")).unwrap_or(true)),
        run: level
            .child("w:rPr")
            .map_or_default(|run| read_run_style(run, theme)),
    }
}

/// How a numbering level's marker is aligned within the paragraph's hanging indent.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
enum MarkerJustification {
    #[default]
    Left,
    Center,
    Right,
}

/// What follows a numbering marker: a tab, a space, or nothing.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
enum Suffix {
    #[default]
    Tab,
    Space,
    Nothing,
}

/// The number each list has counted to, by its `numId` instance and level, for the document being
/// read.
type Counters = HashMap<(String, usize), f64>;

// ── the document ───────────────────────────────────────────────────────────────────────────────

/// A block of the body: a paragraph, or a table.
#[expect(
    clippy::large_enum_variant,
    reason = "a paragraph holds the most state; boxing it would ripple through every match"
)]
enum Block {
    Paragraph(Paragraph),
    Table(Table),
}

/// One paragraph: its pieces in order, its format, and the list level it belongs to.
struct Paragraph {
    items: Vec<Piece>,
    format: ParagraphFormat,
    /// The `w:sectPr` the paragraph's own properties state, which ends its section.
    section: Option<Node>,
    /// The font of the paragraph's mark: the style chain's run properties with the paragraph's own
    /// `w:pPr/w:rPr` over them, which is what an empty paragraph is measured with.
    mark: Look,
}

/// One piece of a paragraph.
enum Piece {
    Text(String, Look),
    Tab(Look),
    /// A numbering marker, aligned within the paragraph's hanging indent, with the formats it
    /// could not draw as stated.
    Marker(String, Look, MarkerJustification, Vec<String>),
    /// The tab after a numbering marker, which lands on the paragraph's text indent or after the
    /// marker when it is wider than the hanging indent.
    MarkerTab(Look),
    /// A line break within the paragraph, which starts a new line without starting a new page.
    LineBreak,
    /// A page break: the rest of the paragraph is laid out on the page after this one.
    PageBreak,
    /// A column break: the rest of the paragraph is laid out in the next column.
    ColumnBreak,
    /// An inline picture at its own size, or the size of a picture whose part could not be embedded.
    Picture(Box<Drawing>),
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
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Field {
    /// The page the field stands on.
    Page,
    /// The document's own page count.
    PageCount,
    /// The section's own page count.
    SectionPageCount,
}

/// An inline picture: its own size in points, its paint in its local frame, and the fill that places
/// its picture.
struct Drawing {
    width: f64,
    height: f64,
    /// The shape paint built in the frame `(0, 0, width, height)`, with its fill left empty.
    paint: ShapePaint,
    /// The picture fill, resolved when the picture is placed.
    fill: paint::PictureFill,
    issues: Vec<Issue>,
    alt: Option<String>,
    /// Where the drawing states it stands, when it is anchored rather than inline.
    anchor: Option<Anchor>,
}

/// Which side of a square wrap text may stand on.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum WrapSide {
    BothSides,
    Left,
    Right,
    Largest,
}

/// How text flows around a floating picture.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Wrap {
    /// No wrapping: the picture floats over or under the text.
    None,
    /// A rectangular wrap on the stated side; `outline` marks a tight or through wrap, which is
    /// drawn as the rectangular kind and named.
    Square { side: WrapSide, outline: bool },
    /// Text stops above the picture and resumes below it.
    TopAndBottom,
}

/// One floating picture's wrap area on the current column, with its wrap distances applied.
#[derive(Clone, Copy)]
struct WrapRect {
    left: f64,
    top: f64,
    right: f64,
    bottom: f64,
    side: WrapSide,
    top_and_bottom: bool,
}

/// Where an anchored picture states it stands, before the flow resolves it against the page.
#[derive(Clone)]
struct Anchor {
    horizontal: Option<Placement>,
    vertical: Option<Placement>,
    /// Whether the picture is drawn behind the page's text.
    behind: bool,
    /// Its order among anchored pictures.
    order: i64,
    wrap: Wrap,
    dist_left: f64,
    dist_right: f64,
    dist_top: f64,
    dist_bottom: f64,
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
#[expect(
    clippy::struct_excessive_bools,
    reason = "each states one independent paragraph property no other field carries"
)]
struct ParagraphFormat {
    indent_left: f64,
    indent_right: f64,
    first_line: f64,
    space_before: Option<f64>,
    space_after: Option<f64>,
    line_spacing: Option<LineSpacing>,
    page_break_before: bool,
    keep_next: bool,
    keep_lines: bool,
    widow_control: bool,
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
            keep_next: false,
            keep_lines: false,
            widow_control: true,
            tabs: Vec::new(),
            alignment: Alignment::Left,
            bidi: None,
        }
    }
}

/// How a paragraph spaces its lines.
#[derive(Clone, Copy)]
enum LineSpacing {
    /// A multiple of the line's own height.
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
    /// Stretched to the column's right edge, on every line except the paragraph's last.
    Justified,
    /// Stretched to the column's right edge, on every line including the last.
    Distributed,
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

/// A table: its columns, its rows and the alignment and notes its reading found.
struct Table {
    /// The width each column states, in points.
    columns: Vec<f64>,
    rows: Vec<Row>,
    /// The share of the column the table gives itself, or `None` when it states none.
    width: Option<f64>,
    indent: f64,
    alignment: Alignment,
    /// The sentence naming a table style the package does not hold, when it names one.
    style_missing: Option<String>,
    /// The shading patterns this table states and this renderer does not draw.
    fill_forms: Vec<String>,
    /// Whether a table nested past the renderer's depth bound was not drawn.
    depth_truncated: bool,
    /// Whether a vertical merge overlapped another and its cells are drawn separately.
    merged_overlap: bool,
}

/// One row of a table: its visible cells and row-level formatting.
struct Row {
    cells: Vec<Cell>,
    height: HeightRule,
    cant_split: bool,
    header: bool,
}

/// One cell's four resolved borders, one edge per adjacent segment along each side.
#[derive(Clone, Default)]
struct CellEdges {
    /// One edge per column the cell spans.
    top: Vec<Edge>,
    /// One edge per column the cell spans, `None` where the cell below draws the shared edge.
    bottom: Vec<Option<Edge>>,
    /// The widest resolved bottom edge segment, for the cell's own vertical padding.
    bottom_width: f64,
    /// One edge per row the cell spans.
    left: Vec<Edge>,
    /// One edge per row the cell spans, `None` where the cell to the right draws the shared edge.
    right: Vec<Option<Edge>>,
    /// The top-left to bottom-right diagonal, when the cell states one.
    tl2br: Option<Edge>,
    /// The top-right to bottom-left diagonal, when the cell states one.
    tr2bl: Option<Edge>,
}

/// One cell of a table, after spans and borders are resolved.
struct Cell {
    blocks: Vec<Block>,
    /// The grid column the cell starts in.
    column: usize,
    /// How many of the table's grid columns it covers.
    span: usize,
    /// How many rows a vertical merge covers.
    row_span: usize,
    /// The final border each side segment draws, after adjacent edges resolve by weight.
    top: Vec<Edge>,
    bottom: Vec<Option<Edge>>,
    /// The widest resolved bottom edge segment, for the cell's own vertical padding.
    bottom_width: f64,
    left: Vec<Edge>,
    right: Vec<Option<Edge>>,
    /// The top-left to bottom-right diagonal, when the cell states one.
    tl2br: Option<Edge>,
    /// The top-right to bottom-left diagonal, when the cell states one.
    tr2bl: Option<Edge>,
    /// The fill colour the cell's shading states, when it states a plain fill.
    fill: Option<page::Colour>,
    margins: CellMargins,
    valign: VerticalAlign,
}

impl Cell {
    /// The widest top edge segment, in points.
    fn top_width(&self) -> f64 {
        self.top.iter().map(Edge::width).fold(0.0, f64::max)
    }

    /// The widest bottom edge segment, in points.
    fn bottom_width(&self) -> f64 {
        self.bottom_width
    }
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
    cell_style: Option<&CellTextStyle>,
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
                cell_style,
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
                        cell_style,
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
                    cell_style,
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
                        cell_style,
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
                cell_style,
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
    cell_style: Option<&CellTextStyle>,
    context: &Context<'_>,
) -> Paragraph {
    let chain = styles.chain(default_style.or(styles.default_style.as_deref()));
    let look = styles.paragraph_look(&chain, cell_style.map(|style| &style.run));
    let mark = styles.run_look(&look, None);
    let mut paragraph = Paragraph {
        items: Vec::new(),
        format: styles.format(&chain, cell_style.map(|style| &style.paragraph), None, None),
        section: None,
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
    cell_style: Option<&CellTextStyle>,
    context: &Context<'_>,
) -> Paragraph {
    let properties = node.child("w:pPr");
    let style = properties
        .and_then(|properties| properties.child("w:pStyle"))
        .and_then(|style| style.attribute("w:val"))
        .or(default_style)
        .or(styles.default_style.as_deref());
    let chain = styles.chain(style);
    let numbering = styles.numbering_of(&chain, properties);
    let level = numbering.as_ref().and_then(|(id, at)| {
        styles
            .numbering
            .level(id, *at)
            .map(|level| (id.clone(), *at, level))
    });
    let look = styles.paragraph_look(&chain, cell_style.map(|style| &style.run));
    let mark = styles.run_look(
        &look,
        properties.and_then(|properties| properties.child("w:rPr")),
    );
    let mut paragraph = Paragraph {
        items: Vec::new(),
        format: styles.format(
            &chain,
            cell_style.map(|style| &style.paragraph),
            properties,
            level.as_ref().map(|(_, _, level)| level),
        ),
        section: properties.and_then(|properties| properties.child("w:sectPr").cloned()),
        mark: mark.clone(),
    };
    if let Some((id, at, level)) = &level {
        let (marker, fallbacks) = styles.numbering.marker(id, *at, counters);
        let mut marker_look = mark.clone();
        apply_run(&mut marker_look, &level.run);
        paragraph.items.push(Piece::Marker(
            marker,
            marker_look.clone(),
            level.jc,
            fallbacks,
        ));
        match level.suffix {
            Suffix::Tab => paragraph.items.push(Piece::MarkerTab(marker_look)),
            Suffix::Space => paragraph
                .items
                .push(Piece::Text(" ".to_string(), marker_look)),
            Suffix::Nothing => {}
        }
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

/// Append text to the last piece when it draws in the same look, so a word split across run children
/// stays one word.
fn push_text(paragraph: &mut Paragraph, text: &str, look: &Look) {
    if let Some(Piece::Text(existing, last)) = paragraph.items.last_mut()
        && last == look
    {
        existing.push_str(text);
        return;
    }
    paragraph
        .items
        .push(Piece::Text(text.to_string(), look.clone()));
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
        "w:t" => push_text(paragraph, &child.text, look),
        // A hyphen that draws but never breaks, and a soft hyphen that is a break opportunity.
        "w:noBreakHyphen" => push_text(paragraph, "\u{2011}", look),
        "w:softHyphen" => push_text(paragraph, "\u{AD}", look),
        "w:tab" => paragraph.items.push(Piece::Tab(look.clone())),
        // A break that wraps text starts a line; a page's or a column's starts a page.
        "w:br" => match child.attribute("w:type") {
            None | Some("textWrapping") => paragraph.items.push(Piece::LineBreak),
            Some("column") => paragraph.items.push(Piece::ColumnBreak),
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

/// The look a footnote's mark is drawn in: the run's own, at a fraction of its size, raised above
/// the baseline.
fn small(look: &Look) -> Look {
    Look {
        font: Font {
            size: Some(look.font.size() * text::SUPERSCRIPT_SCALE),
            ..look.font.clone()
        },
        colour: look.colour,
        rise_pt: look.font.size() * text::SUPERSCRIPT_RISE,
        vertical: Vertical::Baseline,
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
    /// The property kinds the shape could not draw, counted when it is placed.
    issues: Vec<Issue>,
}

/// What a picture part in a group says about itself, for the page's notes.
struct PictureNote {
    fill: paint::PictureFill,
    alt: Option<String>,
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
    /// The picture this part draws, when the part is a picture.
    picture: Option<PictureNote>,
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

/// The first element named `name` in a drawing frame, skipping a text box's own content.
fn frame_find<'a>(node: &'a Node, name: &str) -> Option<&'a Node> {
    node.find_skipping(super::frame::TEXT_BOX_CONTENT, name)
}

/// The VML shape a drawing frame holds, preferring the picture shape over a text box's own shape.
fn vml_frame_shape(node: &Node) -> Option<&Node> {
    vml_picture_shape(node).or_else(|| frame_find(node, "v:shape"))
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
    let vml_element = vml_frame_shape(node);
    let vml = vml_element
        .and_then(|shape| shape.attribute("style"))
        .map(|style| vml_style(style, &mut style_issues));
    let vml_size = vml.as_ref().and_then(|style| style.size);
    let vml_anchor = vml_anchor_of(node, vml.as_ref(), &mut style_issues);
    let with_style = |mut pieces: Vec<Piece>| {
        if !style_issues.is_empty() {
            pieces.push(Piece::Unshown(UnshownKind::ShapeProperty));
        }
        pieces
    };
    // An equation a drawing holds is the content the drawing draws: its markup states the construct,
    // so it is laid out rather than counted as a drawing this arm does not draw. A frame that states
    // where it stands places the equation there, as it places a picture.
    let anchor = frame_find(node, "wp:anchor")
        .and_then(anchor_of)
        .or(vml_anchor);
    // A text box is drawn as the box it is: its own paragraphs, laid out where the shape stands. A
    // shape with text is the same shape, so a `wps:txbx` and a `v:textbox` read alike.
    let text_box = node.find(super::frame::TEXT_BOX_CONTENT).map(|content| {
        Piece::Box(TextBox {
            width: frame_find(node, "wp:extent")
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
                None,
                context,
            ),
            anchor: anchor.clone(),
        })
    });
    let has_picture = vml_picture_shape(node).is_some()
        || frame_find(node, "a:blip").is_some()
        || frame_find(node, "v:imagedata").is_some();
    let text_box = match (has_picture, text_box) {
        (false, Some(text)) => return with_style(vec![text]),
        (_, text) => text,
    };
    if let Some(math) = frame_find(node, "m:oMathPara") {
        return with_style(
            math_piece(math, look, context, true, anchor.clone())
                .into_iter()
                .collect(),
        );
    }
    if let Some(math) = frame_find(node, "m:oMath") {
        return with_style(
            math_piece(math, look, context, false, anchor.clone())
                .into_iter()
                .collect(),
        );
    }
    let blip = frame_find(node, "a:blip");
    let embed = blip.and_then(|blip| blip.attribute("r:embed")).or_else(|| {
        frame_find(node, "v:imagedata")
            .and_then(|data| data.attribute("r:id").or_else(|| data.attribute("o:relid")))
    });
    let preview = embed.and_then(|id| context.rels.get(id));
    let svg_part = blip.and_then(|blip| paint::svg_part_of(blip, context.rels));
    let part = preview.map(String::as_str).or(svg_part.as_deref());
    let stated = Stated {
        content: super::frame::content_of(node),
        media: match preview.map(String::as_str) {
            Some(part) => Media::Part(part),
            None if embed.is_some() || svg_part.is_some() => Media::Unresolved,
            None => Media::None,
        },
        object: frame_find(node, "o:OLEObject")
            .and_then(|object| object.attribute("r:id"))
            .map(|id| context.rels.get(id).map_or(id, String::as_str)),
    };
    let place_picture =
        |anchor| placed_picture(node, vml_size, part, styles, context, vml.as_ref(), anchor);
    let mut pieces = match stated.holds(context.package, DOCX_BASE, context.rels) {
        // The document's report counts the frame — from the object's own part, or from the part the
        // frame names — so nothing of it is the page's.
        Holds::Counted | Holds::Object => Vec::new(),
        // A video or an audio link is not played, so the page names it; the still picture the same
        // frame carries is a part of its own, drawn as the picture it is.
        Holds::Link => vec![
            Piece::Unshown(UnshownKind::Link),
            place_picture(anchor.clone()),
        ],
        Holds::Unshown(kind) => vec![Piece::Unshown(kind)],
        Holds::Picture => vec![place_picture(anchor)],
    };
    if let Some(text) = text_box {
        pieces.insert(0, text);
    }
    with_style(pieces)
}

/// A drawing's picture at its own size, or the kind the page names when this arm cannot place it: a
/// drawing stating no size to place it by, or one naming no part.
fn placed_picture(
    node: &Node,
    vml_size: Option<(f64, f64)>,
    part: Option<&str>,
    styles: &Styles,
    context: &Context<'_>,
    vml: Option<&VmlStyle>,
    anchor: Option<Anchor>,
) -> Piece {
    let (Some((width, height)), Some(part)) = (size_of(node, vml_size), part) else {
        return Piece::Unshown(UnshownKind::Picture);
    };
    let paint_context = paint_context(styles, context);
    let frame = page::Frame {
        x: 0.0,
        y: 0.0,
        width,
        height,
    };
    let shapetype = vml_frame_shape(node).and_then(|shape| vml_shapetype(node, shape));
    let parts = picture_parts(node, frame, Some(part), vml, shapetype, &paint_context);
    Piece::Picture(Box::new(Drawing {
        width,
        height,
        paint: parts.paint,
        fill: parts.fill,
        issues: parts.issues,
        alt: parts.alt,
        anchor,
    }))
}

/// The paint, fill, alt text and named losses one picture states.
struct PictureParts {
    paint: ShapePaint,
    fill: paint::PictureFill,
    alt: Option<String>,
    issues: Vec<Issue>,
}

/// Read one picture's paint, fill, alt text and the markup it cannot draw.
fn picture_parts(
    node: &Node,
    frame: page::Frame,
    part: Option<&str>,
    vml: Option<&VmlStyle>,
    shapetype: Option<&Node>,
    context: &paint::Context<'_>,
) -> PictureParts {
    let mut issues = Vec::new();
    let shape = vml_frame_shape(node).unwrap_or(node);
    let mut painted = paint::picture_shape(frame_find(node, "pic:spPr"), frame, context);
    if let Some(style) = vml {
        let orientation = vml_orientation(style);
        painted.paint.transform.rotation_deg = orientation.rotation_deg;
        painted.paint.transform.flip_h = orientation.flip_h;
        painted.paint.transform.flip_v = orientation.flip_v;
    }
    let fill = if let Some(blip_fill) = frame_find(node, "pic:blipFill") {
        paint::picture_fill_data(blip_fill, context, &mut issues)
    } else {
        vml_picture_fill(shape, part, vml, shapetype, &mut issues)
    };
    issues.extend(painted.issues);
    if vml.is_some() || frame_find(node, "v:imagedata").is_some() {
        vml_picture_markup_issues(shape, shapetype, &mut issues);
    }
    PictureParts {
        paint: painted.paint,
        fill,
        alt: picture_alt(node),
        issues,
    }
}

/// The fill a VML picture states: its crop, treatment and opacity.
fn vml_picture_fill(
    shape: &Node,
    part: Option<&str>,
    vml: Option<&VmlStyle>,
    shapetype: Option<&Node>,
    issues: &mut Vec<Issue>,
) -> paint::PictureFill {
    let imagedata = shape.child("v:imagedata");
    let crop = vml_crop(imagedata, issues);
    let treatment = vml_treatment(imagedata, issues);
    let fill = vml_child(shape, shapetype, "v:fill");
    let fill_opacity = vml_parsed(
        fill.and_then(|fill| {
            fill.attribute("opacity")
                .or_else(|| fill.attribute("fillopacity"))
        })
        .or_else(|| vml_attribute(shape, shapetype, "fillopacity")),
        vml_opacity,
        Issue::Fill,
        issues,
    );
    let shape_opacity = vml_parsed(
        vml_attribute(shape, shapetype, "opacity"),
        vml_opacity,
        Issue::Fill,
        issues,
    );
    let alpha = vml.and_then(|style| style.opacity).unwrap_or(1.0)
        * fill_opacity.unwrap_or(1.0)
        * shape_opacity.unwrap_or(1.0);
    paint::PictureFill {
        part: part.map(str::to_owned),
        crop,
        treatment,
        alpha,
        ..paint::PictureFill::default()
    }
}

/// A picture's alt text: its `o:title`, or a `descr` on the drawing's name.
fn picture_alt(node: &Node) -> Option<String> {
    frame_find(node, "v:imagedata")
        .and_then(|data| data.attribute("o:title"))
        .or_else(|| {
            frame_find(node, "wp:docPr")
                .or_else(|| frame_find(node, "pic:cNvPr"))
                .and_then(|node| node.attribute("descr"))
        })
        .or_else(|| vml_frame_shape(node).and_then(|shape| shape.attribute("alt")))
        .map(str::to_owned)
}

/// Name the paint and effect markup a VML picture shape carries but the picture fill does not draw.
fn vml_picture_markup_issues(shape: &Node, shapetype: Option<&Node>, issues: &mut Vec<Issue>) {
    let stroke = vml_child(shape, shapetype, "v:stroke");
    let stroke_colour = stroke
        .and_then(|stroke| stroke.attribute("color"))
        .or_else(|| vml_attribute(shape, shapetype, "strokecolor"));
    let stroke_stated = stroke.is_some()
        || vml_attribute(shape, shapetype, "stroked").is_some()
        || vml_attribute(shape, shapetype, "strokecolor").is_some()
        || vml_attribute(shape, shapetype, "strokeweight").is_some();
    let stroke_off = vml_attribute(shape, shapetype, "stroked").is_some_and(xml_false)
        || stroke
            .and_then(|stroke| stroke.attribute("on"))
            .is_some_and(xml_false)
        || stroke_colour.is_some_and(|value| value.trim().eq_ignore_ascii_case("none"));
    if stroke_stated && !stroke_off {
        issues.push(Issue::Outline);
    }
    if let Some(shadow) = vml_child(shape, shapetype, "v:shadow")
        && !shadow.attribute("on").is_some_and(xml_false)
    {
        issues.push(Issue::Effect);
    }
    for name in ["v:glow", "v:softedge"] {
        if vml_child(shape, shapetype, name).is_some() {
            issues.push(Issue::Effect);
        }
    }
    for name in ["v:extrusion", "v:skew", "v:3d"] {
        if vml_child(shape, shapetype, name).is_some() {
            issues.push(Issue::Property);
        }
    }
    let fill = vml_child(shape, shapetype, "v:fill");
    let fill_off = vml_attribute(shape, shapetype, "filled").is_some_and(xml_false)
        || fill
            .and_then(|fill| fill.attribute("on"))
            .is_some_and(xml_false);
    let fill_stated = vml_attribute(shape, shapetype, "filled")
        .is_some_and(|value| !xml_false(value))
        || vml_attribute(shape, shapetype, "fillcolor").is_some()
        || fill.is_some_and(|fill| {
            fill.attributes()
                .any(|(name, _)| !matches!(name, "opacity" | "fillopacity" | "on"))
        });
    if fill_stated && !fill_off {
        issues.push(Issue::Fill);
    }
    let standard_picture = shapetype.is_some_and(|shapetype| {
        shapetype.attribute("id") == Some("_x0000_t75")
            || shapetype.attribute("o:spt") == Some("75")
    });
    let states_geometry =
        |node: &Node| node.attribute("path").is_some() || node.attribute("coordsize").is_some();
    let geometry = shape.attribute("path").is_some()
        || (!standard_picture
            && (shape.attribute("coordsize").is_some() || shapetype.is_some_and(states_geometry)));
    if geometry {
        issues.push(Issue::Geometry);
    }
}

/// A VML fraction: a decimal share or a percentage.
fn vml_fraction(value: &str) -> Option<f64> {
    let text = value.trim();
    if let Some(percent) = text.strip_suffix('%') {
        parsed(percent).map(|value| value / 100.0)
    } else {
        parsed(text)
    }
}

/// A VML fixed-point number: a 16.16 value written with a trailing `f`, in decimal or hex.
fn vml_fixed_point(value: &str) -> Option<f64> {
    let text = value.trim();
    let digits = text.strip_suffix('f').or_else(|| text.strip_suffix('F'))?;
    let (negative, digits) = digits
        .strip_prefix('-')
        .map_or((false, digits), |rest| (true, rest));
    let magnitude = digits
        .parse::<u32>()
        .or_else(|_| u32::from_str_radix(digits, 16))
        .ok()?;
    let value = f64::from(magnitude);
    Some(if negative { -value } else { value } / 65_536.0)
}

/// A VML share written as a fixed-point number, a decimal fraction or a percentage.
fn vml_share(value: &str) -> Option<f64> {
    vml_fixed_point(value).or_else(|| vml_fraction(value))
}

/// A VML picture's crop from its `v:imagedata` attributes.
fn vml_crop(imagedata: Option<&Node>, issues: &mut Vec<Issue>) -> Option<super::shape::Crop> {
    paint::crop_of(
        imagedata,
        ["cropleft", "croptop", "cropright", "cropbottom"],
        vml_share,
        issues,
    )
}

/// The colour treatment VML's `v:imagedata` states with `gain`, `blacklevel`, `grayscale`,
/// `bilevel` and `chromakey`.
fn vml_treatment(
    imagedata: Option<&Node>,
    issues: &mut Vec<Issue>,
) -> super::shape::PictureTreatment {
    let mut treatment = super::shape::PictureTreatment::default();
    let Some(data) = imagedata else {
        return treatment;
    };
    if let Some(text) = data.attribute("gain") {
        match vml_share(text) {
            Some(gain) if gain.is_finite() => {
                if (gain - 1.0).abs() > f64::EPSILON {
                    treatment.contrast = Some(gain - 1.0);
                }
            }
            _ => issues.push(Issue::Fill),
        }
    }
    if let Some(text) = data.attribute("blacklevel") {
        match vml_share(text) {
            Some(level) if level.is_finite() => {
                if level != 0.0 {
                    treatment.brightness = Some(level * 2.0);
                }
            }
            _ => issues.push(Issue::Fill),
        }
    }
    if data
        .attribute("grayscale")
        .is_some_and(|value| !xml_false(value))
    {
        treatment.greyscale = true;
    }
    if data
        .attribute("bilevel")
        .is_some_and(|value| !xml_false(value))
    {
        treatment.bi_level = Some(0.5);
    }
    if let Some(text) = data.attribute("chromakey")
        && !matches!(text.trim().to_ascii_lowercase().as_str(), "none" | "auto")
    {
        match vml_colour(text) {
            Some(ink) => {
                treatment.change = Some(super::page::ColourChange {
                    from: ink,
                    to: Ink {
                        colour: ink.colour,
                        alpha: 0.0,
                    },
                    use_alpha: true,
                });
            }
            None => issues.push(Issue::Fill),
        }
    }
    treatment
}

/// The size a drawing states, in points: its `wp:extent`, or the box a `v:shape` states in its own
/// style.
fn size_of(node: &Node, vml_size: Option<(f64, f64)>) -> Option<(f64, f64)> {
    frame_find(node, "wp:extent")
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

/// Where a `wp:anchor` states its picture stands: the offset or alignment it states on each axis,
/// what each is measured from, its wrap and its order. A `wp:simplePos` anchor states no axis of
/// its own and answers none, so the picture is drawn where it stands in the text and the report
/// says why.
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
    let distance = |name: &str| {
        anchor
            .attribute(name)
            .and_then(parsed)
            .map_or(0.0, |emu| emu / page::EMU_PER_POINT)
    };
    let wrap_node = [
        "wp:wrapNone",
        "wp:wrapSquare",
        "wp:wrapTight",
        "wp:wrapThrough",
        "wp:wrapTopAndBottom",
    ]
    .iter()
    .find_map(|name| anchor.child(name));
    let wrap = match wrap_node {
        None => Wrap::None,
        Some(node) => {
            let kind = match node.name.as_str() {
                "wp:wrapNone" => "none",
                "wp:wrapTopAndBottom" => "topandbottom",
                "wp:wrapTight" => "tight",
                "wp:wrapThrough" => "through",
                _ => "square",
            };
            wrap_kind(kind, node.attribute("wrapText"))
        }
    };
    Some(Anchor {
        horizontal,
        vertical,
        behind: anchor.attribute("behindDoc").is_some_and(truthy),
        order: anchor
            .attribute("relativeHeight")
            .and_then(|value| value.trim().parse::<i64>().ok())
            .unwrap_or(0),
        wrap,
        dist_left: distance("distL"),
        dist_right: distance("distR"),
        dist_top: distance("distT"),
        dist_bottom: distance("distB"),
    })
}

/// A VML positioning base as a Word anchor's reference.
fn vml_relative(value: &str, horizontal: bool) -> Option<String> {
    let normalized = value.trim().to_ascii_lowercase().replace(['-', '_'], "");
    Some(match normalized.as_str() {
        "page" => "page".to_string(),
        "margin" => "margin".to_string(),
        "text" => if horizontal { "column" } else { "paragraph" }.to_string(),
        "char" | "character" => if horizontal { "character" } else { "line" }.to_string(),
        "line" => "line".to_string(),
        "column" => "column".to_string(),
        "paragraph" => "paragraph".to_string(),
        "leftmargin" | "leftmarginarea" => "leftMargin".to_string(),
        "rightmargin" | "rightmarginarea" => "rightMargin".to_string(),
        "topmargin" | "topmarginarea" => "topMargin".to_string(),
        "bottommargin" | "bottommarginarea" => "bottomMargin".to_string(),
        "insidemargin" | "innermarginarea" => "insideMargin".to_string(),
        "outsidemargin" | "outermarginarea" => "outsideMargin".to_string(),
        _ => return None,
    })
}

/// A VML floating picture's anchor: its style's position, with the wrap `w10:wrap` states.
fn vml_anchor_of(node: &Node, vml: Option<&VmlStyle>, issues: &mut Vec<Issue>) -> Option<Anchor> {
    let mut anchor = vml?.anchor.clone()?;
    let Some(wrap) = frame_find(node, "w10:wrap") else {
        return Some(anchor);
    };
    let kind = wrap
        .attribute("type")
        .map(|value| value.trim().to_ascii_lowercase());
    anchor.wrap = wrap_kind(kind.as_deref().unwrap_or("square"), wrap.attribute("side"));
    if let Some(horizontal) = anchor.horizontal.as_mut()
        && let Some(anchorx) = wrap.attribute("anchorx")
    {
        match vml_relative(anchorx, true) {
            Some(relative) => horizontal.relative = relative,
            None => issues.push(Issue::Property),
        }
    }
    if let Some(vertical) = anchor.vertical.as_mut()
        && let Some(anchory) = wrap.attribute("anchory")
    {
        match vml_relative(anchory, false) {
            Some(relative) => vertical.relative = relative,
            None => issues.push(Issue::Property),
        }
    }
    Some(anchor)
}

/// A wrap kind and side as the flow's wrap area.
fn wrap_kind(kind: &str, side: Option<&str>) -> Wrap {
    match kind {
        "none" => Wrap::None,
        "topandbottom" => Wrap::TopAndBottom,
        "tight" | "through" => Wrap::Square {
            side: wrap_side(side),
            outline: true,
        },
        _ => Wrap::Square {
            side: wrap_side(side),
            outline: false,
        },
    }
}

/// Which side a square wrap states text may stand on.
fn wrap_side(value: Option<&str>) -> WrapSide {
    match value
        .map(|value| value.trim().to_ascii_lowercase())
        .as_deref()
    {
        Some("left") => WrapSide::Left,
        Some("right") => WrapSide::Right,
        Some("largest") => WrapSide::Largest,
        _ => WrapSide::BothSides,
    }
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
        if child.name == super::frame::TEXT_BOX_CONTENT {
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
    let extent = frame_find(node, "wp:extent")?;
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
}

/// Scale a picture's frame and the paint built in its local frame by `scale`.
fn scale_drawing(drawing: &mut Drawing, scale: f64) {
    drawing.width = super::shape::held(drawing.width * scale);
    drawing.height = super::shape::held(drawing.height * scale);
    let paint = &mut drawing.paint;
    for path in &mut paint.geometry.paths {
        for segment in &mut path.segments {
            segment.map(|x, y| (x * scale, y * scale));
        }
    }
    if let Some(rect) = &mut paint.geometry.text_rect {
        rect.x *= scale;
        rect.y *= scale;
        rect.width *= scale;
        rect.height *= scale;
    }
    paint.transform.centre_x *= scale;
    paint.transform.centre_y *= scale;
    if let Some(stroke) = &mut paint.stroke {
        stroke.width_pt = super::shape::held(stroke.width_pt * scale);
    }
    for effect in &mut paint.effects {
        let (x, y) = effect.offsets_mut();
        *x *= scale;
        *y *= scale;
    }
}

/// Scale every text size, spacing and length a shape's blocks state, as an enclosing group scales
/// the shape's text, holding each to the largest page a render draws.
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
                        | Piece::Marker(_, look, _, _)
                        | Piece::MarkerTab(look)
                        | Piece::Footnote(_, look)
                        | Piece::Mark(_, look)
                        | Piece::Field(_, look) => scale_look(look),
                        Piece::Picture(drawing) => scale_drawing(drawing, scale),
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
                for row in &mut table.rows {
                    row.height = match row.height {
                        HeightRule::Auto => HeightRule::Auto,
                        HeightRule::AtLeast(value) => HeightRule::AtLeast(scaled(value)),
                        HeightRule::Exact(value) => HeightRule::Exact(scaled(value)),
                    };
                    for cell in &mut row.cells {
                        for edge in cell
                            .top
                            .iter_mut()
                            .chain(cell.left.iter_mut())
                            .chain(cell.bottom.iter_mut().flatten())
                            .chain(cell.right.iter_mut().flatten())
                        {
                            *edge = edge.scaled(scale);
                        }
                        cell.bottom_width = scaled(cell.bottom_width);
                        for margin in [
                            &mut cell.margins.left,
                            &mut cell.margins.right,
                            &mut cell.margins.top,
                            &mut cell.margins.bottom,
                        ]
                        .into_iter()
                        .flatten()
                        {
                            *margin = scaled(*margin);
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
    let text = node.find(super::frame::TEXT_BOX_CONTENT)?;
    Some(read_blocks(
        text,
        styles,
        &mut Counters::new(),
        &mut Fields::default(),
        None,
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
    let anchor = frame_find(source, "wp:anchor").and_then(anchor_of);
    let palette = ShapePalette {
        theme: &styles.formats,
        map: &styles.scheme_map,
        rels: context.rels,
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
            let paint_context = paint_context(styles, context);
            let mut painted = paint::read(word_child(shape, "spPr"), None, frame, &paint_context);
            let picture = painted.picture.take().map(|fill| PictureNote {
                fill,
                alt: frame_find(source, "wp:docPr")
                    .and_then(|node| node.attribute("descr"))
                    .or_else(|| word_child(shape, "cNvPr").and_then(|node| node.attribute("descr")))
                    .map(str::to_owned),
                issues: std::mem::take(&mut painted.issues),
            });
            issues.extend(painted.issues);
            let text = shape_text_blocks(shape, styles, context);
            parts.push(ShapePart {
                frame,
                paint: painted.paint,
                text,
                picture,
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
#[expect(
    clippy::too_many_lines,
    reason = "one group: its inherited fill, its shapes, groups and pictures in one walk"
)]
fn collect_word_group(
    group: &Node,
    placement: GroupPlacement,
    depth: usize,
    palette: &ShapePalette<'_>,
    styles: &Styles,
    context: &Context<'_>,
    inherited_fill: Option<&Fill>,
    inherited_picture: Option<&paint::PictureFill>,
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
        group_fill: inherited_fill,
        group_picture: inherited_picture,
    };
    let mut own_picture: Option<paint::PictureFill> = None;
    let fill = properties.and_then(fill_child).map(|element| {
        let mut fill_issues = Vec::new();
        let read = paint::fill_element(element, &group_context, &mut fill_issues);
        issues.extend(fill_issues);
        own_picture = read.picture;
        read.fill
    });
    let group_fill = fill.as_ref().or(inherited_fill);
    let group_picture = if fill.is_some() {
        own_picture.as_ref()
    } else {
        inherited_picture
    };
    let child_context = paint::Context {
        theme: palette.theme,
        map: palette.map,
        rels: Some(palette.rels),
        group_fill,
        group_picture,
    };
    for child in &group.children {
        if child
            .name
            .rsplit_once(':')
            .is_some_and(|(_, local)| local == "pic")
        {
            let properties = child.find("pic:spPr");
            let Some(own) = properties
                .and_then(|properties| properties.child("a:xfrm"))
                .and_then(|xfrm| super::shape::shape_frame(xfrm).ok().flatten())
            else {
                issues.push(Issue::Shape);
                continue;
            };
            let frame = placement.frame(own);
            let mut painted = paint::picture_shape(properties, frame, &child_context);
            let mut picture_note = None;
            if let Some(blip_fill) = child.find("pic:blipFill") {
                let mut fill_issues = Vec::new();
                let data = paint::picture_fill_data(blip_fill, &child_context, &mut fill_issues);
                let mut picture_issues = painted.issues;
                picture_issues.extend(fill_issues);
                picture_note = Some(PictureNote {
                    fill: data,
                    alt: child
                        .find("pic:cNvPr")
                        .and_then(|node| node.attribute("descr"))
                        .map(str::to_owned),
                    issues: picture_issues,
                });
                painted.issues = Vec::new();
            }
            apply_placement(&mut painted.paint, placement);
            issues.extend(painted.issues);
            parts.push(ShapePart {
                frame,
                paint: painted.paint,
                text: None,
                picture: picture_note,
            });
            continue;
        }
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
                let picture = painted.picture.take().map(|fill| PictureNote {
                    fill,
                    alt: word_child(child, "cNvPr")
                        .and_then(|node| node.attribute("descr"))
                        .map(str::to_owned),
                    issues: std::mem::take(&mut painted.issues),
                });
                issues.extend(painted.issues);
                let mut text = shape_text_blocks(child, styles, context);
                if let Some(blocks) = &mut text {
                    scale_blocks(blocks, placement.vertical_scale());
                }
                parts.push(ShapePart {
                    frame,
                    paint: painted.paint,
                    text,
                    picture,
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
                    group_picture,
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
    opacity: Option<f64>,
    wrap_distances: [f64; 4],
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
    if let Some(fixed) = vml_fixed_point(value) {
        return Some(fixed.clamp(0.0, 1.0));
    }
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
    let orientation = vml_orientation(style);
    let transform = Transform {
        rotation_deg: orientation.rotation_deg,
        flip_h: orientation.flip_h,
        flip_v: orientation.flip_v,
        centre_x: centre.0,
        centre_y: centre.1,
        offset_x_pt: 0.0,
        offset_y_pt: 0.0,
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
        if child.name == "v:group" {
            return Some(child);
        }
        if (child.name == "v:shape" || VML_VECTORS.contains(&child.name.as_str()))
            && vml_vector_shape(child)
        {
            return Some(child);
        }
    }
    None
}

/// The VML element a drawing holds that carries a picture, if any.
fn vml_picture_shape(node: &Node) -> Option<&Node> {
    let picture = |node: &Node| {
        (node.name == "v:shape" || VML_VECTORS.contains(&node.name.as_str()))
            && node.child("v:imagedata").is_some()
    };
    if picture(node) {
        Some(node)
    } else {
        node.children.iter().find(|child| picture(child))
    }
}

/// The relationship part a VML picture names, if the document resolves it.
fn vml_picture_part<'a>(node: &Node, context: &'a Context<'_>) -> Option<&'a str> {
    frame_find(node, "v:imagedata")
        .and_then(|data| data.attribute("r:id").or_else(|| data.attribute("o:relid")))
        .and_then(|id| context.rels.get(id))
        .map(String::as_str)
}

/// The paint context a shape reads its theme, scheme map and relationships from.
fn paint_context<'a>(styles: &'a Styles, context: &'a Context<'_>) -> paint::Context<'a> {
    paint::Context {
        theme: &styles.formats,
        map: &styles.scheme_map,
        rels: Some(context.rels),
        group_fill: None,
        group_picture: None,
    }
}

/// Whether a VML element is a vector shape rather than the older picture or text box form.
fn vml_vector_shape(element: &Node) -> bool {
    if element.child("v:imagedata").is_some() {
        return false;
    }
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
        || element.child("v:fill").is_some()
        || [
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
        || (element.child("v:textbox").is_none()
            && element
                .find_skipping(super::frame::TEXT_BOX_CONTENT, "o:OLEObject")
                .is_none())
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
        parts.push(ShapePart {
            frame,
            paint,
            text,
            picture: None,
        });
    }
    ShapePiece {
        width,
        height,
        parts,
        anchor: style.anchor,
        issues,
    }
}

/// Expand a VML group's children into parts under `placement`.
#[expect(
    clippy::too_many_arguments,
    reason = "one group: its scope, inherited shapetype, placement, style, document context and parts"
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
        } else if child.child("v:imagedata").is_some() {
            let style = child
                .attribute("style")
                .map_or_else(VmlStyle::default, |style| vml_style(style, issues));
            let frame = placement.frame(vml_local_frame(&style));
            let inherited = vml_shapetype(scope, child).or(shapetype);
            let paint_context = paint_context(styles, context);
            let part = vml_picture_part(child, context);
            let picture =
                picture_parts(child, frame, part, Some(&style), inherited, &paint_context);
            let mut paint = picture.paint;
            apply_placement(&mut paint, placement);
            let mut text = shape_text_blocks(child, styles, context);
            if let Some(blocks) = &mut text {
                scale_blocks(blocks, placement.vertical_scale());
            }
            parts.push(ShapePart {
                frame,
                paint,
                text,
                picture: Some(PictureNote {
                    fill: picture.fill,
                    alt: picture.alt,
                    issues: picture.issues,
                }),
            });
        } else if (child.name == "v:shape" || VML_VECTORS.contains(&child.name.as_str()))
            && vml_vector_shape(child)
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
            parts.push(ShapePart {
                frame,
                paint,
                text,
                picture: None,
            });
        } else if matches!(
            child.name.as_str(),
            "v:shapetype" | "v:fill" | "v:stroke" | "v:textbox" | super::frame::TEXT_BOX_CONTENT
        ) {
        } else if child.name.starts_with("v:") {
            issues.push(Issue::Shape);
        }
    }
}

/// The size a `v:shape`'s style states, in points: `width:72pt;height:36pt`, and where an
/// absolutely positioned one stands from the page's own edges, its alignment, rotation, flip and
/// `z-index`.
#[expect(
    clippy::too_many_lines,
    reason = "one VML style declaration read in one pass, each property named where malformed"
)]
fn vml_style(style: &str, issues: &mut Vec<Issue>) -> VmlStyle {
    let mut parsed_style = VmlStyle::default();
    let mut positioned = false;
    let mut width = None;
    let mut height = None;
    let mut order = None;
    let mut malformed = false;
    let mut horizontal_align = None;
    let mut vertical_align = None;
    let mut horizontal_relative = None;
    let mut vertical_relative = None;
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
            "margin-left" | "left" => {
                parsed_style.left = vml_length(value);
                malformed |= parsed_style.left.is_none();
            }
            "margin-top" | "top" => {
                parsed_style.top = vml_length(value);
                malformed |= parsed_style.top.is_none();
            }
            "mso-wrap-distance-left" => {
                let distance = vml_length(value);
                malformed |= distance.is_none();
                parsed_style.wrap_distances[0] = distance.unwrap_or(0.0);
            }
            "mso-wrap-distance-right" => {
                let distance = vml_length(value);
                malformed |= distance.is_none();
                parsed_style.wrap_distances[1] = distance.unwrap_or(0.0);
            }
            "mso-wrap-distance-top" => {
                let distance = vml_length(value);
                malformed |= distance.is_none();
                parsed_style.wrap_distances[2] = distance.unwrap_or(0.0);
            }
            "mso-wrap-distance-bottom" => {
                let distance = vml_length(value);
                malformed |= distance.is_none();
                parsed_style.wrap_distances[3] = distance.unwrap_or(0.0);
            }
            "position" => positioned = value.eq_ignore_ascii_case("absolute"),
            "mso-position-horizontal" => {
                positioned = true;
                let value = value.to_ascii_lowercase();
                match value.as_str() {
                    "absolute" => {}
                    "left" | "center" | "right" | "inside" | "outside" => {
                        horizontal_align = Some(value);
                    }
                    "middle" => horizontal_align = Some("center".to_string()),
                    _ => malformed = true,
                }
            }
            "mso-position-vertical" => {
                positioned = true;
                let value = value.to_ascii_lowercase();
                match value.as_str() {
                    "absolute" => {}
                    "top" | "center" | "bottom" | "inside" | "outside" => {
                        vertical_align = Some(value);
                    }
                    "middle" => vertical_align = Some("center".to_string()),
                    _ => malformed = true,
                }
            }
            "mso-position-horizontal-relative" => {
                horizontal_relative = Some(value.to_string());
            }
            "mso-position-vertical-relative" => {
                vertical_relative = Some(value.to_string());
            }
            "rotation" => {
                parsed_style.rotation = match vml_degrees(value) {
                    Some(degrees) => VmlRotation::Degrees(degrees),
                    None => VmlRotation::Malformed,
                };
            }
            "opacity" => {
                parsed_style.opacity = vml_opacity(value);
                malformed |= parsed_style.opacity.is_none();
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
    parsed_style.size = width.zip(height);
    if let Some(order) = order {
        parsed_style.behind = order < 0;
        parsed_style.order = order;
    }
    if positioned {
        let axis = |align: Option<String>,
                    offset: Option<f64>,
                    relative: Option<String>,
                    horizontal: bool,
                    malformed: &mut bool| {
            if align.is_none() && offset.is_none() {
                return None;
            }
            let relative = relative.map_or_else(
                || {
                    if horizontal {
                        "column".to_string()
                    } else {
                        "paragraph".to_string()
                    }
                },
                |value| {
                    vml_relative(&value, horizontal).unwrap_or_else(|| {
                        *malformed = true;
                        "page".to_string()
                    })
                },
            );
            Some(Placement {
                relative,
                offset_pt: if align.is_some() { None } else { offset },
                align,
            })
        };
        let horizontal = axis(
            horizontal_align,
            parsed_style.left,
            horizontal_relative,
            true,
            &mut malformed,
        );
        let vertical = axis(
            vertical_align,
            parsed_style.top,
            vertical_relative,
            false,
            &mut malformed,
        );
        if horizontal.is_some() || vertical.is_some() {
            parsed_style.anchor = Some(Anchor {
                horizontal,
                vertical,
                behind: parsed_style.behind,
                order: parsed_style.order,
                wrap: Wrap::None,
                dist_left: parsed_style.wrap_distances[0],
                dist_right: parsed_style.wrap_distances[1],
                dist_top: parsed_style.wrap_distances[2],
                dist_bottom: parsed_style.wrap_distances[3],
            });
        }
    }
    if malformed || matches!(parsed_style.rotation, VmlRotation::Malformed) {
        issues.push(Issue::Property);
    }
    parsed_style
}

/// The field the renderer works a number out for, from the instruction its `w:instrText` elements
/// spell. Every other field — a table of contents, a page reference — is drawn from its cached
/// result.
fn worked_out(instruction: &str) -> Option<Field> {
    let name = instruction.split_whitespace().next()?;
    match name.to_ascii_uppercase().as_str() {
        "PAGE" => Some(Field::Page),
        "NUMPAGES" => Some(Field::PageCount),
        "SECTIONPAGES" => Some(Field::SectionPageCount),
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

/// One table's raw row cell before vertical merges and styles are resolved.
struct RawCell<'a> {
    node: &'a Node,
    column: usize,
    span: usize,
    vmerge: Option<VMerge>,
}

/// One row of a table before its cells' spans and borders are resolved.
struct RawRow<'a> {
    properties: RowProperties,
    exception: TableProperties,
    cells: Vec<RawCell<'a>>,
}

/// One cell placed on the grid before its style and borders are resolved.
struct PlacedCell<'a> {
    node: &'a Node,
    row: usize,
    column: usize,
    span: usize,
    row_span: usize,
}

/// One cell's vertical-merge statement.
#[derive(Clone, Copy, PartialEq, Eq)]
enum VMerge {
    Restart,
    Continue,
}

/// One visible cell box after vertical merges are resolved.
struct BoxData {
    row: usize,
    column: usize,
    span: usize,
    row_span: usize,
    blocks: Vec<Block>,
    margins: CellMargins,
    valign: VerticalAlign,
    fill: Option<page::Colour>,
    raw_top: Edge,
    raw_bottom: Edge,
    raw_left: Edge,
    raw_right: Edge,
    raw_tl2br: Option<Edge>,
    raw_tr2bl: Option<Edge>,
}

/// The table-look flags that choose conditional style regions.
#[derive(Clone, Copy, Default)]
#[expect(
    clippy::struct_excessive_bools,
    reason = "each of the six flags chooses one conditional style region"
)]
struct TableLook {
    first_row: bool,
    last_row: bool,
    first_column: bool,
    last_column: bool,
    no_h_band: bool,
    no_v_band: bool,
}

/// The look flags a `w:tblLook` element states, its attributes over its bitmask.
fn read_table_look(node: Option<&Node>) -> TableLook {
    let Some(node) = node else {
        return TableLook::default();
    };
    let mask = node
        .attribute("w:val")
        .and_then(|value| {
            let text = value.trim();
            let text = text
                .strip_prefix("0x")
                .or_else(|| text.strip_prefix("0X"))
                .unwrap_or(text);
            u32::from_str_radix(text, 16).ok()
        })
        .unwrap_or(0);
    let bit = |flag: u32| mask & flag != 0;
    let flag = |name: &str, default: bool| {
        node.attribute(name).map_or(default, |value| {
            !matches!(
                value.trim().to_ascii_lowercase().as_str(),
                "0" | "false" | "off" | "none"
            )
        })
    };
    TableLook {
        first_row: flag("w:firstRow", bit(0x0020)),
        last_row: flag("w:lastRow", bit(0x0040)),
        first_column: flag("w:firstColumn", bit(0x0080)),
        last_column: flag("w:lastColumn", bit(0x0100)),
        no_h_band: flag("w:noHBand", bit(0x0200)),
        no_v_band: flag("w:noVBand", bit(0x0400)),
    }
}

/// One border side, named by position or directly.
#[derive(Clone, Copy)]
enum BorderSide {
    Top,
    Bottom,
    Left,
    Right,
}

/// The conditional style regions that apply to a cell at `(row, col)`, in precedence order.
#[expect(
    clippy::too_many_arguments,
    reason = "the cell and its grid position decide the regions that apply"
)]
fn conditional_regions(
    look: TableLook,
    row: usize,
    row_span: usize,
    col: usize,
    col_span: usize,
    rows: usize,
    columns: usize,
    row_band: usize,
    col_band: usize,
) -> Vec<&'static str> {
    let mut regions = Vec::new();
    let row_end = row + row_span;
    let col_end = col + col_span;
    if !look.no_v_band {
        let start = usize::from(look.first_column);
        let end = if look.last_column {
            columns.saturating_sub(1)
        } else {
            columns
        };
        if col >= start && col_end <= end && start < end {
            let band = (col - start) / col_band.max(1);
            regions.push(if band.is_multiple_of(2) {
                "band1Vert"
            } else {
                "band2Vert"
            });
        }
    }
    if !look.no_h_band {
        let start = usize::from(look.first_row);
        let end = if look.last_row {
            rows.saturating_sub(1)
        } else {
            rows
        };
        if row >= start && row_end <= end && start < end {
            let band = (row - start) / row_band.max(1);
            regions.push(if band.is_multiple_of(2) {
                "band1Horz"
            } else {
                "band2Horz"
            });
        }
    }
    if look.first_column && col == 0 {
        regions.push("firstCol");
    }
    if look.last_column && col_end == columns {
        regions.push("lastCol");
    }
    if look.first_row && row == 0 {
        regions.push("firstRow");
    }
    if look.last_row && row_end == rows {
        regions.push("lastRow");
    }
    if look.first_row && look.first_column && row == 0 && col == 0 {
        regions.push("nwCell");
    }
    if look.first_row && look.last_column && row == 0 && col_end == columns {
        regions.push("neCell");
    }
    if look.last_row && look.first_column && row_end == rows && col == 0 {
        regions.push("swCell");
    }
    if look.last_row && look.last_column && row_end == rows && col_end == columns {
        regions.push("seCell");
    }
    regions
}

/// One table, with its rows' cells, its resolved style, borders, fills and notes.
#[expect(
    clippy::too_many_lines,
    clippy::needless_range_loop,
    reason = "one table's rows, style regions, merges, borders and cell properties resolved together"
)]
fn read_table(
    node: &Node,
    styles: &Styles,
    counters: &mut Counters,
    fields: &mut Fields,
    context: &Context<'_>,
) -> Table {
    if context.table_depth >= vocabulary().render.table_depth_max {
        return Table {
            columns: Vec::new(),
            rows: Vec::new(),
            width: None,
            indent: 0.0,
            alignment: Alignment::Left,
            style_missing: None,
            fill_forms: Vec::new(),
            depth_truncated: true,
            merged_overlap: false,
        };
    }
    let palette: &super::theme::Palette = &styles.formats.colours;
    let map = &styles.scheme_map;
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
    let max_table_columns = vocabulary().limits.docx_table_columns_max;
    let columns = node.child("w:tblGrid").map_or_default(|grid| {
        grid.children_named("w:gridCol")
            .take(max_table_columns)
            .filter_map(|column| twips(column.attribute("w:w")))
            .collect::<Vec<f64>>()
    });
    let table_direct = read_table_properties(properties, palette, map);
    let style_id = properties
        .and_then(|properties| properties.child("w:tblStyle"))
        .and_then(|style| style.attribute("w:val"))
        .map(str::to_string)
        .or_else(|| styles.default_table_style.clone());
    let mut style_missing = None;
    let chain: Vec<&TableStyle> = if let Some(id) = &style_id {
        if let Some(chain) = styles.table_chain(Some(id)) {
            chain
        } else {
            style_missing = Some(vocabulary().marks.format(
                "render_table_style_missing",
                &[("style", &crate::support::sentence_value(id.clone()))],
            ));
            Vec::new()
        }
    } else {
        Vec::new()
    };
    let base = Styles::table_base(&chain);
    let row_band = table_direct
        .row_band
        .or(base.table.row_band)
        .unwrap_or(1)
        .max(1);
    let col_band = table_direct
        .col_band
        .or(base.table.col_band)
        .unwrap_or(1)
        .max(1);
    let indent = table_direct.indent.or(base.table.indent).unwrap_or(0.0);
    let alignment = table_direct
        .alignment
        .or(base.table.alignment)
        .unwrap_or(Alignment::Left);
    let look = read_table_look(properties.and_then(|properties| properties.child("w:tblLook")));
    let row_nodes: Vec<&Node> = node.children_named("w:tr").collect();
    let mut raw_rows: Vec<RawRow<'_>> = Vec::with_capacity(row_nodes.len());
    let mut max_columns = columns.len();
    for row in &row_nodes {
        let row_properties = read_row_properties(row.child("w:trPr"));
        let exception = read_table_properties(row.child("w:tblPrEx"), palette, map);
        let mut cells = Vec::new();
        let mut cursor = 0_usize;
        for cell in row.children_named("w:tc") {
            if cursor >= max_table_columns {
                break;
            }
            let tc_pr = cell.child("w:tcPr");
            let mut span = tc_pr
                .and_then(|properties| properties.child("w:gridSpan"))
                .and_then(|span| span.attribute("w:val"))
                .and_then(|value| value.trim().parse::<usize>().ok())
                .unwrap_or(1)
                .max(1);
            if !columns.is_empty() {
                span = span.min(columns.len().saturating_sub(cursor).max(1));
            }
            span = span.min(max_table_columns - cursor).max(1);
            let vmerge = tc_pr
                .and_then(|properties| properties.child("w:vMerge"))
                .map(|merge| {
                    if merge.attribute("w:val") == Some("restart") {
                        VMerge::Restart
                    } else {
                        VMerge::Continue
                    }
                });
            cells.push(RawCell {
                node: cell,
                column: cursor,
                span,
                vmerge,
            });
            cursor += span;
        }
        max_columns = max_columns.max(cursor);
        raw_rows.push(RawRow {
            properties: row_properties,
            exception,
            cells,
        });
    }
    let columns_count = columns.len().max(max_columns).max(1);
    let mut occupancy: Vec<Vec<Option<usize>>> = vec![vec![None; columns_count]; raw_rows.len()];
    let mut placed: Vec<PlacedCell<'_>> = Vec::new();
    let mut previous_merges: Vec<(usize, usize, usize)> = Vec::new();
    let mut merged_overlap = false;
    for (row_index, row) in raw_rows.iter().enumerate() {
        let mut next_merges = Vec::new();
        for raw in &row.cells {
            let column = raw.column.min(columns_count.saturating_sub(1));
            let span = raw.span.min(columns_count.saturating_sub(column)).max(1);
            if raw.vmerge == Some(VMerge::Continue)
                && let Some((id, _, _)) = previous_merges
                    .iter()
                    .find(|(_, start, width)| *start == column && *width == span)
                    .copied()
            {
                if (column..column + span).all(|at| occupancy[row_index][at].is_none()) {
                    placed[id].row_span += 1;
                    for at in column..column + span {
                        occupancy[row_index][at] = Some(id);
                    }
                    next_merges.push((id, column, span));
                    continue;
                }
                merged_overlap = true;
            } else if raw.vmerge == Some(VMerge::Continue) {
                merged_overlap = true;
            }
            if (column..column + span).any(|at| occupancy[row_index][at].is_some()) {
                merged_overlap = true;
            }
            let id = placed.len();
            placed.push(PlacedCell {
                node: raw.node,
                row: row_index,
                column,
                span,
                row_span: 1,
            });
            for at in column..column + span {
                if occupancy[row_index][at].is_none() {
                    occupancy[row_index][at] = Some(id);
                }
            }
            if raw.vmerge == Some(VMerge::Restart) {
                next_merges.push((id, column, span));
            }
        }
        previous_merges = next_merges;
    }
    let mut fill_forms: Vec<String> = Vec::new();
    let mut depth_truncated = false;
    let mut boxes: Vec<BoxData> = Vec::with_capacity(placed.len());
    for item in &placed {
        let row = &raw_rows[item.row];
        let row_direct = &row.exception;
        let cell_props = read_cell_properties(item.node.child("w:tcPr"), palette, map);
        let mut conditional = TableRegionStyle::default();
        for region in conditional_regions(
            look,
            item.row,
            item.row_span,
            item.column,
            item.span,
            raw_rows.len(),
            columns_count,
            row_band,
            col_band,
        ) {
            conditional.over(&Styles::table_region(&chain, region));
        }
        let shading = cell_props
            .shading
            .clone()
            .or_else(|| conditional.cell.shading.clone())
            .or_else(|| base.cell.shading.clone());
        let (fill, fill_form) = match shading {
            Some(shading) => (shading.fill, shading.pattern),
            None => (None, None),
        };
        if let Some(form) = &fill_form
            && !fill_forms.contains(form)
        {
            fill_forms.push(form.clone());
        }
        let mut margins = CellMargins::default();
        margins.over(&base.table.margins);
        margins.over(&base.cell.margins);
        margins.over(&conditional.table.margins);
        margins.over(&conditional.cell.margins);
        margins.over(&table_direct.margins);
        margins.over(&row_direct.margins);
        margins.over(&cell_props.margins);
        let valign = cell_props
            .valign
            .or(conditional.cell.valign)
            .or(base.cell.valign)
            .unwrap_or_default();
        let mut text_style = CellTextStyle {
            paragraph: base.paragraph.clone(),
            run: base.run.clone(),
        };
        merge_paragraph_style(&mut text_style.paragraph, &conditional.paragraph);
        merge_run_style(&mut text_style.run, &conditional.run);
        let child_context = Context {
            table_depth: context.table_depth + 1,
            ..*context
        };
        let blocks = read_blocks(
            item.node,
            styles,
            counters,
            fields,
            None,
            Some(&text_style),
            &child_context,
        );
        if blocks
            .iter()
            .any(|block| matches!(block, Block::Table(table) if table.depth_truncated))
        {
            depth_truncated = true;
        }
        let layers = [
            (&cell_props.borders, BorderPlacement::Cell),
            (&row_direct.borders, BorderPlacement::Row),
            (&table_direct.borders, BorderPlacement::Table),
            (&conditional.cell.borders, BorderPlacement::Cell),
            (&conditional.table.borders, BorderPlacement::Table),
            (&base.cell.borders, BorderPlacement::Cell),
            (&base.table.borders, BorderPlacement::Table),
        ];
        let side = |which: BorderSide| -> Edge {
            layers
                .iter()
                .filter_map(|(borders, placement)| {
                    borders.side(which, *placement, item, raw_rows.len(), columns_count)
                })
                .find(|edge| !edge.is_absent())
                .unwrap_or_else(Edge::none)
        };
        let diagonal = |read: fn(&Borders) -> Option<Edge>| {
            layers
                .iter()
                .filter_map(|(borders, _)| read(borders))
                .find(|edge| !edge.is_absent())
        };
        boxes.push(BoxData {
            row: item.row,
            column: item.column,
            span: item.span,
            row_span: item.row_span,
            blocks,
            margins,
            valign,
            fill,
            raw_top: side(BorderSide::Top),
            raw_bottom: side(BorderSide::Bottom),
            raw_left: side(BorderSide::Left),
            raw_right: side(BorderSide::Right),
            raw_tl2br: diagonal(|borders| borders.tl2br.clone()),
            raw_tr2bl: diagonal(|borders| borders.tr2bl.clone()),
        });
    }
    let resolve = |first: &Edge, second: &Edge| -> Edge {
        if styles.simplified_borders {
            if second.is_absent() {
                first.clone()
            } else {
                second.clone()
            }
        } else {
            Edge::heavier(first, second)
        }
    };
    let mut finals: Vec<CellEdges> = Vec::with_capacity(boxes.len());
    for (id, cell) in boxes.iter().enumerate() {
        let mut top = vec![cell.raw_top.clone(); cell.span];
        if cell.row > 0 {
            for (segment, at) in (cell.column..cell.column + cell.span).enumerate() {
                if let Some(above) = occupancy[cell.row - 1][at]
                    && above != id
                {
                    top[segment] = resolve(&boxes[above].raw_bottom, &top[segment]);
                }
            }
        }
        let row_end = cell.row + cell.row_span;
        let mut bottom = vec![None; cell.span];
        let mut bottom_width = 0.0_f64;
        for (segment, at) in (cell.column..cell.column + cell.span).enumerate() {
            let mut edge = cell.raw_bottom.clone();
            let mut has_below = false;
            if row_end < raw_rows.len()
                && let Some(below) = occupancy[row_end][at]
                && below != id
            {
                edge = resolve(&edge, &boxes[below].raw_top);
                has_below = true;
            }
            bottom_width = bottom_width.max(edge.width());
            if !has_below {
                bottom[segment] = Some(edge);
            }
        }
        let mut left = vec![cell.raw_left.clone(); cell.row_span];
        if cell.column > 0 {
            for (segment, at) in (cell.row..cell.row + cell.row_span).enumerate() {
                if let Some(left_box) = occupancy[at][cell.column - 1]
                    && left_box != id
                {
                    left[segment] = resolve(&boxes[left_box].raw_right, &left[segment]);
                }
            }
        }
        let col_end = cell.column + cell.span;
        let mut right = vec![None; cell.row_span];
        for (segment, at) in (cell.row..cell.row + cell.row_span).enumerate() {
            let mut edge = cell.raw_right.clone();
            let mut has_right = false;
            if col_end < columns_count
                && let Some(right_box) = occupancy[at][col_end]
                && right_box != id
            {
                edge = resolve(&edge, &boxes[right_box].raw_left);
                has_right = true;
            }
            if !has_right {
                right[segment] = Some(edge);
            }
        }
        finals.push(CellEdges {
            top,
            bottom,
            bottom_width,
            left,
            right,
            tl2br: cell.raw_tl2br.clone(),
            tr2bl: cell.raw_tr2bl.clone(),
        });
    }
    let mut rows: Vec<Row> = raw_rows
        .iter()
        .map(|row| Row {
            cells: Vec::new(),
            height: row
                .properties
                .height
                .or(base.row.height)
                .unwrap_or(HeightRule::Auto),
            cant_split: row
                .properties
                .cant_split
                .or(base.row.cant_split)
                .unwrap_or(false),
            header: row.properties.header.or(base.row.header).unwrap_or(false),
        })
        .collect();
    for (cell, edges) in boxes.into_iter().zip(finals) {
        let row = cell.row;
        rows[row].cells.push(Cell {
            blocks: cell.blocks,
            column: cell.column,
            span: cell.span,
            row_span: cell.row_span,
            top: edges.top,
            bottom: edges.bottom,
            bottom_width: edges.bottom_width,
            left: edges.left,
            right: edges.right,
            tl2br: edges.tl2br,
            tr2bl: edges.tr2bl,
            fill: cell.fill,
            margins: cell.margins,
            valign: cell.valign,
        });
    }
    Table {
        columns,
        rows,
        width,
        indent,
        alignment,
        style_missing,
        fill_forms,
        depth_truncated,
        merged_overlap,
    }
}

// ── the flow ──────────────────────────────────────────────────────────────────────────────────

/// One thing a paragraph's text is broken into: a word, the space after it, a tab, a picture, a
/// break, or a field whose text the flow works out as it places it.
enum Atom<'a> {
    Word(String, &'a Look),
    Space(&'a Look),
    Tab(&'a Look),
    Marker(&'a str, &'a Look, MarkerJustification, &'a [String]),
    MarkerTab,
    Picture(&'a Drawing),
    Box(&'a TextBox),
    Shape(&'a ShapePiece),
    Unshown(UnshownKind),
    LineBreak,
    PageBreak,
    ColumnBreak,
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

/// Whether a character splits a word into atoms and separates two words: only a breaking space
/// does, never a no-break space or the invisible characters beside it.
fn breaking_space(character: char) -> bool {
    character.is_whitespace()
        && !matches!(
            character,
            '\u{00A0}' | '\u{202F}' | '\u{2007}' | '\u{2060}' | '\u{FEFF}'
        )
}

/// The pieces of a paragraph as the atoms a line is filled from.
fn atoms_of(items: &[Piece]) -> Vec<Atom<'_>> {
    let mut atoms = Vec::new();
    for item in items {
        match item {
            Piece::Text(text, look) => {
                let mut word = String::new();
                for character in text.chars() {
                    if breaking_space(character) {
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
            Piece::Marker(text, look, justification, fallbacks) => {
                atoms.push(Atom::Marker(text, look, *justification, fallbacks));
            }
            Piece::MarkerTab(_) => atoms.push(Atom::MarkerTab),
            Piece::LineBreak => atoms.push(Atom::LineBreak),
            Piece::PageBreak => atoms.push(Atom::PageBreak),
            Piece::ColumnBreak => atoms.push(Atom::ColumnBreak),
            Piece::Picture(drawing) => atoms.push(Atom::Picture(drawing.as_ref())),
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

/// One run of text on a line being filled.
#[derive(Clone)]
struct Segment {
    x: f64,
    text: String,
    look: Look,
    /// Whether a space precedes the run.
    spaced: bool,
    /// How many spaces precede the run, which justification stretches.
    spaces_before: usize,
    /// How many inter-word spaces stand before the run on its line, the leading spaces excluded:
    /// its share of the line's slack.
    spaces: usize,
    /// The x range the run's ink is clipped to, when it is wider than its column.
    clip: Option<(f64, f64)>,
    /// Whether the run is a list marker hanging outside the column's left edge.
    marker: bool,
    /// The page count this segment stands for, when it is a `NUMPAGES` or `SECTIONPAGES` field.
    count: Option<Count>,
    /// The segment's logical place on its line, which a restatement compares to move what follows
    /// it and widen the decoration rules that span it.
    order: u32,
    /// Whether the segment ends with a hyphen inserted at a soft-hyphen line break.
    soft_break: bool,
}

/// One line being filled: what stands on it, where, and how tall it is.
struct Line<'a> {
    /// The top of the line, from the page's top edge.
    top: f64,
    /// The left edge a wrapped line starts at.
    start: f64,
    /// The text on it, each word at its own place.
    segments: Vec<Segment>,
    /// The numbering formats on the line that fell back to decimal.
    marker_fallbacks: Vec<String>,
    /// The next logical order a segment or page count takes on the line.
    next_order: u32,
    /// The pictures on it, each at its own left edge, logical order and the spaces before it.
    pictures: Vec<(f64, &'a Drawing, u32, usize)>,
    /// The shapes on it, each at its own left edge, logical order and the spaces before it.
    shapes: Vec<(f64, &'a ShapePiece, u32, usize)>,
    /// The tallest picture on it, in points.
    tallest: f64,
    /// The equations standing on it, each at its own left edge, logical order and the spaces
    /// before it.
    maths: Vec<(f64, &'a super::math::MathBox, u32, usize)>,
    /// The narrowest space drawn on it, in points.
    min_space: f64,
    /// How many inter-word spaces the line has seen so far, its segments' and its inline items'
    /// alike: the line's total when it is drawn, and each item's share of the slack.
    seen_spaces: usize,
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
    /// The visual line id this line will carry, allocated when the line starts so a text box met on
    /// it is ordered after it.
    visual: Option<page::LineId>,
    /// Whether the line passed a tab stop or carries a list marker.
    tabbed: bool,
}

impl<'a> Line<'a> {
    /// A line that starts at `top` and `start`, measured with the paragraph's mark.
    fn new(top: f64, start: f64, mark: &Look, faces: &'a Faces, direction: Direction) -> Self {
        let metrics = faces.metrics(
            &mark.named,
            "",
            mark.font.bold,
            mark.font.italic,
            mark.size(),
        );
        Self {
            top,
            start,
            segments: Vec::new(),
            marker_fallbacks: Vec::new(),
            next_order: 0,
            pictures: Vec::new(),
            shapes: Vec::new(),
            tallest: 0.0,
            maths: Vec::new(),
            min_space: f64::INFINITY,
            seen_spaces: 0,
            math_ascent: 0.0,
            math_descent: 0.0,
            mark: metrics,
            ascent: metrics.ascent_pt,
            descent: metrics.descent_pt,
            gap: metrics.line_gap_pt,
            size: mark.size(),
            end: start,
            faces,
            direction,
            visual: None,
            tabbed: false,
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

    /// Note the width of one space drawn on the line.
    fn note_space(&mut self, width: f64) {
        self.min_space = self.min_space.min(width);
    }

    /// Count the inter-word spaces before the next item on the line; the spaces before the line's
    /// first item are not stretched.
    fn note_spaces(&mut self, spaces: usize) {
        if !self.empty() {
            self.seen_spaces += spaces;
        }
    }

    /// Place one run of text at `x`.
    #[expect(
        clippy::too_many_arguments,
        reason = "one placed segment: its pen, text, look, spaces and clip"
    )]
    fn text(
        &mut self,
        page: &Page,
        x: f64,
        text: &str,
        look: &Look,
        spaced: bool,
        spaces_before: usize,
        clip: Option<(f64, f64)>,
    ) {
        if !text.is_empty() {
            let width = self.measure(page, look, text);
            self.text_measured(x, text, look, spaced, spaces_before, clip, width, false);
        }
    }

    /// Place one run of text at `x` that is `width` points wide: a line breaker measured it to decide
    /// where the line breaks, and measures it no second time to place it.
    #[expect(
        clippy::too_many_arguments,
        reason = "one measured segment: its pen, text, look, spaces, clip, width and soft-hyphen break"
    )]
    fn text_measured(
        &mut self,
        x: f64,
        text: &str,
        look: &Look,
        spaced: bool,
        spaces_before: usize,
        clip: Option<(f64, f64)>,
        width: f64,
        soft_break: bool,
    ) {
        self.grow(look, text);
        self.start = self.start.min(x);
        self.end = self.end.max(x + width);
        self.next_order += 1;
        self.note_spaces(spaces_before);
        self.segments.push(Segment {
            x,
            text: text.to_string(),
            look: look.clone(),
            spaced,
            spaces_before,
            spaces: self.seen_spaces,
            clip,
            marker: false,
            count: None,
            order: self.next_order,
            soft_break,
        });
    }

    /// Place a page count at `x`: the run stands on the line empty, and the document fills it in once
    /// its own page count is settled.
    ///
    /// It is part of the line's segments in logical order, so the runs before and after it keep their
    /// places, spacing and decorations when the count's width arrives.
    fn counted(&mut self, x: f64, look: &Look, spaced: bool, spaces_before: usize, count: Count) {
        self.grow(look, "");
        self.start = self.start.min(x);
        self.end = self.end.max(x);
        self.next_order += 1;
        self.note_spaces(spaces_before);
        self.segments.push(Segment {
            x,
            text: String::new(),
            look: look.clone(),
            spaced,
            spaces_before,
            spaces: self.seen_spaces,
            clip: None,
            marker: false,
            count: Some(count),
            order: self.next_order,
            soft_break: false,
        });
    }

    /// Place one equation at `x`, with the inter-word spaces before it.
    fn math(&mut self, x: f64, math: &'a super::math::MathBox, spaces: usize) {
        self.math_ascent = self.math_ascent.max(math.ascent);
        self.math_descent = self.math_descent.max(math.descent);
        self.end = self.end.max(x + math.width);
        self.next_order += 1;
        self.note_spaces(spaces);
        self.maths
            .push((x, math, self.next_order, self.seen_spaces));
    }

    /// Place one picture at `x`, with the inter-word spaces before it.
    fn picture(&mut self, x: f64, drawing: &'a Drawing, spaces: usize) {
        self.tallest = self.tallest.max(drawing.height);
        self.end = self.end.max(x + drawing.width);
        self.next_order += 1;
        self.note_spaces(spaces);
        self.pictures
            .push((x, drawing, self.next_order, self.seen_spaces));
    }

    /// Place one inline shape at `x`, with the inter-word spaces before it.
    fn shape(&mut self, x: f64, shape: &'a ShapePiece, spaces: usize) {
        self.tallest = self.tallest.max(shape.height);
        self.end = self.end.max(x + shape.width);
        self.next_order += 1;
        self.note_spaces(spaces);
        self.shapes
            .push((x, shape, self.next_order, self.seen_spaces));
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
            look.size(),
        );
        if metrics.ascent_pt > self.ascent {
            self.ascent = metrics.ascent_pt;
            // The gap is the tallest face's own, at the size it is drawn at: a smaller run's gap is
            // a smaller face's statement and does not grow the line.
            self.gap = metrics.line_gap_pt;
        } else if metrics.ascent_pt >= self.ascent && metrics.line_gap_pt > self.gap {
            self.gap = metrics.line_gap_pt;
        }
        self.descent = self.descent.max(metrics.descent_pt);
        self.size = self.size.max(look.size());
    }
}

/// How far a line's alignment moves its runs inside its column, given the column's `right` edge,
/// the line's own `end` and the direction the paragraph runs in. Word's alignment names the
/// paragraph's own edges, so right is its trailing edge in a right-to-left paragraph.
fn alignment_shift(alignment: Alignment, direction: Direction, right: f64, end: f64) -> f64 {
    let place = match alignment {
        Alignment::Left | Alignment::Justified | Alignment::Distributed => text::Place::Start,
        Alignment::Center => text::Place::Middle,
        Alignment::Right => text::Place::End,
    };
    text::alignment_offset(place, right - end, direction == Direction::Rtl)
}

/// Where a run stands on a line: its column base, the inter-word slack before it, the line's
/// alignment and the direction the paragraph runs in.
#[expect(
    clippy::too_many_arguments,
    reason = "one run's place on its line: its column, direction, alignment, slack and width"
)]
fn run_x(
    left: f64,
    right: f64,
    right_to_left: bool,
    alignment: f64,
    base_x: f64,
    seen_spaces: usize,
    slack: f64,
    total_spaces: usize,
    width: f64,
) -> f64 {
    let shift = if seen_spaces > 0 && slack > 0.0 && total_spaces > 0 {
        let part = page::spaces_f64(seen_spaces);
        let whole = page::spaces_f64(total_spaces);
        slack * part / whole
    } else {
        0.0
    };
    let logical = base_x + shift;
    if right_to_left {
        left + right - (logical + width) + alignment
    } else {
        logical + alignment
    }
}

/// One shaped run of a line, with the decorations its look draws under and over it.
struct RunPaint {
    item: Text,
    /// The run's left edge before justification and alignment, in the line's column.
    base_x: f64,
    /// How many inter-word spaces precede the run's segment, which justification stretches.
    seen_spaces: usize,
    /// The run's logical place on the line, which a restatement compares.
    order: u32,
    rise: f64,
    underline: page::UnderlineStyle,
    underline_colour: Option<page::Colour>,
    underline_fallback: Option<String>,
    strike: page::StrikeStyle,
    highlight: Option<page::Colour>,
}

impl RunPaint {
    fn band(&self, start: f64, end: f64, colour: page::Colour) -> Band {
        Band {
            start,
            end,
            baseline: self.item.geometry.baseline_pt,
            size: self.item.geometry.size_pt,
            colour,
            clip: self.item.clip_x,
            seen_spaces: self.seen_spaces,
            start_spaces: self.seen_spaces,
            end_spaces: self.seen_spaces,
            start_order: self.order,
            end_order: self.order,
            count: self
                .item
                .word
                .as_ref()
                .is_some_and(|word| word.count.is_some()),
        }
    }
}

/// One decoration's horizontal reach, which joins the spaces between the runs it spans.
#[derive(Clone, Copy)]
struct Band {
    start: f64,
    end: f64,
    baseline: f64,
    size: f64,
    colour: page::Colour,
    clip: Option<(f64, f64)>,
    seen_spaces: usize,
    start_spaces: usize,
    end_spaces: usize,
    start_order: u32,
    end_order: u32,
    count: bool,
}

impl Band {
    fn joins(&self, other: &Band) -> bool {
        (self.baseline - other.baseline).abs() <= page::FIT
            && (self.size - other.size).abs() <= page::FIT
            && same_colour(self.colour, other.colour)
            && self.clip == other.clip
            && (other.start <= self.end + page::FIT || other.seen_spaces != self.seen_spaces)
    }

    fn merge(&mut self, other: &Band) {
        self.end = self.end.max(other.end);
        self.start = self.start.min(other.start);
        self.seen_spaces = other.seen_spaces;
        self.count |= other.count;
        if other.start_order < self.start_order {
            self.start_order = other.start_order;
            self.start_spaces = other.start_spaces;
        }
        if other.end_order > self.end_order {
            self.end_order = other.end_order;
            self.end_spaces = other.end_spaces;
        }
    }
}

/// Add `item` to `bands`, joining the last when `joins` says it continues the same decoration.
fn push_band<T>(
    bands: &mut Vec<T>,
    item: T,
    joins: impl Fn(&T, &T) -> bool,
    merge: impl FnOnce(&mut T, T),
) {
    if let Some(last) = bands.last_mut()
        && joins(last, &item)
    {
        merge(last, item);
    } else {
        bands.push(item);
    }
}

/// Whether two bands of the same style join into one.
fn style_joins<S: PartialEq>(last_style: &S, last: &Band, style: &S, band: &Band) -> bool {
    last_style == style && last.joins(band)
}

/// How one decoration rule of `band` is restated when a page count on the line grows: the band's
/// own span, share and clip, and for a dotted or dashed rule the share interpolated at the rule's
/// place across the band, its place classification dropped, and a zero-width placeholder marked
/// to be laid out as dashes once the field's width is known. A clipped solid rule keeps the
/// band's own edges and is never taken for a dash.
fn rule_restate(
    band: &Band,
    rule: &page::Rule,
    line_id: page::LineId,
    rtl: bool,
    dash: Option<(f64, f64)>,
) -> word::RuleRestate {
    let mut restate = word::RuleRestate {
        id: line_id,
        start_order: Some(band.start_order),
        end_order: Some(band.end_order),
        start_spaces: band.start_spaces,
        end_spaces: band.end_spaces,
        clip: band.clip,
        dash: None,
    };
    let Some(dash) = dash else {
        return restate;
    };
    if rule.width_pt <= page::FIT {
        restate.dash = Some(dash);
        return restate;
    }
    let span = band.end - band.start;
    if span > page::FIT && rule.width_pt < span - page::FIT {
        let share = page::share_across(
            restate.start_spaces,
            restate.end_spaces,
            band.start,
            span,
            rule.x_pt,
            rule.width_pt,
            rtl,
        );
        restate.start_spaces = share;
        restate.end_spaces = share;
    }
    // A dash is placed by where it stands against the field, not by the band it was tiled in: a
    // single dash covering a narrow band beside a count must not widen over the count's placeholder.
    restate.start_order = None;
    restate.end_order = None;
    restate
}

/// An underline band and its style.
struct UnderlineBand {
    band: Band,
    style: page::UnderlineStyle,
    /// The page-count runs the band spans, each standing at zero width: a dotted or dashed rule
    /// covers the count's grown width with a placeholder of its own.
    counts: Vec<Band>,
}

/// A strikethrough band and its style.
struct StrikeBand {
    band: Band,
    style: page::StrikeStyle,
}

/// How a section's columns balance on the last page they fill.
#[derive(Clone, Copy, Debug)]
struct Balance {
    /// The document page the section's balanced last page stands on, counted from one.
    last_page: usize,
    /// The bottom of each column on the last page.
    last_bottom: f64,
    /// How much of a line's height may overhang the balanced bottom.
    slack: f64,
}

/// One finished page's place in the document and in its section.
#[derive(Clone, Debug)]
struct PageMeta {
    section: usize,
    page_in_section: usize,
    printed: u64,
    label: String,
}

/// The lines a dry-run paragraph measured: each line's height and the line indices explicit breaks
/// start at.
struct Planned {
    heights: Vec<f64>,
    explicit: BTreeSet<usize>,
}

/// What a shape's own text draws, with the equation ranges it recorded relative to those items.
#[derive(Default)]
struct ShapeItems {
    items: Vec<Item>,
    inlines: Vec<word::Inline>,
}

impl ShapeItems {
    fn append(&mut self, other: ShapeItems) {
        let offset = self.items.len();
        self.items.extend(other.items);
        for inline in other.inlines {
            self.inlines.push(word::Inline {
                range: inline.range.start.saturating_add(offset)
                    ..inline.range.end.saturating_add(offset),
                ..inline
            });
        }
    }
}

/// One vertical band of a cell's content: a visual line, or another item standing at its height.
#[derive(Clone)]
struct ContentBand {
    top: f64,
    bottom: f64,
    /// Whether the band holds a text line, which a clipped row counts.
    line: bool,
    /// The cell items standing in the band, by index.
    indices: Vec<usize>,
}

/// One cell box laid out at its table column's width, waiting to be placed.
struct LaidBox<'b> {
    cell: &'b Cell,
    /// The row index within the laid table.
    row: usize,
    column: usize,
    span: usize,
    row_span: usize,
    /// The box's left edge and width, relative to the table's left edge.
    x: f64,
    width: f64,
    margin_top: f64,
    margin_bottom: f64,
    content_height: f64,
    items: Vec<Item>,
    /// The page the cell was laid on, for its report and faces.
    flow: Option<Page>,
    bands: Vec<ContentBand>,
    /// The content height past which an exact row clips the box.
    clip: Option<f64>,
    /// Whether a previous column already drew this box's top border.
    top_drawn: bool,
    /// Source characters of this cell's content already consumed by earlier columns, drawn or
    /// named.
    consumed_text: usize,
    /// Items of this cell already consumed by earlier columns, counted by kind.
    consumed_items: HashMap<ItemKind, usize>,
    /// The page's face-choice bound the cell spent, charged to the page that draws it.
    face_choice: Option<page::FaceChoiceSpent>,
}

/// One row of a laid table: its height and where it stands from the table's top.
struct LaidRow {
    index: usize,
    height: f64,
    top: f64,
    cant_split: bool,
    /// The text lines an exact height clipped from its cells.
    clipped: Vec<String>,
}

/// One table laid out at a column width.
struct TableLayout<'b> {
    table: &'b Table,
    width: f64,
    columns: Vec<f64>,
    boxes: Vec<LaidBox<'b>>,
    rows: Vec<LaidRow>,
    total_height: f64,
}

/// A cell's position in its table, stable across a column-width reflow.
type CellKey = (usize, usize);

/// The kind of a cell item carried by count across a reflow, for matching a drawn item: a
/// page-count field has no source characters for text carry to count. A decoration rule belongs to
/// its text line and is dropped or kept with the line, so it is not carried separately.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
enum ItemKind {
    Rule,
    Path,
    Shape,
    Field,
}

impl ItemKind {
    fn of(item: &Item) -> Option<Self> {
        match item {
            Item::Text(text)
                if text.text.is_empty()
                    && text.word.as_ref().is_some_and(|word| word.count.is_some()) =>
            {
                Some(Self::Field)
            }
            Item::Text(_) => None,
            Item::Rule(rule) if rule.restate.is_some() => None,
            Item::Rule(_) => Some(Self::Rule),
            Item::Path(_) => Some(Self::Path),
            Item::Shape(_) => Some(Self::Shape),
        }
    }
}

/// Content a previous column already drew from one cell.
#[derive(Clone, Default)]
struct CellCarry {
    /// Source characters of text already consumed by earlier columns, drawn or named, excluding a
    /// hyphen the previous width inserted at a soft-hyphen break.
    text_chars: usize,
    /// Drawn items carried by kind, counted from the cell's start.
    items: HashMap<ItemKind, usize>,
    /// Whether the box's top border was already drawn.
    top_drawn: bool,
}

/// Content a previous column already drew, so a reflowed layout continues after it.
struct Carry<'a> {
    /// Already-drawn content, by cell position.
    cells: &'a HashMap<CellKey, CellCarry>,
    /// Table rows before this index were already drawn and take no height.
    zero_before: Option<usize>,
}

/// The row tops of `layout`, closed by the table's total height.
fn table_row_tops(layout: &TableLayout<'_>) -> Vec<f64> {
    let mut tops: Vec<f64> = layout.rows.iter().map(|row| row.top).collect();
    tops.push(layout.total_height);
    tops
}

/// A cell's vertical box and where its content stands inside it.
struct CellPlacement {
    top: f64,
    bottom: f64,
    content_top: f64,
    gap: f64,
}

/// A cell band's absolute top and bottom in the table, or `None` when a clip hides it.
fn placed_band(
    cell: &LaidBox<'_>,
    place: &CellPlacement,
    index: usize,
    band: &ContentBand,
) -> Option<(f64, f64)> {
    if let Some(clip) = cell.clip
        && band.bottom > clip + page::FIT
    {
        return None;
    }
    let shift = place.content_top + place.gap * f64::from(u32::try_from(index).unwrap_or(u32::MAX));
    Some((shift + band.top, shift + band.bottom))
}

/// The source text a cell text item stands for and whether a soft-hyphen break appended a hyphen
/// to it: its reported text when case mapping changed the drawn characters, otherwise its drawn
/// text.
fn source_parts(text: &page::Text) -> (&str, bool) {
    let raw = text.reported.as_deref().unwrap_or(&text.text);
    (raw, soft_break(text))
}

fn soft_break(text: &page::Text) -> bool {
    text.word.as_ref().is_some_and(|word| word.soft_break)
}

fn source_chars(text: &page::Text) -> usize {
    let (raw, inserted) = source_parts(text);
    raw.chars().count().saturating_sub(usize::from(inserted))
}

/// A band's text items in band order.
fn band_text<'a>(
    items: &'a [Item],
    band: &'a ContentBand,
) -> impl Iterator<Item = (usize, &'a page::Text)> + 'a {
    band.indices
        .iter()
        .filter_map(|&index| match items.get(index) {
            Some(Item::Text(text)) => Some((index, text)),
            _ => None,
        })
}

fn band_text_chars(items: &[Item], band: &ContentBand) -> usize {
    band_text(items, band)
        .map(|(_, text)| source_chars(text))
        .sum()
}

/// The source text a band holds after skipping `left` characters.
fn band_remainder(items: &[Item], band: &ContentBand, mut left: usize) -> String {
    let mut out = String::new();
    let mut previous_right: Option<f64> = None;
    for (_, text) in band_text(items, band) {
        let (raw, inserted) = source_parts(text);
        let source = if inserted {
            raw.strip_suffix('-').unwrap_or(raw)
        } else {
            raw
        };
        let count = source.chars().count();
        if left < count {
            if !out.is_empty()
                && previous_right.is_some_and(|right| text.geometry.x_pt > right + page::FIT)
            {
                out.push(' ');
            }
            out.extend(source.chars().skip(left));
            left = 0;
        } else {
            left -= count;
        }
        if count > 0 {
            previous_right = Some(text.geometry.x_pt + text.width());
        }
    }
    out
}

/// Whether a partially drawn band can be continued at the new width without guessing: plain
/// left-aligned text runs with no decoration, field or other content.
fn trimmable_band(items: &[Item], band: &ContentBand, content_left: f64) -> bool {
    let mut first = true;
    let mut count = 0;
    for (_, text) in band_text(items, band) {
        count += 1;
        if text.text.is_empty()
            || text.reported.is_some()
            || soft_break(text)
            || text.style.direction != Direction::Ltr
            || !text
                .word
                .as_ref()
                .is_some_and(|word| word.left_aligned && !word.tabbed && word.count.is_none())
        {
            return false;
        }
        if first {
            if (text.geometry.x_pt - content_left).abs() > page::FIT {
                return false;
            }
            first = false;
        }
    }
    !first && band.indices.len() == count
}

/// Continue a plain left-aligned band from `remaining` source characters on: drop the drawn
/// prefix, trim the run it ends in, and place what remains from the cell's left edge with the
/// line's original spacing.
fn trim_band(
    items: &mut [Item],
    band: &ContentBand,
    drop: &mut [bool],
    remaining: usize,
    content_left: f64,
    flow: &Page,
    faces: &Faces,
) {
    let places: Vec<(usize, f64, f64)> = band_text(items, band)
        .map(|(index, text)| (index, text.geometry.x_pt, text.width()))
        .collect();
    let mut left = remaining;
    for &(index, _, _) in &places {
        let Some(Item::Text(text)) = items.get(index) else {
            continue;
        };
        let count = text.text.chars().count();
        if left >= count {
            drop[index] = true;
            left -= count;
        } else if left > 0 {
            if let Some(item) = items.get_mut(index) {
                trim_text_prefix(item, left, flow, faces);
            }
            left = 0;
        }
    }
    let mut previous_old_right = 0.0;
    let mut previous_new_right = 0.0;
    let mut first = true;
    for &(index, old_x, old_width) in &places {
        if drop[index] {
            continue;
        }
        let Some(Item::Text(text)) = items.get_mut(index) else {
            continue;
        };
        if first {
            text.geometry.x_pt = content_left;
            first = false;
        } else {
            text.geometry.x_pt = previous_new_right + (old_x - previous_old_right);
        }
        previous_old_right = old_x + old_width;
        previous_new_right = text.geometry.x_pt + text.width();
    }
}

/// A page-count field kept on a named remainder line, with its restatement line and place.
struct KeptField {
    index: usize,
    group: Option<page::LineId>,
    order: Option<u32>,
    x: f64,
    spaces: usize,
    id: page::LineId,
}

/// Drop a band's text and the decoration rules of the text it drops. With a `cut`, zero-length
/// page-count fields at or after it stay for their restated numbers to be drawn. Non-tabbed fields
/// get left restatement lines and one shared shift preserving their relative places from
/// `content_left`, with zero-gap fields sharing a line so the first's growth moves the next; tabbed
/// fields keep their original line ids, layouts and positions.
#[expect(
    clippy::too_many_lines,
    reason = "one named remainder band's kept fields and their decoration rules"
)]
fn drop_band_text(
    items: &mut Vec<Item>,
    band: &mut ContentBand,
    cut: Option<usize>,
    drop: &mut Vec<bool>,
    content_left: f64,
    flow: &mut Page,
) {
    let tabbed =
        band_text(items, band).any(|(_, text)| text.word.as_ref().is_some_and(|word| word.tabbed));
    let fresh_line = |flow: &mut Page, direction: Direction| {
        let id = flow.next_line_id();
        flow.restate_line(
            id,
            word::RestateLayout::new(word::RestateAlign::Left, direction, 0.0, 0.0, 0.0, 0),
        );
        id
    };
    let mut left = cut.unwrap_or(usize::MAX);
    let mut kept: Vec<KeptField> = Vec::new();
    let mut anchors: Vec<(f64, page::LineId)> = Vec::new();
    for &index in &band.indices {
        let Some(item) = items.get(index) else {
            continue;
        };
        match item {
            Item::Text(text)
                if cut.is_some() && text.word.as_ref().is_some_and(|word| word.count.is_some()) =>
            {
                if left > 0 || drop[index] {
                    drop[index] = true;
                    continue;
                }
                let group = text
                    .word
                    .as_ref()
                    .and_then(|word| word.restate_id.or(word.line_id));
                // Fields at the same place with no gap share one restatement line so the first
                // one's growth moves the next.
                let id = if tabbed {
                    group.unwrap_or_else(|| fresh_line(flow, text.style.direction))
                } else if let Some(&(_, id)) = anchors
                    .iter()
                    .find(|(x, _)| (text.geometry.x_pt - x).abs() <= page::FIT)
                {
                    id
                } else {
                    let id = fresh_line(flow, text.style.direction);
                    anchors.push((text.geometry.x_pt, id));
                    id
                };
                kept.push(KeptField {
                    index,
                    group,
                    order: text.word.as_ref().and_then(|word| word.restate_order),
                    x: text.geometry.x_pt,
                    spaces: text.word.as_ref().map_or(0, |word| word.restate_spaces),
                    id,
                });
            }
            Item::Text(text) => {
                let count = source_chars(text);
                if left >= count {
                    left -= count;
                } else {
                    left = 0;
                }
                drop[index] = true;
            }
            _ => {}
        }
    }
    let anchor = kept
        .iter()
        .map(|field| field.x)
        .fold(f64::INFINITY, f64::min);
    let delta = if tabbed || !anchor.is_finite() {
        0.0
    } else {
        content_left - anchor
    };
    for field in &mut kept {
        let Some(Item::Text(text)) = items.get_mut(field.index) else {
            continue;
        };
        if !tabbed {
            if let Some(word) = &mut text.word {
                word.line_id = Some(field.id);
                word.restate_id = Some(field.id);
            }
            field.x += delta;
            text.geometry.x_pt = field.x;
        } else if field.group.is_none()
            && let Some(word) = &mut text.word
        {
            word.line_id = Some(field.id);
            word.restate_id = Some(field.id);
        }
    }
    let mut added = Vec::new();
    for &index in &band.indices {
        let Some(Item::Rule(source)) = items.get(index) else {
            continue;
        };
        let Some(meta) = source.restate else {
            continue;
        };
        let source = source.clone();
        let (Some(start_order), Some(end_order)) = (meta.start_order, meta.end_order) else {
            drop[index] = true;
            continue;
        };
        let mut matching: Vec<&KeptField> = kept
            .iter()
            .filter(|field| {
                field.group == Some(meta.id)
                    && field
                        .order
                        .is_some_and(|order| start_order <= order && order <= end_order)
            })
            .collect();
        matching.sort_by_key(|field| field.order);
        let Some((first, rest)) = matching.split_first() else {
            drop[index] = true;
            continue;
        };
        let piece = |field: &KeptField, mut rule: Rule| -> Rule {
            rule.x_pt = field.x;
            rule.width_pt = 0.0;
            rule.restate = Some(word::RuleRestate {
                id: field.id,
                start_order: field.order,
                end_order: field.order,
                start_spaces: field.spaces,
                end_spaces: field.spaces,
                clip: None,
                dash: meta.dash,
            });
            rule
        };
        for &field in rest {
            let added_index = items.len();
            items.push(Item::Rule(piece(field, source.clone())));
            drop.push(false);
            added.push(added_index);
        }
        items[index] = Item::Rule(piece(first, source));
    }
    band.indices.extend(added);
}

fn note_line_remainder(flow: &mut Page, text: &str) {
    let lines = crate::support::sentence_value(text.to_owned());
    flow.state(
        vocabulary()
            .marks
            .format("render_table_line_split", &[("lines", &lines)]),
    );
}

/// One cell's laid content being continued after a previous column, with the source characters
/// already consumed.
struct CarryApply {
    items: Vec<Item>,
    bands: Vec<ContentBand>,
    content_height: f64,
    flow: Page,
    consumed_text: usize,
}

impl CarryApply {
    fn new(items: Vec<Item>, content_height: f64, flow: Page, consumed_text: usize) -> Self {
        let bands = bands_of(&items, vocabulary().render.line_band_pt);
        Self {
            items,
            bands,
            content_height,
            flow,
            consumed_text,
        }
    }

    /// Remove a previous column's drawn content from the cell, in band order, and shift what
    /// remains to the cell's content top. A partially drawn line continues only where it can be
    /// placed faithfully; otherwise its remaining text is named on the page.
    fn apply(&mut self, carry: &CellCarry, faces: &Faces, content_left: f64) {
        if carry.text_chars == 0 && carry.items.is_empty() {
            return;
        }
        let mut drop = vec![false; self.items.len()];
        drop_carried_items(&self.items, carry, &mut drop);
        let named_band = self.trim_text(carry.text_chars, &mut drop, content_left, faces);
        self.keep(&drop, named_band);
    }

    fn trim_text(
        &mut self,
        mut remaining: usize,
        drop: &mut Vec<bool>,
        content_left: f64,
        faces: &Faces,
    ) -> Option<usize> {
        let mut named_band = None;
        for band_index in 0..self.bands.len() {
            let text_total = band_text_chars(&self.items, &self.bands[band_index]);
            if text_total == 0 {
                let carried = self.bands[band_index]
                    .indices
                    .iter()
                    .any(|&index| drop.get(index).copied().unwrap_or(false));
                if remaining > 0 || carried {
                    drop_band_text(
                        &mut self.items,
                        &mut self.bands[band_index],
                        None,
                        drop,
                        content_left,
                        &mut self.flow,
                    );
                }
                continue;
            }
            if remaining >= text_total {
                drop_band_text(
                    &mut self.items,
                    &mut self.bands[band_index],
                    None,
                    drop,
                    content_left,
                    &mut self.flow,
                );
                remaining -= text_total;
                continue;
            }
            if remaining == 0 {
                continue;
            }
            if trimmable_band(&self.items, &self.bands[band_index], content_left) {
                trim_band(
                    &mut self.items,
                    &self.bands[band_index],
                    drop,
                    remaining,
                    content_left,
                    &self.flow,
                    faces,
                );
            } else {
                let remainder = band_remainder(&self.items, &self.bands[band_index], remaining);
                if !remainder.is_empty() {
                    note_line_remainder(&mut self.flow, &remainder);
                }
                self.consumed_text += text_total - remaining;
                named_band = Some(band_index);
                drop_band_text(
                    &mut self.items,
                    &mut self.bands[band_index],
                    Some(remaining),
                    drop,
                    content_left,
                    &mut self.flow,
                );
            }
            remaining = 0;
        }
        named_band
    }

    fn keep(&mut self, drop: &[bool], named_band: Option<usize>) {
        let mut mapping: Vec<Option<usize>> = vec![None; self.items.len()];
        let mut kept: Vec<Item> = Vec::with_capacity(self.items.len());
        for (old_index, item) in std::mem::take(&mut self.items).into_iter().enumerate() {
            if drop[old_index] {
                continue;
            }
            mapping[old_index] = Some(kept.len());
            kept.push(item);
        }
        let first_top = self.bands.first().map_or(0.0, |band| band.top);
        let mut kept_bands: Vec<ContentBand> = Vec::new();
        for (band_index, band) in self.bands.iter().enumerate() {
            let indices: Vec<usize> = band
                .indices
                .iter()
                .filter_map(|&old| mapping.get(old).copied().flatten())
                .collect();
            if indices.is_empty() && named_band != Some(band_index) {
                continue;
            }
            kept_bands.push(ContentBand {
                top: band.top,
                bottom: band.bottom,
                line: band.line,
                indices,
            });
        }
        if kept_bands.is_empty() {
            self.items.clear();
            self.bands.clear();
            self.content_height = 0.0;
            self.flow.remap_inlines(&mapping);
            return;
        }
        let shift = (kept_bands[0].top - first_top).max(0.0);
        for item in &mut kept {
            page::translate(item, 0.0, -shift);
        }
        for band in &mut kept_bands {
            band.top -= shift;
            band.bottom -= shift;
        }
        let remaining_bottom = kept_bands.last().map_or(0.0, |band| band.bottom);
        self.content_height = (self.content_height - shift).max(remaining_bottom).max(0.0);
        self.items = kept;
        self.bands = kept_bands;
        self.flow.remap_inlines(&mapping);
    }
}

/// Mark the items a previous column consumed, counted by kind.
fn drop_carried_items(items: &[Item], carry: &CellCarry, drop: &mut [bool]) {
    let mut left = carry.items.clone();
    for (index, item) in items.iter().enumerate() {
        let Some(kind) = ItemKind::of(item) else {
            continue;
        };
        if let Some(count) = left.get_mut(&kind)
            && *count > 0
        {
            *count -= 1;
            drop[index] = true;
        }
    }
}

/// Trim `chars` leading characters from a text item, reshaping what remains.
fn trim_text_prefix(item: &mut Item, chars: usize, flow: &Page, faces: &Faces) {
    let Item::Text(text) = item else {
        return;
    };
    text.text = text.text.chars().skip(chars).collect();
    text.shape = None;
    flow.shape_text(faces, text);
}

fn cell_placement(cell: &LaidBox<'_>, row_tops: &[f64]) -> CellPlacement {
    let top = row_tops[cell.row];
    let bottom = row_tops[cell.row + cell.row_span];
    let inner_height = (bottom
        - top
        - cell.cell.top_width() / 2.0
        - cell.cell.bottom_width() / 2.0
        - cell.margin_top
        - cell.margin_bottom)
        .max(0.0);
    let content_top = top
        + cell.cell.top_width() / 2.0
        + cell.margin_top
        + cell.cell.valign.offset(cell.content_height, inner_height);
    let gap = cell
        .cell
        .valign
        .line_gap(cell.content_height, inner_height, cell.bands.len());
    CellPlacement {
        top,
        bottom,
        content_top,
        gap,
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
    /// The top of each column of the section on the current page.
    column_top: f64,
    /// The width of the column the flow is in.
    column_width: f64,
    /// The column the flow is in.
    column_index: usize,
    /// How the section's columns balance on its last page, when they do.
    balance: Option<Balance>,
    /// The share of a line's height that may overhang a balanced column bottom.
    balance_slack: f64,
    /// The bottom each column on the current page reached when it was left.
    column_ends: Vec<f64>,
    /// The column separators drawn on the current page for the current section: their item index,
    /// left edge and top.
    separators: Vec<(usize, f64, f64)>,
    /// The section the flow is drawing and the section the current page belongs to.
    flow_section: usize,
    page_section: usize,
    page_in_section: usize,
    page_printed: u64,
    page_label: String,
    last_printed: u64,
    page_meta: Vec<PageMeta>,
    section_pages: usize,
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
    /// Whether the top of the next page keeps a paragraph's space before: the document's start and
    /// the page a section break starts.
    keep_space_before: bool,
    /// Whether the flow measures its lines without drawing them, to plan a paragraph's pages.
    dry_run: bool,
    /// Whether the line being flushed is the paragraph's final line.
    closing_line: bool,
    /// The heights the dry run has measured.
    planned: Vec<f64>,
    /// The line indices a dry run's explicit breaks start at.
    plan_explicit: BTreeSet<usize>,
    /// The line heights of the paragraph being laid out.
    plan_lines: Vec<f64>,
    /// The line of the paragraph being laid out.
    line_index: usize,
    /// The lines of the paragraph being laid out that start a new page.
    breaks: BTreeSet<usize>,
    /// Whether the flow starts a page of its own when it runs out of room.
    paginates: bool,
    /// Whether a page is open.
    open: bool,
    /// The pages closed so far.
    pages: Vec<Page>,
    /// The footnotes each closed page carries.
    carried: Vec<Vec<usize>>,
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
    behind: Vec<(i64, usize, ShapeItems)>,
    /// Anchored shapes in front of the current page's flow content, by order and encounter.
    front: Vec<(i64, usize, ShapeItems)>,
    /// How many anchored shapes the current page has met, so ties keep encounter order.
    shapes_seen: usize,
    /// The floating pictures' wrap areas on the current column.
    wraps: Vec<WrapRect>,
    /// The line height a wrap area tests a line against, set per paragraph.
    wrap_height: f64,
    /// The header and footer furniture each section's pages draw.
    furniture: &'a [Furniture],
    /// The document's background, when it states one.
    background: Option<Background>,
    /// The document page count the header's fields are measured with.
    estimated_total: usize,
    /// The page count of each section the header's fields are measured with.
    estimated_section_pages: Vec<usize>,
    /// The top of the current page's body: below its top margin and the header it draws.
    body_top: f64,
    /// Whether the flow measures a header's height, ignoring anchored shapes' own room.
    header_measure: bool,
}

impl<'a> Layout<'a> {
    /// The fields every flow starts with: no page open, no balance, and the page's own counters.
    #[expect(
        clippy::too_many_arguments,
        reason = "one flow's initial state: what it reads, where it stands, its page and its bounds"
    )]
    fn base(
        styles: &'a Styles,
        package: &'a Package<'a>,
        section: Section,
        page: Page,
        column_left: f64,
        column_top: f64,
        column_width: f64,
        bottom: f64,
        paginates: bool,
        keep_space_before: bool,
        faces: &'a Faces,
        ideographs: bool,
    ) -> Self {
        let mut page = page;
        page.ensure_word();
        Self {
            styles,
            package,
            section,
            column_left,
            column_top,
            column_width,
            column_index: 0,
            balance: None,
            balance_slack: 0.0,
            column_ends: Vec::new(),
            separators: Vec::new(),
            flow_section: 0,
            page_section: 0,
            page_in_section: 0,
            page_printed: 0,
            page_label: String::new(),
            last_printed: 0,
            page_meta: Vec::new(),
            section_pages: 0,
            page,
            footnotes: Vec::new(),
            y: column_top,
            bottom,
            at_top: true,
            keep_space_before,
            dry_run: false,
            closing_line: false,
            planned: Vec::new(),
            plan_explicit: BTreeSet::new(),
            plan_lines: Vec::new(),
            line_index: 0,
            breaks: BTreeSet::new(),
            paginates,
            open: false,
            pages: Vec::new(),
            carried: Vec::new(),
            stopped: false,
            truncated: false,
            number: 1,
            total: 0,
            faces,
            ideographs,
            behind: Vec::new(),
            front: Vec::new(),
            shapes_seen: 0,
            wraps: Vec::new(),
            wrap_height: 12.0,
            furniture: &[],
            background: None,
            estimated_total: 0,
            estimated_section_pages: Vec::new(),
            body_top: column_top,
            header_measure: false,
        }
    }

    /// A flow over the body: it starts a page when it runs out of room.
    fn new(
        styles: &'a Styles,
        package: &'a Package<'a>,
        section: Section,
        faces: &'a Faces,
        ideographs: bool,
    ) -> Self {
        let column_left = section
            .columns
            .columns
            .first()
            .map_or(section.page.left, |column| column.left);
        let column_width = section
            .columns
            .columns
            .first()
            .map_or_else(|| section.column(), |column| column.width);
        let page = Page::new(section.page.width, section.page.height);
        let top = section.page.top;
        let bottom = section.body_bottom();
        Self::base(
            styles,
            package,
            section,
            page,
            column_left,
            top,
            column_width,
            bottom,
            true,
            true,
            faces,
            ideographs,
        )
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
        section: &Section,
        left: f64,
        top: f64,
        faces: &'a Faces,
        ideographs: bool,
        onto: &Page,
    ) -> Self {
        let page = Page::within(onto, section.page.width, section.page.height);
        Self::base(
            styles,
            package,
            section.clone(),
            page,
            left,
            top,
            0.0,
            f64::INFINITY,
            false,
            false,
            faces,
            ideographs,
        )
    }

    /// Open the first page.
    fn open(&mut self) {
        self.flow_section = 0;
        let (printed, label, fallback) = self.printed_for(&self.section, true);
        self.begin_page(0, 0, printed, label, true);
        self.note_number_fallback(fallback);
    }

    /// The printed number and label a page states, and the format that fell back to decimal.
    fn printed_for(
        &self,
        section: &Section,
        first_in_section: bool,
    ) -> (u64, String, Option<String>) {
        let printed = if first_in_section {
            section
                .numbering
                .start
                .unwrap_or_else(|| self.last_printed.saturating_add(1))
        } else {
            self.last_printed.saturating_add(1)
        };
        let (label, fallback) = numbering::page_label(printed, section.numbering.format.as_deref());
        (printed, label, fallback)
    }

    /// Note on the page that its section's page-number format fell back to decimal.
    fn note_number_fallback(&mut self, fallback: Option<String>) {
        if let Some(format) = fallback {
            let format = crate::support::sentence_value(format);
            self.page.note(
                vocabulary()
                    .marks
                    .format("render_page_number_fallback", &[("format", &format)]),
            );
        }
    }

    /// Open a fresh page of the current section, with its place and printed label.
    fn begin_page(
        &mut self,
        section_index: usize,
        page_in_section: usize,
        printed: u64,
        label: String,
        keep_space_before: bool,
    ) {
        self.page = self
            .page
            .continuing_line_ids(self.section.page.width, self.section.page.height);
        self.open = true;
        self.number = self.pages.len() + 1;
        if let Some(background) = self.background {
            if let Some(colour) = background.fill {
                self.page.push(Item::Rule(Rule {
                    x_pt: 0.0,
                    y_pt: 0.0,
                    width_pt: self.section.page.width,
                    height_pt: self.section.page.height,
                    colour,
                    transform: None,
                    restate: None,
                }));
            }
            if background.unshown {
                self.page.add_unshown(UnshownKind::Background, 1);
            }
            if background.form_unshown {
                self.page.state(
                    vocabulary()
                        .marks
                        .format("render_background_form_unshown", &[]),
                );
            }
        }
        let top = self.body_top_for(page_in_section == 0, printed, &label);
        self.column_top = top;
        self.body_top = top;
        self.y = top;
        self.at_top = true;
        self.keep_space_before = keep_space_before;
        self.select_column(0);
        self.column_ends.clear();
        self.page_section = section_index;
        self.page_in_section = page_in_section;
        self.page_printed = printed;
        self.page_label = label;
        self.last_printed = printed;
        self.bottom = self.column_bottom(self.number);
        self.balance_slack = self.balance_slack_for(self.number);
        self.separators.clear();
        let bottom = self.column_bottom(self.number);
        self.draw_column_separators(top, bottom);
    }

    /// The top of a page's body: below its top margin and the bottom of the header the page draws,
    /// whichever is lower. A page with no header reserves nothing.
    fn body_top_for(&self, first: bool, printed: u64, label: &str) -> f64 {
        let top = self.section.page.top;
        let Some(furniture) = self.furniture.get(self.flow_section) else {
            return top;
        };
        let (header, _) = furniture.of(first, printed);
        if header.is_empty() {
            return top;
        }
        let header_top = self.section.page.header;
        let section = &self.section;
        let measure = Page::measurement(section.page.width, section.page.height);
        let mut flow = Self::boxed(
            self.styles,
            self.package,
            section,
            section.page.left,
            header_top,
            self.faces,
            self.ideographs,
            &measure,
        );
        flow.header_measure = true;
        flow.number = self.pages.len() + 1;
        flow.total = self.estimated_total;
        flow.section_pages = self
            .estimated_section_pages
            .get(self.flow_section)
            .copied()
            .unwrap_or(0);
        flow.page_label = label.to_string();
        flow.blocks(header, section.column());
        top.max(header_top + (flow.y - header_top).max(0.0))
    }

    /// The bottom a column of the section on document page `page` may reach.
    fn column_bottom(&self, page: usize) -> f64 {
        match self.balance {
            Some(balance) if page == balance.last_page => balance.last_bottom,
            _ => self.section.body_bottom(),
        }
    }

    /// How much a line may overhang the balanced bottom on document page `page`.
    fn balance_slack_for(&self, page: usize) -> f64 {
        match self.balance {
            Some(balance) if page == balance.last_page => balance.slack,
            _ => 0.0,
        }
    }

    /// Make `index` the column the flow is in, taking its place from the section's columns.
    fn select_column(&mut self, index: usize) {
        self.column_index = index;
        self.wraps.clear();
        if let Some(column) = self.section.columns.columns.get(index) {
            self.column_left = column.left;
            self.column_width = column.width;
        }
    }

    /// Draw the vertical rules between a section's columns from `top` to `bottom`: each is one thin
    /// filled closed path, remembered so a balanced last page can shorten it to its text height.
    fn draw_column_separators(&mut self, top: f64, bottom: f64) {
        for separator in self.section.columns.separators.clone() {
            let left = separator - SEPARATOR_WIDTH / 2.0;
            let at = self.page.items.len();
            if self
                .page
                .push(Item::Shape(Self::separator(left, top, bottom)))
            {
                self.separators.push((at, left, top));
            }
        }
    }

    /// One column separator: a filled vertical rule `SEPARATOR_WIDTH` wide from `top` to `bottom`.
    fn separator(left: f64, top: f64, bottom: f64) -> page::Shape {
        const WIDTH: f64 = SEPARATOR_WIDTH;
        let height = (bottom - top).max(0.0);
        let frame = page::Frame {
            x: left,
            y: top,
            width: WIDTH,
            height,
        };
        let transform = page::Transform {
            rotation_deg: 0.0,
            flip_h: false,
            flip_v: false,
            centre_x: left + WIDTH / 2.0,
            centre_y: top + height / 2.0,
            offset_x_pt: 0.0,
            offset_y_pt: 0.0,
        };
        let ink = Ink::opaque([0.0, 0.0, 0.0]);
        page::Shape {
            paths: vec![page::ShapePath {
                segments: vec![
                    page::PathSegment::Move(left, top),
                    page::PathSegment::Line(left, top + height),
                    page::PathSegment::Line(left + WIDTH, top + height),
                    page::PathSegment::Line(left + WIDTH, top),
                    page::PathSegment::Line(left, top),
                ],
                fill: page::Fill::Solid(ink),
                stroke: None,
                space: page::FillSpace { frame, transform },
            }],
            effects: Vec::new(),
        }
    }

    /// Shorten the current page's column separators to its balanced bottom, when it is the balanced
    /// last page of its section.
    fn shorten_separators(&mut self) {
        if self
            .balance
            .is_none_or(|balance| balance.last_page != self.number)
        {
            return;
        }
        let bottom = self.column_bottom(self.number);
        for &(index, left, top) in &self.separators {
            if let Some(Item::Shape(shape)) = self.page.items.get_mut(index) {
                *shape = Self::separator(left, top, bottom);
            }
        }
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
        let same_section = self.page_section == self.flow_section;
        let (page_in_section, first) = if same_section {
            (self.page_in_section + 1, false)
        } else {
            (0, true)
        };
        let (printed, label, fallback) = self.printed_for(&self.section, first);
        self.begin_page(self.flow_section, page_in_section, printed, label, false);
        self.note_number_fallback(fallback);
    }

    /// Move to the next column of the section, or to the next page when the last column is full.
    fn next_column(&mut self) {
        if self.paginates && self.column_index + 1 < self.section.columns.columns.len() {
            self.column_ends.push(self.y);
            self.select_column(self.column_index + 1);
            self.y = self.column_top;
            self.at_top = true;
            self.keep_space_before = false;
            self.bottom = self.column_bottom(self.number);
            self.balance_slack = self.balance_slack_for(self.number);
            return;
        }
        self.turn();
    }

    /// The lowest point the current page's columns reach.
    fn flow_end(&self) -> f64 {
        self.column_ends.iter().copied().fold(self.y, f64::max)
    }

    /// Adopt a section as the flow's own, resetting its balance and column limit.
    fn adopt_section(&mut self, index: usize, section: Section) {
        self.section = section;
        self.flow_section = index;
        self.balance = None;
        self.balance_slack = 0.0;
        self.bottom = self.section.body_bottom();
        self.separators.clear();
    }

    /// Begin a new section: continuous keeps the page when the geometry stays, nextColumn keeps the
    /// page and advances one column while columns remain, and every other kind starts a page.
    fn start_section(&mut self, index: usize, section: Section) {
        let same_geometry = !self.section.geometry_changed(&section);
        let shared = index > 0
            && section.start == sections::Start::Continuous
            && same_geometry
            && self.open
            && !self.stopped;
        if shared {
            let end = self.flow_end();
            self.adopt_section(index, section);
            self.select_column(0);
            self.column_ends.clear();
            self.column_top = end.max(self.section.page.top).max(self.body_top);
            self.y = self.column_top;
            self.at_top = (self.y - self.body_top).abs() <= page::FIT;
            self.keep_space_before = true;
            self.draw_column_separators(self.column_top, self.section.body_bottom());
            return;
        }
        let next_column = index > 0
            && section.start == sections::Start::NextColumn
            && same_geometry
            && self.open
            && !self.stopped
            && self.column_index + 1 < self.section.columns.columns.len()
            && self.column_index + 1 < section.columns.columns.len();
        if next_column {
            let next = self.column_index + 1;
            self.column_ends.clear();
            self.adopt_section(index, section);
            self.select_column(next);
            self.y = self.column_top;
            self.at_top = true;
            self.keep_space_before = false;
            self.draw_column_separators(self.column_top, self.section.body_bottom());
            return;
        }
        if self.open {
            self.close();
        }
        if !self.paginates || self.stopped {
            return;
        }
        if self.pages.len() >= vocabulary().render.pages_max {
            self.truncated = true;
            self.stopped = true;
            return;
        }
        let (first_printed, first_label, first_fallback) = self.printed_for(&section, true);
        let wrong_parity = match section.start {
            sections::Start::EvenPage => !first_printed.is_multiple_of(2),
            sections::Start::OddPage => first_printed.is_multiple_of(2),
            _ => false,
        };
        let (printed, label, fallback) = if wrong_parity {
            let (fill_printed, fill_label, fill_fallback) = self.printed_for(&self.section, false);
            self.begin_page(
                self.flow_section,
                self.page_in_section + 1,
                fill_printed,
                fill_label,
                true,
            );
            self.note_number_fallback(fill_fallback);
            self.close();
            if self.pages.len() >= vocabulary().render.pages_max {
                self.truncated = true;
                self.stopped = true;
                return;
            }
            self.printed_for(&section, true)
        } else {
            (first_printed, first_label, first_fallback)
        };
        self.adopt_section(index, section);
        self.begin_page(index, 0, printed, label, true);
        self.note_number_fallback(fallback);
    }

    /// Close the page being built into the pages the answer carries.
    fn close(&mut self) {
        if !self.paginates || !self.open {
            return;
        }
        self.flush_anchored();
        let next = self
            .page
            .continuing_line_ids(self.section.page.width, self.section.page.height);
        let page = std::mem::replace(&mut self.page, next);
        self.page_meta.push(PageMeta {
            section: self.page_section,
            page_in_section: self.page_in_section,
            printed: self.page_printed,
            label: self.page_label.clone(),
        });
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
        let sorted = |mut entries: Vec<(i64, usize, ShapeItems)>| {
            entries.sort_by_key(|(order, sequence, _)| (*order, *sequence));
            let mut out = ShapeItems::default();
            for (_, _, items) in entries {
                out.append(items);
            }
            out
        };
        let mut behind_items = sorted(std::mem::take(&mut self.behind));
        let mut front_items = sorted(std::mem::take(&mut self.front));
        let behind = behind_items.items.len();
        // `begin_page` places the background fill as the page's first item; it stays ahead of the
        // anchored shapes, so the offsets below count it when it is there.
        let background_item = if self
            .background
            .is_some_and(|background| background.fill.is_some())
            && !self.page.items.is_empty()
        {
            Some(self.page.items.remove(0))
        } else {
            None
        };
        let behind_offset = usize::from(background_item.is_some());
        let mut items = Vec::new();
        if let Some(background_item) = background_item {
            items.push(background_item);
        }
        items.extend(std::mem::take(&mut behind_items.items));
        items.append(&mut self.page.items);
        let front_offset = items.len();
        items.extend(std::mem::take(&mut front_items.items));
        let max = vocabulary().render.items_max_per_page;
        if items.len() > max {
            self.page.report.dropped = self.page.report.dropped.saturating_add(items.len() - max);
            items.truncate(max);
        }
        self.page.items = items;
        for (index, _, _) in &mut self.separators {
            *index += behind;
        }
        self.page.shift_inlines(behind_offset, behind);
        self.page.add_inlines(behind_items.inlines, behind_offset);
        self.page.add_inlines(front_items.inlines, front_offset);
        self.page.clamp_inlines();
    }

    /// Place one picture at `(x, y)`, resolving its part and reporting what it states.
    fn picture_item(&mut self, drawing: &Drawing, x: f64, y: f64) -> Option<Item> {
        let frame = page::Frame {
            x,
            y,
            width: drawing.width,
            height: drawing.height,
        };
        super::picture::place(
            &mut self.page,
            self.package,
            &drawing.fill,
            drawing.alt.as_deref(),
            drawing.paint.clone(),
            drawing.issues.clone(),
            |paint| paint::to_item_at(&paint, frame, x, y),
        )
        .0
    }

    /// The items a shape draws at `(x, y)`: each part's shape before its text, with the shape's
    /// issues counted on the page.
    fn shape_items(&mut self, piece: &ShapePiece, x: f64, y: f64) -> ShapeItems {
        super::shape::note_issues(&mut self.page, piece.issues.iter().copied());
        let mut out = ShapeItems::default();
        for part in &piece.parts {
            let frame = page::Frame {
                x: x + part.frame.x,
                y: y + part.frame.y,
                width: part.frame.width,
                height: part.frame.height,
            };
            let (item, text_rect, transform) = if let Some(note) = &part.picture {
                super::picture::place(
                    &mut self.page,
                    self.package,
                    &note.fill,
                    note.alt.as_deref(),
                    part.paint.clone(),
                    note.issues.clone(),
                    |paint| paint::to_item_at(&paint, frame, x, y),
                )
            } else {
                let (item, text_rect, transform) = paint::to_item_at(&part.paint, frame, x, y);
                (super::shape::non_empty(item), text_rect, transform)
            };
            if let Some(item) = item {
                out.items.push(item);
            }
            if let Some(blocks) = &part.text {
                let rect = text_rect.unwrap_or(frame);
                out.append(self.shape_text(blocks, rect, transform));
            }
        }
        out
    }

    /// Lay a shape's own blocks in `rect`, applying the shape's transform to every run it draws.
    fn shape_text(
        &mut self,
        blocks: &[Block],
        rect: page::Frame,
        transform: Option<Transform>,
    ) -> ShapeItems {
        let mut section = self.section.clone();
        section.page.left = rect.x;
        section.page.right = (section.page.width - rect.x - rect.width.max(0.0)).max(0.0);
        let mut flow = Self::lay_boxed(
            self.styles,
            self.package,
            &section,
            blocks,
            rect.y,
            self.number,
            self.total,
            &self.page_label,
            self.section_pages,
            self.faces,
            self.ideographs,
            &self.page,
        );
        flow.flush_anchored();
        self.footnotes.append(&mut flow.footnotes);
        let mut items = std::mem::take(&mut flow.page.items);
        page::transform_items(&mut items, transform);
        let inlines = flow.page.take_inlines();
        self.page.absorb(self.faces, flow.page);
        ShapeItems { items, inlines }
    }

    /// Place an anchored picture at its anchor: register its wrap area when it states one, and
    /// otherwise put it behind or in front of the page's text as its own order says.
    fn anchored_picture(&mut self, drawing: &Drawing, anchor: &Anchor, x: f64, y: f64) {
        let wrap = match anchor.wrap {
            Wrap::None => None,
            Wrap::Square { side, outline } => {
                if outline
                    && let Some(part) = drawing
                        .fill
                        .part
                        .as_deref()
                        .or(drawing.fill.svg_part.as_deref())
                {
                    let name = super::picture::picture_name(part, drawing.fill.svg_part.as_deref());
                    self.page.note(
                        vocabulary()
                            .marks
                            .format("render_picture_wrap_outline", &[("name", &name)]),
                    );
                }
                Some((side, false))
            }
            Wrap::TopAndBottom => Some((WrapSide::BothSides, true)),
        };
        if let Some((side, top_and_bottom)) = wrap {
            self.wraps.push(WrapRect {
                left: x - anchor.dist_left,
                top: y - anchor.dist_top,
                right: x + drawing.width + anchor.dist_right,
                bottom: y + drawing.height + anchor.dist_bottom,
                side,
                top_and_bottom,
            });
        }
        let Some(item) = self.picture_item(drawing, x, y) else {
            return;
        };
        let wrapped = wrap.is_some();
        let sequence = self.shapes_seen;
        self.shapes_seen += 1;
        let entry = (
            anchor.order,
            sequence,
            ShapeItems {
                items: vec![item],
                inlines: Vec::new(),
            },
        );
        if !wrapped && anchor.behind {
            self.behind.push(entry);
        } else {
            self.front.push(entry);
        }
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
        if anchor.behind {
            self.behind.push((anchor.order, sequence, items));
        } else {
            self.front.push((anchor.order, sequence, items));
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
        let (x, y) = anchored.unwrap_or((
            self.column_left,
            line.top + line_height(line.natural(), line, None),
        ));
        let mut section = self.section.clone();
        section.page.left = x;
        section.page.right = (section.page.width - x - width).max(0.0);
        let mut flow = Self::lay_boxed(
            self.styles,
            self.package,
            &section,
            &text_box.blocks,
            y,
            self.number,
            self.total,
            &self.page_label,
            self.section_pages,
            self.faces,
            self.ideographs,
            &self.page,
        );
        let bottom = flow.y;
        // A footnote a box's text references belongs to the page that carries the box.
        self.footnotes.append(&mut flow.footnotes);
        Self::carry(&mut self.page, self.faces, flow, 0.0, page::Flow::Body);
        if anchored.is_none() {
            self.y = self.y.max(bottom);
        }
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
        let odd = if self.page_printed != 0 {
            self.page_printed % 2 == 1
        } else {
            self.number % 2 == 1
        };
        let left_edge = self.section.page.left;
        let right_edge = self.section.page.width - self.section.page.right;
        let top_edge = self.section.page.top;
        let bottom_edge = self.section.page.height - self.section.page.bottom;
        let resolved = |placement: Option<&Placement>, horizontal: bool| {
            let placement = placement?;
            let align = placement.align.as_deref().map(|align| {
                match (align, horizontal, odd) {
                    ("inside", true, true) | ("outside", true, false) => "left",
                    ("inside", true, false) | ("outside", true, true) => "right",
                    ("inside", false, true) | ("outside", false, false) => "top",
                    ("inside", false, false) | ("outside", false, true) => "bottom",
                    _ => align,
                }
                .to_string()
            });
            Some(Placement {
                relative: placement.relative.clone(),
                offset_pt: placement.offset_pt,
                align,
            })
        };
        let horizontal = resolved(anchor.horizontal.as_ref(), true);
        let x = placement(
            horizontal.as_ref(),
            |relative| match relative {
                "page" => Some(0.0),
                "margin" | "leftMargin" => Some(left_edge),
                "rightMargin" => Some(right_edge),
                "insideMargin" => Some(if odd { left_edge } else { right_edge }),
                "outsideMargin" => Some(if odd { right_edge } else { left_edge }),
                "column" | "character" | "paragraph" => Some(self.column_left),
                _ => None,
            },
            |relative| match relative {
                "page" => Some(self.section.page.width),
                "margin" | "leftMargin" => Some(across),
                "column" | "character" | "paragraph" => Some(self.column_width),
                "rightMargin" | "insideMargin" | "outsideMargin" => Some(0.0),
                _ => None,
            },
            width,
        )?;
        let vertical = resolved(anchor.vertical.as_ref(), false);
        let y = placement(
            vertical.as_ref(),
            |relative| match relative {
                "page" => Some(0.0),
                "margin" | "topMargin" => Some(top_edge),
                "bottomMargin" => Some(bottom_edge),
                "insideMargin" => Some(if odd { top_edge } else { bottom_edge }),
                "outsideMargin" => Some(if odd { bottom_edge } else { top_edge }),
                "paragraph" => Some(paragraph_top),
                "line" => Some(line.top),
                _ => None,
            },
            |relative| match relative {
                "page" => Some(self.section.page.height),
                "margin" | "topMargin" => Some(down),
                "bottomMargin" | "insideMargin" | "outsideMargin" => Some(0.0),
                "paragraph" => Some((self.bottom - paragraph_top).max(0.0)),
                "line" => Some(line_height(line.natural(), line, None)),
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
        if self.header_measure {
            return true;
        }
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

    /// The line's horizontal bounds at the current vertical position, and the position it must
    /// move to when a wrap leaves no room beside it for a stretch `required` points wide.
    fn bounds_at(
        &self,
        format: &ParagraphFormat,
        direction: Direction,
        required: f64,
    ) -> (f64, f64, Option<f64>) {
        let (left, right) = if direction == Direction::Rtl {
            (format.indent_right, format.indent_left)
        } else {
            (format.indent_left, format.indent_right)
        };
        let base_left = self.column_left + left;
        let base_right = self.column_left + self.column_width - right;
        let height = self.wrap_height;
        let top = self.y;
        let bottom = top + height;
        let mut line_left = base_left;
        let mut line_right = base_right;
        for rect in &self.wraps {
            if top >= rect.bottom || bottom <= rect.top {
                continue;
            }
            if rect.top_and_bottom {
                return (base_left, base_right, Some(rect.bottom));
            }
            if rect.right <= line_left || rect.left >= line_right {
                continue;
            }
            let left_room = (rect.left - line_left).max(0.0);
            let right_room = (line_right - rect.right).max(0.0);
            let fits = |room: f64| room > page::FIT && room + page::FIT >= required;
            let left_usable = fits(left_room);
            let right_usable = fits(right_room);
            let on_right = match rect.side {
                WrapSide::Left => {
                    if left_usable {
                        false
                    } else {
                        return (base_left, base_right, Some(rect.bottom));
                    }
                }
                WrapSide::Right => {
                    if right_usable {
                        true
                    } else {
                        return (base_left, base_right, Some(rect.bottom));
                    }
                }
                WrapSide::Largest | WrapSide::BothSides => {
                    if !left_usable && !right_usable {
                        return (base_left, base_right, Some(rect.bottom));
                    }
                    if left_usable && right_usable {
                        left_room < right_room
                    } else {
                        right_usable
                    }
                }
            };
            if on_right {
                line_left = line_left.max(rect.right);
            } else {
                line_right = line_right.min(rect.left);
            }
        }
        (line_left, line_right, None)
    }

    /// Step the flow past any wrap band it cannot stand beside, answering whether it moved.
    fn step_wrap(&mut self, format: &ParagraphFormat, direction: Direction) -> bool {
        self.step_wrap_for(format, direction, 0.0)
    }

    /// Step the flow past any wrap band that leaves no room for a stretch `required` points wide.
    fn step_wrap_for(
        &mut self,
        format: &ParagraphFormat,
        direction: Direction,
        required: f64,
    ) -> bool {
        let mut moved = false;
        while let (_, _, Some(bottom)) = self.bounds_at(format, direction, required) {
            if bottom <= self.y {
                break;
            }
            self.y = bottom;
            moved = true;
        }
        moved
    }

    /// The line's horizontal bounds, stepping past a wrap band first and keeping the line's top
    /// with the flow.
    fn refresh_bounds(&mut self, format: &ParagraphFormat, line: &mut Line<'_>) -> (f64, f64) {
        if self.step_wrap(format, line.direction) {
            line.top = self.y;
        }
        let (left, right, _) = self.bounds_at(format, line.direction, 0.0);
        (left, right)
    }

    /// The left and right edges of a line in this flow's current column, mirrored for a paragraph
    /// that runs right to left: its start indent comes off the right edge and its end indent off the
    /// left. A wrap band the line cannot stand beside is stepped past by [`Self::step_wrap`].
    fn bounds(&self, format: &ParagraphFormat, direction: Direction) -> (f64, f64) {
        let (left, right, _) = self.bounds_at(format, direction, 0.0);
        (left, right)
    }

    /// How many pages the section's blocks fill when its columns are laid out at their own widths,
    /// with `balance` fixing a candidate bottom on the last page.
    fn measure_section(
        &self,
        blocks: &[Block],
        section: &Section,
        balance: Option<Balance>,
        start_top: f64,
        start_column: usize,
    ) -> (usize, bool) {
        let mut scratch = Self::base(
            self.styles,
            self.package,
            section.clone(),
            Page::measurement(section.page.width, section.page.height),
            section.page.left,
            section.page.top,
            section.column(),
            section.body_bottom(),
            true,
            self.keep_space_before,
            self.faces,
            self.ideographs,
        );
        scratch.balance = balance;
        scratch.total = self.total;
        scratch.section_pages = self.section_pages;
        scratch.furniture = self.furniture;
        scratch.estimated_total = self.estimated_total;
        scratch
            .estimated_section_pages
            .clone_from(&self.estimated_section_pages);
        scratch.flow_section = self.flow_section;
        scratch.begin_page(
            self.flow_section,
            self.page_in_section,
            self.page_printed,
            self.page_label.clone(),
            self.keep_space_before,
        );
        scratch.select_column(start_column);
        scratch.column_top = start_top;
        scratch.y = start_top;
        scratch.at_top = (start_top - scratch.body_top).abs() <= page::FIT;
        scratch.bottom = scratch.column_bottom(scratch.number);
        scratch.blocks(blocks, section.column());
        scratch.close();
        (scratch.pages.len(), scratch.truncated)
    }

    /// Balance a multi-column section's last page: lay the section out at its own column widths and
    /// find the lowest bottom that still fits it in the same number of pages.
    fn set_balance(&mut self, blocks: &[Block], section: &Section) {
        self.balance = None;
        self.balance_slack = 0.0;
        self.bottom = section.body_bottom();
        if section.columns.len() <= 1 || !self.paginates || self.stopped {
            return;
        }
        let (pages, truncated) =
            self.measure_section(blocks, section, None, self.column_top, self.column_index);
        if truncated {
            return;
        }
        let page_top = self.body_top;
        let body_bottom = section.body_bottom();
        let candidate = |bottom: f64| Balance {
            last_page: pages,
            last_bottom: bottom,
            slack: 0.0,
        };
        let mut low = page_top;
        let mut high = body_bottom;
        while high - low > BALANCE_SLACK {
            let middle = f64::midpoint(low, high);
            let (measured, truncated) = self.measure_section(
                blocks,
                section,
                Some(candidate(middle)),
                self.column_top,
                self.column_index,
            );
            if !truncated && measured <= pages {
                high = middle;
            } else {
                low = middle;
            }
        }
        self.balance = Some(Balance {
            last_page: self.number.saturating_add(pages).saturating_sub(1),
            last_bottom: high,
            slack: BALANCE_SLACK,
        });
        self.bottom = self.column_bottom(self.number);
        self.balance_slack = self.balance_slack_for(self.number);
        self.shorten_separators();
    }

    /// Lay every block out, in order, within the section the flow currently holds.
    fn blocks(&mut self, blocks: &[Block], width: f64) {
        if !self.paginates {
            self.column_width = width;
        }
        let mut pending: Option<(f64, Planned)> = None;
        for (index, block) in blocks.iter().enumerate() {
            if self.stopped {
                return;
            }
            let width = if self.paginates {
                self.column_width
            } else {
                width
            };
            match block {
                Block::Paragraph(paragraph) => {
                    let planned = pending
                        .take()
                        .filter(|(planned_width, _)| {
                            (planned_width - self.column_width).abs() <= page::FIT
                        })
                        .map(|(_, planned)| planned);
                    let mut next_plan = None;
                    let keep_with = if self.paginates && paragraph.format.keep_next {
                        match blocks.get(index + 1) {
                            Some(Block::Paragraph(next)) => {
                                let planned = self.plan_paragraph(next, width);
                                let first = planned.heights.first().copied().unwrap_or(0.0)
                                    + next.format.space_before.unwrap_or(0.0);
                                next_plan = Some((width, planned));
                                first
                            }
                            Some(Block::Table(next)) => self.table_first_row_height(next, width),
                            _ => 0.0,
                        }
                    } else {
                        0.0
                    };
                    self.paragraph(paragraph, keep_with, planned);
                    pending = next_plan;
                }
                Block::Table(table) => {
                    pending = None;
                    self.table(table, width);
                }
            }
        }
    }

    /// Measure a paragraph's lines without drawing them, answering each line's height and the lines
    /// its explicit breaks start at.
    fn plan_paragraph(&self, paragraph: &Paragraph, width: f64) -> Planned {
        let mut flow = Self::base(
            self.styles,
            self.package,
            self.section.clone(),
            Page::measurement(self.section.page.width, self.section.page.height),
            self.column_left,
            self.column_top,
            width,
            self.bottom,
            false,
            self.keep_space_before,
            self.faces,
            self.ideographs,
        );
        flow.column_index = self.column_index;
        flow.at_top = self.at_top;
        flow.dry_run = true;
        flow.y = self.y;
        flow.page_label.clone_from(&self.page_label);
        flow.total = self.total;
        flow.section_pages = self.section_pages;
        flow.paragraph(paragraph, 0.0, None);
        Planned {
            heights: flow.planned,
            explicit: flow.plan_explicit,
        }
    }

    /// The lines of a planned paragraph that start a new page under its keep, widow and orphan
    /// rules. A kept group that cannot fit one page is laid out anyway rather than turned forever.
    /// Each stretch an explicit break separates starts at the page's top.
    #[expect(
        clippy::too_many_lines,
        reason = "one paragraph's lines through keep, widow and explicit-break rules"
    )]
    fn plan_breaks(
        &self,
        planned: &Planned,
        start_y: f64,
        format: &ParagraphFormat,
        keep_with: f64,
    ) -> BTreeSet<usize> {
        let mut breaks = BTreeSet::new();
        let heights = &planned.heights;
        if !self.paginates || heights.is_empty() {
            return breaks;
        }
        let page_top = self.body_top;
        let body_height = (self.bottom - page_top).max(0.0);
        let tail = if keep_with > 0.0 {
            keep_with + format.space_after.unwrap_or(0.0)
        } else {
            0.0
        };
        let mut segment_start = 0;
        let mut first = true;
        while segment_start < heights.len() {
            let segment_end = planned
                .explicit
                .range((segment_start + 1)..)
                .next()
                .copied()
                .unwrap_or(heights.len())
                .min(heights.len());
            let lines = &heights[segment_start..segment_end];
            let explicit_start = first && planned.explicit.contains(&0);
            let mut y = if first && !explicit_start {
                start_y
            } else {
                page_top
            };
            let mut at_page_top = if first && !explicit_start {
                self.at_top
            } else {
                true
            };
            let segment_tail = if segment_end == heights.len() {
                tail
            } else {
                0.0
            };
            if first && format.keep_lines && !at_page_top {
                let whole: f64 = lines.iter().sum();
                if whole <= body_height + page::FIT && start_y + whole > self.bottom + page::FIT {
                    breaks.insert(0);
                    y = page_top;
                    at_page_top = true;
                }
            }
            let mut index = 0;
            while index < lines.len() {
                let room = self.bottom - y;
                let mut fit = 0;
                let mut used = 0.0;
                while index + fit < lines.len()
                    && used + lines[index + fit]
                        <= room + page::FIT + self.balance_slack * lines[index + fit]
                {
                    used += lines[index + fit];
                    fit += 1;
                }
                let remaining = lines.len() - index;
                if fit == remaining {
                    if segment_tail > 0.0 && y + used + segment_tail > self.bottom + page::FIT {
                        let moved = if remaining >= 2 { 2 } else { 1 };
                        if remaining <= moved {
                            if !at_page_top {
                                breaks.insert(segment_start + index);
                                y = page_top;
                                at_page_top = true;
                                continue;
                            }
                            break;
                        }
                        if at_page_top {
                            break;
                        }
                        fit -= moved;
                    } else {
                        break;
                    }
                }
                if fit == 0 {
                    if !at_page_top {
                        breaks.insert(segment_start + index);
                        y = page_top;
                        at_page_top = true;
                        continue;
                    }
                    fit = 1;
                }
                if fit < remaining && format.widow_control && remaining >= 2 {
                    if fit == 1 && !at_page_top {
                        breaks.insert(segment_start + index);
                        y = page_top;
                        at_page_top = true;
                        continue;
                    }
                    if remaining - fit == 1 && fit >= 2 {
                        fit -= 1;
                    }
                    if fit == 1 && remaining > 1 && !at_page_top {
                        breaks.insert(segment_start + index);
                        y = page_top;
                        at_page_top = true;
                        continue;
                    }
                }
                if fit >= remaining {
                    break;
                }
                breaks.insert(segment_start + index + fit);
                index += fit;
                y = page_top;
                at_page_top = true;
            }
            first = false;
            segment_start = segment_end;
        }
        breaks
    }

    /// Lay one paragraph out, breaking its text into lines at the column's own width.
    #[expect(
        clippy::too_many_lines,
        reason = "one paragraph's pieces, each placed where the one before it ends"
    )]
    fn paragraph(&mut self, paragraph: &Paragraph, keep_with: f64, cached: Option<Planned>) {
        let format = &paragraph.format;
        if format.page_break_before && !(self.at_top && self.column_index == 0) {
            if self.dry_run {
                self.plan_explicit.insert(self.planned.len());
                self.y = self.column_top;
                self.at_top = true;
            } else {
                self.turn();
            }
        }
        let leading = if !self.at_top || self.keep_space_before {
            format.space_before.unwrap_or(0.0)
        } else {
            0.0
        };
        self.y += leading;
        self.keep_space_before = false;
        let direction = Self::direction(paragraph);
        self.wrap_height = paragraph.mark.size().max(1.0) * WRAP_LINE_HEIGHT;
        self.step_wrap(format, direction);
        let (mut left, mut right) = self.bounds(format, direction);
        let atoms = atoms_of(&paragraph.items);
        let measure = self.measure(&atoms, direction);
        let one_line = !atoms.iter().any(|atom| {
            matches!(
                atom,
                Atom::PageBreak
                    | Atom::ColumnBreak
                    | Atom::LineBreak
                    | Atom::Tab(_)
                    | Atom::MarkerTab
                    | Atom::MathPara(_, _, _, _)
            )
        }) && measure.advances.iter().sum::<f64>()
            <= (right - (left + format.first_line)).max(0.0) + page::FIT;
        let needs_plan = (!one_line || format.keep_next)
            && self.paginates
            && (format.widow_control || format.keep_lines || format.keep_next);
        if !self.dry_run && (needs_plan || cached.is_some()) {
            let planned =
                cached.unwrap_or_else(|| self.plan_paragraph(paragraph, self.column_width));
            self.breaks = self.plan_breaks(&planned, self.y, format, keep_with);
            self.plan_lines = planned.heights;
            self.line_index = 0;
        } else {
            self.plan_lines.clear();
            self.breaks.clear();
            self.line_index = 0;
        }
        let paragraph_top = self.y;
        self.closing_line = false;
        let mut x = left + format.first_line;
        let mut line = Line::new(self.y, left, &paragraph.mark, self.faces, direction);
        line.start = x;
        line.visual = Some(self.page.next_line_id());
        let mut pending: Option<(f64, usize)> = None;
        // Whether the paragraph's last atom has already drawn what it stands for, so its end draws
        // no line of its own: a display equation draws lines of its own, and a page break with
        // nothing after it puts nothing on the page it breaks to.
        let mut closed = false;
        let mut tabs = 0_usize;
        for (index, atom) in atoms.iter().enumerate() {
            if self.stopped {
                return;
            }
            match atom {
                Atom::Space(look) => {
                    let width = line.measure(&self.page, look, " ");
                    line.note_space(width);
                    pending = Some(match pending {
                        Some((total, count)) => (total + width, count + 1),
                        None => (width, 1),
                    });
                }
                Atom::Word(text, look) => {
                    closed = false;
                    let (space, spaces) = pending.take().unwrap_or((0.0, 0));
                    x = self.place_word(
                        &mut line,
                        x,
                        text,
                        look,
                        space,
                        spaces,
                        measure.advances[index],
                        format,
                        &paragraph.mark,
                    );
                    (left, right) = self.refresh_bounds(format, &mut line);
                }
                Atom::Marker(text, look, justification, fallbacks) => {
                    closed = false;
                    pending = None;
                    line.tabbed = true;
                    let width = line.measure(&self.page, look, text);
                    let hanging = left + format.first_line;
                    let marker_x = match justification {
                        MarkerJustification::Left => hanging,
                        MarkerJustification::Center => f64::midpoint(hanging, left) - width / 2.0,
                        MarkerJustification::Right => left - width,
                    };
                    line.marker_fallbacks.extend(fallbacks.iter().cloned());
                    if !text.is_empty() {
                        line.text_measured(marker_x, text, look, false, 0, None, width, false);
                        if let Some(segment) = line.segments.last_mut() {
                            segment.marker = true;
                        }
                    }
                    x = marker_x + width;
                }
                Atom::MarkerTab => {
                    closed = false;
                    pending = None;
                    line.tabbed = true;
                    x = if x < left {
                        left
                    } else {
                        (self.column_left + self.stop(&format.tabs, x).position).max(x)
                    };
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
                            if self.header_measure {
                                continue;
                            }
                            self.anchored_picture(drawing, anchor, x_pt, y_pt);
                            if line.empty() {
                                let (new_left, new_right) = self.refresh_bounds(format, &mut line);
                                if (new_left - left).abs() > page::FIT {
                                    x = new_left + (x - left);
                                    left = new_left;
                                }
                                right = new_right;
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
                    let (space, spaces) = pending.take().unwrap_or((0.0, 0));
                    let spaces = if !line.empty() && x + space + drawing.width > right + page::FIT {
                        self.flush(&mut line, format, &paragraph.mark, left, right);
                        (left, right) = self.refresh_bounds(format, &mut line);
                        x = left;
                        0
                    } else {
                        x += space;
                        spaces
                    };
                    line.picture(x, drawing, spaces);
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
                    let (space, spaces) = pending.take().unwrap_or((0.0, 0));
                    let spaces = if !line.empty() && x + space + math.width > right + page::FIT {
                        self.flush(&mut line, format, &paragraph.mark, left, right);
                        (left, right) = self.refresh_bounds(format, &mut line);
                        x = left;
                        0
                    } else {
                        x += space;
                        spaces
                    };
                    line.math(x, math, spaces);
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
                        (left, right) = self.refresh_bounds(format, &mut line);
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
                        line.math(x, math, 0);
                        self.flush(&mut line, &display, &paragraph.mark, left, right);
                        (left, right) = self.refresh_bounds(format, &mut line);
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
                    let (space, spaces) = pending.take().unwrap_or((0.0, 0));
                    let spaces = if !line.empty() && x + space + shape.width > right + page::FIT {
                        self.flush(&mut line, format, &paragraph.mark, left, right);
                        (left, right) = self.refresh_bounds(format, &mut line);
                        x = left;
                        0
                    } else {
                        x += space;
                        spaces
                    };
                    line.shape(x, shape, spaces);
                    x += shape.width;
                }
                Atom::Mark(id, look) => {
                    closed = false;
                    let (space, spaces) = pending.take().unwrap_or((0.0, 0));
                    let text = id.to_string();
                    let advance = space + line.measure(&self.page, look, &text);
                    if !line.empty() && x + advance > right + page::FIT {
                        self.flush(&mut line, format, &paragraph.mark, left, right);
                        (left, right) = self.refresh_bounds(format, &mut line);
                        x = left;
                        line.text(&self.page, x, &text, look, false, 0, None);
                    } else {
                        x += space;
                        line.text(&self.page, x, &text, look, space > 0.0, spaces, None);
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
                    let (space, spaces) = pending.take().unwrap_or((0.0, 0));
                    let text = id.to_string();
                    let advance = space + line.measure(&self.page, look, &text);
                    // A mark belongs to its word but is not part of it: the line the report states
                    // separates it by a space, as it separates any two runs that do not touch.
                    if !line.empty() && x + advance > right + page::FIT {
                        self.flush(&mut line, format, &paragraph.mark, left, right);
                        (left, right) = self.refresh_bounds(format, &mut line);
                        x = left;
                        line.text(&self.page, x, &text, look, true, 1, None);
                    } else {
                        x += space;
                        line.text(&self.page, x, &text, look, true, spaces, None);
                    }
                    x += advance - space;
                    if !self.footnotes.contains(id) {
                        self.footnotes.push(*id);
                    }
                }
                Atom::Field(field, look) => {
                    closed = false;
                    let (space, between) = pending.take().unwrap_or((0.0, 0));
                    let text = self.field_text(**field);
                    let advance = space + line.measure(&self.page, look, &text);
                    let mut spaced = space > 0.0;
                    let mut spaces_before = between;
                    if !line.empty() && x + advance > right + page::FIT {
                        self.flush(&mut line, format, &paragraph.mark, left, right);
                        (left, right) = self.refresh_bounds(format, &mut line);
                        x = left;
                        spaced = false;
                        spaces_before = 0;
                    } else {
                        x += space;
                    }
                    if text.is_empty()
                        && matches!(field, Field::PageCount | Field::SectionPageCount)
                    {
                        // A page count the body's own pass cannot know yet stands where the field
                        // is, and is filled in once the document's pages are settled. It joins the
                        // line it stands on, so it is placed with the line's own baseline and the
                        // runs after it can be moved when its own width arrives.
                        let count = if matches!(**field, Field::PageCount) {
                            Count::Pages
                        } else {
                            Count::SectionPages
                        };
                        line.counted(x, look, spaced, spaces_before, count);
                    } else {
                        line.text(&self.page, x, &text, look, spaced, spaces_before, None);
                    }
                    x += advance - space;
                }
                Atom::LineBreak => {
                    closed = false;
                    pending = None;
                    self.flush(&mut line, format, &paragraph.mark, left, right);
                    (left, right) = self.refresh_bounds(format, &mut line);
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
                    if self.dry_run {
                        self.plan_explicit.insert(self.planned.len());
                        self.y = self.column_top;
                        self.at_top = true;
                    } else {
                        self.turn();
                    }
                    (left, right) = self.refresh_bounds(format, &mut line);
                    x = left;
                    line.top = self.y;
                    line.start = left;
                }
                Atom::ColumnBreak => {
                    pending = None;
                    closed = false;
                    if !line.empty() {
                        self.flush(&mut line, format, &paragraph.mark, left, right);
                    }
                    if self.dry_run {
                        self.plan_explicit.insert(self.planned.len());
                        self.y = self.column_top;
                        self.at_top = true;
                    } else {
                        self.next_column();
                    }
                    (left, right) = self.refresh_bounds(format, &mut line);
                    x = left;
                    line.top = self.y;
                    line.start = left;
                }
            }
        }
        if !line.empty() || !closed {
            self.closing_line = true;
            self.flush(&mut line, format, &paragraph.mark, left, right);
        }
        if !self.at_top {
            let trailing = format.space_after.unwrap_or(0.0);
            self.y += trailing;
        }
    }

    /// The text a field draws: the page it stands on, the document's page count when it is known, or
    /// the result the document caches.
    fn field_text(&self, field: Field) -> String {
        match field {
            Field::Page => self.page_label.clone(),
            Field::PageCount if self.total > 0 => self.total.to_string(),
            Field::SectionPageCount if self.section_pages > 0 => self.section_pages.to_string(),
            Field::PageCount | Field::SectionPageCount => String::new(),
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
            Atom::Marker(text, look, _, _) => look.measure(page, self.faces, text, direction),
            Atom::Picture(drawing) => drawing.width,
            Atom::Shape(shape) => shape.width,
            Atom::Math(math, _) => math.width,
            Atom::Footnote(id, look) | Atom::Mark(id, look) => {
                look.measure(page, self.faces, &id.to_string(), direction)
            }
            Atom::Field(field, look) => {
                look.measure(page, self.faces, &self.field_text(**field), direction)
            }
            Atom::MathPara(_, _, _, _)
            | Atom::Tab(_)
            | Atom::MarkerTab
            | Atom::LineBreak
            | Atom::PageBreak
            | Atom::ColumnBreak
            | Atom::Unshown(_)
            | Atom::UndrawnEquation
            | Atom::Box(_) => 0.0,
        }
    }

    /// The direction a paragraph runs in: what its format states with `w:bidi` — including the
    /// explicit `w:val="0"`, which is a paragraph stated left-to-right and not one that states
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
        x: f64,
        text: &str,
        look: &Look,
        space: f64,
        spaces: usize,
        advance_hint: f64,
        format: &ParagraphFormat,
        mark: &Look,
    ) -> f64 {
        let required = advance_hint.max(0.0);
        let mut x = x;
        let (left, right) = if line.empty() {
            let (old_left, _) = self.bounds(format, line.direction);
            if self.step_wrap_for(format, line.direction, required) {
                line.top = self.y;
                let (left, _) = self.bounds(format, line.direction);
                x = left + (x - old_left).max(0.0);
            }
            let (left, right, _) = self.bounds_at(format, line.direction, required);
            (left, right)
        } else {
            self.bounds(format, line.direction)
        };
        let mut placement = WordPlacement {
            layout: self,
            line,
            format,
            mark,
            look,
            x,
            space,
            spaces,
            required,
            column: text::Column { left, right },
            hint: Some(advance_hint),
        };
        text::break_word(&mut placement, text)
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
        line.tabbed = true;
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
            line.text(&self.page, x, &dots, look, false, 0, None);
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

    /// Re-break a line's segments into the current column when the flow moves to a narrower column.
    /// Each group is answered with where its last segment ends.
    #[expect(
        clippy::too_many_arguments,
        reason = "one line's reflow: its segments, old and new columns, indent, tabs and direction"
    )]
    fn wrap_segments(
        &self,
        segments: &[Segment],
        old_left: f64,
        left: f64,
        right: f64,
        indent: f64,
        tabs: &[TabStop],
        direction: Direction,
    ) -> Vec<(Vec<Segment>, f64)> {
        let column = text::Column { left, right };
        let mut groups: Vec<(Vec<Segment>, f64)> = Vec::new();
        let mut current: Vec<Segment> = Vec::new();
        let mut end = left + indent;
        let mut x = left + indent;
        let mut previous: Option<(f64, f64)> = None;
        let mut after_marker: Option<f64> = None;
        for segment in segments {
            let width = segment
                .look
                .measure(&self.page, self.faces, &segment.text, direction);
            if segment.marker {
                let start = if current.is_empty() {
                    left + (segment.x - old_left)
                } else {
                    x
                };
                let mut copy = segment.clone();
                copy.x = start;
                copy.spaces = current
                    .last()
                    .map_or(0, |last| last.spaces + copy.spaces_before);
                copy.clip = column.clip(width, copy.clip);
                x = left;
                end = end.max(start + width);
                current.push(copy);
                previous = None;
                after_marker = Some(start + width);
                continue;
            }
            let gap = previous.map_or(0.0, |(start, width)| {
                if segment.x >= start + width {
                    (segment.x - (start + width)).max(0.0)
                } else if start >= segment.x + width {
                    (start - (segment.x + width)).max(0.0)
                } else {
                    0.0
                }
            });
            let start = if let Some(marker_end) = after_marker.take() {
                if marker_end < left {
                    left
                } else {
                    (self.column_left + self.stop(tabs, marker_end).position).max(marker_end)
                }
            } else if current.is_empty() {
                if groups.is_empty() {
                    left + indent
                } else {
                    left
                }
            } else {
                x + gap
            };
            let placed = column.place(start, width, current.is_empty());
            let mut copy = segment.clone();
            copy.x = placed.x;
            copy.clip = column.clip(width, segment.clip);
            if placed.new_line {
                groups.push((std::mem::take(&mut current), end));
                copy.spaced = false;
                copy.spaces_before = 0;
                copy.spaces = 0;
                x = placed.x + width;
                end = x;
            } else {
                if current.is_empty() && !groups.is_empty() {
                    copy.spaced = false;
                    copy.spaces_before = 0;
                }
                copy.spaces = current
                    .last()
                    .map_or(0, |last| last.spaces + copy.spaces_before);
                x = placed.x + width;
                end = end.max(x);
            }
            current.push(copy);
            previous = Some((segment.x, width));
        }
        if !current.is_empty() {
            groups.push((current, end));
        }
        groups
    }

    /// Tag the decoration rules just pushed after `before` with the band's span, so a page count on
    /// the line moves and widens them with the runs they decorate.
    fn tag_rules(
        &mut self,
        before: usize,
        band: &Band,
        line_id: page::LineId,
        rtl: bool,
        dash: Option<(f64, f64)>,
    ) {
        for item in &mut self.page.items[before..] {
            if let Item::Rule(rule) = item {
                rule.restate = Some(rule_restate(band, rule, line_id, rtl, dash));
            }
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
        if self.dry_run {
            let height = line_height(line.natural(), line, Some(format));
            self.planned.push(height);
            self.y += height;
            self.at_top = false;
            let (faces, direction) = (line.faces, line.direction);
            *line = Line::new(self.y, left, mark, faces, direction);
            line.visual = Some(self.page.next_line_id());
            return;
        }
        let right_to_left = line.direction == Direction::Rtl;
        let closing = self.closing_line;
        let last_line = closing
            || (!self.plan_lines.is_empty() && self.line_index + 1 >= self.plan_lines.len());
        self.closing_line = false;
        let justify = match format.alignment {
            Alignment::Distributed => true,
            Alignment::Justified => !last_line,
            _ => false,
        };
        let left_aligned = matches!(format.alignment, Alignment::Left);
        let tabbed = line.tabbed;
        let mut alignment = alignment_shift(format.alignment, line.direction, right, line.end);
        let mut left = left;
        let mut right = right;
        let mut slack = if justify { right - line.end } else { 0.0 };
        let total_spaces = line.seen_spaces;
        let segments = std::mem::take(&mut line.segments);
        let saved_segments = if self.paginates {
            segments.clone()
        } else {
            Vec::new()
        };
        let mut marker_fallbacks = std::mem::take(&mut line.marker_fallbacks);
        // The line's runs are shaped before its height and break are decided: the line is as tall
        // as the faces its runs are actually drawn in, and the break must know that height.
        let mut runs: Vec<RunPaint> = Vec::new();
        let mut clamped: Vec<String> = Vec::new();
        let counts: Vec<(Metrics, Option<String>)> = segments
            .iter()
            .filter(|segment| segment.count.is_some())
            .map(|segment| {
                let look = &segment.look;
                let size = look.size().min(self.page.geometry.height_pt);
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
        for segment in segments {
            let seen_spaces = segment.spaces;
            if let Some(field) = segment.count {
                let look = segment.look;
                let x = run_x(
                    left,
                    right,
                    right_to_left,
                    alignment,
                    segment.x,
                    seen_spaces,
                    slack,
                    total_spaces,
                    0.0,
                );
                let size = look.size().min(self.page.geometry.height_pt);
                if size < look.size() {
                    clamped.push(
                        vocabulary()
                            .marks
                            .format("render_size_clamped", &[("pt", &super::mark_value(size))]),
                    );
                }
                let mut item = Text {
                    text: String::new(),
                    geometry: page::TextGeometry {
                        x_pt: x,
                        baseline_pt: 0.0,
                        size_pt: size,
                        transform: None,
                    },
                    style: page::TextStyle {
                        bold: look.font.bold,
                        italic: look.font.italic,
                        colour: look.colour,
                        spaced: segment.spaced,
                        named: look.named.clone(),
                        direction: line.direction,
                        kerning: look.kerns(size),
                        ligatures: look.ligatures,
                        letter_spacing_pt: look.font.character_spacing,
                    },
                    shape: None,
                    reported: None,
                    clip_x: None,
                    word: Some(word::WordText {
                        line_id: None,
                        restate_id: None,
                        restate_spaces: seen_spaces,
                        restate_order: Some(segment.order),
                        flow: page::Flow::Body,
                        count: Some(field),
                        soft_break: false,
                        left_aligned,
                        tabbed,
                    }),
                };
                self.page.shape_text(self.faces, &mut item);
                runs.push(RunPaint {
                    item,
                    base_x: segment.x,
                    seen_spaces,
                    order: segment.order,
                    rise: look.rise(),
                    underline: look.underline,
                    underline_colour: look.underline_colour,
                    underline_fallback: look.underline_fallback.clone(),
                    strike: look.strike,
                    highlight: look.highlight,
                });
                continue;
            }
            let whole_width = if segment.look.maps_case() || right_to_left {
                line.measure(&self.page, &segment.look, &segment.text)
            } else {
                0.0
            };
            let rendered = segment.look.drawn(&segment.text);
            let mut offset = 0.0;
            let mut first = true;
            let mut views = rendered.views().peekable();
            while let Some(piece) = views.next() {
                let last_piece = views.peek().is_none();
                let look = if segment.look.maps_case() {
                    segment.look.plain(piece.scale)
                } else {
                    segment.look.clone()
                };
                let width = if segment.look.maps_case() {
                    line.measure(&self.page, &look, piece.text)
                } else {
                    whole_width
                };
                let base_x = segment.x + offset;
                let x = run_x(
                    left,
                    right,
                    right_to_left,
                    alignment,
                    base_x,
                    seen_spaces,
                    slack,
                    total_spaces,
                    width,
                );
                offset += width;
                // A run taller than the page it stands on is drawn at the page's height: the text
                // stays on the page, and the size the document states is named rather than drawn
                // off it.
                let size = look.size().min(self.page.geometry.height_pt);
                if size < look.size() {
                    clamped.push(
                        vocabulary()
                            .marks
                            .format("render_size_clamped", &[("pt", &super::mark_value(size))]),
                    );
                }
                let mut item = Text {
                    text: piece.text.to_owned(),
                    geometry: page::TextGeometry {
                        x_pt: x,
                        baseline_pt: 0.0,
                        size_pt: size,
                        transform: None,
                    },
                    style: page::TextStyle {
                        bold: look.font.bold,
                        italic: look.font.italic,
                        colour: look.colour,
                        spaced: segment.spaced && first,
                        named: look.named.clone(),
                        direction: line.direction,
                        kerning: look.kerns(size),
                        ligatures: look.ligatures,
                        letter_spacing_pt: look.font.character_spacing,
                    },
                    shape: None,
                    reported: segment
                        .look
                        .maps_case()
                        .then(|| piece.reported.unwrap_or(piece.text).to_owned()),
                    clip_x: segment.clip,
                    word: Some(word::WordText {
                        line_id: None,
                        restate_id: None,
                        restate_spaces: seen_spaces,
                        restate_order: Some(segment.order),
                        flow: page::Flow::Body,
                        count: None,
                        soft_break: segment.soft_break && last_piece,
                        left_aligned,
                        tabbed,
                    }),
                };
                self.page.shape_text(self.faces, &mut item);
                runs.push(RunPaint {
                    item,
                    base_x,
                    seen_spaces,
                    order: segment.order,
                    rise: look.rise(),
                    underline: look.underline,
                    underline_colour: look.underline_colour,
                    underline_fallback: look.underline_fallback.clone(),
                    strike: look.strike,
                    highlight: look.highlight,
                });
                first = false;
            }
        }
        // The line's height is the union of the faces drawn on it — the paragraph mark's face, the
        // page counts' faces and every face the runs were drawn in — and the break must know that
        // height. The face that raised it, when it is one the run that drew it does not name, is the
        // one the page says the line stands on.
        let mark_metrics = line.mark;
        let (ascent, descent, standing) =
            line_reach(self.faces, &runs, &counts, mark_metrics, line, format);
        let height = ascent + descent;
        let mut limit = self.bottom + self.balance_slack * height;
        let forced_break = self.breaks.contains(&self.line_index);
        if self.paginates && !self.at_top && (forced_break || self.y + height > limit + page::FIT) {
            loop {
                let old_left = left;
                let old_right = right;
                self.next_column();
                if self.stopped {
                    return;
                }
                self.step_wrap(format, line.direction);
                let (new_left, new_right) = self.bounds(format, line.direction);
                if new_right - new_left < old_right - old_left - page::FIT
                    && line.end - line.start > new_right - new_left + page::FIT
                    && !saved_segments.iter().any(|segment| segment.count.is_some())
                    && line.pictures.is_empty()
                    && line.maths.is_empty()
                    && line.shapes.is_empty()
                    && !saved_segments.is_empty()
                {
                    let indent = if self.line_index == 0 {
                        format.first_line
                    } else {
                        0.0
                    };
                    let groups = self.wrap_segments(
                        &saved_segments,
                        old_left,
                        new_left,
                        new_right,
                        indent,
                        &format.tabs,
                        line.direction,
                    );
                    let index_before = self.line_index;
                    let planned = !self.plan_lines.is_empty();
                    let plan_lines = std::mem::take(&mut self.plan_lines);
                    let breaks = std::mem::take(&mut self.breaks);
                    let mut fresh = None;
                    let count = groups.len();
                    for (index, (group, end)) in groups.into_iter().enumerate() {
                        let start = group
                            .iter()
                            .find(|segment| !segment.marker)
                            .map_or(new_left, |segment| segment.x);
                        let mut next =
                            Line::new(self.y, new_left, mark, line.faces, line.direction);
                        next.visual = if index == 0 {
                            line.visual
                        } else {
                            Some(self.page.next_line_id())
                        };
                        next.start = start;
                        next.seen_spaces = group.last().map_or(0, |segment| segment.spaces);
                        next.min_space = line.min_space;
                        next.segments = group;
                        next.end = end;
                        if index == 0 {
                            next.marker_fallbacks = std::mem::take(&mut marker_fallbacks);
                        }
                        self.closing_line = index + 1 == count && closing;
                        self.flush(&mut next, format, mark, new_left, new_right);
                        fresh = Some(next);
                        if self.stopped {
                            break;
                        }
                    }
                    if let Some(next) = fresh {
                        *line = next;
                    }
                    if planned {
                        let added = self.line_index.saturating_sub(index_before + 1);
                        let mut adjusted = Vec::with_capacity(plan_lines.len() + added);
                        adjusted
                            .extend_from_slice(&plan_lines[..index_before.min(plan_lines.len())]);
                        adjusted.resize(index_before + 1 + added, 0.0);
                        if index_before + 1 < plan_lines.len() {
                            adjusted.extend_from_slice(&plan_lines[index_before + 1..]);
                        }
                        self.plan_lines = adjusted;
                        let mut adjusted_breaks = BTreeSet::new();
                        for at in breaks {
                            if at > index_before {
                                adjusted_breaks.insert(at + added);
                            }
                        }
                        self.breaks = adjusted_breaks;
                    } else {
                        self.plan_lines.clear();
                        self.breaks.clear();
                    }
                    return;
                }
                let delta = new_left - old_left;
                if delta.abs() > page::FIT || (new_right - right).abs() > page::FIT {
                    let new_start = line.start + delta;
                    let new_end = line.end + delta;
                    let new_alignment =
                        alignment_shift(format.alignment, line.direction, new_right, new_end);
                    let new_slack = if justify { new_right - new_end } else { 0.0 };
                    slack = new_slack;
                    for run in &mut runs {
                        let base_x = run.base_x + delta;
                        run.item.geometry.x_pt = run_x(
                            new_left,
                            new_right,
                            right_to_left,
                            new_alignment,
                            base_x,
                            run.seen_spaces,
                            new_slack,
                            total_spaces,
                            run.item.width(),
                        );
                        run.base_x = base_x;
                        if run.item.clip_x.is_some() {
                            run.item.clip_x = Some((new_left, new_right));
                        }
                    }
                    for (x, _, _, _) in &mut line.maths {
                        *x += delta;
                    }
                    for (x, _, _, _) in &mut line.pictures {
                        *x += delta;
                    }
                    for (x, _, _, _) in &mut line.shapes {
                        *x += delta;
                    }
                    line.start = new_start;
                    line.end = new_end;
                    alignment = new_alignment;
                    left = new_left;
                    right = new_right;
                }
                line.top = self.y;
                limit = self.bottom + self.balance_slack * height;
                if forced_break
                    || self.y + height <= limit + page::FIT
                    || (self.at_top && self.column_index == 0)
                {
                    break;
                }
            }
        }
        let line_id = line.visual.unwrap_or_else(|| self.page.next_line_id());
        for run in &mut runs {
            let word = run.item.word_mut();
            word.line_id = Some(line_id);
            word.restate_id = Some(line_id);
        }
        let restate_align = match format.alignment {
            Alignment::Justified | Alignment::Distributed if justify => {
                word::RestateAlign::Justified
            }
            Alignment::Right => word::RestateAlign::Right,
            Alignment::Center => word::RestateAlign::Center,
            _ => word::RestateAlign::Left,
        };
        if !counts.is_empty() {
            // The room the line's spaces have to shrink into before any of them closes up: each
            // space shrinks by the same share of the line's slack, so the narrowest space bounds it.
            let space_room = if line.min_space.is_finite() {
                line.min_space * page::spaces_f64(total_spaces)
            } else {
                0.0
            };
            self.page.restate_line(
                line_id,
                word::RestateLayout::new(
                    restate_align,
                    line.direction,
                    left,
                    right,
                    slack,
                    total_spaces,
                )
                .with_space_room(space_room),
            );
        }
        let baseline = line.top + ascent;
        // A line whose height comes from a face the run does not name says so: the page is taller
        // than the document's own face would make it, and the face that set it is named rather than
        // left as an unexplained gap.
        if let Some(face) = standing.as_deref() {
            self.page.note(vocabulary().marks.format(
                "render_line_face",
                &[("face", &crate::support::sentence_value(face.to_owned()))],
            ));
        }
        for format in &marker_fallbacks {
            let format = crate::support::sentence_value(format.clone());
            self.page.note(
                vocabulary()
                    .marks
                    .format("render_numbering_fallback", &[("format", &format)]),
            );
        }
        let mut fallback_styles: Vec<String> = Vec::new();
        for run in &runs {
            if let Some(style) = &run.underline_fallback
                && !fallback_styles.contains(style)
            {
                fallback_styles.push(style.clone());
            }
        }
        for style in fallback_styles {
            let style = crate::support::sentence_value(style);
            self.page.note(
                vocabulary()
                    .marks
                    .format("render_underline_style", &[("style", &style)]),
            );
        }
        for note in clamped {
            self.page.note(note);
        }
        // A right-to-left paragraph reads from the column's right edge: every run's place is
        // mirrored across the column, and each run's own characters are ordered by the face that
        // shaped them.
        for run in &mut runs {
            run.item.geometry.baseline_pt = baseline - run.rise;
        }
        let mut order: Vec<usize> = (0..runs.len()).collect();
        order.sort_by(|one, other| {
            runs[*one]
                .item
                .geometry
                .x_pt
                .total_cmp(&runs[*other].item.geometry.x_pt)
        });
        let mut highlights: Vec<Band> = Vec::new();
        let mut underlines: Vec<UnderlineBand> = Vec::new();
        let mut strikes: Vec<StrikeBand> = Vec::new();
        for &index in &order {
            let run = &runs[index];
            let x = run.item.geometry.x_pt;
            let end = x + run.item.width();
            if let Some(colour) = run.highlight {
                push_band(
                    &mut highlights,
                    run.band(x, end, colour),
                    Band::joins,
                    |last, band| {
                        last.merge(&band);
                    },
                );
            }
            if run.underline != page::UnderlineStyle::None {
                let colour = run.underline_colour.unwrap_or(run.item.style.colour);
                let band = run.band(x, end, colour);
                let counts = if run
                    .item
                    .word
                    .as_ref()
                    .is_some_and(|word| word.count.is_some())
                {
                    vec![band]
                } else {
                    Vec::new()
                };
                push_band(
                    &mut underlines,
                    UnderlineBand {
                        band,
                        style: run.underline,
                        counts,
                    },
                    |last, item| style_joins(&last.style, &last.band, &item.style, &item.band),
                    |last, item| {
                        last.band.merge(&item.band);
                        last.counts.extend(item.counts);
                    },
                );
            }
            if run.strike != page::StrikeStyle::None {
                push_band(
                    &mut strikes,
                    StrikeBand {
                        band: run.band(x, end, run.item.style.colour),
                        style: run.strike,
                    },
                    |last, item| style_joins(&last.style, &last.band, &item.style, &item.band),
                    |last, item| last.band.merge(&item.band),
                );
            }
        }
        for band in highlights {
            let before = self.page.items.len();
            let zero = band.count && band.end - band.start <= page::FIT;
            page::highlight(
                &mut self.page,
                band.start,
                band.end - band.start,
                band.baseline,
                band.size,
                band.colour,
                band.clip,
                zero,
            );
            self.tag_rules(before, &band, line_id, right_to_left, None);
        }
        // The place each page count on the line stands, zero-width until it is restated: a dotted
        // or dashed decoration band with one strictly inside it is cut there. A line without such a
        // decoration needs none.
        let count_places: Vec<f64> = if runs
            .iter()
            .any(|run| page::dash_pattern(run.underline, run.item.geometry.size_pt).is_some())
        {
            runs.iter()
                .filter(|run| {
                    run.item
                        .word
                        .as_ref()
                        .is_some_and(|word| word.count.is_some())
                })
                .map(|run| run.item.geometry.x_pt)
                .collect()
        } else {
            Vec::new()
        };
        for run in runs {
            self.page.push_text(self.faces, run.item);
        }
        for mark in underlines {
            let band = mark.band;
            let zero = band.count && band.end - band.start <= page::FIT;
            let dash = page::dash_pattern(mark.style, band.size);
            // A dotted or dashed band with a page count strictly inside it is cut at the count:
            // each side tiles its own dashes, so no dash straddles the field and widens over the
            // count's placeholder. A count at the band's edge is placed per dash.
            let mut cuts: Vec<f64> = Vec::new();
            if dash.is_some() {
                cuts.extend(
                    count_places
                        .iter()
                        .copied()
                        .filter(|&at| at > band.start + page::FIT && at < band.end - page::FIT),
                );
                cuts.sort_by(f64::total_cmp);
            }
            cuts.push(band.end);
            let mut from = band.start;
            for to in cuts {
                let before = self.page.items.len();
                page::underline(
                    &mut self.page,
                    from,
                    to - from,
                    band.baseline,
                    band.size,
                    band.colour,
                    mark.style,
                    band.clip,
                    zero,
                );
                self.tag_rules(before, &band, line_id, right_to_left, dash);
                from = to;
            }
            // A dotted or dashed rule leaves the width a count grows into bare: the count's own
            // zero-width placeholder fills it with the same dashes. A band that is only the count
            // has already placed that placeholder.
            if let Some(dash) = dash
                && !zero
            {
                for count in mark.counts {
                    let before = self.page.items.len();
                    page::underline(
                        &mut self.page,
                        count.start,
                        0.0,
                        count.baseline,
                        count.size,
                        count.colour,
                        mark.style,
                        count.clip,
                        true,
                    );
                    self.tag_rules(before, &count, line_id, right_to_left, Some(dash));
                }
            }
        }
        for mark in strikes {
            let band = mark.band;
            let before = self.page.items.len();
            let zero = band.count && band.end - band.start <= page::FIT;
            page::strikethrough(
                &mut self.page,
                band.start,
                band.end - band.start,
                band.baseline,
                band.size,
                band.colour,
                mark.style,
                band.clip,
                zero,
            );
            self.tag_rules(before, &band, line_id, right_to_left, None);
        }
        for (x, math, order, spaces) in std::mem::take(&mut line.maths) {
            let x = run_x(
                left,
                right,
                right_to_left,
                alignment,
                x,
                spaces,
                slack,
                total_spaces,
                math.width,
            );
            let first = self.page.items.len();
            let at = math.place(&mut self.page, self.faces, x, baseline, 1.0);
            for item in &mut self.page.items[first..] {
                if let Item::Text(text) = item {
                    let word = text.word_mut();
                    if word.line_id.is_none() {
                        word.line_id = Some(line_id);
                        word.restate_id = Some(line_id);
                    }
                    word.restate_order = Some(order);
                }
            }
            self.page.inline_line(at, line_id, Some(order), spaces);
        }
        for (x, drawing, order, spaces) in std::mem::take(&mut line.pictures) {
            let x = run_x(
                left,
                right,
                right_to_left,
                alignment,
                x,
                spaces,
                slack,
                total_spaces,
                drawing.width,
            );
            let first = self.page.items.len();
            if let Some(item) = self.picture_item(drawing, x, line.top) {
                self.page.push(item);
            }
            if self.page.items.len() > first {
                let at = self.page.inline(first, baseline);
                self.page.inline_line(at, line_id, Some(order), spaces);
            }
        }
        for (x, shape, order, spaces) in std::mem::take(&mut line.shapes) {
            let x = run_x(
                left,
                right,
                right_to_left,
                alignment,
                x,
                spaces,
                slack,
                total_spaces,
                shape.width,
            );
            let items = self.shape_items(shape, x, line.top);
            let offset = self.page.items.len();
            for item in items.items {
                self.page.push(item);
            }
            if self.page.items.len() > offset {
                let at = self.page.inline(offset, baseline);
                self.page.inline_line(at, line_id, Some(order), spaces);
            }
            self.page.add_inlines(items.inlines, offset);
        }
        // A box drawn while the line was being built may already have moved the flow past itself.
        self.y = self.y.max(line.top + height);
        self.at_top = false;
        self.line_index += 1;
        let (faces, direction) = (line.faces, line.direction);
        *line = Line::new(self.y, left, mark, faces, direction);
        line.visual = Some(self.page.next_line_id());
    }

    /// The height of one table's first row, as it is laid out in `width`.
    fn table_first_row_height(&self, table: &Table, width: f64) -> f64 {
        if table.rows.is_empty() {
            return 0.0;
        }
        let mut measure = Page::measurement(self.section.page.width, self.section.page.height);
        measure.ensure_word();
        let layout = self.lay_table_rows(table, 0, 1, width, &measure);
        let height = layout.rows.first().map_or(0.0, |row| row.height);
        for cell in layout.boxes {
            if let Some(spent) = cell.face_choice {
                spent.restore();
            }
        }
        height
    }

    /// The left edge of a table of `table_width` in the flow's current column.
    fn table_left(&self, table: &Table, width: f64, table_width: f64) -> f64 {
        match table.alignment {
            Alignment::Center => self.column_left + (width - table_width) / 2.0,
            Alignment::Right => self.column_left + width - table_width,
            _ => self.column_left + table.indent,
        }
    }

    /// Lay the rows `first..last` of `table` at `width`, onto `onto`.
    fn lay_table_rows<'b>(
        &self,
        table: &'b Table,
        first: usize,
        last: usize,
        width: f64,
        onto: &Page,
    ) -> TableLayout<'b> {
        self.lay_table_rows_with(table, first, last, width, onto, None)
    }

    /// Lay the rows `first..last` of `table` at `width`, onto `onto`, continuing from the content
    /// a previous column already drew when `carry` names it.
    #[expect(
        clippy::too_many_lines,
        reason = "one table slice's cells, row heights, merged spans and clipping laid out together"
    )]
    fn lay_table_rows_with<'b>(
        &self,
        table: &'b Table,
        first: usize,
        last: usize,
        width: f64,
        onto: &Page,
        carry: Option<&Carry<'_>>,
    ) -> TableLayout<'b> {
        let last = last.min(table.rows.len());
        let first = first.min(last);
        let columns = table.columns(width);
        let row_count = last - first;
        let mut offsets = vec![0.0_f64; columns.len() + 1];
        for (index, column) in columns.iter().enumerate() {
            offsets[index + 1] = offsets[index] + column;
        }
        let mut boxes = Vec::new();
        for row in first..last {
            let local_row = row - first;
            for cell in &table.rows[row].cells {
                let column = cell.column.min(columns.len().saturating_sub(1));
                let span = cell
                    .span
                    .min(columns.len().saturating_sub(column).max(1))
                    .max(1);
                let row_span = cell.row_span.min(row_count - local_row).max(1);
                let x = offsets.get(column).copied().unwrap_or(0.0);
                let end_column = (column + span).min(columns.len());
                let box_width = offsets.get(end_column).copied().unwrap_or(x) - x;
                let margin_left = cell.margins.left.unwrap_or(0.0);
                let margin_right = cell.margins.right.unwrap_or(0.0);
                let margin_top = cell.margins.top.unwrap_or(0.0);
                let margin_bottom = cell.margins.bottom.unwrap_or(0.0);
                let room = (box_width - margin_left - margin_right).max(page::FIT);
                let mark = onto.face_choice_mark();
                let mut inside = Layout::boxed(
                    self.styles,
                    self.package,
                    &self.section,
                    x + margin_left,
                    0.0,
                    self.faces,
                    self.ideographs,
                    onto,
                );
                inside.blocks(&cell.blocks, room);
                let carried = carry.and_then(|carry| carry.cells.get(&(row, column)));
                let top_drawn = carried.is_some_and(|carried| carried.top_drawn);
                let consumed_text = carried.map_or(0, |carried| carried.text_chars);
                let consumed_items =
                    carried.map_or_else(HashMap::new, |carried| carried.items.clone());
                let items = std::mem::take(&mut inside.page.items);
                let mut apply = CarryApply::new(items, inside.y, inside.page, consumed_text);
                if let Some(carried) = carried {
                    apply.apply(carried, self.faces, x + margin_left);
                }
                let CarryApply {
                    items,
                    bands,
                    content_height,
                    flow,
                    consumed_text,
                } = apply;
                let face_choice = Some(onto.face_choice_spent(mark));
                boxes.push(LaidBox {
                    cell,
                    row: local_row,
                    column,
                    span,
                    row_span,
                    x,
                    width: box_width,
                    margin_top,
                    margin_bottom,
                    content_height,
                    items,
                    flow: Some(flow),
                    bands,
                    clip: None,
                    top_drawn,
                    consumed_text,
                    consumed_items,
                    face_choice,
                });
            }
        }
        let mut row_base = vec![0.0_f64; row_count];
        let mut top_half = vec![0.0_f64; row_count];
        let mut bottom_half = vec![0.0_f64; row_count];
        for cell in &boxes {
            if cell.row_span == 1 {
                let need = cell.content_height + cell.margin_top + cell.margin_bottom;
                row_base[cell.row] = row_base[cell.row].max(need);
            }
            top_half[cell.row] = top_half[cell.row].max(cell.cell.top_width() / 2.0);
            let end = (cell.row + cell.row_span - 1).min(row_count - 1);
            bottom_half[end] = bottom_half[end].max(cell.cell.bottom_width() / 2.0);
        }
        let mut heights = vec![0.0_f64; row_count];
        for row in 0..row_count {
            let content = row_base[row] + top_half[row] + bottom_half[row];
            heights[row] = table.rows[first + row].height.height(content);
        }
        let zero_before = carry.and_then(|carry| carry.zero_before);
        if let Some(before) = zero_before {
            for (row, height) in heights.iter_mut().enumerate() {
                if first + row < before {
                    *height = 0.0;
                }
            }
        }
        for cell in &boxes {
            if cell.row_span > 1 && row_count > 0 {
                let end = (cell.row + cell.row_span).min(row_count) - 1;
                let need = cell.content_height
                    + cell.margin_top
                    + cell.margin_bottom
                    + cell.cell.top_width() / 2.0
                    + cell.cell.bottom_width() / 2.0;
                let sum: f64 = heights[cell.row..=end].iter().sum();
                if need > sum + page::FIT
                    && let Some(grow) = (cell.row..=end).rev().find(|&row| {
                        zero_before.is_none_or(|before| first + row >= before)
                            && table.rows[first + row].height.clip().is_none()
                    })
                {
                    heights[grow] += need - sum;
                }
            }
        }
        let mut tops = vec![0.0_f64; row_count + 1];
        for row in 0..row_count {
            tops[row + 1] = tops[row] + heights[row];
        }
        let mut clipped: Vec<Vec<String>> = vec![Vec::new(); row_count];
        for cell in &mut boxes {
            let end = (cell.row + cell.row_span).min(row_count);
            if (cell.row..end).any(|row| table.rows[first + row].height.clip().is_some()) {
                let total: f64 = heights[cell.row..end].iter().sum();
                let available = (total
                    - cell.cell.top_width() / 2.0
                    - cell.cell.bottom_width() / 2.0
                    - cell.margin_top
                    - cell.margin_bottom)
                    .max(0.0);
                cell.clip = Some(available);
                let clips_undrawn_row = (cell.row..end).any(|row| {
                    table.rows[first + row].height.clip().is_some()
                        && zero_before.is_none_or(|before| first + row >= before)
                });
                if !clips_undrawn_row {
                    continue;
                }
                let mut hidden = Vec::new();
                for band in cell
                    .bands
                    .iter()
                    .filter(|band| band.line && band.bottom > available + page::FIT)
                {
                    for &index in &band.indices {
                        if let Some(Item::Text(text)) = cell.items.get(index)
                            && !text.text.is_empty()
                        {
                            hidden.push(text.text.clone());
                        }
                    }
                }
                clipped[cell.row].extend(hidden);
            }
        }
        let rows = (0..row_count)
            .map(|row| LaidRow {
                index: first + row,
                height: heights[row],
                top: tops[row],
                cant_split: table.rows[first + row].cant_split,
                clipped: std::mem::take(&mut clipped[row]),
            })
            .collect();
        TableLayout {
            table,
            width,
            columns,
            boxes,
            rows,
            total_height: tops[row_count],
        }
    }

    /// Note on the page the table-level marks its reading found.
    fn note_table(&mut self, table: &Table) {
        if table.depth_truncated {
            self.page.state(vocabulary().marks.format(
                "render_table_depth",
                &[("max", &vocabulary().render.table_depth_max.to_string())],
            ));
        }
        if let Some(missing) = &table.style_missing {
            self.page.note(missing.clone());
        }
        for form in &table.fill_forms {
            let form = crate::support::sentence_value(form.clone());
            self.page.state(
                vocabulary()
                    .marks
                    .format("render_table_fill_form", &[("form", &form)]),
            );
        }
        if table.merged_overlap {
            self.page.note(
                vocabulary()
                    .marks
                    .get("render_table_merged_overlap")
                    .to_string(),
            );
        }
    }

    /// Give back the face-choice bound every still-undrawn cell in `layout` spent.
    fn discard_layout(layout: &mut TableLayout<'_>) {
        for cell in &mut layout.boxes {
            if let Some(spent) = cell.face_choice.take() {
                spent.restore();
            }
        }
    }

    /// The highest cut in row `row` at or below `limit` that crosses no item band, and above `start`.
    fn row_cut(layout: &TableLayout<'_>, row: usize, start: f64, limit: f64) -> f64 {
        let row_bottom = layout.rows[row].top + layout.rows[row].height;
        let row_tops = table_row_tops(layout);
        let mut bands: Vec<(f64, f64)> = Vec::new();
        for cell in &layout.boxes {
            if cell.row > row || cell.row + cell.row_span <= row {
                continue;
            }
            let place = cell_placement(cell, &row_tops);
            for (band_index, band) in cell.bands.iter().enumerate() {
                let Some((top, bottom)) = placed_band(cell, &place, band_index, band) else {
                    continue;
                };
                if bottom <= start + page::FIT {
                    continue;
                }
                bands.push((top, bottom));
            }
        }
        Self::clear_cut(limit.min(row_bottom), start, &mut bands)
    }

    /// Reduce `cut` to the nearest band top that crosses no band, or `start` when one reaches it.
    fn clear_cut(mut cut: f64, start: f64, bands: &mut [(f64, f64)]) -> f64 {
        bands.sort_by(|one, two| two.0.total_cmp(&one.0));
        for &(top, bottom) in bands.iter() {
            if top < cut - page::FIT && bottom > cut + page::FIT {
                cut = top;
                if cut <= start + page::FIT {
                    return start;
                }
            }
        }
        cut.max(start)
    }

    /// Record the content a layout already drew from each cell up to table height `t`.
    fn collect_carry(layout: &TableLayout<'_>, t: f64, cells: &mut HashMap<CellKey, CellCarry>) {
        let row_tops = table_row_tops(layout);
        for cell in &layout.boxes {
            let key = (layout.rows[cell.row].index, cell.column);
            let place = cell_placement(cell, &row_tops);
            let mut drawn = vec![false; cell.items.len()];
            let mut text_chars = cell.consumed_text;
            for (index, band) in cell.bands.iter().enumerate() {
                let Some((_, bottom)) = placed_band(cell, &place, index, band) else {
                    continue;
                };
                if bottom > t + page::FIT {
                    continue;
                }
                for &item_index in &band.indices {
                    if let Some(slot) = drawn.get_mut(item_index) {
                        *slot = true;
                    }
                    if let Some(Item::Text(text)) = cell.items.get(item_index) {
                        text_chars += source_chars(text);
                    }
                }
            }
            let mut items = cell.consumed_items.clone();
            for (index, item) in cell.items.iter().enumerate() {
                if drawn[index]
                    && let Some(kind) = ItemKind::of(item)
                {
                    *items.entry(kind).or_default() += 1;
                }
            }
            // A zero-height row at the cut boundary already had its top line drawn as its bottom
            // border in the previous column.
            let top = row_tops[cell.row];
            let bottom = row_tops[cell.row + cell.row_span];
            let top_drawn = cell.top_drawn
                || (t > page::FIT && (top < t - page::FIT || bottom <= t + page::FIT));
            if text_chars == 0 && items.is_empty() && !top_drawn {
                continue;
            }
            let entry = cells.entry(key).or_default();
            entry.text_chars = text_chars;
            entry.items = items;
            entry.top_drawn |= top_drawn;
        }
    }

    /// Name on the page that a row stated not to split is taller than the page and splits anyway.
    fn note_row_split(&mut self) {
        self.page
            .note(vocabulary().marks.get("render_table_row_split").to_string());
    }

    /// Name on the page that a merged cell crosses a page or column boundary and is drawn in parts.
    fn note_merge_split(&mut self) {
        self.page.note(
            vocabulary()
                .marks
                .get("render_table_merge_split")
                .to_string(),
        );
    }

    /// Draw the part of `layout` from table height `t` to `t_end` at the flow's current position.
    #[expect(
        clippy::too_many_lines,
        reason = "one table segment's fills, text, faces, line ids and borders drawn together"
    )]
    fn draw_segment(&mut self, layout: &mut TableLayout<'_>, t: f64, t_end: f64) {
        let row_tops = table_row_tops(layout);
        let table_width: f64 = layout.columns.iter().sum();
        let mut column_offsets = Vec::with_capacity(layout.columns.len() + 1);
        column_offsets.push(0.0);
        for width in &layout.columns {
            let last: f64 = column_offsets.last().copied().unwrap_or(0.0);
            column_offsets.push(last + width);
        }
        let table_left = self.table_left(layout.table, layout.width, table_width);
        let page_y = self.y;
        let y_of = |at: f64| page_y + (at - t);
        for row in &layout.rows {
            if !row.clipped.is_empty() && row.top >= t - page::FIT && row.top < t_end - page::FIT {
                let lines = crate::support::sentence_value(row.clipped.join("; "));
                self.page.state(vocabulary().marks.format(
                    "render_table_clipped",
                    &[
                        ("count", &row.clipped.len().to_string()),
                        ("s", crate::support::plural(row.clipped.len())),
                        ("lines", &lines),
                    ],
                ));
            }
        }
        for cell in &layout.boxes {
            if cell.row_span > 1 {
                let top = row_tops[cell.row];
                let bottom = row_tops[cell.row + cell.row_span];
                if (top < t - page::FIT && bottom > t + page::FIT)
                    || (top < t_end - page::FIT && bottom > t_end + page::FIT)
                {
                    self.note_merge_split();
                }
            }
        }
        // Fills first, over the whole part of each box the segment covers.
        for cell in &layout.boxes {
            let Some(fill) = cell.cell.fill else {
                continue;
            };
            let box_top = row_tops[cell.row];
            let box_bottom = row_tops[cell.row + cell.row_span];
            let top = box_top.max(t);
            let bottom = box_bottom.min(t_end);
            if bottom <= top + page::FIT {
                continue;
            }
            self.page.push(Item::Rule(Rule {
                x_pt: table_left + cell.x,
                y_pt: y_of(top),
                width_pt: cell.width,
                height_pt: bottom - top,
                colour: fill,
                transform: None,
                restate: None,
            }));
        }
        // Text and shapes, sliced at the segment's boundaries by their bands.
        let mut row_items: Vec<Item> = Vec::new();
        let mut flows: Vec<(Page, usize)> = Vec::new();
        for cell in &mut layout.boxes {
            let place = cell_placement(cell, &row_tops);
            let box_top = place.top;
            let box_bottom = place.bottom;
            if box_bottom <= t + page::FIT || box_top >= t_end - page::FIT {
                continue;
            }
            let completes =
                box_bottom <= t_end + page::FIT || t_end >= layout.total_height - page::FIT;
            if completes && let Some(spent) = cell.face_choice.take() {
                spent.charge(&self.page);
            }
            let start = row_items.len();
            let mut first = true;
            for (band_index, band) in cell.bands.iter().enumerate() {
                let Some((band_top, band_bottom)) = placed_band(cell, &place, band_index, band)
                else {
                    continue;
                };
                if band_top < t - page::FIT || band_bottom > t_end + page::FIT {
                    continue;
                }
                for &index in &band.indices {
                    let Some(source) = cell.items.get(index) else {
                        continue;
                    };
                    let mut item = source.clone();
                    if first && let Item::Text(text) = &mut item {
                        text.style.spaced = true;
                        first = false;
                    }
                    page::translate(&mut item, table_left, page_y + (band_top - band.top - t));
                    row_items.push(item);
                }
            }
            if let Some(flow) = cell.flow.take() {
                flows.push((flow, start));
            }
        }
        let band = vocabulary().render.line_band_pt;
        let mut baselines: Vec<f64> = row_items
            .iter()
            .filter_map(|item| match item {
                Item::Text(text)
                    if text
                        .word
                        .as_ref()
                        .is_some_and(|word| word.line_id.is_some()) =>
                {
                    Some(text.geometry.baseline_pt)
                }
                _ => None,
            })
            .collect();
        baselines.sort_by(f64::total_cmp);
        let mut groups: Vec<f64> = Vec::new();
        for baseline in baselines {
            if groups
                .last()
                .is_none_or(|last| (baseline - last).abs() > band)
            {
                groups.push(baseline);
            }
        }
        let ids: Vec<page::LineId> = groups.iter().map(|_| self.page.next_line_id()).collect();
        for item in &mut row_items {
            if let Item::Text(text) = item
                && let Some(line_id) = text.word.as_ref().and_then(|word| word.line_id)
                && let Some(at) = groups
                    .iter()
                    .position(|baseline| (text.geometry.baseline_pt - baseline).abs() <= band)
            {
                let word = text.word_mut();
                if word.restate_id.is_none() {
                    word.restate_id = Some(line_id);
                }
                word.line_id = Some(ids[at]);
            }
        }
        let page_offset = self.page.items.len();
        for item in row_items {
            self.page.push(item);
        }
        for (flow, offset) in flows {
            self.page.absorb_at(self.faces, flow, page_offset + offset);
        }
        // Borders after the content, as the row's own border stands over its cells. Collinear
        // contiguous edges of one stroke merge into one line, as the format draws them.
        let mut segments = Vec::new();
        for cell in &layout.boxes {
            let box_top = row_tops[cell.row];
            let box_bottom = row_tops[cell.row + cell.row_span];
            let x0 = table_left + cell.x;
            let x1 = x0 + cell.width;
            for (segment, at) in (cell.row..cell.row + cell.row_span).enumerate() {
                let top = row_tops[at].max(t);
                let bottom = row_tops[at + 1].min(t_end);
                if bottom <= top + page::FIT {
                    continue;
                }
                if let Some(edge) = cell.cell.left.get(segment) {
                    segments.push(shared_table::Segment {
                        edge: edge.clone(),
                        from: (x0, y_of(top)),
                        to: (x0, y_of(bottom)),
                    });
                }
                if let Some(edge) = cell.cell.right.get(segment).and_then(Option::as_ref) {
                    segments.push(shared_table::Segment {
                        edge: edge.clone(),
                        from: (x1, y_of(top)),
                        to: (x1, y_of(bottom)),
                    });
                }
            }
            if !cell.top_drawn && box_top >= t - page::FIT && box_top < t_end - page::FIT {
                for (segment, column) in (cell.column..cell.column + cell.span).enumerate() {
                    let Some(edge) = cell.cell.top.get(segment) else {
                        continue;
                    };
                    let xa = table_left + column_offsets.get(column).copied().unwrap_or(cell.x);
                    let xb = table_left
                        + column_offsets
                            .get(column + 1)
                            .copied()
                            .unwrap_or(cell.x + cell.width);
                    segments.push(shared_table::Segment {
                        edge: edge.clone(),
                        from: (xa, y_of(box_top)),
                        to: (xb, y_of(box_top)),
                    });
                }
            }
            if box_bottom > t + page::FIT && box_bottom <= t_end + page::FIT {
                for (segment, column) in (cell.column..cell.column + cell.span).enumerate() {
                    let Some(edge) = cell.cell.bottom.get(segment).and_then(Option::as_ref) else {
                        continue;
                    };
                    let xa = table_left + column_offsets.get(column).copied().unwrap_or(cell.x);
                    let xb = table_left
                        + column_offsets
                            .get(column + 1)
                            .copied()
                            .unwrap_or(cell.x + cell.width);
                    segments.push(shared_table::Segment {
                        edge: edge.clone(),
                        from: (xa, y_of(box_bottom)),
                        to: (xb, y_of(box_bottom)),
                    });
                }
            }
        }
        for segment in shared_table::merge_segments(segments) {
            if segment.edge.is_none() {
                continue;
            }
            segment.edge.note_fallback(&mut self.page);
            segment.edge.draw(&mut self.page, segment.from, segment.to);
        }
        for cell in &layout.boxes {
            let box_top = row_tops[cell.row];
            let box_bottom = row_tops[cell.row + cell.row_span];
            if box_bottom <= t + page::FIT || box_top >= t_end - page::FIT {
                continue;
            }
            let x0 = table_left + cell.x;
            let x1 = x0 + cell.width;
            let y_top = y_of(box_top);
            let y_bottom = y_of(box_bottom);
            let height = y_bottom - y_top;
            if height.abs() <= page::FIT {
                continue;
            }
            let clip_top = y_of(t);
            let clip_bottom = y_of(t_end);
            let u0 = ((clip_top - y_top) / height).clamp(0.0, 1.0);
            let u1 = ((clip_bottom - y_top) / height).clamp(0.0, 1.0);
            if u1 <= u0 + page::FIT {
                continue;
            }
            for (edge, from_left) in [(&cell.cell.tl2br, true), (&cell.cell.tr2bl, false)] {
                let Some(edge) = edge else {
                    continue;
                };
                if edge.is_none() {
                    continue;
                }
                let (ax, bx) = if from_left { (x0, x1) } else { (x1, x0) };
                edge.note_fallback(&mut self.page);
                edge.draw(
                    &mut self.page,
                    (ax + (bx - ax) * u0, y_top + height * u0),
                    (ax + (bx - ax) * u1, y_top + height * u1),
                );
            }
        }
    }

    /// Place a laid table at the flow's current position, splitting rows and repeating headings as
    /// the pages require.
    #[expect(
        clippy::too_many_lines,
        reason = "one table's row splitting, page turns, heading repeats and reflow across columns"
    )]
    fn place_table<'b>(
        &mut self,
        table: &'b Table,
        mut layout: TableLayout<'b>,
        allow_split: bool,
    ) {
        let header_count = table.rows.iter().take_while(|row| row.header).count();
        let body_height = (self.section.body_bottom() - self.body_top).max(page::FIT);
        let mut t = 0.0_f64;
        let mut stalled = 0_usize;
        let mut drawn = false;
        let mut drawn_items: HashMap<CellKey, CellCarry> = HashMap::new();
        loop {
            if self.stopped || t >= layout.total_height - page::FIT {
                break;
            }
            let remaining = layout.total_height - t;
            let available = if self.paginates && self.open {
                self.bottom - self.y
            } else {
                f64::INFINITY
            };
            let t_end;
            if !self.paginates || remaining <= available + page::FIT {
                t_end = layout.total_height;
            } else {
                let limit = t + available;
                let mut crossing = None;
                for (index, row) in layout.rows.iter().enumerate() {
                    let bottom = row.top + row.height;
                    if bottom <= t + page::FIT {
                        continue;
                    }
                    if bottom > limit + page::FIT {
                        crossing = Some(index);
                        break;
                    }
                }
                let Some(index) = crossing else {
                    t_end = layout.total_height;
                    if t_end > t + page::FIT {
                        self.draw_segment(&mut layout, t, t_end);
                        self.y += t_end - t;
                        self.at_top = false;
                    }
                    break;
                };
                let row = &layout.rows[index];
                let row_top = row.top;
                let row_bottom = row_top + row.height;
                let mut end = t;
                if row_top < t - page::FIT {
                    let cut = Self::row_cut(&layout, index, t, limit);
                    if cut > t + page::FIT {
                        end = cut;
                    }
                    if row.cant_split && row.height > body_height && end < row_bottom {
                        self.note_row_split();
                    }
                } else if row.cant_split && row.height <= body_height {
                    end = if row_top > t + page::FIT { row_top } else { t };
                } else {
                    let start = t.max(row_top);
                    let cut = Self::row_cut(&layout, index, start, limit);
                    if cut > start + page::FIT {
                        end = cut;
                        if row.cant_split && row.height > body_height && end < row_bottom {
                            self.note_row_split();
                        }
                    } else if row_top > t + page::FIT {
                        end = row_top;
                    }
                }
                if !allow_split && end < row_bottom - page::FIT {
                    end = if row_top > t + page::FIT { row_top } else { t };
                }
                if end <= t + page::FIT
                    && (self.y <= self.body_top + page::FIT || self.at_top || stalled > 0)
                {
                    if row.cant_split && row.height > body_height && row_bottom > t + page::FIT {
                        self.note_row_split();
                    }
                    end = layout.total_height;
                }
                t_end = end;
                if t_end < layout.total_height - page::FIT {
                    let row_tops = table_row_tops(&layout);
                    let crosses = layout.boxes.iter().any(|cell| {
                        let top = row_tops[cell.row];
                        let bottom = row_tops[cell.row + cell.row_span];
                        cell.row_span > 1 && top < t_end - page::FIT && bottom > t_end + page::FIT
                    });
                    if crosses {
                        self.note_merge_split();
                    }
                }
            }
            if t_end > t + page::FIT {
                self.draw_segment(&mut layout, t, t_end);
                self.y += t_end - t;
                self.at_top = false;
                t = t_end;
                stalled = 0;
                drawn = true;
            } else {
                stalled += 1;
            }
            if t >= layout.total_height - page::FIT {
                break;
            }
            if !self.paginates {
                break;
            }
            let old_width = self.column_width;
            let pages_before = self.pages.len();
            self.next_column();
            if self.stopped {
                return;
            }
            let new_page = self.pages.len() > pages_before;
            let width_changed = (self.column_width - old_width).abs() > page::FIT;
            if width_changed {
                let next_row = layout
                    .rows
                    .iter()
                    .position(|row| row.top + row.height > t + page::FIT)
                    .unwrap_or(layout.rows.len());
                let actual = layout
                    .rows
                    .get(next_row)
                    .map_or(table.rows.len(), |row| row.index);
                if actual >= table.rows.len() {
                    Self::discard_layout(&mut layout);
                    break;
                }
                let carry_first = (0..actual)
                    .find(|&anchor| {
                        table.rows[anchor]
                            .cells
                            .iter()
                            .any(|cell| cell.row_span > 1 && anchor + cell.row_span > actual)
                    })
                    .unwrap_or(actual);
                Self::collect_carry(&layout, t, &mut drawn_items);
                let first = carry_first;
                let zero_before = (first < actual).then_some(actual);
                Self::discard_layout(&mut layout);
                let carry = Carry {
                    cells: &drawn_items,
                    zero_before,
                };
                layout = self.lay_table_rows_with(
                    table,
                    first,
                    table.rows.len(),
                    self.column_width,
                    &self.page,
                    Some(&carry),
                );
                t = 0.0;
            }
            let continuing_header = width_changed
                && layout
                    .rows
                    .iter()
                    .any(|row| row.index < header_count && row.top + row.height > t + page::FIT);
            if header_count > 0
                && new_page
                && drawn
                && !continuing_header
                && t < layout.total_height - page::FIT
            {
                let mut header_layout =
                    self.lay_table_rows(table, 0, header_count, self.column_width, &self.page);
                let height = header_layout.total_height;
                if height > 0.0 {
                    self.draw_segment(&mut header_layout, 0.0, height);
                    self.y += height;
                    self.at_top = false;
                    let header_end = layout
                        .rows
                        .iter()
                        .take_while(|row| row.index < header_count)
                        .map(|row| row.top + row.height)
                        .last()
                        .unwrap_or(0.0);
                    t = t.max(header_end);
                }
                Self::discard_layout(&mut header_layout);
            }
        }
    }

    /// Lay one table out: its rows' cells, then the borders each row draws. In a section of several
    /// columns a table that fits within one column is kept whole in one column rather than cut
    /// between its rows; a taller one flows row by row.
    fn table(&mut self, table: &Table, width: f64) {
        if table.rows.is_empty() {
            self.note_table(table);
            return;
        }
        self.note_table(table);
        if self.dry_run {
            let layout = self.lay_table_rows(table, 0, table.rows.len(), width, &self.page);
            let total = layout.total_height;
            for cell in layout.boxes {
                if let Some(spent) = cell.face_choice {
                    spent.restore();
                }
            }
            self.y += total;
            self.at_top = false;
            return;
        }
        let mut layout = self.lay_table_rows(table, 0, table.rows.len(), width, &self.page);
        let buffering = self.paginates && self.section.columns.len() > 1;
        let room = self.section.body_bottom() - self.body_top;
        if buffering && layout.total_height <= room + page::FIT {
            loop {
                let limit = self.bottom + self.balance_slack * layout.total_height;
                if self.y + layout.total_height <= limit + page::FIT || self.stopped {
                    break;
                }
                let old_width = self.column_width;
                self.next_column();
                if self.stopped {
                    return;
                }
                if (self.column_width - old_width).abs() > page::FIT {
                    Self::discard_layout(&mut layout);
                    layout = self.lay_table_rows(
                        table,
                        0,
                        table.rows.len(),
                        self.column_width,
                        &self.page,
                    );
                    if layout.total_height > room + page::FIT {
                        self.place_table(table, layout, true);
                        return;
                    }
                }
            }
            self.place_table(table, layout, false);
            return;
        }
        self.place_table(table, layout, true);
    }

    /// The number of pages each section has, by section index; a section with no page has none.
    fn section_page_counts(&self, sections: usize) -> Vec<usize> {
        let mut counts = vec![0_usize; sections.max(1)];
        for meta in &self.page_meta {
            if let Some(count) = counts.get_mut(meta.section) {
                *count += 1;
            }
        }
        counts
    }

    /// Fill in the page counts the body placed, now that the document's own page count is known.
    fn settle(&mut self) {
        let total = self.pages.len();
        let section_counts = self.section_page_counts(self.flow_section.saturating_add(1));
        for index in 0..self.pages.len() {
            let Some(meta) = self.page_meta.get(index) else {
                continue;
            };
            let section_pages = section_counts.get(meta.section).copied().unwrap_or(0);
            // A restated count is found again after each restatement: settling a dotted or dashed
            // decoration replaces its placeholder with several rules and moves the runs after it.
            let mut from = 0;
            while let Some(offset) = self.pages[index].items[from..].iter().position(|item| {
                matches!(item, Item::Text(text)
                        if text.word.as_ref().is_some_and(|word| word.count.is_some()))
            }) {
                let position = from + offset;
                let Some(Item::Text(text)) = self.pages[index].items.get(position) else {
                    break;
                };
                let characters = match text.word.as_ref().and_then(|word| word.count) {
                    Some(Count::SectionPages) => section_pages.to_string(),
                    Some(Count::Pages) => total.to_string(),
                    None => break,
                };
                // The run is shaped again in the faces it is drawn in: the field's cached result was
                // the width it was placed with, and the count is a different number of digits.
                self.pages[index].restate(self.faces, position, characters);
                // Restating a count clears it, so the scan resumes where it stood.
                from = position;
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
        section: &Section,
        blocks: &[Block],
        top: f64,
        number: usize,
        total: usize,
        page_label: &str,
        section_pages: usize,
        faces: &'a Faces,
        ideographs: bool,
        onto: &Page,
    ) -> Self {
        let left = section.page.left;
        let width = section.column();
        let mut flow = Self::boxed(styles, package, section, left, top, faces, ideographs, onto);
        flow.number = number;
        flow.total = total;
        flow.page_label = page_label.to_string();
        flow.section_pages = section_pages;
        flow.blocks(blocks, width);
        flow
    }

    /// The items a flow carries: its anchored items flushed, its text retagged `rank` and every item
    /// moved by `shift`.
    fn carried_items(flow: &mut Layout<'_>, shift: f64, rank: page::Flow) -> Vec<Item> {
        flow.flush_anchored();
        std::mem::take(&mut flow.page.items)
            .into_iter()
            .map(|mut item| {
                if let Item::Text(text) = &mut item {
                    text.word_mut().flow = rank;
                }
                page::translate(&mut item, 0.0, shift);
                item
            })
            .collect()
    }

    /// Move a box's own items onto `page`, shifted by `shift` and ordered in its flow `rank`, and
    /// fold its report into the page's.
    fn carry(page: &mut Page, faces: &Faces, mut flow: Layout<'_>, shift: f64, rank: page::Flow) {
        let items = Self::carried_items(&mut flow, shift, rank);
        let offset = page.items.len();
        for item in items {
            page.push(item);
        }
        page.absorb_at(faces, flow.page, offset);
    }

    /// Carry a flow's items onto `page` at `at`, moving the items after it and their inline ranges.
    fn carry_at(
        page: &mut Page,
        faces: &Faces,
        mut flow: Layout<'_>,
        shift: f64,
        rank: page::Flow,
        at: usize,
    ) {
        let mut items = Self::carried_items(&mut flow, shift, rank);
        let at = at.min(page.items.len());
        let room = vocabulary()
            .render
            .items_max_per_page
            .saturating_sub(page.items.len());
        if items.len() > room {
            page.report.dropped = page.report.dropped.saturating_add(items.len() - room);
            items.truncate(room);
        }
        let count = items.len();
        page.shift_inlines(at, count);
        page.items.splice(at..at, items);
        page.absorb_at(faces, flow.page, at);
    }

    /// Draw the header and the footer each page belongs to, and its footnotes below its body.
    #[expect(
        clippy::too_many_lines,
        reason = "one page's header, footer and footnotes, each laid in its box on the page"
    )]
    fn furnish(
        &mut self,
        sections: &[Section],
        furniture: &[Furniture],
        notes: &[(usize, Vec<Block>)],
    ) {
        let styles = self.styles;
        let package = self.package;
        let total = self.pages.len();
        let faces = self.faces;
        let ideographs = self.ideographs;
        let section_counts = self.section_page_counts(sections.len());
        let background_drawn = self
            .background
            .is_some_and(|background| background.fill.is_some());
        for (index, page) in self.pages.iter_mut().enumerate() {
            let number = index + 1;
            let meta = self.page_meta.get(index).cloned().unwrap_or(PageMeta {
                section: 0,
                page_in_section: 0,
                printed: number as u64,
                label: number.to_string(),
            });
            let section = sections
                .get(meta.section)
                .cloned()
                .unwrap_or_else(|| self.section.clone());
            let section_pages = section_counts.get(meta.section).copied().unwrap_or(0);
            let furniture = furniture.get(meta.section);
            let first = meta.page_in_section == 0;
            let (header, footer) = furniture.map_or((&[][..], &[][..]), |furniture| {
                furniture.of(first, meta.printed)
            });
            if !header.is_empty() {
                let flow = Self::lay_boxed(
                    styles,
                    package,
                    &section,
                    header,
                    section.page.header,
                    number,
                    total,
                    &meta.label,
                    section_pages,
                    faces,
                    ideographs,
                    page,
                );
                Self::carry_at(
                    page,
                    faces,
                    flow,
                    0.0,
                    page::Flow::Header,
                    usize::from(background_drawn),
                );
            }
            let carried = self.carried.get(index).cloned().unwrap_or_default();
            let mut items = Vec::new();
            let mut note_flows = Vec::new();
            let mut top = 0.0;
            for id in carried {
                let Some((_, blocks)) = notes.iter().find(|(note, _)| *note == id) else {
                    continue;
                };
                let mut flow = Self::lay_boxed(
                    styles,
                    package,
                    &section,
                    blocks,
                    top,
                    number,
                    total,
                    &meta.label,
                    section_pages,
                    faces,
                    ideographs,
                    page,
                );
                top = flow.y;
                flow.flush_anchored();
                let offset = items.len();
                items.extend(std::mem::take(&mut flow.page.items));
                note_flows.push((flow.page, offset));
            }
            let page_offset = page.items.len();
            if !items.is_empty() {
                let shift = (section.page.height - section.page.bottom) - top;
                let rule = shift - NOTE_GAP;
                for mut item in items {
                    if let Item::Text(text) = &mut item {
                        text.word_mut().flow = page::Flow::Notes;
                    }
                    page::translate(&mut item, 0.0, shift);
                    page.push(item);
                }
                page.push(Item::Rule(Rule {
                    x_pt: section.page.left,
                    y_pt: rule,
                    width_pt: section.column() * 0.25,
                    height_pt: NOTE_RULE,
                    colour: [0.0, 0.0, 0.0],
                    transform: None,
                    restate: None,
                }));
            }
            for (flow, offset) in note_flows {
                page.absorb_at(faces, flow, page_offset + offset);
            }
            if !footer.is_empty() {
                let flow = Self::lay_boxed(
                    styles,
                    package,
                    &section,
                    footer,
                    0.0,
                    number,
                    total,
                    &meta.label,
                    section_pages,
                    faces,
                    ideographs,
                    page,
                );
                let shift = (section.page.height - section.page.footer) - flow.y;
                Self::carry(page, faces, flow, shift, page::Flow::Footer);
            }
        }
    }
}

/// One word being placed in a paragraph's line, under the shared word-breaking driver.
struct WordPlacement<'a, 'b, 'c> {
    layout: &'a mut Layout<'b>,
    line: &'a mut Line<'c>,
    format: &'a ParagraphFormat,
    mark: &'a Look,
    look: &'a Look,
    x: f64,
    space: f64,
    spaces: usize,
    required: f64,
    column: text::Column,
    hint: Option<f64>,
}

impl text::WordBreak for WordPlacement<'_, '_, '_> {
    fn displayed(&self, rest: &str, has_soft: bool) -> String {
        if has_soft {
            rest.chars()
                .filter(|character| *character != '\u{AD}')
                .map(|character| {
                    if character == NO_BREAK_HYPHEN {
                        '-'
                    } else {
                        character
                    }
                })
                .collect()
        } else {
            drawn_text(rest).into_owned()
        }
    }

    fn measured(&mut self, rest: &str, displayed: &str, has_soft: bool) -> text::Measured {
        let base = self.x + self.space;
        let hinted = self.hint.take();
        if !has_soft
            && !rest.contains(NO_BREAK_HYPHEN)
            && let Some(width) = hinted
        {
            return text::Measured {
                base,
                whole: width,
                widths: None,
                leading: 0,
            };
        }
        let widths = self.prefix_widths(rest, displayed, has_soft);
        let whole = widths.last().copied().unwrap_or(0.0);
        text::Measured {
            base,
            whole,
            widths: Some(widths),
            leading: 0,
        }
    }

    fn prefix_widths(&mut self, _rest: &str, displayed: &str, _has_soft: bool) -> Vec<f64> {
        self.line
            .measure_prefixes(&self.layout.page, self.look, displayed)
    }

    fn column(&self) -> text::Column {
        self.column
    }

    fn ideographs(&self) -> bool {
        self.layout.ideographs
    }

    fn hyphen(&self, has_soft: bool) -> f64 {
        if has_soft {
            self.line.measure(&self.layout.page, self.look, "-")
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
        soft_break: bool,
    ) {
        self.line.text_measured(
            x,
            text,
            self.look,
            self.space > 0.0,
            self.spaces,
            clip,
            width,
            soft_break,
        );
    }

    fn line_empty(&self) -> bool {
        self.line.empty()
    }

    fn next_line(&mut self) {
        self.layout.flush(
            self.line,
            self.format,
            self.mark,
            self.column.left,
            self.column.right,
        );
        if self
            .layout
            .step_wrap_for(self.format, self.line.direction, self.required)
        {
            self.line.top = self.layout.y;
        }
        let (left, right) = self.layout.bounds(self.format, self.line.direction);
        self.column = text::Column { left, right };
        self.x = left;
        self.space = 0.0;
        self.spaces = 0;
    }

    fn unsegmented(&mut self, characters: &[char]) {
        if let Some(script) = crate::font::r#break::unsegmented(characters) {
            self.layout.page.state(
                vocabulary()
                    .marks
                    .format("render_script_unsegmented", &[("script", script)]),
            );
        }
    }

    fn cut(&self, prefix: &str) -> String {
        drawn_text(prefix).into_owned()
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
    runs: &[RunPaint],
    counts: &[(Metrics, Option<String>)],
    mark: Metrics,
) -> (f64, f64, f64, Option<String>) {
    let mut union = Union::new(mark);
    for run in runs {
        let item = &run.item;
        for segment in item.drawn().into_iter().flat_map(|drawn| &drawn.segments) {
            union.raise(
                segment.ascent_pt,
                segment.descent_pt,
                segment.line_gap_pt,
                || {
                    faces.unnamed(
                        &item.style.named,
                        item.style.bold,
                        item.style.italic,
                        segment.face,
                    )
                },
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
fn line_height(natural: f64, line: &Line<'_>, format: Option<&ParagraphFormat>) -> f64 {
    let rule = match format.and_then(|format| format.line_spacing) {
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
    runs: &[RunPaint],
    counts: &[(Metrics, Option<String>)],
    mark: Metrics,
    line: &Line<'_>,
    format: &ParagraphFormat,
) -> (f64, f64, Option<String>) {
    let (ascent, descent, gap, standing) = union_faces(faces, runs, counts, mark);
    let height = line_height(ascent + descent + gap, line, Some(format));
    let (mut ascent, mut descent) = super::math::reach(
        height,
        (ascent, descent),
        (line.math_ascent, line.math_descent),
    );
    if matches!(format.line_spacing, Some(LineSpacing::Exact(_)))
        && ascent + descent > height + page::FIT
    {
        ascent = ascent.min(height);
        descent = (height - ascent).max(0.0);
    }
    (ascent, descent, standing)
}

/// The vertical extent of a shape's drawn paths.
fn shape_bounds(shape: &page::Shape) -> (f64, f64) {
    let mut top = f64::INFINITY;
    let mut bottom = f64::NEG_INFINITY;
    for path in &shape.paths {
        for segment in &path.segments {
            let points: &[(f64, f64)] = match segment {
                page::PathSegment::Move(x, y) | page::PathSegment::Line(x, y) => &[(*x, *y)],
                page::PathSegment::Curve(x1, y1, x2, y2, x, y) => {
                    &[(*x1, *y1), (*x2, *y2), (*x, *y)]
                }
            };
            for &(_, y) in points {
                top = top.min(y);
                bottom = bottom.max(y);
            }
        }
    }
    if top.is_finite() {
        (top, bottom)
    } else {
        (0.0, 0.0)
    }
}

/// The vertical extent of one item.
fn item_bounds(item: &Item) -> (f64, f64) {
    match item {
        Item::Text(text) => {
            let (top, bottom) = match &text.shape {
                Some(shape) => (
                    text.geometry.baseline_pt - shape.ascent_pt,
                    text.geometry.baseline_pt + shape.descent_pt,
                ),
                None => (
                    text.geometry.baseline_pt - text.geometry.size_pt * 0.8,
                    text.geometry.baseline_pt + text.geometry.size_pt * 0.2,
                ),
            };
            (top, bottom)
        }
        Item::Rule(rule) => (rule.y_pt, rule.y_pt + rule.height_pt),
        Item::Path(path) => (path.y_pt, path.y_pt),
        Item::Shape(shape) => shape_bounds(shape),
    }
}

/// Group a cell's items into vertical bands: text lines, with any item standing at a line's height
/// attached to it, and other items as bands of their own.
fn bands_of(items: &[Item], tolerance: f64) -> Vec<ContentBand> {
    struct Group {
        top: f64,
        bottom: f64,
        line_id: Option<page::LineId>,
        baseline: f64,
        line: bool,
        indices: Vec<usize>,
        first: usize,
    }
    let mut groups: Vec<Group> = Vec::new();
    for (index, item) in items.iter().enumerate() {
        let Item::Text(text) = item else {
            continue;
        };
        let line_id = text.word.as_ref().and_then(|word| word.line_id);
        let baseline = text.geometry.baseline_pt;
        let (top, bottom) = match &text.shape {
            Some(shape) => (baseline - shape.ascent_pt, baseline + shape.descent_pt),
            None => (
                baseline - text.geometry.size_pt * 0.8,
                baseline + text.geometry.size_pt * 0.2,
            ),
        };
        let found = groups.iter().position(|group| {
            group.line
                && match (group.line_id, line_id) {
                    (Some(one), Some(two)) => one == two,
                    _ => (group.baseline - baseline).abs() <= tolerance,
                }
        });
        if let Some(at) = found {
            let group = &mut groups[at];
            group.top = group.top.min(top);
            group.bottom = group.bottom.max(bottom);
            group.indices.push(index);
        } else {
            groups.push(Group {
                top,
                bottom,
                line_id,
                baseline,
                line: true,
                indices: vec![index],
                first: index,
            });
        }
    }
    for (index, item) in items.iter().enumerate() {
        if matches!(item, Item::Text(_)) {
            continue;
        }
        let (top, bottom) = item_bounds(item);
        let mut best: Option<(usize, f64)> = None;
        for (at, group) in groups.iter().enumerate().filter(|(_, group)| group.line) {
            let overlap = bottom.min(group.bottom) - top.max(group.top);
            if overlap > 0.0 && best.is_none_or(|(_, most)| overlap > most) {
                best = Some((at, overlap));
            }
        }
        if best.is_none() {
            let centre = f64::midpoint(top, bottom);
            for (at, group) in groups.iter().enumerate().filter(|(_, group)| group.line) {
                if centre >= group.top - tolerance && centre <= group.bottom + tolerance {
                    best = Some((at, 0.0));
                    break;
                }
            }
        }
        if let Some((at, _)) = best {
            let group = &mut groups[at];
            group.top = group.top.min(top);
            group.bottom = group.bottom.max(bottom);
            group.indices.push(index);
        } else {
            groups.push(Group {
                top,
                bottom,
                line_id: None,
                baseline: top,
                line: false,
                indices: vec![index],
                first: index,
            });
        }
    }
    groups.sort_by(|one, two| one.top.total_cmp(&two.top).then(one.first.cmp(&two.first)));
    groups
        .into_iter()
        .map(|mut group| {
            group.indices.sort_unstable();
            ContentBand {
                top: group.top,
                bottom: group.bottom,
                line: group.line,
                indices: group.indices,
            }
        })
        .collect()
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
            .flat_map(|row| row.cells.iter().map(|cell| cell.column + cell.span))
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

/// The share of a line's height that may overhang a balanced column bottom.
const BALANCE_SLACK: f64 = 0.5;

/// The width of a column separator's filled rule, in points.
const SEPARATOR_WIDTH: f64 = 0.1;

#[cfg(test)]
mod tests {
    use super::*;
    use crate::font::set::Metrics;
    use crate::render::{lines_of, pictures_of};
    use std::fmt::Write as _;

    /// [`super::render`] with the default formula input: a Word document holds no formula.
    fn laid_out(parts: &[(String, Vec<u8>)], faces: &Faces) -> Result<Laid, Failure> {
        super::render(
            parts,
            "document.docx",
            faces,
            &crate::FormulaInput::default(),
        )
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
        ("w10", "urn:schemas-microsoft-com:office:word"),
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
    #[expect(
        clippy::cast_possible_truncation,
        reason = "a test line key rounds a baseline in half-points"
    )]
    fn line_key(baseline: f64) -> i64 {
        (baseline * 2.0).round() as i64
    }

    #[expect(
        clippy::cast_precision_loss,
        reason = "a test line key is a half-point baseline"
    )]
    fn key_baseline(key: i64) -> f64 {
        key as f64 / 2.0
    }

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
    fn a_table_row_carried_to_another_page_pays_that_page_s_face_choice_bound() {
        // A row laid on one page and drawn on the next keeps its layout; the bound it spent is
        // charged to the page that draws it, not to the page it left.
        let filler: String = (0..4).map(|at| one_line(&format!("filler{at}"))).collect();
        let text = "Alpha beta gamma delta epsilon zeta eta theta iota kappa lambda mu nu xi \
                    omicron pi rho sigma tau upsilon phi chi psi omega";
        let table = format!(
            concat!(
                r#"<w:tbl><w:tblGrid><w:gridCol w:w="4000"/></w:tblGrid>"#,
                r#"<w:tr><w:tc><w:p><w:r><w:t>{text}</w:t></w:r></w:p></w:tc></w:tr>"#,
                r#"</w:tbl>"#
            ),
            text = text
        );
        let blocks = format!("{filler}{table}");
        let laid = laid_out(
            &package(&[(
                "word/document.xml",
                body(&blocks, &section_of_lines(5)).as_bytes(),
            )]),
            Faces::carried(),
        )
        .expect("it renders");
        assert_eq!(laid.pages.len(), 2);
        assert!(
            lines_of(&laid.pages[0].items)
                .iter()
                .any(|line| line.text.contains("Alpha")),
            "the row starts on the first page"
        );
        assert!(
            lines_of(&laid.pages[1].items)
                .iter()
                .any(|line| line.text.contains("omega")),
            "the row continues on the second page"
        );
        assert!(
            laid.pages[1].face_choice_left() < vocabulary().render.items_max_per_page,
            "the page that draws the row pays its face-choice bound"
        );
    }

    #[test]
    fn a_buffered_table_too_tall_for_the_narrower_column_flows_row_by_row() {
        // The table fits the wide first column but not the narrow second one: moved to the narrow
        // column it no longer fits a column at all, so it flows row by row from there rather than
        // looking for another column.
        let faces = Faces::carried();
        let section = unequal_two_column_section(faces, 12);
        let filler = line_paragraph("", &["a"; 10]);
        let text = "alpha ".repeat(70);
        let table = format!(
            concat!(
                r#"<w:tbl><w:tblGrid><w:gridCol w:w="5000"/></w:tblGrid>"#,
                r#"<w:tr><w:tc><w:p><w:r><w:t>{text}</w:t></w:r></w:p></w:tc></w:tr>"#,
                r#"</w:tbl>"#
            ),
            text = text
        );
        let blocks = format!("{filler}{table}");
        let parts = package(&[("word/document.xml", body(&blocks, &section).as_bytes())]);
        let laid = laid_out(&parts, faces).expect("it renders");
        let page = &laid.pages[0];
        let lines = lines_of(&page.items);
        let row = lines
            .iter()
            .find(|line| line.text.contains("alpha"))
            .expect("the table's row stands on the page the table started on");
        assert!(
            row.x_pt > 300.0,
            "the row stands in the narrow second column: {}",
            row.x_pt
        );
    }

    #[test]
    fn a_row_gives_back_the_face_choice_bound_of_the_page_it_was_laid_on() {
        // A row laid again for another column gives back exactly what its discarded layout spent,
        // on the page it was laid on: a later layout on that page keeps its own spending, and the
        // page the flow moved to keeps its own.
        let faces = Faces::carried();
        let styles = Styles::default();
        let parts: Vec<(String, Vec<u8>)> = Vec::new();
        let package = Package::new(&parts);
        let mut layout = Layout::new(&styles, &package, Section::of(None), faces, false);
        layout.open();
        let mark = layout.page.face_choice_mark();
        layout.page.spend(5);
        let spent = layout.page.face_choice_spent(mark);
        layout.page.spend(7);
        layout.turn();
        layout.page.spend(2);
        spent.restore();
        assert_eq!(
            layout.pages[0].face_choice_left(),
            vocabulary().render.items_max_per_page - 7,
            "the page the row left gets back what its discarded layout spent, and no more"
        );
        assert_eq!(
            layout.page.face_choice_left(),
            vocabulary().render.items_max_per_page - 2,
            "the page the row moved to keeps its own spending"
        );
        let mark = layout.page.face_choice_mark();
        layout.page.spend(3);
        layout.page.face_choice_spent(mark).restore();
        assert_eq!(
            layout.page.face_choice_left(),
            vocabulary().render.items_max_per_page - 2,
            "a row laid again on the same page gives the bound back to it"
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
        assert!(
            laid.pages[0].report.notes.is_empty(),
            "{:?}",
            laid.pages[0].report.notes
        );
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
        let mut layout = Layout::new(&styles, &package, section.clone(), &faces, false);
        layout.open();
        for _ in 0..vocabulary().render.items_max_per_page {
            layout.page.push(Item::Rule(Rule {
                x_pt: 0.0,
                y_pt: 0.0,
                width_pt: 1.0,
                height_pt: 1.0,
                colour: [0.0, 0.0, 0.0],
                transform: None,
                restate: None,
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
        line.segments.push(Segment {
            x: left,
            text: "x".to_owned(),
            look: run,
            spaced: false,
            spaces_before: 0,
            spaces: 0,
            clip: None,
            marker: false,
            count: None,
            order: 1,
            soft_break: false,
        });
        layout.flush(&mut line, &ParagraphFormat::default(), &mark, left, right);
        assert_eq!(layout.pages.len(), 1, "the page that was full is closed");
        let Some(Item::Text(text)) = layout.page.items.first() else {
            panic!("the line is drawn on the fresh page");
        };
        // At ten points the run's face reaches twenty points above the baseline and the mark's face
        // eight: the line stands on the face the run is drawn in, from the top of the new page.
        assert_eq!(text.geometry.baseline_pt, section.page.top + 20.0);
        assert!(
            layout.page.report.notes.is_empty(),
            "the run is drawn in the face it names: {:?}",
            layout.page.report.notes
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
            page.report.unshown.count(UnshownKind::Equation),
            1,
            "the equation that draws nothing is counted, and the one that states nothing is not: {:?}",
            page.report.unshown.drawn()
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
        assert!(
            (page.geometry.width_pt - 595.3).abs() < 0.01,
            "{}",
            page.geometry.width_pt
        );
        assert!(
            (page.geometry.height_pt - 841.9).abs() < 0.01,
            "{}",
            page.geometry.height_pt
        );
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

    /// The horizontal span of a shape's paths, as left and right.
    fn shape_span(shape: &page::Shape) -> (f64, f64) {
        shape
            .paths
            .iter()
            .flat_map(|path| &path.segments)
            .map(|segment| match *segment {
                page::PathSegment::Move(x, _)
                | page::PathSegment::Line(x, _)
                | page::PathSegment::Curve(_, _, _, _, x, _) => x,
            })
            .fold((f64::INFINITY, f64::NEG_INFINITY), |(left, right), x| {
                (left.min(x), right.max(x))
            })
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
        assert_eq!(
            laid.pages[0].faces.families,
            vec!["DejaVu Sans".to_string()]
        );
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
        assert_eq!(
            laid.pages[0].faces.families,
            vec!["Fixture Han".to_string()]
        );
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
            first_run(&laid.pages[0]).width()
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
            laid.pages[0].report.notes,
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
        assert!(
            laid.pages[0].report.notes.is_empty(),
            "{:?}",
            laid.pages[0].report.notes
        );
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
                laid.pages[0].report.notes,
                [format!(
                    "a line stands on {height}'s height, which the run does not name"
                )],
                "the face that raised the line is named: {:?}",
                laid.pages[0].report.notes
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
            laid.pages[0].report.notes.is_empty(),
            "no face the run does not name sets the line's height: {:?}",
            laid.pages[0].report.notes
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
            laid.pages[0].report.notes,
            ["a line stands on Wide Face's height, which the run does not name"],
            "the face whose gap raised the line is named: {:?}",
            laid.pages[0].report.notes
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
            laid.pages[0].report.notes,
            ["a line stands on Fallback Face's height, which the run does not name"],
            "the unnamed face setting the ascent is still named: {:?}",
            laid.pages[0].report.notes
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
        let width = count.shape.as_ref().expect("the count is shaped").width_pt;
        assert!(
            after.geometry.x_pt >= count.geometry.x_pt + width - 1e-9,
            "the word after the count starts past it: {} against {}",
            after.geometry.x_pt,
            count.geometry.x_pt + width
        );
        assert!(
            (count.geometry.baseline_pt - after.geometry.baseline_pt).abs() < 1e-9,
            "the count stands on the line's own baseline: {} against {}",
            count.geometry.baseline_pt,
            after.geometry.baseline_pt
        );
    }

    #[test]
    fn a_right_aligned_page_count_line_keeps_its_right_edge() {
        let blocks = concat!(
            r#"<w:p><w:pPr><w:jc w:val="right"/></w:pPr>"#,
            r#"<w:r><w:t xml:space="preserve">Page </w:t></w:r>"#,
            r#"<w:r><w:fldChar w:fldCharType="begin"/></w:r>"#,
            r"<w:r><w:instrText>NUMPAGES</w:instrText></w:r>",
            r#"<w:r><w:fldChar w:fldCharType="separate"/></w:r>"#,
            r#"<w:r><w:fldChar w:fldCharType="end"/></w:r>"#,
            r#"<w:r><w:t xml:space="preserve"> of all</w:t></w:r></w:p>"#,
        );
        let laid = laid_out(&alone(blocks), Faces::carried()).expect("it renders");
        let page = &laid.pages[0];
        let right = column_right(page);
        let end = text_items(page)
            .into_iter()
            .map(|item| item.geometry.x_pt + item.width())
            .fold(f64::NEG_INFINITY, f64::max);
        assert!(
            (end - right).abs() < 0.5,
            "the right-aligned line ends at the column's edge: {end} against {right}"
        );
    }

    #[test]
    fn a_justified_page_count_line_keeps_its_right_edge() {
        for (alignment, tail) in [
            ("distribute", ""),
            ("both", "<w:r><w:br/><w:t>Next</w:t></w:r>"),
        ] {
            let blocks = format!(
                concat!(
                    r#"<w:p><w:pPr><w:jc w:val="{alignment}"/></w:pPr>"#,
                    r#"<w:r><w:t xml:space="preserve">Page </w:t></w:r>"#,
                    r#"<w:r><w:fldChar w:fldCharType="begin"/></w:r>"#,
                    r"<w:r><w:instrText>NUMPAGES</w:instrText></w:r>",
                    r#"<w:r><w:fldChar w:fldCharType="separate"/></w:r>"#,
                    r#"<w:r><w:fldChar w:fldCharType="end"/></w:r>"#,
                    r#"<w:r><w:t xml:space="preserve"> of all</w:t></w:r>{tail}</w:p>"#
                ),
                alignment = alignment,
                tail = tail
            );
            let laid = laid_out(&alone(&blocks), Faces::carried()).expect("it renders");
            let page = &laid.pages[0];
            let items = text_items(page);
            let top = items
                .iter()
                .map(|item| item.geometry.baseline_pt)
                .fold(f64::INFINITY, f64::min);
            let end = items
                .iter()
                .filter(|item| (item.geometry.baseline_pt - top).abs() < 0.5)
                .map(|item| item.geometry.x_pt + item.width())
                .fold(f64::NEG_INFINITY, f64::max);
            let right = column_right(page);
            assert!(
                (end - right).abs() < 0.5,
                "{alignment}: the line ends at the column's edge: {end} against {right}"
            );
        }
    }

    #[test]
    fn a_page_count_stands_between_its_runs_for_every_alignment() {
        for alignment in ["left", "right", "center", "both", "distribute"] {
            let tail = if alignment == "both" {
                r"<w:r><w:br/><w:t>Next</w:t></w:r>"
            } else {
                ""
            };
            let blocks = format!(
                concat!(
                    r#"<w:p><w:pPr><w:jc w:val="{alignment}"/></w:pPr>"#,
                    r#"<w:r><w:t xml:space="preserve">Page </w:t></w:r>"#,
                    r#"<w:r><w:fldChar w:fldCharType="begin"/></w:r>"#,
                    r"<w:r><w:instrText>NUMPAGES</w:instrText></w:r>",
                    r#"<w:r><w:fldChar w:fldCharType="separate"/></w:r>"#,
                    r#"<w:r><w:fldChar w:fldCharType="end"/></w:r>"#,
                    r#"<w:r><w:t xml:space="preserve"> of all</w:t></w:r>{tail}</w:p>"#
                ),
                alignment = alignment,
                tail = tail
            );
            let laid = laid_out(&alone(&blocks), Faces::carried()).expect("it renders");
            let page = &laid.pages[0];
            let left = 72.0;
            let right = column_right(page);
            let items = text_items(page);
            let first_line: Vec<&&Text> = items
                .iter()
                .filter(|item| item.geometry.baseline_pt < 120.0)
                .collect();
            let before = first_line
                .iter()
                .find(|item| item.text.contains("Page"))
                .expect("the word before the count");
            let count = first_line
                .iter()
                .find(|item| item.text == "1")
                .expect("the count");
            let after = first_line
                .iter()
                .find(|item| item.text.contains("of"))
                .expect("the words after the count");
            assert!(
                before.geometry.x_pt + before.width() <= count.geometry.x_pt + 0.01,
                "{alignment}: the count does not overlap the word before it: {before:?} {count:?}"
            );
            assert!(
                count.geometry.x_pt + count.width() <= after.geometry.x_pt + 0.01,
                "{alignment}: the words after the count start past it: {count:?} {after:?}"
            );
            let min_x = first_line
                .iter()
                .map(|item| item.geometry.x_pt)
                .fold(f64::INFINITY, f64::min);
            let max_x = first_line
                .iter()
                .map(|item| item.geometry.x_pt + item.width())
                .fold(f64::NEG_INFINITY, f64::max);
            match alignment {
                "left" => assert!((min_x - left).abs() < 0.5, "{alignment}: {min_x}"),
                "right" => assert!((max_x - right).abs() < 0.5, "{alignment}: {max_x}"),
                "center" => {
                    let middle = f64::midpoint(min_x, max_x);
                    assert!(
                        (middle - f64::midpoint(left, right)).abs() < 0.5,
                        "{alignment}: {middle}"
                    );
                }
                _ => {
                    assert!((min_x - left).abs() < 0.5, "{alignment}: {min_x}");
                    assert!((max_x - right).abs() < 0.5, "{alignment}: {max_x}");
                }
            }
        }
    }

    #[test]
    fn a_right_to_left_page_count_line_keeps_its_centre_or_end_edge() {
        for alignment in ["center", "right"] {
            let blocks = format!(
                concat!(
                    r#"<w:p><w:pPr><w:bidi/><w:jc w:val="{alignment}"/></w:pPr>"#,
                    r#"<w:r><w:t xml:space="preserve">Page </w:t></w:r>"#,
                    r#"<w:r><w:fldChar w:fldCharType="begin"/></w:r>"#,
                    r"<w:r><w:instrText>NUMPAGES</w:instrText></w:r>",
                    r#"<w:r><w:fldChar w:fldCharType="separate"/></w:r>"#,
                    r#"<w:r><w:fldChar w:fldCharType="end"/></w:r>"#,
                    r#"<w:r><w:t xml:space="preserve"> of all</w:t></w:r></w:p>"#
                ),
                alignment = alignment
            );
            let laid = laid_out(&alone(&blocks), Faces::carried()).expect("it renders");
            let page = &laid.pages[0];
            let items = text_items(page);
            let min_x = items
                .iter()
                .map(|item| item.geometry.x_pt)
                .fold(f64::INFINITY, f64::min);
            let max_x = items
                .iter()
                .map(|item| item.geometry.x_pt + item.width())
                .fold(f64::NEG_INFINITY, f64::max);
            let left = 72.0;
            let right = column_right(page);
            if alignment == "center" {
                let middle = f64::midpoint(min_x, max_x);
                assert!(
                    (middle - f64::midpoint(left, right)).abs() < 0.5,
                    "the RTL centred line keeps the column centre: {middle} against {}",
                    f64::midpoint(left, right)
                );
            } else {
                assert!(
                    (min_x - left).abs() < 0.5,
                    "the RTL right line keeps the column's end edge: {min_x} against {left}"
                );
            }
        }
    }

    #[test]
    fn a_right_to_left_paragraph_follows_its_alignment_and_indent() {
        let right = laid_out(
            &alone(concat!(
                r#"<w:p><w:pPr><w:bidi/><w:jc w:val="right"/></w:pPr>"#,
                r"<w:r><w:t>abc</w:t></w:r></w:p>"
            )),
            Faces::carried(),
        )
        .expect("it renders");
        let items = text_items(&right.pages[0]);
        let min_x = items
            .iter()
            .map(|item| item.geometry.x_pt)
            .fold(f64::INFINITY, f64::min);
        assert!(
            (min_x - 72.0).abs() < 0.5,
            "a right-to-left right-aligned line stands at the column's end: {min_x}"
        );

        let indented = laid_out(
            &alone(concat!(
                r#"<w:p><w:pPr><w:bidi/><w:ind w:firstLine="720"/></w:pPr>"#,
                r"<w:r><w:t>abc</w:t></w:r></w:p>"
            )),
            Faces::carried(),
        )
        .expect("it renders");
        let page = &indented.pages[0];
        let max_x = text_items(page)
            .iter()
            .map(|item| item.geometry.x_pt + item.width())
            .fold(f64::NEG_INFINITY, f64::max);
        let right_edge = column_right(page);
        assert!(
            (max_x - (right_edge - 36.0)).abs() < 0.5,
            "a right-to-left first-line indent moves in from the right edge: {max_x} against {}",
            right_edge - 36.0
        );

        let text = vec!["abc"; 200].join(" ");
        let hanging = laid_out(
            &alone(&format!(
                r#"<w:p><w:pPr><w:bidi/><w:ind w:left="720" w:hanging="360"/></w:pPr><w:r><w:t>{text}</w:t></w:r></w:p>"#
            )),
            Faces::carried(),
        )
        .expect("it renders");
        let page = &hanging.pages[0];
        let mut edges: std::collections::BTreeMap<i64, f64> = std::collections::BTreeMap::new();
        for item in text_items(page) {
            let entry = edges
                .entry(line_key(item.geometry.baseline_pt))
                .or_insert(f64::NEG_INFINITY);
            *entry = entry.max(item.geometry.x_pt + item.width());
        }
        let edges: Vec<f64> = edges.into_values().collect();
        assert!(edges.len() >= 2, "the hanging paragraph wraps: {edges:?}");
        let right_edge = column_right(page);
        assert!(
            (edges[0] - (right_edge - 18.0)).abs() < 0.5,
            "the hanging first line starts 18 points in from the right: {} against {}",
            edges[0],
            right_edge - 18.0
        );
        assert!(
            (edges[1] - (right_edge - 36.0)).abs() < 0.5,
            "the next line starts at the 36-point indent: {} against {}",
            edges[1],
            right_edge - 36.0
        );
    }

    #[test]
    fn a_numbering_level_stating_bidi_makes_its_paragraph_run_right_to_left() {
        let numbering = concat!(
            r#"<w:numbering><w:abstractNum w:abstractNumId="0">"#,
            r#"<w:lvl w:ilvl="0"><w:start w:val="1"/><w:numFmt w:val="bullet"/><w:lvlText w:val="•"/>"#,
            r#"<w:pPr><w:bidi/><w:ind w:left="720" w:hanging="360"/></w:pPr></w:lvl></w:abstractNum>"#,
            r#"<w:num w:numId="1"><w:abstractNumId w:val="0"/></w:num></w:numbering>"#,
        );
        let blocks = r#"<w:p><w:pPr><w:jc w:val="right"/><w:numPr><w:ilvl w:val="0"/><w:numId w:val="1"/></w:numPr></w:pPr><w:r><w:t>abc</w:t></w:r></w:p>"#;
        let laid = laid_out(&numbered(blocks, numbering), Faces::carried()).expect("it renders");
        let items = text_items(&laid.pages[0]);
        let min_x = items
            .iter()
            .map(|item| item.geometry.x_pt)
            .fold(f64::INFINITY, f64::min);
        assert!(
            (min_x - 72.0).abs() < 0.5,
            "a right-aligned level-stated right-to-left paragraph stands at the column's end: {min_x}"
        );
    }

    #[test]
    fn a_centred_paragraph_with_a_first_line_indent_centres_on_the_indented_extent() {
        for bidi in ["", "<w:bidi/>"] {
            let blocks = format!(
                r#"<w:p><w:pPr>{bidi}<w:jc w:val="center"/><w:ind w:firstLine="720"/></w:pPr><w:r><w:t>abc</w:t></w:r></w:p>"#
            );
            let laid = laid_out(&alone(&blocks), Faces::carried()).expect("it renders");
            let page = &laid.pages[0];
            let items = text_items(page);
            let min_x = items
                .iter()
                .map(|item| item.geometry.x_pt)
                .fold(f64::INFINITY, f64::min);
            let max_x = items
                .iter()
                .map(|item| item.geometry.x_pt + item.width())
                .fold(f64::NEG_INFINITY, f64::max);
            let right = column_right(page);
            let expected = if bidi.is_empty() {
                f64::midpoint(72.0 + 36.0, right)
            } else {
                f64::midpoint(72.0, right - 36.0)
            };
            assert!(
                (f64::midpoint(min_x, max_x) - expected).abs() < 0.5,
                "{bidi:?}: the line centres on its indented extent: {} against {expected}",
                f64::midpoint(min_x, max_x)
            );
        }
    }

    #[test]
    fn a_style_stating_bidi_makes_its_paragraph_run_right_to_left() {
        let styles = concat!(
            r#"<w:styles><w:style w:type="paragraph" w:styleId="Rtl">"#,
            r#"<w:pPr><w:bidi/><w:jc w:val="right"/></w:pPr></w:style></w:styles>"#,
        );
        let parts = package(&[
            (
                "word/document.xml",
                body(
                    r#"<w:p><w:pPr><w:pStyle w:val="Rtl"/></w:pPr><w:r><w:t>abc</w:t></w:r></w:p>"#,
                    SECTION,
                )
                .as_bytes(),
            ),
            ("word/styles.xml", styles.as_bytes()),
        ]);
        let laid = laid_out(&parts, Faces::carried()).expect("it renders");
        let items = text_items(&laid.pages[0]);
        let min_x = items
            .iter()
            .map(|item| item.geometry.x_pt)
            .fold(f64::INFINITY, f64::min);
        assert!(
            (min_x - 72.0).abs() < 0.5,
            "a right-aligned right-to-left style places its line at the column's end: {min_x}"
        );
    }

    #[test]
    fn an_inline_picture_in_a_right_to_left_paragraph_is_mirrored() {
        let picture = crate::test_support::build::png();
        let blocks = format!(
            r"<w:p><w:pPr><w:bidi/></w:pPr><w:r>{}</w:r></w:p>",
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
        let pictures = pictures_of(&laid.pages[0].items);
        assert_eq!(pictures.len(), 1);
        assert!(
            pictures[0].x_pt > 300.0,
            "the picture stands at the right-to-left line's start edge: {}",
            pictures[0].x_pt
        );
    }

    #[test]
    fn an_inline_shape_in_a_right_to_left_paragraph_is_mirrored() {
        let blocks = concat!(
            r#"<w:p><w:pPr><w:bidi/></w:pPr><w:r><w:pict>"#,
            r#"<v:shape style="width:120pt;height:40pt" path="m 0,0 l 120,0 l 120,40 x e"/>"#,
            r"</w:pict></w:r></w:p>",
        );
        let laid = laid_out(&alone(blocks), Faces::carried()).expect("it renders");
        let shapes = shapes_of(&laid.pages[0].items);
        assert_eq!(shapes.len(), 1);
        let (left, _) = shape_span(shapes[0]);
        assert!(
            left > 300.0,
            "the shape stands at the right-to-left line's start edge: {left}"
        );
    }

    #[test]
    fn a_clipped_solid_underline_keeps_the_band_s_own_restatement_share() {
        let band = Band {
            start: 10.0,
            end: 110.0,
            baseline: 100.0,
            size: 10.0,
            colour: [0.0, 0.0, 0.0],
            clip: Some((10.0, 60.0)),
            seen_spaces: 3,
            start_spaces: 1,
            end_spaces: 4,
            start_order: 2,
            end_order: 5,
            count: true,
        };
        let mut rule = page::Rule {
            x_pt: 10.0,
            y_pt: 101.0,
            width_pt: 50.0,
            height_pt: 0.5,
            colour: [0.0, 0.0, 0.0],
            transform: None,
            restate: None,
        };
        let id = page::LineId::new(7).expect("a line id is not zero");
        let solid = rule_restate(&band, &rule, id, false, None);
        assert_eq!((solid.start_spaces, solid.end_spaces), (1, 4));
        assert_eq!((solid.start_order, solid.end_order), (Some(2), Some(5)));
        assert_eq!(solid.clip, Some((10.0, 60.0)));
        assert!(solid.dash.is_none());

        let dashed = rule_restate(&band, &rule, id, false, Some((2.0, 2.0)));
        assert_eq!((dashed.start_order, dashed.end_order), (None, None));
        assert_eq!(dashed.start_spaces, dashed.end_spaces);
        assert!((1..4).contains(&dashed.start_spaces));
        assert!(dashed.dash.is_none());

        rule.width_pt = 0.0;
        let zero = rule_restate(&band, &rule, id, false, Some((2.0, 2.0)));
        assert_eq!(zero.dash, Some((2.0, 2.0)));
    }

    #[test]
    fn a_page_count_field_draws_its_own_decoration() {
        for decoration in [
            r#"<w:u w:val="single"/>"#,
            r#"<w:highlight w:val="yellow"/>"#,
            "<w:strike/>",
        ] {
            let blocks = format!(
                concat!(
                    r#"<w:p><w:r><w:t xml:space="preserve">Page </w:t></w:r>"#,
                    r#"<w:r><w:fldChar w:fldCharType="begin"/></w:r>"#,
                    r"<w:r><w:instrText>NUMPAGES</w:instrText></w:r>",
                    r#"<w:r><w:rPr>{decoration}</w:rPr><w:fldChar w:fldCharType="separate"/></w:r>"#,
                    r#"<w:r><w:fldChar w:fldCharType="end"/></w:r>"#,
                    r#"<w:r><w:t xml:space="preserve"> of all</w:t></w:r></w:p>"#
                ),
                decoration = decoration
            );
            let laid = laid_out(&alone(&blocks), Faces::carried()).expect("it renders");
            let page = &laid.pages[0];
            let count = text_items(page)
                .into_iter()
                .find(|text| text.text == "1")
                .expect("the count is drawn");
            let width = count.width();
            let rules = rule_items(page);
            assert!(
                rules.iter().any(|rule| {
                    rule.x_pt <= count.geometry.x_pt + 0.5
                        && rule.x_pt + rule.width_pt >= count.geometry.x_pt + width - 0.5
                        && rule.width_pt > 1.0
                }),
                "{decoration}: the count's own decoration is drawn: {rules:?}"
            );
        }
    }

    #[test]
    fn a_dotted_underline_over_a_page_count_keeps_its_dashes() {
        let blocks = concat!(
            r#"<w:p><w:pPr><w:jc w:val="distribute"/></w:pPr>"#,
            r#"<w:r><w:rPr><w:u w:val="dotted"/></w:rPr><w:t xml:space="preserve">Page </w:t></w:r>"#,
            r#"<w:r><w:fldChar w:fldCharType="begin"/></w:r>"#,
            r"<w:r><w:instrText>NUMPAGES</w:instrText></w:r>",
            r#"<w:r><w:rPr><w:u w:val="dotted"/></w:rPr><w:fldChar w:fldCharType="separate"/></w:r>"#,
            r#"<w:r><w:fldChar w:fldCharType="end"/></w:r>"#,
            r#"<w:r><w:rPr><w:u w:val="dotted"/></w:rPr><w:t xml:space="preserve"> of all</w:t></w:r></w:p>"#,
        );
        let laid = laid_out(&alone(blocks), Faces::carried()).expect("it renders");
        let rules = rule_items(&laid.pages[0]);
        assert!(rules.len() > 4, "the dotted line is drawn: {rules:?}");
        let widest = rules
            .iter()
            .map(|rule| rule.width_pt)
            .fold(0.0_f64, f64::max);
        assert!(
            widest < 20.0,
            "the dots stay dots instead of collapsing into a full line: {widest}"
        );
        let narrow = rules.iter().filter(|rule| rule.width_pt <= 1.0).count();
        assert!(
            narrow + 2 >= rules.len(),
            "almost every dot keeps its own width: {narrow} of {}",
            rules.len()
        );
    }

    #[test]
    fn a_page_count_field_keeps_its_decoration_when_its_band_merges_on_one_side() {
        for decoration in [
            r#"<w:u w:val="single"/>"#,
            r#"<w:highlight w:val="yellow"/>"#,
        ] {
            for before in [true, false] {
                let rpr = format!("<w:rPr>{decoration}</w:rPr>");
                let (lead, trail) = if before {
                    (rpr.as_str(), "")
                } else {
                    ("", rpr.as_str())
                };
                let blocks = format!(
                    concat!(
                        r#"<w:p><w:r>{lead}<w:t xml:space="preserve">Page </w:t></w:r>"#,
                        r#"<w:r><w:fldChar w:fldCharType="begin"/></w:r>"#,
                        r"<w:r><w:instrText>NUMPAGES</w:instrText></w:r>",
                        r#"<w:r>{rpr}<w:fldChar w:fldCharType="separate"/></w:r>"#,
                        r#"<w:r><w:fldChar w:fldCharType="end"/></w:r>"#,
                        r#"<w:r>{trail}<w:t xml:space="preserve"> of all</w:t></w:r></w:p>"#,
                    ),
                    lead = lead,
                    trail = trail,
                    rpr = rpr
                );
                let laid = laid_out(&alone(&blocks), Faces::carried()).expect("it renders");
                let page = &laid.pages[0];
                let count = text_items(page)
                    .into_iter()
                    .find(|text| text.text == "1")
                    .expect("the count is drawn");
                let width = count.width();
                assert!(
                    rule_items(page).iter().any(|rule| {
                        rule.x_pt <= count.geometry.x_pt + 0.5
                            && rule.x_pt + rule.width_pt >= count.geometry.x_pt + width - 0.5
                    }),
                    "{decoration} (before={before}): the merged decoration widens over the \
                     count: {:?}",
                    rule_items(page)
                );
            }
        }
    }

    #[test]
    fn a_shared_decoration_stays_continuous_across_a_page_count() {
        let blocks = |rpr: &str| {
            format!(
                concat!(
                    r#"<w:p><w:r>{rpr}<w:t xml:space="preserve">Page </w:t></w:r>"#,
                    r#"<w:r><w:fldChar w:fldCharType="begin"/></w:r>"#,
                    r"<w:r><w:instrText>NUMPAGES</w:instrText></w:r>",
                    r#"<w:r>{rpr}<w:fldChar w:fldCharType="separate"/></w:r>"#,
                    r#"<w:r><w:fldChar w:fldCharType="end"/></w:r>"#,
                    r#"<w:r>{rpr}<w:t xml:space="preserve"> of all</w:t></w:r></w:p>"#,
                ),
                rpr = rpr
            )
        };
        for (decoration, underline) in [
            (r#"<w:u w:val="single"/>"#, page::UnderlineStyle::Single),
            (
                r#"<w:highlight w:val="yellow"/>"#,
                page::UnderlineStyle::None,
            ),
            (r#"<w:u w:val="dotted"/>"#, page::UnderlineStyle::Dotted),
        ] {
            let rpr = format!("<w:rPr>{decoration}</w:rPr>");
            let laid = laid_out(&alone(&blocks(&rpr)), Faces::carried()).expect("it renders");
            let page = &laid.pages[0];
            let items = text_items(page);
            let left = items
                .iter()
                .map(|text| text.geometry.x_pt)
                .fold(f64::INFINITY, f64::min);
            let right = items
                .iter()
                .map(|text| text.geometry.x_pt + text.width())
                .fold(f64::NEG_INFINITY, f64::max);
            let gap = page::dash_pattern(underline, items[0].geometry.size_pt)
                .map_or(0.5, |(_, gap)| gap + 0.5);
            assert_covers(&rule_spans(page), left, right, gap, decoration);
        }
    }

    #[test]
    fn a_dotted_underline_merged_with_a_same_style_run_covers_the_count() {
        // A dotted or dashed underline merged with a same-style run before the count, after it,
        // or on both sides tiles its dashes across the count's grown width: no dash widens over
        // the placeholder, no two dashes paint over one another, and the dashes cover the run.
        for (style, kind) in [
            ("dotted", page::UnderlineStyle::Dotted),
            ("dashed", page::UnderlineStyle::Dashed),
        ] {
            for sides in ["lead", "trail", "both"] {
                let rpr = format!(r#"<w:rPr><w:u w:val="{style}"/></w:rPr>"#);
                let (lead, trail) = match sides {
                    "lead" => (rpr.as_str(), ""),
                    "trail" => ("", rpr.as_str()),
                    _ => (rpr.as_str(), rpr.as_str()),
                };
                let blocks = format!(
                    concat!(
                        r#"<w:p><w:r>{lead}<w:t xml:space="preserve">Page </w:t></w:r>"#,
                        r#"<w:r><w:fldChar w:fldCharType="begin"/></w:r>"#,
                        r"<w:r><w:instrText>NUMPAGES</w:instrText></w:r>",
                        r#"<w:r>{rpr}<w:fldChar w:fldCharType="separate"/></w:r>"#,
                        r#"<w:r><w:fldChar w:fldCharType="end"/></w:r>"#,
                        r#"<w:r>{trail}<w:t xml:space="preserve"> of all</w:t></w:r></w:p>"#,
                    ),
                    lead = lead,
                    trail = trail,
                    rpr = rpr
                );
                let laid = laid_out(&alone(&blocks), Faces::carried()).expect("it renders");
                let page = &laid.pages[0];
                let items = text_items(page);
                let count = items
                    .iter()
                    .find(|text| text.text == "1")
                    .expect("the count is drawn");
                let width = count.width();
                let (dash, gap) =
                    page::dash_pattern(kind, count.geometry.size_pt).expect("a dash pattern");
                let rules = rule_items(page);
                assert!(
                    rules.iter().any(|rule| {
                        let middle = rule.x_pt + rule.width_pt / 2.0;
                        middle >= count.geometry.x_pt - 0.5
                            && middle <= count.geometry.x_pt + width + 0.5
                    }),
                    "{style} ({sides}): a dash stands over the count: {rules:?}"
                );
                assert!(
                    rules.iter().all(|rule| rule.width_pt <= dash + 0.5),
                    "{style} ({sides}): no dash widens over the count: {rules:?}"
                );
                let spans = rule_spans(page);
                assert_disjoint(&spans, &format!("{style} ({sides})"));
                let left = if sides == "trail" {
                    count.geometry.x_pt
                } else {
                    items
                        .iter()
                        .map(|text| text.geometry.x_pt)
                        .fold(f64::INFINITY, f64::min)
                };
                let right = if sides == "lead" {
                    count.geometry.x_pt + width
                } else {
                    items
                        .iter()
                        .map(|text| text.geometry.x_pt + text.width())
                        .fold(f64::NEG_INFINITY, f64::max)
                };
                assert_covers(
                    &spans,
                    left,
                    right,
                    gap + 0.5,
                    &format!("{style} ({sides})"),
                );
            }
        }
    }

    #[test]
    fn a_dotted_underline_spanning_a_plain_count_breaks_at_it() {
        // A dotted underline on the runs either side of a count that is not itself underlined
        // merges into one band across it: the band is cut at the count, so the dash that would
        // straddle the field does not widen over it and the count stays bare.
        let blocks = concat!(
            r#"<w:p><w:r><w:rPr><w:u w:val="dotted"/></w:rPr><w:t>Page</w:t></w:r>"#,
            r#"<w:r><w:fldChar w:fldCharType="begin"/></w:r>"#,
            r"<w:r><w:instrText>NUMPAGES</w:instrText></w:r>",
            r#"<w:r><w:fldChar w:fldCharType="separate"/></w:r>"#,
            r#"<w:r><w:fldChar w:fldCharType="end"/></w:r>"#,
            r#"<w:r><w:rPr><w:u w:val="dotted"/></w:rPr><w:t xml:space="preserve"> of all</w:t></w:r></w:p>"#,
        );
        let laid = laid_out(&alone(blocks), Faces::carried()).expect("it renders");
        let page = &laid.pages[0];
        let items = text_items(page);
        let count = items
            .iter()
            .find(|text| text.text == "1")
            .expect("the count is drawn");
        let width = count.width();
        let (dash, gap) = page::dash_pattern(page::UnderlineStyle::Dotted, count.geometry.size_pt)
            .expect("a dash pattern");
        let rules = rule_items(page);
        assert!(
            rules.iter().all(|rule| rule.width_pt <= dash + 0.5),
            "no dash widens over the count: {rules:?}"
        );
        assert!(
            rules.iter().all(|rule| {
                let middle = rule.x_pt + rule.width_pt / 2.0;
                middle <= count.geometry.x_pt + 0.5 || middle >= count.geometry.x_pt + width - 0.5
            }),
            "the count is not underlined: {rules:?}"
        );
        let spans = rule_spans(page);
        assert_disjoint(&spans, "the dotted underline");
        let left = items
            .iter()
            .map(|text| text.geometry.x_pt)
            .fold(f64::INFINITY, f64::min);
        let right = items
            .iter()
            .map(|text| text.geometry.x_pt + text.width())
            .fold(f64::NEG_INFINITY, f64::max);
        let lead: Vec<(f64, f64)> = spans
            .iter()
            .copied()
            .filter(|&(start, _)| start < count.geometry.x_pt)
            .collect();
        assert_covers(
            &lead,
            left,
            count.geometry.x_pt,
            gap + 0.5,
            "the lead dashes",
        );
        let trail: Vec<(f64, f64)> = spans
            .iter()
            .copied()
            .filter(|&(start, _)| start > count.geometry.x_pt)
            .collect();
        assert_covers(
            &trail,
            count.geometry.x_pt + width,
            right,
            gap + 0.5,
            "the trail dashes",
        );
    }

    #[test]
    fn a_narrow_trail_dash_beside_a_count_does_not_widen_over_it() {
        // A dotted underline whose trail is narrower than one dash, with the count at the band's
        // start: the single dash stays with the trail and moves past the grown count instead of
        // widening over the count's placeholder.
        let blocks = concat!(
            r#"<w:p><w:r><w:fldChar w:fldCharType="begin"/></w:r>"#,
            r"<w:r><w:instrText>NUMPAGES</w:instrText></w:r>",
            r#"<w:r><w:rPr><w:sz w:val="2"/><w:u w:val="dotted"/></w:rPr><w:fldChar w:fldCharType="separate"/></w:r>"#,
            r#"<w:r><w:fldChar w:fldCharType="end"/></w:r>"#,
            r#"<w:r><w:rPr><w:sz w:val="2"/><w:u w:val="dotted"/></w:rPr><w:t>.</w:t></w:r></w:p>"#,
        );
        let laid = laid_out(&alone(blocks), Faces::carried()).expect("it renders");
        let page = &laid.pages[0];
        let items = text_items(page);
        let count = items
            .iter()
            .find(|text| text.text == "1")
            .expect("the count is drawn");
        let width = count.width();
        let (dash, _) = page::dash_pattern(page::UnderlineStyle::Dotted, count.geometry.size_pt)
            .expect("a dash pattern");
        let rules = rule_items(page);
        assert!(
            rules.iter().any(|rule| {
                let middle = rule.x_pt + rule.width_pt / 2.0;
                middle >= count.geometry.x_pt - 0.5 && middle <= count.geometry.x_pt + width + 0.5
            }),
            "the count's placeholder covers the count: {rules:?}"
        );
        assert!(
            rules.iter().all(|rule| rule.width_pt <= dash + 0.5),
            "no dash widens over the count: {rules:?}"
        );
        assert_disjoint(&rule_spans(page), "the dotted underline");
    }

    #[test]
    fn a_second_page_count_after_a_dotted_one_is_still_filled_in() {
        let blocks = concat!(
            r#"<w:p><w:r><w:t xml:space="preserve">Page </w:t></w:r>"#,
            r#"<w:r><w:fldChar w:fldCharType="begin"/></w:r>"#,
            r"<w:r><w:instrText>NUMPAGES</w:instrText></w:r>",
            r#"<w:r><w:rPr><w:u w:val="dotted"/></w:rPr><w:fldChar w:fldCharType="separate"/></w:r>"#,
            r#"<w:r><w:fldChar w:fldCharType="end"/></w:r></w:p>"#,
            r#"<w:p><w:r><w:t xml:space="preserve">Sheet </w:t></w:r>"#,
            r#"<w:r><w:fldChar w:fldCharType="begin"/></w:r>"#,
            r"<w:r><w:instrText>SECTIONPAGES</w:instrText></w:r>",
            r#"<w:r><w:fldChar w:fldCharType="separate"/></w:r>"#,
            r#"<w:r><w:fldChar w:fldCharType="end"/></w:r></w:p>"#,
        );
        let laid = laid_out(&alone(blocks), Faces::carried()).expect("it renders");
        let page = &laid.pages[0];
        let lines = lines_of(&page.items);
        assert!(
            lines.iter().any(|line| line.text == "Sheet 1"),
            "the second count is filled in after the dotted one expands: {lines:?}"
        );
    }

    #[test]
    fn a_dotted_or_dashed_underline_on_a_page_count_alone_is_laid_out_as_dashes() {
        for style in ["dotted", "dashed"] {
            let blocks = format!(
                concat!(
                    r#"<w:p><w:r><w:t xml:space="preserve">Page </w:t></w:r>"#,
                    r#"<w:r><w:fldChar w:fldCharType="begin"/></w:r>"#,
                    r"<w:r><w:instrText>NUMPAGES</w:instrText></w:r>",
                    r#"<w:r><w:rPr><w:u w:val="{style}"/></w:rPr><w:fldChar w:fldCharType="separate"/></w:r>"#,
                    r#"<w:r><w:fldChar w:fldCharType="end"/></w:r>"#,
                    r#"<w:r><w:t xml:space="preserve"> of all</w:t></w:r></w:p>"#,
                ),
                style = style
            );
            let laid = laid_out(&alone(&blocks), Faces::carried()).expect("it renders");
            let page = &laid.pages[0];
            let count = text_items(page)
                .into_iter()
                .find(|text| text.text == "1")
                .expect("the count is drawn");
            let width = count.width();
            let rules = rule_items(page);
            assert!(
                rules.len() > 1,
                "{style}: the field's underline is drawn as dashes: {rules:?}"
            );
            let left = rules
                .iter()
                .map(|rule| rule.x_pt)
                .fold(f64::INFINITY, f64::min);
            let right = rules
                .iter()
                .map(|rule| rule.x_pt + rule.width_pt)
                .fold(f64::NEG_INFINITY, f64::max);
            assert!(
                left <= count.geometry.x_pt + 0.5 && right >= count.geometry.x_pt + width - 0.5,
                "{style}: the dashes span the count: {left}..{right} against {}..{}",
                count.geometry.x_pt,
                count.geometry.x_pt + width
            );
            assert!(
                rules.iter().all(|rule| rule.width_pt < width),
                "{style}: no dash spans the whole count: {rules:?}"
            );
            let mut spans: Vec<(f64, f64)> = rules
                .iter()
                .map(|rule| (rule.x_pt, rule.x_pt + rule.width_pt))
                .collect();
            spans.sort_by(|one, other| one.0.total_cmp(&other.0));
            for pair in spans.windows(2) {
                assert!(
                    pair[1].0 >= pair[0].1 - 0.5,
                    "{style}: the dashes do not paint over one another: {:?} over {:?}",
                    pair[0],
                    pair[1]
                );
            }
        }
    }

    #[test]
    fn a_justified_line_whose_count_grows_past_its_slack_stays_inside_the_column() {
        // The line is filled to its last word, so the count's growth at twice the body's size
        // outgrows the little slack the line has left: the line keeps its right edge rather than
        // overflowing the column.
        let words = "a ".repeat(400);
        let blocks = format!(
            concat!(
                r#"<w:p><w:pPr><w:jc w:val="both"/></w:pPr>"#,
                r#"<w:r><w:t xml:space="preserve">Page </w:t></w:r>"#,
                r#"<w:r><w:fldChar w:fldCharType="begin"/></w:r>"#,
                r"<w:r><w:instrText>NUMPAGES</w:instrText></w:r>",
                r#"<w:r><w:rPr><w:sz w:val="40"/></w:rPr><w:fldChar w:fldCharType="separate"/></w:r>"#,
                r#"<w:r><w:fldChar w:fldCharType="end"/></w:r>"#,
                r#"<w:r><w:t xml:space="preserve"> {words}</w:t></w:r></w:p>"#,
            ),
            words = words
        );
        let faces = crate::test_support::font::uniform("Page 1a of");
        let laid = laid_out(&alone(&blocks), &faces).expect("it renders");
        let page = &laid.pages[0];
        let right = column_right(page);
        let items = text_items(page);
        let max_x = items
            .iter()
            .map(|item| item.geometry.x_pt + item.width())
            .fold(f64::NEG_INFINITY, f64::max);
        assert!(
            max_x <= right + 0.5,
            "the justified line stays inside its column: {max_x} against {right}"
        );
        let count = items
            .iter()
            .find(|item| !item.text.is_empty() && item.text.chars().all(|c| c.is_ascii_digit()))
            .expect("the count is drawn");
        assert!(
            count.geometry.x_pt + count.width() <= right + 0.5,
            "the grown count stands inside the column"
        );
    }

    #[test]
    fn a_justified_line_s_spaces_close_no_further_than_their_own_width() {
        // The line stands close to its column's edge, so the count's growth outgrows the slack the
        // line has left and its spaces close: each shrinks by its share of the growth and none past
        // its own width, the count's own gap included.
        let word = "b".repeat(21);
        let words = [word.as_str(); 4].join(" ");
        let blocks = format!(
            concat!(
                r#"<w:p><w:pPr><w:jc w:val="both"/></w:pPr>"#,
                r#"<w:r><w:t xml:space="preserve">Page </w:t></w:r>"#,
                r#"<w:r><w:fldChar w:fldCharType="begin"/></w:r>"#,
                r"<w:r><w:instrText>NUMPAGES</w:instrText></w:r>",
                r#"<w:r><w:rPr><w:sz w:val="340"/></w:rPr><w:fldChar w:fldCharType="separate"/></w:r>"#,
                r#"<w:r><w:fldChar w:fldCharType="end"/></w:r>"#,
                r#"<w:r><w:t xml:space="preserve"> of all {words} tail</w:t></w:r></w:p>"#,
            ),
            words = words
        );
        let faces = crate::test_support::font::uniform(&format!("Page of all {word} tail1"));
        let laid = laid_out(&alone(&blocks), &faces).expect("it renders");
        let page = &laid.pages[0];
        let right = column_right(page);
        let items = text_items(page);
        let count = *items
            .iter()
            .find(|item| !item.text.is_empty() && item.text.chars().all(|c| c.is_ascii_digit()))
            .expect("the count is drawn");
        let mut on_line: Vec<&Text> = items
            .iter()
            .copied()
            .filter(|item| (item.geometry.baseline_pt - count.geometry.baseline_pt).abs() < 0.5)
            .collect();
        on_line.sort_by(|one, other| one.geometry.x_pt.total_cmp(&other.geometry.x_pt));
        let mut closed = false;
        for pair in on_line.windows(2) {
            let (one, other) = (pair[0], pair[1]);
            let gap = other.geometry.x_pt - (one.geometry.x_pt + one.width());
            assert!(
                gap >= -0.5,
                "the line's spaces close no further than their own width: {:?} against {:?}",
                one.text,
                other.text
            );
            closed |= gap < 2.0;
        }
        assert!(closed, "the line's spaces close: {on_line:?}");
        let end = on_line
            .iter()
            .map(|item| item.geometry.x_pt + item.width())
            .fold(f64::NEG_INFINITY, f64::max);
        assert!(
            end <= right + 0.5,
            "the justified line stays inside its column: {end} against {right}"
        );
    }

    #[test]
    fn a_justified_line_s_inline_picture_does_not_let_its_spaces_close_past_zero() {
        // The one space the line's runs count lies after the picture: the room the spaces have to
        // shrink into is the space's own width, not the picture's advance, so the word after the
        // picture never closes onto it.
        let picture = crate::test_support::build::png();
        let word = format!("{} {}", "b".repeat(60), "c".repeat(60));
        let blocks = format!(
            concat!(
                r#"<w:p><w:pPr><w:jc w:val="both"/></w:pPr>"#,
                r#"<w:r><w:t>Page</w:t></w:r>"#,
                r#"<w:r><w:fldChar w:fldCharType="begin"/></w:r>"#,
                r"<w:r><w:instrText>NUMPAGES</w:instrText></w:r>",
                r#"<w:r><w:rPr><w:sz w:val="308"/></w:rPr><w:fldChar w:fldCharType="separate"/></w:r>"#,
                r#"<w:r><w:fldChar w:fldCharType="end"/></w:r>"#,
                r#"<w:r><w:t xml:space="preserve"> </w:t></w:r>"#,
                r"<w:r>{drawing}</w:r>",
                r#"<w:r><w:t xml:space="preserve"> {word} tail</w:t></w:r></w:p>"#,
            ),
            drawing = drawing("914400", "457200", "rIdMedia0"),
            word = word
        );
        let faces = crate::test_support::font::uniform("Page1 b c tail");
        let parts = package(&[
            ("word/document.xml", body(&blocks, SECTION).as_bytes()),
            (
                "word/_rels/document.xml.rels",
                relationships(&[("rIdMedia0", "media/picture.png")]).as_bytes(),
            ),
            ("word/media/picture.png", &picture),
        ]);
        let laid = laid_out(&parts, &faces).expect("it renders");
        let page = &laid.pages[0];
        let picture = pictures_of(&page.items)
            .into_iter()
            .next()
            .expect("the picture is drawn");
        let word = text_items(page)
            .into_iter()
            .find(|text| text.text.starts_with('b'))
            .expect("the word is drawn");
        let gap = word.geometry.x_pt - (picture.x_pt + picture.width_pt);
        assert!(
            gap >= -0.5,
            "the space after the picture does not close past zero: {gap}"
        );
    }

    #[test]
    fn an_inline_picture_on_a_justified_line_takes_its_share_of_the_slack() {
        // The picture stands between two words of a justified line: the spaces before and after it
        // stretch with the line's other spaces, the space the picture's own run carries included.
        let picture = crate::test_support::build::png();
        let blocks = concat!(
            r#"<w:p><w:pPr><w:jc w:val="both"/></w:pPr>"#,
            r#"<w:r><w:t xml:space="preserve">alpha beta </w:t></w:r>"#,
            r"<w:r>{drawing}</w:r>",
            r#"<w:r><w:t xml:space="preserve"> gamma</w:t></w:r>"#,
            r#"<w:r><w:br/><w:t>delta</w:t></w:r></w:p>"#,
        );
        let blocks = blocks.replace("{drawing}", &drawing("914400", "457200", "rIdMedia0"));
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
        let picture = pictures_of(&page.items)
            .into_iter()
            .next()
            .expect("the picture is drawn");
        let beta = text_items(page)
            .into_iter()
            .find(|text| text.text == "beta")
            .expect("the word before the picture is drawn");
        let gamma = text_items(page)
            .into_iter()
            .find(|text| text.text == "gamma")
            .expect("the word after the picture is drawn");
        let before = picture.x_pt - (beta.geometry.x_pt + beta.width());
        let after = gamma.geometry.x_pt - (picture.x_pt + picture.width_pt);
        assert!(
            (before - after).abs() < 0.5,
            "the spaces either side of the picture stretch alike: {before} against {after}"
        );
        assert!(
            before > 5.0,
            "the space before the picture stretches with the line: {before}"
        );
    }

    #[test]
    fn an_inline_shape_on_a_justified_line_takes_its_share_of_the_slack() {
        let blocks = concat!(
            r#"<w:p><w:pPr><w:jc w:val="both"/></w:pPr>"#,
            r#"<w:r><w:t xml:space="preserve">alpha beta </w:t></w:r>"#,
            r"<w:r><w:pict>",
            r#"<v:shape style="width:120pt;height:40pt" path="m 0,0 l 120,0 l 120,40 x e"/>"#,
            r"</w:pict></w:r>",
            r#"<w:r><w:t xml:space="preserve"> gamma</w:t></w:r>"#,
            r#"<w:r><w:br/><w:t>delta</w:t></w:r></w:p>"#,
        );
        let laid = laid_out(&alone(blocks), Faces::carried()).expect("it renders");
        let page = &laid.pages[0];
        let shape = shapes_of(&page.items).into_iter().next().expect("drawn");
        let (left, right) = shape_span(shape);
        let beta = text_items(page)
            .into_iter()
            .find(|text| text.text == "beta")
            .expect("the word before the shape is drawn");
        let gamma = text_items(page)
            .into_iter()
            .find(|text| text.text == "gamma")
            .expect("the word after the shape is drawn");
        let before = left - (beta.geometry.x_pt + beta.width());
        let after = gamma.geometry.x_pt - right;
        assert!(
            (before - after).abs() < 0.5,
            "the spaces either side of the shape stretch alike: {before} against {after}"
        );
        assert!(
            before > 5.0,
            "the space before the shape stretches with the line: {before}"
        );
    }

    #[test]
    fn a_picture_and_a_shape_after_a_grown_page_count_move_with_it() {
        let picture = crate::test_support::build::png();
        let picture_blocks = concat!(
            r#"<w:p><w:r><w:t xml:space="preserve">Page </w:t></w:r>"#,
            r#"<w:r><w:fldChar w:fldCharType="begin"/></w:r>"#,
            r"<w:r><w:instrText>NUMPAGES</w:instrText></w:r>",
            r#"<w:r><w:fldChar w:fldCharType="separate"/></w:r>"#,
            r#"<w:r><w:fldChar w:fldCharType="end"/></w:r>"#,
            r#"<w:r><w:t xml:space="preserve"> </w:t></w:r>"#,
            r"<w:r>{drawing}</w:r></w:p>",
        )
        .replace("{drawing}", &drawing("914400", "457200", "rIdMedia0"));
        let parts = package(&[
            (
                "word/document.xml",
                body(&picture_blocks, SECTION).as_bytes(),
            ),
            (
                "word/_rels/document.xml.rels",
                relationships(&[("rIdMedia0", "media/picture.png")]).as_bytes(),
            ),
            ("word/media/picture.png", &picture),
        ]);
        let laid = laid_out(&parts, Faces::carried()).expect("it renders");
        let page = &laid.pages[0];
        let count = text_items(page)
            .into_iter()
            .find(|text| text.text == "1")
            .expect("the count is drawn");
        let picture = pictures_of(&page.items)
            .into_iter()
            .next()
            .expect("the picture is drawn");
        assert!(
            picture.x_pt >= count.geometry.x_pt + count.width() - 0.5,
            "the picture moves past the grown count: {} against {}",
            picture.x_pt,
            count.geometry.x_pt + count.width()
        );
        let shape_blocks = concat!(
            r#"<w:p><w:r><w:t xml:space="preserve">Page </w:t></w:r>"#,
            r#"<w:r><w:fldChar w:fldCharType="begin"/></w:r>"#,
            r"<w:r><w:instrText>NUMPAGES</w:instrText></w:r>",
            r#"<w:r><w:fldChar w:fldCharType="separate"/></w:r>"#,
            r#"<w:r><w:fldChar w:fldCharType="end"/></w:r>"#,
            r#"<w:r><w:t xml:space="preserve"> </w:t></w:r>"#,
            r"<w:r><w:pict>",
            r#"<v:shape style="width:120pt;height:40pt" path="m 0,0 l 120,0 l 120,40 x e"/>"#,
            r"</w:pict></w:r></w:p>",
        );
        let laid = laid_out(&alone(shape_blocks), Faces::carried()).expect("it renders");
        let page = &laid.pages[0];
        let count = text_items(page)
            .into_iter()
            .find(|text| text.text == "1")
            .expect("the count is drawn");
        let shape = shapes_of(&page.items).into_iter().next().expect("drawn");
        let (left, _) = shape_span(shape);
        assert!(
            left >= count.geometry.x_pt + count.width() - 0.5,
            "the shape moves past the grown count: {left} against {}",
            count.geometry.x_pt + count.width()
        );
    }

    #[test]
    fn a_justified_line_starting_with_its_count_keeps_the_count_inside_the_column() {
        // The count stands first on the line and grows past what the line's spaces can absorb: the
        // line cannot shrink further, so the count keeps its place at the column's left edge rather
        // than moving past it, and the excess stands past the right edge.
        let word = format!("{} {}", "c".repeat(60), "d".repeat(80));
        let blocks = format!(
            concat!(
                r#"<w:p><w:pPr><w:jc w:val="both"/></w:pPr>"#,
                r#"<w:r><w:fldChar w:fldCharType="begin"/></w:r>"#,
                r"<w:r><w:instrText>NUMPAGES</w:instrText></w:r>",
                r#"<w:r><w:rPr><w:sz w:val="800"/></w:rPr><w:fldChar w:fldCharType="separate"/></w:r>"#,
                r#"<w:r><w:fldChar w:fldCharType="end"/></w:r>"#,
                r#"<w:r><w:t xml:space="preserve"> {word} tail</w:t></w:r></w:p>"#,
            ),
            word = word
        );
        let faces = crate::test_support::font::uniform("1c d tail");
        let laid = laid_out(&alone(&blocks), &faces).expect("it renders");
        let page = &laid.pages[0];
        let count = text_items(page)
            .into_iter()
            .find(|item| !item.text.is_empty() && item.text.chars().all(|c| c.is_ascii_digit()))
            .expect("the count is drawn");
        assert!(
            count.geometry.x_pt >= 72.0 - 0.5,
            "the count keeps the column's left edge: {}",
            count.geometry.x_pt
        );
    }

    #[test]
    fn a_justified_line_s_equation_keeps_its_place_among_the_stretched_spaces() {
        // The equation stands after the count on a justified line: the space before it stretches
        // and compresses with the line's other spaces, down to nothing when the count's growth
        // outgrows the slack, so the count's growth neither draws the equation over the word
        // before it nor pushes it past the column's edge.
        for (sz, closed) in [(80, false), (160, true)] {
            let word = "b".repeat(70);
            let blocks = format!(
                concat!(
                    r#"<w:p><w:pPr><w:jc w:val="both"/></w:pPr>"#,
                    r#"<w:r><w:t xml:space="preserve">Page </w:t></w:r>"#,
                    r#"<w:r><w:fldChar w:fldCharType="begin"/></w:r>"#,
                    r"<w:r><w:instrText>NUMPAGES</w:instrText></w:r>",
                    r#"<w:r><w:rPr><w:sz w:val="{sz}"/></w:rPr><w:fldChar w:fldCharType="separate"/></w:r>"#,
                    r#"<w:r><w:fldChar w:fldCharType="end"/></w:r>"#,
                    r#"<w:r><w:t xml:space="preserve"> of all {word} </w:t></w:r>"#,
                    r"<m:oMath><m:r><m:t>x</m:t></m:r></m:oMath>",
                    r#"<w:r><w:t xml:space="preserve"> tail</w:t></w:r>"#,
                    r#"<w:r><w:t xml:space="preserve"> {tail}</w:t></w:r></w:p>"#,
                ),
                sz = sz,
                word = word,
                tail = "c".repeat(60)
            );
            let faces = crate::test_support::font::uniform("Page of all bx tailc1");
            let laid = laid_out(&alone(&blocks), &faces).expect("it renders");
            let page = &laid.pages[0];
            let right = column_right(page);
            let items = text_items(page);
            let equation = items
                .iter()
                .find(|text| text.text == "x")
                .expect("the equation is drawn");
            let before = items
                .iter()
                .find(|text| text.text.starts_with('b'))
                .expect("the word before the equation is drawn");
            let gap = equation.geometry.x_pt - (before.geometry.x_pt + before.width());
            assert!(
                gap >= -0.5,
                "the equation does not draw over the word before it: {gap}"
            );
            if closed {
                assert!(
                    gap <= 0.5,
                    "the space before the equation closes to nothing: {gap}"
                );
            }
            let end = equation.geometry.x_pt + equation.width();
            assert!(
                end <= right + 0.5,
                "the equation stays inside the column: {end} against {right}"
            );
        }
    }

    #[test]
    fn a_justified_line_without_spaces_keeps_its_count_inside_the_column() {
        // The line is one word that fills its column with no space to justify: the count's growth
        // outgrows the little slack left and the line still keeps its right edge.
        let word = "a".repeat(90);
        let blocks = format!(
            concat!(
                r#"<w:p><w:pPr><w:jc w:val="both"/></w:pPr><w:r><w:t>{word}</w:t></w:r>"#,
                r#"<w:r><w:fldChar w:fldCharType="begin"/></w:r>"#,
                r"<w:r><w:instrText>NUMPAGES</w:instrText></w:r>",
                r#"<w:r><w:rPr><w:sz w:val="40"/></w:rPr><w:fldChar w:fldCharType="separate"/></w:r>"#,
                r#"<w:r><w:fldChar w:fldCharType="end"/></w:r>"#,
                r#"<w:r><w:t xml:space="preserve"> zzz</w:t></w:r></w:p>"#,
            ),
            word = word
        );
        let faces = crate::test_support::font::uniform(&format!("{word}1z"));
        let laid = laid_out(&alone(&blocks), &faces).expect("it renders");
        let page = &laid.pages[0];
        let right = column_right(page);
        let items = text_items(page);
        let max_x = items
            .iter()
            .map(|item| item.geometry.x_pt + item.width())
            .fold(f64::NEG_INFINITY, f64::max);
        assert!(
            max_x <= right + 0.5,
            "the justified line stays inside its column: {max_x} against {right}"
        );
        let count = items
            .iter()
            .find(|item| !item.text.is_empty() && item.text.chars().all(|c| c.is_ascii_digit()))
            .expect("the count is drawn");
        assert!(
            count.geometry.x_pt + count.width() <= right + 0.5,
            "the grown count stands inside the column"
        );
    }

    #[test]
    fn two_page_count_fields_on_a_distributed_line_keep_the_right_edge() {
        let blocks = concat!(
            r#"<w:p><w:pPr><w:jc w:val="distribute"/></w:pPr>"#,
            r#"<w:r><w:t xml:space="preserve">Page </w:t></w:r>"#,
            r#"<w:r><w:fldChar w:fldCharType="begin"/></w:r>"#,
            r"<w:r><w:instrText>NUMPAGES</w:instrText></w:r>",
            r#"<w:r><w:fldChar w:fldCharType="separate"/></w:r>"#,
            r#"<w:r><w:fldChar w:fldCharType="end"/></w:r>"#,
            r#"<w:r><w:t xml:space="preserve"> of </w:t></w:r>"#,
            r#"<w:r><w:fldChar w:fldCharType="begin"/></w:r>"#,
            r"<w:r><w:instrText>SECTIONPAGES</w:instrText></w:r>",
            r#"<w:r><w:fldChar w:fldCharType="separate"/></w:r>"#,
            r#"<w:r><w:fldChar w:fldCharType="end"/></w:r>"#,
            r#"<w:r><w:t xml:space="preserve"> all</w:t></w:r></w:p>"#,
        );
        let laid = laid_out(&alone(blocks), Faces::carried()).expect("it renders");
        let page = &laid.pages[0];
        let items = text_items(page);
        let min_x = items
            .iter()
            .map(|item| item.geometry.x_pt)
            .fold(f64::INFINITY, f64::min);
        let max_x = items
            .iter()
            .map(|item| item.geometry.x_pt + item.width())
            .fold(f64::NEG_INFINITY, f64::max);
        let right = column_right(page);
        assert!(
            (min_x - 72.0).abs() < 0.5,
            "the distributed line starts at the left edge: {min_x}"
        );
        assert!(
            (max_x - right).abs() < 0.5,
            "the distributed line keeps its right edge after both fields grow: {max_x} against {right}"
        );
    }

    #[test]
    fn a_page_count_line_draws_the_decoration_of_its_runs_and_widens_it() {
        let blocks = concat!(
            r#"<w:p><w:pPr><w:jc w:val="both"/></w:pPr>"#,
            r#"<w:r><w:rPr><w:u w:val="single"/></w:rPr><w:t xml:space="preserve">Page </w:t></w:r>"#,
            r#"<w:r><w:fldChar w:fldCharType="begin"/></w:r>"#,
            r"<w:r><w:instrText>NUMPAGES</w:instrText></w:r>",
            r#"<w:r><w:rPr><w:u w:val="single"/></w:rPr><w:fldChar w:fldCharType="separate"/></w:r>"#,
            r#"<w:r><w:fldChar w:fldCharType="end"/></w:r>"#,
            r#"<w:r><w:rPr><w:u w:val="single"/></w:rPr><w:t xml:space="preserve"> of all</w:t></w:r></w:p>"#,
        );
        let laid = laid_out(&alone(blocks), Faces::carried()).expect("it renders");
        let page = &laid.pages[0];
        let rules = rule_items(page);
        assert!(!rules.is_empty(), "the underline is drawn");
        let items = text_items(page);
        let min_x = items
            .iter()
            .map(|item| item.geometry.x_pt)
            .fold(f64::INFINITY, f64::min);
        let max_x = items
            .iter()
            .map(|item| item.geometry.x_pt + item.width())
            .fold(f64::NEG_INFINITY, f64::max);
        let left = rules
            .iter()
            .map(|rule| rule.x_pt)
            .fold(f64::INFINITY, f64::min);
        let right = rules
            .iter()
            .map(|rule| rule.x_pt + rule.width_pt)
            .fold(f64::NEG_INFINITY, f64::max);
        assert!(
            left <= min_x + 0.5 && right >= max_x - 0.5,
            "the underline spans the line and its count: {left}..{right} against {min_x}..{max_x}"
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
        assert_eq!(lines.len(), 1, "the row's cells are one line: {lines:?}");
        assert_eq!(lines[0].text, "Left Right");
        // The cells start at the table's own left edge plus the default style's 108-twip margin.
        assert!((lines[0].x_pt - 77.4).abs() < 0.01, "{}", lines[0].x_pt);
        let right = page
            .items
            .iter()
            .find_map(|item| match item {
                Item::Text(text) if text.text == "Right" => Some(text.geometry.x_pt),
                _ => None,
            })
            .expect("the second cell's word is drawn");
        assert!(right > lines[0].x_pt);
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
        let lines = lines_of(&page.items);
        assert_eq!(lines.len(), 1, "the row's cells are one line: {lines:?}");
        assert_eq!(lines[0].text, "Wide Third");
        let third = page
            .items
            .iter()
            .find_map(|item| match item {
                Item::Text(text) if text.text == "Third" => Some(text.geometry.x_pt),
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
        assert_eq!(page.report.unshown.drawn(), Vec::<String>::new());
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
            laid.pages[0].report.stated.is_empty(),
            "{:?}",
            laid.pages[0].report.stated
        );
    }

    #[test]
    fn an_anchored_picture_relative_to_a_column_uses_that_column_width() {
        let picture = crate::test_support::build::png();
        let section = SECTION.replace(
            "</w:sectPr>",
            r#"<w:cols w:num="2" w:space="720"/></w:sectPr>"#,
        );
        let blocks = concat!(
            r#"<w:p><w:r><w:br w:type="column"/></w:r></w:p>"#,
            r#"<w:p><w:r><w:drawing><wp:anchor><wp:simplePos x="0" y="0"/>"#,
            r#"<wp:positionH relativeFrom="column"><wp:align>right</wp:align></wp:positionH>"#,
            r#"<wp:positionV relativeFrom="page"><wp:posOffset>0</wp:posOffset></wp:positionV>"#,
            r#"<wp:extent cx="914400" cy="457200"/><a:graphic>"#,
            r#"<a:graphicData uri="http://schemas.openxmlformats.org/drawingml/2006/picture">"#,
            r#"<pic:pic><pic:blipFill><a:blip r:embed="rIdMedia0"/></pic:blipFill></pic:pic>"#,
            r"</a:graphicData></a:graphic></wp:anchor></w:drawing></w:r></w:p>",
        );
        let parts = package(&[
            ("word/document.xml", body(blocks, &section).as_bytes()),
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
            (pictures[0].x_pt - (595.3 - 72.0 - 72.0)).abs() < 0.05,
            "{}",
            pictures[0].x_pt
        );
    }

    #[test]
    fn a_top_and_bottom_wrapped_picture_moves_following_text_below_it() {
        let picture = crate::test_support::build::png();
        let blocks = concat!(
            r#"<w:p><w:r><w:drawing><wp:anchor><wp:simplePos x="0" y="0"/>"#,
            r#"<wp:positionH relativeFrom="page"><wp:posOffset>3600000</wp:posOffset></wp:positionH>"#,
            r#"<wp:positionV relativeFrom="page"><wp:posOffset>720000</wp:posOffset></wp:positionV>"#,
            r#"<wp:extent cx="914400" cy="457200"/><wp:wrapTopAndBottom/><a:graphic>"#,
            r#"<a:graphicData uri="http://schemas.openxmlformats.org/drawingml/2006/picture">"#,
            r#"<pic:pic><pic:blipFill><a:blip r:embed="rIdMedia0"/></pic:blipFill></pic:pic>"#,
            r#"</a:graphicData></a:graphic></wp:anchor></w:drawing></w:r>"#,
            r"<w:r><w:t>Below</w:t></w:r></w:p>",
        );
        let parts = package(&[
            ("word/document.xml", body(blocks, SECTION).as_bytes()),
            (
                "word/_rels/document.xml.rels",
                relationships(&[("rIdMedia0", "media/picture.png")]).as_bytes(),
            ),
            ("word/media/picture.png", &picture),
        ]);
        let laid = laid_out(&parts, Faces::carried()).expect("it renders");
        let text = laid.pages[0]
            .items
            .iter()
            .find_map(|item| match item {
                Item::Text(text) if text.text == "Below" => Some(text),
                _ => None,
            })
            .expect("the following text is drawn");
        let bottom = (720_000.0 + 457_200.0) / page::EMU_PER_POINT;
        assert!(text.geometry.baseline_pt > bottom, "{text:?}");
    }

    #[test]
    fn anchored_picture_margins_land_on_the_margin_and_mirror_by_parity() {
        let picture = crate::test_support::build::png();
        let anchor = |horizontal: &str, vertical: &str, id: u32| {
            format!(
                concat!(
                    r#"<w:p><w:r><w:drawing><wp:anchor><wp:simplePos x="0" y="0"/>"#,
                    r#"<wp:positionH relativeFrom="{h}"><wp:posOffset>0</wp:posOffset></wp:positionH>"#,
                    r#"<wp:positionV relativeFrom="{v}"><wp:posOffset>0</wp:posOffset></wp:positionV>"#,
                    r#"<wp:extent cx="914400" cy="457200"/><wp:wrapNone/>"#,
                    r#"<wp:docPr id="{id}" name="Picture {id}"/><a:graphic>"#,
                    r#"<a:graphicData uri="http://schemas.openxmlformats.org/drawingml/2006/picture">"#,
                    r#"<pic:pic><pic:blipFill><a:blip r:embed="rIdMedia0"/></pic:blipFill></pic:pic>"#,
                    r#"</a:graphicData></a:graphic></wp:anchor></w:drawing></w:r></w:p>"#,
                ),
                h = horizontal,
                v = vertical,
                id = id
            )
        };
        let blocks = format!(
            "{}{}{}{}",
            anchor("rightMargin", "page", 1),
            anchor("page", "bottomMargin", 2),
            anchor("outsideMargin", "page", 3),
            anchor("insideMargin", "page", 4),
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
        assert_eq!(pictures.len(), 4, "{pictures:?}");
        let page_width = 11906.0 / 20.0;
        let page_height = 16838.0 / 20.0;
        let margin = 72.0;
        assert!(
            (pictures[0].x_pt - (page_width - margin)).abs() < 0.01,
            "{:?}",
            pictures[0]
        );
        assert!(
            (pictures[1].y_pt - (page_height - margin)).abs() < 0.01,
            "{:?}",
            pictures[1]
        );
        assert!(
            (pictures[2].x_pt - (page_width - margin)).abs() < 0.01,
            "{:?}",
            pictures[2]
        );
        assert!(
            (pictures[3].x_pt - margin).abs() < 0.01,
            "{:?}",
            pictures[3]
        );
    }

    #[test]
    fn anchored_picture_inside_and_outside_alignments_mirror_by_parity() {
        let picture = crate::test_support::build::png();
        let anchor = |relative: &str, align: &str, id: u32| {
            format!(
                concat!(
                    r#"<w:p><w:r><w:drawing><wp:anchor><wp:simplePos x="0" y="0"/>"#,
                    r#"<wp:positionH relativeFrom="{relative}"><wp:align>{align}</wp:align></wp:positionH>"#,
                    r#"<wp:positionV relativeFrom="page"><wp:posOffset>0</wp:posOffset></wp:positionV>"#,
                    r#"<wp:extent cx="914400" cy="457200"/><wp:wrapNone/>"#,
                    r#"<wp:docPr id="{id}" name="Picture {id}"/><a:graphic>"#,
                    r#"<a:graphicData uri="http://schemas.openxmlformats.org/drawingml/2006/picture">"#,
                    r#"<pic:pic><pic:blipFill><a:blip r:embed="rIdMedia0"/></pic:blipFill></pic:pic>"#,
                    r#"</a:graphicData></a:graphic></wp:anchor></w:drawing></w:r></w:p>"#,
                ),
                relative = relative,
                align = align,
                id = id
            )
        };
        let blocks = format!(
            "{}{}{}{}{}{}{}",
            anchor("insideMargin", "center", 1),
            anchor("outsideMargin", "center", 2),
            anchor("page", "outside", 3),
            r#"<w:p><w:r><w:br w:type="page"/></w:r></w:p>"#,
            anchor("insideMargin", "center", 4),
            anchor("outsideMargin", "center", 5),
            anchor("page", "outside", 6),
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
        assert_eq!(laid.pages.len(), 2);
        let odd = pictures_of(&laid.pages[0].items);
        let even = pictures_of(&laid.pages[1].items);
        assert!((odd[0].x_pt - even[1].x_pt).abs() < 0.01);
        assert!((odd[1].x_pt - even[0].x_pt).abs() < 0.01);
        assert!((odd[0].x_pt - odd[1].x_pt).abs() > 100.0);
        assert!(odd[2].x_pt > odd[0].x_pt && even[2].x_pt < even[0].x_pt);
    }

    #[test]
    fn a_picture_is_drawn_behind_text_only_when_it_states_no_wrap() {
        let picture = crate::test_support::build::png();
        let markup = |wrap: &str, behind: &str| {
            format!(
                concat!(
                    r#"<w:p><w:r><w:drawing><wp:anchor behindDoc="{behind}" relativeHeight="1">"#,
                    r#"<wp:simplePos x="0" y="0"/>"#,
                    r#"<wp:positionH relativeFrom="page"><wp:posOffset>914400</wp:posOffset></wp:positionH>"#,
                    r#"<wp:positionV relativeFrom="page"><wp:posOffset>914400</wp:posOffset></wp:positionV>"#,
                    r#"<wp:extent cx="914400" cy="457200"/>{wrap}"#,
                    r#"<wp:docPr id="1" name="Picture 1"/><a:graphic>"#,
                    r#"<a:graphicData uri="http://schemas.openxmlformats.org/drawingml/2006/picture">"#,
                    r#"<pic:pic><pic:blipFill><a:blip r:embed="rIdMedia0"/></pic:blipFill></pic:pic>"#,
                    r#"</a:graphicData></a:graphic></wp:anchor></w:drawing></w:r></w:p>"#,
                ),
                behind = behind,
                wrap = wrap
            )
        };
        let build = |wrap: &str, behind: &str| {
            let blocks = format!(
                "<w:p><w:r><w:t>Text</w:t></w:r></w:p>{}",
                markup(wrap, behind)
            );
            let parts = package(&[
                ("word/document.xml", body(&blocks, SECTION).as_bytes()),
                (
                    "word/_rels/document.xml.rels",
                    relationships(&[("rIdMedia0", "media/picture.png")]).as_bytes(),
                ),
                ("word/media/picture.png", &picture),
            ]);
            laid_out(&parts, Faces::carried()).expect("it renders")
        };
        let behind = build("<wp:wrapNone/>", "1");
        let first_shape = behind.pages[0]
            .items
            .iter()
            .position(|item| matches!(item, Item::Shape(_)));
        let first_text = behind.pages[0]
            .items
            .iter()
            .position(|item| matches!(item, Item::Text(_)));
        assert!(first_shape < first_text, "a behind picture is drawn first");
        let wrapped = build(r#"<wp:wrapSquare wrapText="bothSides"/>"#, "1");
        let first_shape = wrapped.pages[0]
            .items
            .iter()
            .position(|item| matches!(item, Item::Shape(_)));
        let first_text = wrapped.pages[0]
            .items
            .iter()
            .position(|item| matches!(item, Item::Text(_)));
        assert!(
            first_text < first_shape,
            "a wrapped picture's behind flag does not put it behind the text"
        );
        let tight = build(r#"<wp:wrapTight wrapText="bothSides"/>"#, "0");
        assert!(
            tight.pages[0]
                .report
                .notes
                .iter()
                .any(|note| note.contains("wrap follows its outline")),
            "{:?}",
            tight.pages[0].report.notes
        );
    }

    #[test]
    fn a_floating_picture_with_no_room_beside_it_moves_text_below() {
        let picture = crate::test_support::build::png();
        let markup = |wrap: &str, width: &str| {
            format!(
                concat!(
                    r#"<w:p><w:r><w:drawing><wp:anchor behindDoc="1" relativeHeight="1">"#,
                    r#"<wp:simplePos x="0" y="0"/>"#,
                    r#"<wp:positionH relativeFrom="page"><wp:posOffset>914400</wp:posOffset></wp:positionH>"#,
                    r#"<wp:positionV relativeFrom="page"><wp:posOffset>914400</wp:posOffset></wp:positionV>"#,
                    r#"<wp:extent cx="{width}" cy="635000"/>"#,
                    r#"<wp:wrapSquare wrapText="{wrap}"/>"#,
                    r#"<wp:docPr id="1" name="Picture 1"/><a:graphic>"#,
                    r#"<a:graphicData uri="http://schemas.openxmlformats.org/drawingml/2006/picture">"#,
                    r#"<pic:pic><pic:blipFill><a:blip r:embed="rIdMedia0"/></pic:blipFill></pic:pic>"#,
                    r#"</a:graphicData></a:graphic></wp:anchor></w:drawing></w:r></w:p>"#,
                ),
                wrap = wrap,
                width = width
            )
        };
        for (wrap, width) in [("bothSides", "5588000"), ("right", "5359400")] {
            let blocks = format!(
                "{}<w:p><w:r><w:t>Wonderful world</w:t></w:r></w:p>",
                markup(wrap, width)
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
            let placed = pictures_of(&page.items);
            assert_eq!(placed.len(), 1);
            let bottom = placed[0].y_pt + placed[0].height_pt;
            let line = lines_of(&page.items)
                .into_iter()
                .next()
                .expect("the paragraph draws a line");
            assert!(
                line.y_pt > bottom,
                "{wrap}: the text starts below the picture ({line:?}, bottom {bottom})"
            );
        }
    }

    #[test]
    fn a_wmf_preview_and_a_core_header_dib_are_drawn() {
        let blocks = concat!(
            r#"<w:p><w:r><w:drawing><wp:inline><wp:extent cx="914400" cy="457200"/>"#,
            r#"<wp:docPr id="1" name="Picture 1"/><a:graphic>"#,
            r#"<a:graphicData uri="http://schemas.openxmlformats.org/drawingml/2006/picture">"#,
            r#"<pic:pic><pic:blipFill><a:blip r:embed="rIdWmf"/></pic:blipFill></pic:pic>"#,
            r#"</a:graphicData></a:graphic></wp:inline></w:drawing></w:r></w:p>"#,
            r#"<w:p><w:r><w:drawing><wp:inline><wp:extent cx="914400" cy="457200"/>"#,
            r#"<wp:docPr id="2" name="Picture 2"/><a:graphic>"#,
            r#"<a:graphicData uri="http://schemas.openxmlformats.org/drawingml/2006/picture">"#,
            r#"<pic:pic><pic:blipFill><a:blip r:embed="rIdDib"/></pic:blipFill></pic:pic>"#,
            r#"</a:graphicData></a:graphic></wp:inline></w:drawing></w:r></w:p>"#,
        );
        let wmf = crate::test_support::build::wmf_with_bitmap();
        let dib = crate::test_support::build::os2_dib();
        let parts = package(&[
            ("word/document.xml", body(blocks, SECTION).as_bytes()),
            (
                "word/_rels/document.xml.rels",
                relationships(&[
                    ("rIdWmf", "media/picture.wmf"),
                    ("rIdDib", "media/picture.dib"),
                ])
                .as_bytes(),
            ),
            ("word/media/picture.wmf", &wmf),
            ("word/media/picture.dib", &dib),
        ]);
        let laid = laid_out(&parts, Faces::carried()).expect("it renders");
        let page = &laid.pages[0];
        assert_eq!(page.report.unshown.count(UnshownKind::Picture), 0);
        assert_eq!(pictures_of(&page.items).len(), 2);
        assert!(
            page.report
                .notes
                .iter()
                .any(|note| note.contains("drawn from its raster preview")),
            "{:?}",
            page.report.notes
        );
    }

    #[test]
    fn a_svg_picture_is_drawn_from_its_raster_preview_and_named_as_that() {
        let preview = crate::test_support::build::png();
        let svg = crate::test_support::build::svg();
        let blocks = concat!(
            r#"<w:p><w:r><w:drawing><wp:inline><wp:extent cx="914400" cy="457200"/>"#,
            r#"<wp:docPr id="1" name="Picture 1"/><a:graphic>"#,
            r#"<a:graphicData uri="http://schemas.openxmlformats.org/drawingml/2006/picture">"#,
            r#"<pic:pic><pic:blipFill><a:blip r:embed="rIdPreview">"#,
            r#"<a:extLst><a:ext uri="{96DAC541-7B7A-43D3-8B79-37D633B846F1}">"#,
            r#"<asvg:svgBlip xmlns:asvg="http://schemas.microsoft.com/office/drawing/2016/SVG/main" r:embed="rIdSvg"/>"#,
            r#"</a:ext></a:extLst></a:blip></pic:blipFill></pic:pic>"#,
            r#"</a:graphicData></a:graphic></wp:inline></w:drawing></w:r></w:p>"#,
        );
        let parts = package(&[
            ("word/document.xml", body(blocks, SECTION).as_bytes()),
            (
                "word/_rels/document.xml.rels",
                relationships(&[
                    ("rIdPreview", "media/preview.png"),
                    ("rIdSvg", "media/picture.svg"),
                ])
                .as_bytes(),
            ),
            ("word/media/preview.png", &preview),
            ("word/media/picture.svg", &svg),
        ]);
        let laid = laid_out(&parts, Faces::carried()).expect("it renders");
        assert_eq!(pictures_of(&laid.pages[0].items).len(), 1);
        assert!(
            laid.pages[0]
                .report
                .notes
                .iter()
                .any(|note| note.contains("drawn from its raster preview")),
            "{:?}",
            laid.pages[0].report.notes
        );
        assert_eq!(laid.pages[0].report.unshown.count(UnshownKind::Picture), 0);
        assert_eq!(laid.pages[0].report.unshown.count(UnshownKind::Drawing), 0);
        assert!(
            laid.unshown.is_empty(),
            "the SVG part drawn through its preview is not also a document-level drawing: {:?}",
            laid.unshown
        );
    }

    #[test]
    fn an_svg_named_only_in_svg_blip_is_one_page_picture_loss() {
        let svg = crate::test_support::build::svg();
        let blocks = concat!(
            r#"<w:p><w:r><w:drawing><wp:inline><wp:extent cx="914400" cy="457200"/>"#,
            r#"<wp:docPr id="1" name="Picture 1" descr="SVG only"/><a:graphic>"#,
            r#"<a:graphicData uri="http://schemas.openxmlformats.org/drawingml/2006/picture">"#,
            r#"<pic:pic><pic:blipFill><a:blip>"#,
            r#"<a:extLst><a:ext uri="{96DAC541-7B7A-43D3-8B79-37D633B846F1}">"#,
            r#"<asvg:svgBlip xmlns:asvg="http://schemas.microsoft.com/office/drawing/2016/SVG/main" r:embed="rIdSvg"/>"#,
            r#"</a:ext></a:extLst></a:blip></pic:blipFill></pic:pic>"#,
            r#"</a:graphicData></a:graphic></wp:inline></w:drawing></w:r></w:p>"#,
        );
        let parts = package(&[
            ("word/document.xml", body(blocks, SECTION).as_bytes()),
            (
                "word/_rels/document.xml.rels",
                relationships(&[("rIdSvg", "media/picture.svg")]).as_bytes(),
            ),
            ("word/media/picture.svg", &svg),
        ]);
        let laid = laid_out(&parts, Faces::carried()).expect("it renders");
        assert_eq!(laid.pages[0].report.unshown.count(UnshownKind::Picture), 1);
        assert_eq!(laid.pages[0].report.unshown.count(UnshownKind::Shape), 0);
        assert!(laid.unshown.is_empty(), "{:?}", laid.unshown);
        assert!(
            laid.pages[0]
                .report
                .notes
                .iter()
                .any(|note| note.contains("SVG only")),
            "{:?}",
            laid.pages[0].report.notes
        );
        assert!(
            laid.pages[0]
                .report
                .notes
                .iter()
                .all(|note| !note.contains("drawn from its raster preview")),
            "{:?}",
            laid.pages[0].report.notes
        );
    }

    #[test]
    fn an_empty_picture_shape_is_one_picture_loss_without_a_preview_note() {
        let preview = crate::test_support::build::png();
        let svg = crate::test_support::build::svg();
        let shape = concat!(
            r#"<wps:wsp><wps:spPr><a:xfrm rot="5400000"/>"#,
            r#"<a:custGeom><a:pathLst/></a:custGeom>"#,
            r#"<a:blipFill><a:blip r:embed="rIdPreview">"#,
            r#"<a:extLst><a:ext uri="{96DAC541-7B7A-43D3-8B79-37D633B846F1}">"#,
            r#"<asvg:svgBlip xmlns:asvg="http://schemas.microsoft.com/office/drawing/2016/SVG/main" r:embed="rIdSvg"/>"#,
            r#"</a:ext></a:extLst></a:blip></a:blipFill></wps:spPr>"#,
            r#"<wps:txbx><w:txbxContent><w:p><w:r><w:t>Text</w:t></w:r></w:p></w:txbxContent></wps:txbx>"#,
            r#"</wps:wsp>"#,
        );
        let drawing = anchored_wps("", "914400", "457200", "914400", "914400", shape);
        let blocks = format!(r"<w:p><w:r>{drawing}</w:r></w:p>");
        let parts = package(&[
            ("word/document.xml", body(&blocks, SECTION).as_bytes()),
            (
                "word/_rels/document.xml.rels",
                relationships(&[
                    ("rIdPreview", "media/preview.png"),
                    ("rIdSvg", "media/picture.svg"),
                ])
                .as_bytes(),
            ),
            ("word/media/preview.png", &preview),
            ("word/media/picture.svg", &svg),
        ]);
        let laid = laid_out(&parts, Faces::carried()).expect("it renders");
        assert_eq!(laid.pages[0].report.unshown.count(UnshownKind::Picture), 1);
        assert_eq!(laid.pages[0].report.unshown.count(UnshownKind::Shape), 0);
        assert!(laid.unshown.is_empty(), "{:?}", laid.unshown);
        assert!(
            laid.pages[0]
                .report
                .notes
                .iter()
                .all(|note| !note.contains("drawn from its raster preview")),
            "{:?}",
            laid.pages[0].report.notes
        );
    }

    #[test]
    fn a_drawn_picture_part_is_not_counted_undrawn_by_a_later_empty_placement() {
        let picture = crate::test_support::build::png();
        let filled = concat!(
            r#"<wps:wsp><wps:cNvPr id="1" name="Filled" descr="First alt"/>"#,
            r#"<wps:spPr><a:xfrm/><a:prstGeom prst="rect"><a:avLst/></a:prstGeom>"#,
            r#"<a:blipFill><a:blip r:embed="rIdMedia0"/></a:blipFill></wps:spPr></wps:wsp>"#,
        );
        let empty = concat!(
            r#"<wps:wsp><wps:cNvPr id="2" name="Empty" descr="Later alt"/>"#,
            r#"<wps:spPr><a:xfrm/><a:custGeom><a:pathLst/></a:custGeom>"#,
            r#"<a:blipFill><a:blip r:embed="rIdMedia0"/></a:blipFill></wps:spPr></wps:wsp>"#,
        );
        let drawing = |shape: &str| anchored_wps("", "914400", "457200", "0", "0", shape);
        let blocks = format!(
            "<w:p><w:r>{}{}</w:r></w:p>",
            drawing(filled),
            drawing(empty)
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
        assert_eq!(laid.pages[0].report.unshown.count(UnshownKind::Picture), 0);
        assert!(
            laid.pages[0]
                .report
                .notes
                .iter()
                .any(|note| note.contains("First alt"))
        );
        assert!(
            laid.pages[0]
                .report
                .notes
                .iter()
                .all(|note| !note.contains("Later alt")),
            "{:?}",
            laid.pages[0].report.notes
        );
    }

    #[test]
    fn an_explicit_identity_lum_leaves_a_picture_treatment_identity() {
        let picture = crate::test_support::build::png();
        let shape = concat!(
            r#"<wps:wsp><wps:spPr><a:xfrm/><a:prstGeom prst="rect"><a:avLst/></a:prstGeom>"#,
            r#"<a:blipFill><a:blip r:embed="rIdMedia0">"#,
            r#"<a:lum bright="0" contrast="0"/></a:blip></a:blipFill></wps:spPr></wps:wsp>"#,
        );
        let drawing = anchored_wps("", "914400", "457200", "0", "0", shape);
        let parts = package(&[
            (
                "word/document.xml",
                body(&format!("<w:p><w:r>{drawing}</w:r></w:p>"), SECTION).as_bytes(),
            ),
            (
                "word/_rels/document.xml.rels",
                relationships(&[("rIdMedia0", "media/picture.png")]).as_bytes(),
            ),
            ("word/media/picture.png", &picture),
        ]);
        let laid = laid_out(&parts, Faces::carried()).expect("it renders");
        let shapes = shapes_of(&laid.pages[0].items);
        let Fill::Picture { treatment, .. } = &shapes[0].paths[0].fill else {
            panic!("the shape is a picture fill");
        };
        assert!(treatment.is_identity());
    }

    #[test]
    fn a_word_shape_picture_fill_reports_the_shape_s_alt_text() {
        let picture = crate::test_support::build::png();
        let shape = concat!(
            r#"<wps:wsp><wps:cNvPr id="1" name="Picture" descr="Shape alt"/>"#,
            r#"<wps:spPr><a:xfrm/><a:prstGeom prst="rect"><a:avLst/></a:prstGeom>"#,
            r#"<a:blipFill><a:blip r:embed="rIdMedia0"/></a:blipFill></wps:spPr></wps:wsp>"#,
        );
        let drawing = anchored_wps("", "914400", "457200", "0", "0", shape);
        let parts = package(&[
            (
                "word/document.xml",
                body(&format!("<w:p><w:r>{drawing}</w:r></w:p>"), SECTION).as_bytes(),
            ),
            (
                "word/_rels/document.xml.rels",
                relationships(&[("rIdMedia0", "media/picture.png")]).as_bytes(),
            ),
            ("word/media/picture.png", &picture),
        ]);
        let laid = laid_out(&parts, Faces::carried()).expect("it renders");
        assert!(
            laid.pages[0]
                .report
                .notes
                .iter()
                .any(|note| note.contains("Shape alt")),
            "{:?}",
            laid.pages[0].report.notes
        );
    }

    #[test]
    fn a_group_draws_every_picture_child_in_its_own_space() {
        let picture = crate::test_support::build::png();
        let group = concat!(
            r#"<w:p><w:r><w:drawing><wp:anchor><wp:simplePos x="0" y="0"/>"#,
            r#"<wp:positionH relativeFrom="page"><wp:posOffset>0</wp:posOffset></wp:positionH>"#,
            r#"<wp:positionV relativeFrom="page"><wp:posOffset>0</wp:posOffset></wp:positionV>"#,
            r#"<wp:extent cx="2540000" cy="1270000"/><a:graphic><a:graphicData>"#,
            r#"<wpg:wgp><wpg:grpSpPr><a:xfrm>"#,
            r#"<a:off x="0" y="0"/><a:ext cx="2540000" cy="1270000"/>"#,
            r#"<a:chOff x="0" y="0"/><a:chExt cx="1270000" cy="635000"/></a:xfrm></wpg:grpSpPr>"#,
            r#"<pic:pic><pic:nvPicPr><pic:cNvPr id="1" name="First"/><pic:cNvPicPr/></pic:nvPicPr>"#,
            r#"<pic:blipFill><a:blip r:embed="rIdMedia0"/></pic:blipFill>"#,
            r#"<pic:spPr><a:xfrm><a:off x="0" y="0"/><a:ext cx="635000" cy="635000"/></a:xfrm>"#,
            r#"<a:prstGeom prst="rect"><a:avLst/></a:prstGeom></pic:spPr></pic:pic>"#,
            r#"<pic:pic><pic:nvPicPr><pic:cNvPr id="2" name="Second"/><pic:cNvPicPr/></pic:nvPicPr>"#,
            r#"<pic:blipFill><a:blip r:embed="rIdMedia0"/></pic:blipFill>"#,
            r#"<pic:spPr><a:xfrm><a:off x="635000" y="0"/><a:ext cx="635000" cy="635000"/></a:xfrm>"#,
            r#"<a:prstGeom prst="rect"><a:avLst/></a:prstGeom></pic:spPr></pic:pic>"#,
            r#"</wpg:wgp></a:graphicData></a:graphic></wp:anchor></w:drawing></w:r></w:p>"#,
        );
        let parts = package(&[
            ("word/document.xml", body(group, SECTION).as_bytes()),
            (
                "word/_rels/document.xml.rels",
                relationships(&[("rIdMedia0", "media/picture.png")]).as_bytes(),
            ),
            ("word/media/picture.png", &picture),
        ]);
        let laid = laid_out(&parts, Faces::carried()).expect("it renders");
        let pictures = pictures_of(&laid.pages[0].items);
        assert_eq!(pictures.len(), 2, "{pictures:?}");
        assert!(pictures[1].x_pt > pictures[0].x_pt, "{pictures:?}");
        assert!(
            (pictures[1].x_pt - pictures[0].x_pt - 100.0).abs() < 0.01,
            "{pictures:?}"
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
                .report
                .notes
                .iter()
                .any(|line| line.contains("anchor")),
            "{:?}",
            laid.pages[0].report.notes
        );
        assert_eq!(laid.pages[0].report.unshown.drawn(), Vec::<String>::new());
    }

    #[test]
    fn a_multi_column_section_flows_text_across_columns_and_draws_the_separator() {
        let section = SECTION.replace(
            "</w:sectPr>",
            r#"<w:cols w:num="2" w:space="720" w:sep="1"/></w:sectPr>"#,
        );
        let text = "word ".repeat(60);
        let blocks = format!(r"<w:p><w:r><w:t>{text}</w:t></w:r></w:p>");
        let parts = package(&[("word/document.xml", body(&blocks, &section).as_bytes())]);
        let laid = laid_out(&parts, Faces::carried()).expect("it renders");
        assert_eq!(laid.pages.len(), 1, "the text fits one page of two columns");
        let page = &laid.pages[0];
        let column_two = 72.0 + (595.3 - 144.0 - 36.0) / 2.0 + 36.0;
        let mut left_lines = std::collections::BTreeSet::new();
        let mut right_lines = std::collections::BTreeSet::new();
        for item in &page.items {
            if let Item::Text(run) = item
                && !run.text.trim().is_empty()
            {
                let key = line_key(run.geometry.baseline_pt);
                if run.geometry.x_pt > column_two - 1.0 {
                    right_lines.insert(key);
                } else {
                    left_lines.insert(key);
                }
            }
        }
        assert!(!left_lines.is_empty(), "the first column draws text");
        assert!(!right_lines.is_empty(), "the second column draws text");
        assert!(
            left_lines.len().abs_diff(right_lines.len()) <= 1,
            "the columns balance: {} against {} lines",
            left_lines.len(),
            right_lines.len()
        );
        let separator = 72.0 + (595.3 - 144.0 - 36.0) / 2.0 + 18.0;
        let (top, bottom) = separator_span(page, separator).expect("the column separator is drawn");
        let last = left_lines
            .iter()
            .chain(right_lines.iter())
            .map(|&at| key_baseline(at))
            .fold(f64::NEG_INFINITY, f64::max);
        assert!(
            (top - 72.0).abs() < 0.5,
            "the separator starts at the body top: {top}"
        );
        assert!(
            (bottom - last).abs() < 20.0,
            "the separator ends at the balanced text height: {bottom} against {last}"
        );
        assert!(laid.notes.is_empty(), "{:?}", laid.notes);
    }

    #[test]
    fn lines_in_two_columns_on_one_baseline_stay_separate() {
        let section = SECTION.replace(
            "</w:sectPr>",
            r#"<w:cols w:num="2" w:space="720"/></w:sectPr>"#,
        );
        let blocks = concat!(
            r"<w:p><w:r><w:t>One</w:t></w:r></w:p>",
            r"<w:p><w:r><w:t>Five</w:t></w:r></w:p>",
        );
        let parts = package(&[("word/document.xml", body(blocks, &section).as_bytes())]);
        let laid = laid_out(&parts, Faces::carried()).expect("it renders");
        let lines = lines_of(&laid.pages[0].items);
        let one = lines
            .iter()
            .find(|line| line.text == "One")
            .expect("the first column's line");
        let five = lines
            .iter()
            .find(|line| line.text == "Five")
            .expect("the second column's line");
        assert!(
            five.x_pt > one.x_pt + 100.0,
            "the second column keeps its x"
        );
        assert!((one.y_pt - five.y_pt).abs() <= page::FIT);
    }

    #[test]
    fn a_column_break_starts_the_next_column() {
        let section = SECTION.replace(
            "</w:sectPr>",
            r#"<w:cols w:num="2" w:space="720"/></w:sectPr>"#,
        );
        let blocks = concat!(
            r"<w:p><w:r><w:t>Left</w:t></w:r>",
            r#"<w:r><w:br w:type="column"/></w:r>"#,
            r"<w:r><w:t>Right</w:t></w:r></w:p>",
        );
        let parts = package(&[("word/document.xml", body(blocks, &section).as_bytes())]);
        let laid = laid_out(&parts, Faces::carried()).expect("it renders");
        let page = &laid.pages[0];
        let left = page
            .items
            .iter()
            .find_map(|item| match item {
                Item::Text(run) if run.text == "Left" => Some(run.geometry.x_pt),
                _ => None,
            })
            .expect("the text before the break");
        let right = page
            .items
            .iter()
            .find_map(|item| match item {
                Item::Text(run) if run.text == "Right" => Some(run.geometry.x_pt),
                _ => None,
            })
            .expect("the text after the break");
        assert!(
            left < 100.0,
            "the first text stands in the first column: {left}"
        );
        assert!(
            right > 300.0,
            "the column break starts the second column: {right}"
        );
        assert_eq!(laid.pages.len(), 1);
    }

    #[test]
    fn a_continuous_section_break_keeps_the_page_when_the_geometry_stays() {
        let first = SECTION;
        let second = SECTION.replace("<w:sectPr>", r#"<w:sectPr><w:type w:val="continuous"/>"#);
        let blocks = format!(
            r"<w:p><w:pPr>{first}</w:pPr><w:r><w:t>First</w:t></w:r></w:p><w:p><w:r><w:t>Second</w:t></w:r></w:p>"
        );
        let parts = package(&[("word/document.xml", body(&blocks, &second).as_bytes())]);
        let laid = laid_out(&parts, Faces::carried()).expect("it renders");
        assert_eq!(
            laid.pages.len(),
            1,
            "the continuous break stays on the page"
        );
        let page = &laid.pages[0];
        let first_y = page
            .items
            .iter()
            .find_map(|item| match item {
                Item::Text(run) if run.text == "First" => Some(run.geometry.baseline_pt),
                _ => None,
            })
            .expect("the first paragraph");
        let second_y = page
            .items
            .iter()
            .find_map(|item| match item {
                Item::Text(run) if run.text == "Second" => Some(run.geometry.baseline_pt),
                _ => None,
            })
            .expect("the second paragraph");
        assert!(second_y > first_y, "the second section follows the first");

        let next = SECTION.replace("<w:sectPr>", r#"<w:sectPr><w:type w:val="nextPage"/>"#);
        let parts = package(&[("word/document.xml", body(&blocks, &next).as_bytes())]);
        let laid = laid_out(&parts, Faces::carried()).expect("it renders");
        assert_eq!(laid.pages.len(), 2, "a next-page break starts a page");
    }

    #[test]
    fn a_continuous_section_break_with_another_page_size_starts_a_page() {
        let first = SECTION;
        let landscape = SECTION
            .replace(r#"w:w="11906" w:h="16838""#, r#"w:w="16838" w:h="11906""#)
            .replace("<w:sectPr>", r#"<w:sectPr><w:type w:val="continuous"/>"#);
        let blocks = format!(
            r"<w:p><w:pPr>{first}</w:pPr><w:r><w:t>Portrait</w:t></w:r></w:p><w:p><w:r><w:t>Landscape</w:t></w:r></w:p>"
        );
        let parts = package(&[("word/document.xml", body(&blocks, &landscape).as_bytes())]);
        let laid = laid_out(&parts, Faces::carried()).expect("it renders");
        assert_eq!(laid.pages.len(), 2);
        assert!((laid.pages[0].geometry.width_pt - 595.3).abs() < 0.1);
        assert!((laid.pages[1].geometry.width_pt - 841.9).abs() < 0.1);
    }

    #[test]
    fn sections_print_their_own_number_and_inherit_a_linked_header() {
        let header = r"<w:hdr><w:p><w:r><w:t>Head</w:t></w:r></w:p></w:hdr>";
        let footer1 = r"<w:ftr><w:p><w:r><w:t>F1</w:t></w:r></w:p></w:ftr>";
        let footer2 = concat!(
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
            r#"<w:r><w:t xml:space="preserve"> (</w:t></w:r>"#,
            r#"<w:r><w:fldChar w:fldCharType="begin"/></w:r>"#,
            r"<w:r><w:instrText>SECTIONPAGES</w:instrText></w:r>",
            r#"<w:r><w:fldChar w:fldCharType="separate"/></w:r>"#,
            r#"<w:r><w:fldChar w:fldCharType="end"/></w:r>"#,
            r"<w:r><w:t>)</w:t></w:r></w:p></w:ftr>",
        );
        let first = SECTION.replace(
            "<w:sectPr>",
            concat!(
                r#"<w:sectPr><w:headerReference w:type="default" r:id="rIdHeader"/>"#,
                r#"<w:footerReference w:type="default" r:id="rIdFooter1"/>"#,
            ),
        );
        let second = SECTION.replace(
            "<w:sectPr>",
            concat!(
                r#"<w:sectPr><w:pgNumType w:start="3" w:fmt="upperRoman"/>"#,
                r#"<w:footerReference w:type="default" r:id="rIdFooter2"/>"#,
            ),
        );
        let blocks = format!(
            concat!(
                r"<w:p><w:r><w:t>One</w:t></w:r></w:p>",
                r#"<w:p><w:r><w:br w:type="page"/></w:r><w:r><w:t>Two</w:t></w:r></w:p>"#,
                r#"<w:p><w:pPr>{first}</w:pPr><w:r><w:t>Three</w:t></w:r></w:p>"#,
                r"<w:p><w:r><w:t>Four</w:t></w:r></w:p>",
            ),
            first = first,
        );
        let parts = package(&[
            ("word/document.xml", body(&blocks, &second).as_bytes()),
            (
                "word/_rels/document.xml.rels",
                relationships(&[
                    ("rIdHeader", "header1.xml"),
                    ("rIdFooter1", "footer1.xml"),
                    ("rIdFooter2", "footer2.xml"),
                ])
                .as_bytes(),
            ),
            ("word/header1.xml", header.as_bytes()),
            ("word/footer1.xml", footer1.as_bytes()),
            ("word/footer2.xml", footer2.as_bytes()),
        ]);
        let laid = laid_out(&parts, Faces::carried()).expect("it renders");
        assert_eq!(
            laid.pages.len(),
            3,
            "section one has two pages and section two one"
        );
        for page in &laid.pages {
            let lines = lines_of(&page.items);
            assert!(
                lines.iter().any(|line| line.text.contains("Head")),
                "the linked header stands on every page: {lines:?}"
            );
        }
        assert!(
            lines_of(&laid.pages[0].items)
                .iter()
                .any(|line| line.text.contains("F1"))
        );
        let last = lines_of(&laid.pages[2].items);
        assert!(
            last.iter()
                .any(|line| line.text.contains("Page III of 3 (1)")),
            "the section's printed label, the document's count and its own count: {last:?}"
        );
    }

    #[test]
    fn a_continuous_section_break_balances_the_columns_it_ends() {
        let two_columns = SECTION.replace(
            "<w:sectPr>",
            r#"<w:sectPr><w:cols w:num="2" w:space="720"/>"#,
        );
        let after = SECTION.replace("<w:sectPr>", r#"<w:sectPr><w:type w:val="continuous"/>"#);
        let text = "word ".repeat(40);
        let blocks = format!(
            r"<w:p><w:pPr>{two_columns}</w:pPr><w:r><w:t>{text}</w:t></w:r></w:p><w:p><w:r><w:t>After</w:t></w:r></w:p>"
        );
        let parts = package(&[("word/document.xml", body(&blocks, &after).as_bytes())]);
        let laid = laid_out(&parts, Faces::carried()).expect("it renders");
        assert_eq!(
            laid.pages.len(),
            1,
            "the continuous break stays on the page"
        );
        let page = &laid.pages[0];
        let column_two = 72.0 + (595.3 - 144.0 - 36.0) / 2.0 + 36.0;
        let mut left_lines = std::collections::BTreeSet::new();
        let mut right_lines = std::collections::BTreeSet::new();
        for item in &page.items {
            if let Item::Text(run) = item
                && !run.text.trim().is_empty()
                && run.text != "After"
            {
                let key = line_key(run.geometry.baseline_pt);
                if run.geometry.x_pt > column_two - 1.0 {
                    right_lines.insert(key);
                } else {
                    left_lines.insert(key);
                }
            }
        }
        assert!(!left_lines.is_empty() && !right_lines.is_empty());
        assert!(left_lines.len().abs_diff(right_lines.len()) <= 1);
        let after = page
            .items
            .iter()
            .find_map(|item| match item {
                Item::Text(run) if run.text == "After" => Some(run),
                _ => None,
            })
            .expect("the section after the break is drawn");
        let columns_bottom = left_lines
            .iter()
            .chain(right_lines.iter())
            .max()
            .copied()
            .expect("column lines");
        assert!(
            after.geometry.baseline_pt * 2.0 > key_baseline(columns_bottom) - 1.0,
            "the next section starts below the balanced columns"
        );
    }

    #[test]
    fn a_table_fitting_one_column_is_not_split_by_balancing() {
        let section = section_of_lines(6).replace(
            "<w:sectPr>",
            r#"<w:sectPr><w:cols w:num="2" w:space="720"/>"#,
        );
        let filler = line_paragraph("", &["first", "second"]);
        let table = concat!(
            r#"<w:tbl><w:tblGrid><w:gridCol w:w="4000"/></w:tblGrid>"#,
            r"<w:tr><w:tc><w:p><w:r><w:t>r1</w:t></w:r></w:p></w:tc></w:tr>",
            r"<w:tr><w:tc><w:p><w:r><w:t>r2</w:t></w:r></w:p></w:tc></w:tr>",
            r"<w:tr><w:tc><w:p><w:r><w:t>r3</w:t></w:r></w:p></w:tc></w:tr></w:tbl>",
        );
        let blocks = format!("{filler}{table}");
        let parts = package(&[("word/document.xml", body(&blocks, &section).as_bytes())]);
        let laid = laid_out(&parts, Faces::carried()).expect("it renders");
        assert_eq!(laid.pages.len(), 1, "the table stays on one page");
        let page = &laid.pages[0];
        let column_two = 72.0 + (595.3 - 144.0 - 36.0) / 2.0 + 36.0;
        let rows: Vec<f64> = ["r1", "r2", "r3"]
            .iter()
            .map(|label| {
                text_items(page)
                    .into_iter()
                    .find(|text| text.text == *label)
                    .unwrap_or_else(|| panic!("the row {label} is drawn"))
                    .geometry
                    .x_pt
            })
            .collect();
        let left = rows.iter().all(|x| *x < column_two - 1.0);
        let right = rows.iter().all(|x| *x > column_two - 1.0);
        assert!(
            left || right,
            "the table's rows stay in one column: {rows:?} against {column_two}"
        );
    }

    #[test]
    fn a_table_moved_to_a_narrower_column_is_laid_out_at_that_column_s_width() {
        let faces = crate::test_support::font::uniform("alpha beta gamma delta epsilon zeta eta b");
        let section = unequal_two_column_section(&faces, 8);
        let filler = line_paragraph("", &["a"; 6]);
        let table = concat!(
            r"<w:tbl>",
            r"<w:tr><w:tc><w:p><w:r><w:t>alpha beta gamma delta epsilon zeta eta</w:t></w:r></w:p></w:tc></w:tr>",
            r"<w:tr><w:tc><w:p><w:r><w:t>row two</w:t></w:r></w:p></w:tc></w:tr>",
            r"<w:tr><w:tc><w:p><w:r><w:t>row three</w:t></w:r></w:p></w:tc></w:tr>",
            r"</w:tbl>",
        );
        // A page follows, so the table stands on a page the section does not balance.
        let trailing = line_paragraph("", &["b"; 12]);
        let blocks = format!("{filler}{table}{trailing}");
        let parts = package(&[("word/document.xml", body(&blocks, &section).as_bytes())]);
        let laid = laid_out(&parts, &faces).expect("it renders");
        assert_eq!(laid.pages.len(), 2, "the trailing text fills a second page");
        let page = &laid.pages[0];
        let second = 72.0 + 265.0 + 36.0;
        let rows: Vec<&Text> = text_items(page)
            .into_iter()
            .filter(|text| text.text != "a")
            .collect();
        assert!(!rows.is_empty(), "the table's text is drawn");
        assert!(
            rows.iter().all(|text| text.geometry.x_pt >= second - 0.5),
            "the table stands in the second column: {rows:?}"
        );
        assert!(
            rows.iter()
                .all(|text| { text.geometry.x_pt + text.width() <= second + 150.0 + 0.5 }),
            "the table's cells stay inside the narrower column"
        );
    }

    #[test]
    fn a_buffered_table_reaches_a_fresh_column_whole_in_a_continuous_section() {
        // The continuous section starts mid-page, where the table no longer fits the room left on
        // the page: it is kept whole and moved to a fresh column rather than cut between its rows.
        let faces = crate::test_support::font::uniform(
            "alpha beta gamma delta epsilon zeta eta theta a row-",
        );
        let section = unequal_two_column_section(&faces, 12);
        let first = section.replace(
            r#"<w:cols w:num="2" w:space="720" w:equalWidth="0"><w:col w:w="5300"/><w:col w:w="3000"/></w:cols>"#,
            "",
        );
        let after = section.replace("<w:sectPr>", r#"<w:sectPr><w:type w:val="continuous"/>"#);
        let filler = line_paragraph(&first, &["a"; 6]);
        let mut rows = String::new();
        for index in 0..8 {
            write!(
                rows,
                r"<w:tr><w:tc><w:p><w:r><w:t>row-{index}</w:t></w:r></w:p></w:tc></w:tr>"
            )
            .expect("a string is always writable");
        }
        let table = format!(r"<w:tbl>{rows}</w:tbl>");
        let blocks = format!("{filler}{table}");
        let parts = package(&[("word/document.xml", body(&blocks, &after).as_bytes())]);
        let laid = laid_out(&parts, &faces).expect("it renders");
        let second = 72.0 + 265.0 + 36.0;
        let mut placed: Vec<(usize, f64)> = Vec::new();
        for (index, page) in laid.pages.iter().enumerate() {
            for text in text_items(page) {
                if text.text.starts_with("row-") {
                    placed.push((index, text.geometry.x_pt));
                }
            }
        }
        assert_eq!(
            placed.len(),
            8,
            "every row of the table is drawn: {placed:?}"
        );
        assert!(
            placed.iter().all(|&(page, _)| page == placed[0].0),
            "the table stays on one page: {placed:?}"
        );
        assert!(
            placed
                .iter()
                .all(|&(_, x)| (x >= second - 0.5) == (placed[0].1 >= second - 0.5)),
            "the table stays in one column: {placed:?}"
        );
    }

    #[test]
    fn a_table_row_moved_to_a_narrower_column_is_laid_out_at_that_column_s_width() {
        let faces = crate::test_support::font::uniform(
            "alpha beta gamma delta epsilon zeta eta theta iota kappa lambda",
        );
        let section = unequal_two_column_section(&faces, 3);
        let row = |text: &str| {
            format!("<w:tr><w:tc><w:p><w:r><w:t>{text}</w:t></w:r></w:p></w:tc></w:tr>")
        };
        let table = format!(
            r"<w:tbl>{}{}{}{}{}</w:tbl>",
            row("a"),
            row("a"),
            row("a"),
            row("alpha beta gamma delta epsilon zeta eta theta iota kappa lambda"),
            row("b"),
        );
        let parts = package(&[("word/document.xml", body(&table, &section).as_bytes())]);
        let laid = laid_out(&parts, &faces).expect("it renders");
        let page = &laid.pages[0];
        let second = 72.0 + 265.0 + 36.0;
        let moved: Vec<&Text> = text_items(page)
            .into_iter()
            .filter(|text| text.text != "a" && text.text != "b")
            .collect();
        assert!(!moved.is_empty(), "the tall row is drawn");
        assert!(
            moved.iter().all(|text| text.geometry.x_pt >= second - 0.5),
            "the row moved to the second column: {moved:?}"
        );
        assert!(
            moved
                .iter()
                .all(|text| { text.geometry.x_pt + text.width() <= second + 150.0 + 0.5 }),
            "the moved row is laid out at the narrower column's width: {moved:?}"
        );
    }

    #[test]
    fn a_section_page_number_format_without_a_language_rule_falls_back_and_is_named() {
        let section = SECTION.replace(
            "<w:sectPr>",
            concat!(
                r#"<w:sectPr><w:pgNumType w:start="7" w:fmt="chineseCounting"/>"#,
                r#"<w:footerReference w:type="default" r:id="rIdFooter"/>"#,
            ),
        );
        let footer = concat!(
            r"<w:ftr><w:p><w:r><w:t>Page </w:t></w:r>",
            r#"<w:r><w:fldChar w:fldCharType="begin"/></w:r>"#,
            r"<w:r><w:instrText>PAGE</w:instrText></w:r>",
            r#"<w:r><w:fldChar w:fldCharType="separate"/></w:r>"#,
            r#"<w:r><w:fldChar w:fldCharType="end"/></w:r></w:p></w:ftr>"#,
        );
        let parts = package(&[
            (
                "word/document.xml",
                body(r"<w:p><w:r><w:t>Body</w:t></w:r></w:p>", &section).as_bytes(),
            ),
            (
                "word/_rels/document.xml.rels",
                relationships(&[("rIdFooter", "footer1.xml")]).as_bytes(),
            ),
            ("word/footer1.xml", footer.as_bytes()),
        ]);
        let laid = laid_out(&parts, Faces::carried()).expect("it renders");
        let page = &laid.pages[0];
        assert!(
            page.report.notes.iter().any(|note| {
                *note
                    == vocabulary().marks.format(
                        "render_page_number_fallback",
                        &[("format", "chineseCounting")],
                    )
            }),
            "the page names the format it could not write: {:?}",
            page.report.notes
        );
        assert!(
            lines_of(&page.items)
                .iter()
                .any(|line| line.text.contains("Page 7")),
            "the page prints the number in decimal: {:?}",
            lines_of(&page.items)
        );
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
            page.report.unshown.drawn(),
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
        assert_eq!(
            laid.pages[0]
                .report
                .unshown
                .count(UnshownKind::ShapeGeometry),
            1
        );
        assert_eq!(laid.pages[0].report.unshown.count(UnshownKind::Shape), 0);
        assert_eq!(laid.pages[0].report.unshown.count(UnshownKind::Picture), 0);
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
            .geometry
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
    fn a_rotated_shape_turns_its_text_s_picture_with_it() {
        let picture = crate::test_support::build::png();
        let shape = format!(
            concat!(
                r#"<wps:wsp><wps:spPr><a:xfrm rot="5400000"/>"#,
                r#"<a:prstGeom prst="rect"><a:avLst/></a:prstGeom></wps:spPr>"#,
                r"<wps:txbx><w:txbxContent><w:p><w:r>{}</w:r></w:p></w:txbxContent></wps:txbx>",
                r"</wps:wsp>",
            ),
            drawing("914400", "457200", "rIdMedia0")
        );
        let drawing = anchored_wps("", "914400", "457200", "914400", "914400", &shape);
        let blocks = format!(r"<w:p><w:r>{drawing}</w:r></w:p>");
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
        assert_eq!(pictures.len(), 1, "the shape's text draws its picture");
        assert!(
            (pictures[0].rotation_deg - 90.0).abs() < 0.01,
            "the picture turns with the shape's text: {}",
            pictures[0].rotation_deg
        );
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
            (text.geometry.size_pt - 20.0).abs() < 0.01,
            "the group scales the shape's text: {}",
            text.geometry.size_pt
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
        assert_eq!(page.report.unshown.count(UnshownKind::ShapeProperty), 0);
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
        assert_eq!(page.report.unshown.count(UnshownKind::ShapeProperty), 0);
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
        assert_eq!(page.report.unshown.count(UnshownKind::ShapeGeometry), 0);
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
        assert_eq!(page.report.unshown.count(UnshownKind::ShapeGeometry), 0);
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
    fn a_vml_picture_applies_its_crop_treatment_and_title() {
        let picture = crate::test_support::build::png();
        let blocks = concat!(
            r#"<w:p><w:r><w:pict><v:shape style="width:72pt;height:72pt">"#,
            r#"<v:imagedata r:id="rIdMedia0" o:title="Alt VML" cropleft="0.25" croptop="0.1" cropright="0.25" cropbottom="0.1" gain="0.5" blacklevel="0.25" grayscale="t"/>"#,
            r"</v:shape></w:pict></w:r></w:p>",
        );
        let parts = package(&[
            ("word/document.xml", body(blocks, SECTION).as_bytes()),
            (
                "word/_rels/document.xml.rels",
                relationships(&[("rIdMedia0", "media/picture.png")]).as_bytes(),
            ),
            ("word/media/picture.png", &picture),
        ]);
        let laid = laid_out(&parts, Faces::carried()).expect("it renders");
        let page = &laid.pages[0];
        let shapes = shapes_of(&page.items);
        let Fill::Picture {
            crop, treatment, ..
        } = &shapes[0].paths[0].fill
        else {
            panic!("the VML picture is a picture fill");
        };
        assert_eq!(crop, &Some([0.25, 0.1, 0.25, 0.1]));
        assert!(treatment.greyscale);
        assert_eq!(treatment.contrast, Some(-0.5));
        assert_eq!(treatment.brightness, Some(0.5));
        assert!(
            page.report
                .notes
                .iter()
                .any(|line| line.contains("Alt VML")),
            "{:?}",
            page.report.notes
        );
    }

    #[test]
    fn a_vml_picture_applies_shape_and_fill_opacity() {
        let picture = crate::test_support::build::png();
        let cases = [
            (
                r#"<v:shape style="width:72pt;height:72pt;opacity:0.5">"#,
                r#"<v:imagedata r:id="rIdMedia0"/>"#,
            ),
            (
                r#"<v:shape style="width:72pt;height:72pt">"#,
                r#"<v:fill opacity="0.5"/><v:imagedata r:id="rIdMedia0"/>"#,
            ),
        ];
        for (shape, child) in cases {
            let blocks =
                format!(r"<w:p><w:r><w:pict>{shape}{child}</v:shape></w:pict></w:r></w:p>");
            let parts = package(&[
                ("word/document.xml", body(&blocks, SECTION).as_bytes()),
                (
                    "word/_rels/document.xml.rels",
                    relationships(&[("rIdMedia0", "media/picture.png")]).as_bytes(),
                ),
                ("word/media/picture.png", &picture),
            ]);
            let laid = laid_out(&parts, Faces::carried()).expect("it renders");
            let shapes = shapes_of(&laid.pages[0].items);
            let Fill::Picture { alpha, .. } = &shapes[0].paths[0].fill else {
                panic!("the VML picture is a picture fill");
            };
            assert!((alpha - 0.5).abs() < 1e-9, "opacity is applied: {alpha}");
        }
    }

    #[test]
    fn a_malformed_crop_is_named_and_not_applied() {
        let picture = crate::test_support::build::png();
        let blocks = concat!(
            r#"<w:p><w:r><w:pict><v:shape style="width:72pt;height:72pt">"#,
            r#"<v:imagedata r:id="rIdMedia0" cropleft="0.6" cropright="0.4"/>"#,
            r"</v:shape></w:pict></w:r></w:p>",
        );
        let parts = package(&[
            ("word/document.xml", body(blocks, SECTION).as_bytes()),
            (
                "word/_rels/document.xml.rels",
                relationships(&[("rIdMedia0", "media/picture.png")]).as_bytes(),
            ),
            ("word/media/picture.png", &picture),
        ]);
        let laid = laid_out(&parts, Faces::carried()).expect("it renders");
        let page = &laid.pages[0];
        let shapes = shapes_of(&page.items);
        let Fill::Picture { crop, .. } = &shapes[0].paths[0].fill else {
            panic!("the VML picture is a picture fill");
        };
        assert_eq!(crop, &None, "the impossible crop is not applied");
        assert_eq!(
            page.report.unshown.count(UnshownKind::ShapeFill),
            1,
            "the malformed crop is named"
        );
    }

    #[test]
    fn a_vml_picture_reads_fixed_point_crop_and_opacity() {
        let picture = crate::test_support::build::png();
        let blocks = concat!(
            r#"<w:p><w:r><w:pict><v:shape style="width:72pt;height:72pt;opacity:52429f">"#,
            r#"<v:imagedata r:id="rIdMedia0" cropleft="32429f"/>"#,
            r"</v:shape></w:pict></w:r></w:p>",
        );
        let parts = package(&[
            ("word/document.xml", body(blocks, SECTION).as_bytes()),
            (
                "word/_rels/document.xml.rels",
                relationships(&[("rIdMedia0", "media/picture.png")]).as_bytes(),
            ),
            ("word/media/picture.png", &picture),
        ]);
        let laid = laid_out(&parts, Faces::carried()).expect("it renders");
        let shapes = shapes_of(&laid.pages[0].items);
        let Fill::Picture { crop, alpha, .. } = &shapes[0].paths[0].fill else {
            panic!("the VML picture is a picture fill");
        };
        let crop = crop.expect("the fixed-point crop is read");
        assert!((crop[0] - 32_429.0 / 65_536.0).abs() < 1e-9, "{crop:?}");
        assert!((alpha - 52_429.0 / 65_536.0).abs() < 1e-9, "{alpha}");
    }

    #[test]
    fn a_vml_group_draws_its_picture_children() {
        let picture = crate::test_support::build::png();
        let blocks = concat!(
            r#"<w:p><w:r><w:pict><v:group style="width:144pt;height:72pt" coordsize="144,72">"#,
            r#"<v:shape style="width:72pt;height:36pt"><v:imagedata r:id="rIdMedia0"/></v:shape>"#,
            r"</v:group></w:pict></w:r></w:p>",
        );
        let parts = package(&[
            ("word/document.xml", body(blocks, SECTION).as_bytes()),
            (
                "word/_rels/document.xml.rels",
                relationships(&[("rIdMedia0", "media/picture.png")]).as_bytes(),
            ),
            ("word/media/picture.png", &picture),
        ]);
        let laid = laid_out(&parts, Faces::carried()).expect("it renders");
        assert_eq!(pictures_of(&laid.pages[0].items).len(), 1);
        assert_eq!(laid.pages[0].report.unshown.count(UnshownKind::Picture), 0);
        assert_eq!(laid.pages[0].report.unshown.count(UnshownKind::Shape), 0);
    }

    #[test]
    fn a_vml_picture_inherits_its_shapetype_fill_and_opacity() {
        let picture = crate::test_support::build::png();
        let blocks = concat!(
            r#"<w:p><w:r><w:pict>"#,
            r##"<v:shapetype id="_x0000_t5"><v:fill color="#ff0000" fillopacity="50%"/></v:shapetype>"##,
            r##"<v:shape type="#_x0000_t5" style="width:72pt;height:36pt"><v:imagedata r:id="rIdMedia0"/></v:shape>"##,
            r"</w:pict></w:r></w:p>",
        );
        let parts = package(&[
            ("word/document.xml", body(blocks, SECTION).as_bytes()),
            (
                "word/_rels/document.xml.rels",
                relationships(&[("rIdMedia0", "media/picture.png")]).as_bytes(),
            ),
            ("word/media/picture.png", &picture),
        ]);
        let laid = laid_out(&parts, Faces::carried()).expect("it renders");
        let page = &laid.pages[0];
        assert_eq!(page.report.unshown.count(UnshownKind::ShapeFill), 1);
        let shapes = shapes_of(&page.items);
        let Fill::Picture { alpha, .. } = &shapes[0].paths[0].fill else {
            panic!("the VML picture is a picture fill");
        };
        assert!((alpha - 0.5).abs() < 1e-9, "{alpha}");
    }

    #[test]
    fn a_vml_vector_element_carrying_a_picture_draws_it_and_names_its_geometry() {
        let picture = crate::test_support::build::png();
        let blocks = concat!(
            r##"<w:p><w:r><w:pict><v:rect style="width:72pt;height:36pt" filled="t" fillcolor="#ff0000" path="m 0,0 l 10,0 x e">"##,
            r#"<v:imagedata r:id="rIdMedia0"/></v:rect></w:pict></w:r></w:p>"#,
        );
        let parts = package(&[
            ("word/document.xml", body(blocks, SECTION).as_bytes()),
            (
                "word/_rels/document.xml.rels",
                relationships(&[("rIdMedia0", "media/picture.png")]).as_bytes(),
            ),
            ("word/media/picture.png", &picture),
        ]);
        let laid = laid_out(&parts, Faces::carried()).expect("it renders");
        let page = &laid.pages[0];
        assert_eq!(pictures_of(&page.items).len(), 1);
        assert_eq!(page.report.unshown.count(UnshownKind::Shape), 0);
        assert_eq!(page.report.unshown.count(UnshownKind::ShapeGeometry), 1);
        assert_eq!(page.report.unshown.count(UnshownKind::ShapeFill), 1);
    }

    #[test]
    fn a_vml_text_box_shape_holding_a_picture_draws_both() {
        let picture = crate::test_support::build::png();
        let blocks = concat!(
            r#"<w:p><w:r><w:pict><v:shape style="width:72pt;height:36pt">"#,
            r#"<v:imagedata r:id="rIdMedia0"/><v:textbox><w:txbxContent><w:p><w:r><w:t>Inside</w:t></w:r></w:p></w:txbxContent></v:textbox>"#,
            r"</v:shape></w:pict></w:r></w:p>",
        );
        let parts = package(&[
            ("word/document.xml", body(blocks, SECTION).as_bytes()),
            (
                "word/_rels/document.xml.rels",
                relationships(&[("rIdMedia0", "media/picture.png")]).as_bytes(),
            ),
            ("word/media/picture.png", &picture),
        ]);
        let laid = laid_out(&parts, Faces::carried()).expect("it renders");
        let page = &laid.pages[0];
        assert_eq!(pictures_of(&page.items).len(), 1);
        assert!(
            page.items
                .iter()
                .any(|item| matches!(item, Item::Text(text) if text.text == "Inside"))
        );
    }

    #[test]
    fn a_vml_text_box_holding_a_picture_draws_it_once() {
        let picture = crate::test_support::build::png();
        let blocks = concat!(
            r#"<w:p><w:r><w:pict><v:shape style="width:72pt;height:72pt"><v:textbox><w:txbxContent>"#,
            r#"<w:p><w:r><w:pict><v:shape style="width:36pt;height:18pt"><v:imagedata r:id="rIdMedia0"/></v:shape></w:pict></w:r></w:p>"#,
            r"</w:txbxContent></v:textbox></v:shape></w:pict></w:r></w:p>",
        );
        let parts = package(&[
            ("word/document.xml", body(blocks, SECTION).as_bytes()),
            (
                "word/_rels/document.xml.rels",
                relationships(&[("rIdMedia0", "media/picture.png")]).as_bytes(),
            ),
            ("word/media/picture.png", &picture),
        ]);
        let laid = laid_out(&parts, Faces::carried()).expect("it renders");
        let page = &laid.pages[0];
        assert_eq!(pictures_of(&page.items).len(), 1);
        assert_eq!(page.report.unshown.count(UnshownKind::Picture), 0);
    }

    #[test]
    fn a_legacy_shape_keeps_its_own_picture_when_its_text_box_holds_a_chart() {
        let picture = crate::test_support::build::png();
        let blocks = format!(
            r#"<w:p><w:r><w:pict><v:shape style="width:72pt;height:36pt"><v:imagedata r:id="rIdMedia0"/><v:textbox><w:txbxContent>{}<w:p><w:r><w:t>Inside</w:t></w:r></w:p></w:txbxContent></v:textbox></v:shape></w:pict></w:r></w:p>"#,
            chart("rIdChart")
        );
        let rels = concat!(
            r#"<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships">"#,
            r#"<Relationship Id="rIdMedia0" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/image" Target="media/picture.png"/>"#,
            r#"<Relationship Id="rIdChart" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/chart" Target="charts/chart1.xml"/>"#,
            r"</Relationships>"
        );
        let parts = package(&[
            ("word/document.xml", body(&blocks, SECTION).as_bytes()),
            ("word/_rels/document.xml.rels", rels.as_bytes()),
            ("word/media/picture.png", &picture),
            ("word/charts/chart1.xml", b"<c:chartSpace/>"),
        ]);
        let laid = laid_out(&parts, Faces::carried()).expect("it renders");
        let page = &laid.pages[0];
        assert_eq!(pictures_of(&page.items).len(), 1);
        assert!(
            page.items
                .iter()
                .any(|item| matches!(item, Item::Text(text) if text.text == "Inside"))
        );
    }

    #[test]
    fn a_vml_group_text_box_keeps_its_text_when_its_content_holds_an_object() {
        let blocks = concat!(
            r#"<w:p><w:r><w:pict><v:group style="width:144pt;height:72pt" coordsize="144,72">"#,
            r#"<v:shape style="width:72pt;height:36pt"><w:txbxContent>"#,
            r#"<w:p><w:r><w:t>Boxed</w:t></w:r></w:p>"#,
            r#"<w:p><w:r><w:object><o:OLEObject r:id="rIdObject"/></w:object></w:r></w:p>"#,
            r#"</w:txbxContent></v:shape></v:group></w:pict></w:r></w:p>"#,
        );
        let parts = package(&[("word/document.xml", body(blocks, SECTION).as_bytes())]);
        let laid = laid_out(&parts, Faces::carried()).expect("it renders");
        let page = &laid.pages[0];
        assert!(
            page.items
                .iter()
                .any(|item| matches!(item, Item::Text(text) if text.text == "Boxed"))
        );
    }

    #[test]
    fn a_vml_picture_shapetype_rectangle_names_no_geometry_loss() {
        let picture = crate::test_support::build::png();
        let blocks = concat!(
            r#"<w:p><w:r><w:pict>"#,
            r##"<v:shapetype id="_x0000_t75" coordsize="21600,21600" o:spt="75" o:preferrelative="t" path="m@4@5l@4@11@9@11@9@5xe" filled="f" stroked="f"><v:stroke joinstyle="miter"/></v:shapetype>"##,
            r##"<v:shape type="#_x0000_t75" style="width:72pt;height:36pt"><v:imagedata r:id="rIdMedia0"/></v:shape>"##,
            r"</w:pict></w:r></w:p>",
        );
        let parts = package(&[
            ("word/document.xml", body(blocks, SECTION).as_bytes()),
            (
                "word/_rels/document.xml.rels",
                relationships(&[("rIdMedia0", "media/picture.png")]).as_bytes(),
            ),
            ("word/media/picture.png", &picture),
        ]);
        let laid = laid_out(&parts, Faces::carried()).expect("it renders");
        let page = &laid.pages[0];
        assert_eq!(pictures_of(&page.items).len(), 1);
        assert_eq!(page.report.unshown.count(UnshownKind::ShapeGeometry), 0);
    }

    #[test]
    fn a_vml_floating_picture_stands_at_its_anchor_and_wraps() {
        let picture = crate::test_support::build::png();
        let blocks = concat!(
            r#"<w:p><w:r><w:pict><v:shape style="position:absolute;margin-left:100pt;margin-top:50pt;width:72pt;height:36pt;mso-position-horizontal-relative:page;mso-position-vertical-relative:page">"#,
            r#"<v:imagedata r:id="rIdMedia0"/><w10:wrap type="square" side="right"/>"#,
            r"</v:shape></w:pict></w:r><w:r><w:t>Wrapped</w:t></w:r></w:p>",
        );
        let parts = package(&[
            ("word/document.xml", body(blocks, SECTION).as_bytes()),
            (
                "word/_rels/document.xml.rels",
                relationships(&[("rIdMedia0", "media/picture.png")]).as_bytes(),
            ),
            ("word/media/picture.png", &picture),
        ]);
        let laid = laid_out(&parts, Faces::carried()).expect("it renders");
        let pictures = pictures_of(&laid.pages[0].items);
        assert_eq!(pictures.len(), 1);
        assert!((pictures[0].x_pt - 100.0).abs() < 0.01, "{:?}", pictures[0]);
        assert!((pictures[0].y_pt - 50.0).abs() < 0.01, "{:?}", pictures[0]);
        let text = laid.pages[0]
            .items
            .iter()
            .find_map(|item| match item {
                Item::Text(text) if text.text == "Wrapped" => Some(text),
                _ => None,
            })
            .expect("the wrapped text is drawn");
        assert!(text.geometry.x_pt >= 171.9, "{}", text.geometry.x_pt);
    }

    #[test]
    fn a_vml_wrap_side_and_distance_place_text_beside_the_picture() {
        let picture = crate::test_support::build::png();
        let blocks = concat!(
            r#"<w:p><w:r><w:pict><v:shape style="position:absolute;margin-left:100pt;margin-top:50pt;width:72pt;height:36pt;mso-wrap-distance-right:10pt;mso-position-horizontal-relative:page;mso-position-vertical-relative:page">"#,
            r#"<v:imagedata r:id="rIdMedia0"/><w10:wrap type="square" side="right"/>"#,
            r"</v:shape></w:pict></w:r><w:r><w:t>Text beside the picture wraps on its right side.</w:t></w:r></w:p>",
        );
        let parts = package(&[
            ("word/document.xml", body(blocks, SECTION).as_bytes()),
            (
                "word/_rels/document.xml.rels",
                relationships(&[("rIdMedia0", "media/picture.png")]).as_bytes(),
            ),
            ("word/media/picture.png", &picture),
        ]);
        let laid = laid_out(&parts, Faces::carried()).expect("it renders");
        let text = laid.pages[0]
            .items
            .iter()
            .find_map(|item| match item {
                Item::Text(text) if text.text == "Text" => Some(text),
                _ => None,
            })
            .expect("the paragraph's text is drawn");
        assert!(
            text.geometry.x_pt >= 181.9,
            "the wrap distance keeps the text right of the picture: {}",
            text.geometry.x_pt
        );
    }

    #[test]
    fn a_vml_floating_picture_uses_its_alignment_and_relative_base() {
        let picture = crate::test_support::build::png();
        let blocks = concat!(
            r#"<w:p><w:r><w:pict><v:shape style="position:absolute;width:72pt;height:36pt;mso-position-horizontal:center;mso-position-horizontal-relative:margin;mso-position-vertical:bottom;mso-position-vertical-relative:margin">"#,
            r#"<v:imagedata r:id="rIdMedia0"/></v:shape></w:pict></w:r></w:p>"#,
            r#"<w:p><w:r><w:pict><v:shape style="position:absolute;width:72pt;height:36pt;mso-position-horizontal:right;mso-position-horizontal-relative:text;mso-position-vertical:top;mso-position-vertical-relative:page">"#,
            r#"<v:imagedata r:id="rIdMedia0"/></v:shape></w:pict></w:r></w:p>"#,
        );
        let parts = package(&[
            ("word/document.xml", body(blocks, SECTION).as_bytes()),
            (
                "word/_rels/document.xml.rels",
                relationships(&[("rIdMedia0", "media/picture.png")]).as_bytes(),
            ),
            ("word/media/picture.png", &picture),
        ]);
        let laid = laid_out(&parts, Faces::carried()).expect("it renders");
        let pictures = pictures_of(&laid.pages[0].items);
        assert_eq!(pictures.len(), 2, "{pictures:?}");
        let page_width = 11906.0 / 20.0;
        let page_height = 16838.0 / 20.0;
        let margin = 72.0;
        let across = page_width - 2.0 * margin;
        let down = page_height - 2.0 * margin;
        let expected_x = margin + (across - 72.0) / 2.0;
        let expected_y = margin + down - 36.0;
        assert!(
            (pictures[0].x_pt - expected_x).abs() < 0.01,
            "{:?}",
            pictures[0]
        );
        assert!(
            (pictures[0].y_pt - expected_y).abs() < 0.01,
            "{:?}",
            pictures[0]
        );
        let expected_text_x = margin + across - 72.0;
        assert!(
            (pictures[1].x_pt - expected_text_x).abs() < 0.01,
            "{:?}",
            pictures[1]
        );
        assert!((pictures[1].y_pt).abs() < 0.01, "{:?}", pictures[1]);
    }

    #[test]
    fn a_vml_floating_picture_defaults_to_text_and_reads_margin_bases() {
        let picture = crate::test_support::build::png();
        let blocks = concat!(
            r#"<w:p><w:r><w:pict><v:shape style="position:absolute;margin-left:10pt;margin-top:20pt;width:72pt;height:36pt">"#,
            r#"<v:imagedata r:id="rIdMedia0"/></v:shape></w:pict></w:r></w:p>"#,
            r#"<w:p><w:r><w:pict><v:shape style="position:absolute;width:72pt;height:36pt;mso-position-horizontal:right;mso-position-horizontal-relative:right-margin;mso-position-vertical:top;mso-position-vertical-relative:top-margin">"#,
            r#"<v:imagedata r:id="rIdMedia0"/></v:shape></w:pict></w:r></w:p>"#,
        );
        let parts = package(&[
            ("word/document.xml", body(blocks, SECTION).as_bytes()),
            (
                "word/_rels/document.xml.rels",
                relationships(&[("rIdMedia0", "media/picture.png")]).as_bytes(),
            ),
            ("word/media/picture.png", &picture),
        ]);
        let laid = laid_out(&parts, Faces::carried()).expect("it renders");
        let pictures = pictures_of(&laid.pages[0].items);
        assert_eq!(pictures.len(), 2, "{pictures:?}");
        let margin = 72.0;
        let page_width = 11906.0 / 20.0;
        assert!(
            (pictures[0].x_pt - (margin + 10.0)).abs() < 0.01,
            "{:?}",
            pictures[0]
        );
        assert!(
            (pictures[0].y_pt - (margin + 20.0)).abs() < 0.01,
            "{:?}",
            pictures[0]
        );
        assert!(
            (pictures[1].x_pt - (page_width - margin - 72.0)).abs() < 0.01,
            "{:?}",
            pictures[1]
        );
        assert!(
            (pictures[1].y_pt - margin).abs() < 0.01,
            "{:?}",
            pictures[1]
        );
    }

    #[test]
    fn a_vml_picture_with_paint_and_effect_markup_is_drawn_and_names_them() {
        let picture = crate::test_support::build::png();
        let markup = concat!(
            r##"filled="t" fillcolor="#ff0000" stroked="t" strokecolor="#0000ff">"##,
            r##"<v:stroke color="#0000ff" weight="2pt"/><v:shadow on="t" offset="4pt,3pt" color="#000000"/>"##,
            r##"<v:glow/><v:softedge/><v:imagedata r:id="rIdMedia0"/>"##,
        );
        let top = format!(
            r#"<w:p><w:r><w:pict><v:shape style="width:72pt;height:72pt" {markup}</v:shape></w:pict></w:r></w:p>"#
        );
        let grouped = format!(
            r#"<w:p><w:r><w:pict><v:group style="width:144pt;height:72pt" coordsize="144,72"><v:shape style="width:72pt;height:36pt" {markup}</v:shape></v:group></w:pict></w:r></w:p>"#
        );
        for blocks in [top, grouped] {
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
            assert_eq!(pictures_of(&page.items).len(), 1, "{blocks}");
            assert_eq!(page.report.unshown.count(UnshownKind::Shape), 0, "{blocks}");
            assert_eq!(
                page.report.unshown.count(UnshownKind::ShapeOutline),
                1,
                "{blocks}"
            );
            assert_eq!(
                page.report.unshown.count(UnshownKind::PictureEffect),
                3,
                "{blocks}"
            );
            assert_eq!(
                page.report.unshown.count(UnshownKind::ShapeFill),
                1,
                "{blocks}"
            );
        }
    }

    #[test]
    fn a_vml_picture_reads_bilevel_and_chromakey() {
        let picture = crate::test_support::build::png();
        let blocks = concat!(
            r#"<w:p><w:r><w:pict><v:shape style="width:72pt;height:72pt">"#,
            r##"<v:imagedata r:id="rIdMedia0" bilevel="t" chromakey="#ff0000"/>"##,
            r"</v:shape></w:pict></w:r></w:p>",
        );
        let parts = package(&[
            ("word/document.xml", body(blocks, SECTION).as_bytes()),
            (
                "word/_rels/document.xml.rels",
                relationships(&[("rIdMedia0", "media/picture.png")]).as_bytes(),
            ),
            ("word/media/picture.png", &picture),
        ]);
        let laid = laid_out(&parts, Faces::carried()).expect("it renders");
        let shapes = shapes_of(&laid.pages[0].items);
        let Fill::Picture { treatment, .. } = &shapes[0].paths[0].fill else {
            panic!("the VML picture is a picture fill");
        };
        assert_eq!(treatment.bi_level, Some(0.5));
        let change = treatment
            .change
            .as_ref()
            .expect("chromakey changes a colour");
        assert!((change.from.colour[0] - 1.0).abs() < 1e-9);
        assert_eq!(change.to.alpha, 0.0);
        assert!(change.use_alpha);
    }

    #[test]
    fn a_malformed_vml_picture_margin_and_wrap_distance_are_named_once() {
        let picture = crate::test_support::build::png();
        let blocks = concat!(
            r#"<w:p><w:r><w:pict><v:shape style="position:absolute;margin-left:bad;margin-top:bad;mso-wrap-distance-left:bad;width:72pt;height:36pt">"#,
            r#"<v:imagedata r:id="rIdMedia0"/></v:shape></w:pict></w:r></w:p>"#,
        );
        let parts = package(&[
            ("word/document.xml", body(blocks, SECTION).as_bytes()),
            (
                "word/_rels/document.xml.rels",
                relationships(&[("rIdMedia0", "media/picture.png")]).as_bytes(),
            ),
            ("word/media/picture.png", &picture),
        ]);
        let laid = laid_out(&parts, Faces::carried()).expect("it renders");
        let page = &laid.pages[0];
        assert_eq!(page.report.unshown.count(UnshownKind::ShapeProperty), 1);
        assert_eq!(pictures_of(&page.items).len(), 1);
    }

    #[test]
    fn a_malformed_vml_picture_rotation_is_named_once() {
        let picture = crate::test_support::build::png();
        let blocks = concat!(
            r#"<w:p><w:r><w:pict><v:shape style="width:72pt;height:72pt;rotation:bogus">"#,
            r#"<v:imagedata r:id="rIdMedia0"/></v:shape></w:pict></w:r></w:p>"#,
        );
        let parts = package(&[
            ("word/document.xml", body(blocks, SECTION).as_bytes()),
            (
                "word/_rels/document.xml.rels",
                relationships(&[("rIdMedia0", "media/picture.png")]).as_bytes(),
            ),
            ("word/media/picture.png", &picture),
        ]);
        let laid = laid_out(&parts, Faces::carried()).expect("it renders");
        assert_eq!(
            laid.pages[0]
                .report
                .unshown
                .count(UnshownKind::ShapeProperty),
            1
        );
        assert_eq!(pictures_of(&laid.pages[0].items).len(), 1);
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
        assert_eq!(page.report.unshown.count(UnshownKind::ShapeOutline), 0);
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
        assert_eq!(page.report.unshown.count(UnshownKind::ShapeFill), 0);
        assert_eq!(page.report.unshown.count(UnshownKind::ShapeOutline), 0);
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
        assert_eq!(page.report.unshown.count(UnshownKind::ShapeFill), 0);
        assert_eq!(page.report.unshown.count(UnshownKind::ShapeOutline), 0);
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
        assert_eq!(page.report.unshown.count(UnshownKind::ShapeFill), 0);
        assert_eq!(page.report.unshown.count(UnshownKind::ShapeOutline), 0);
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
        assert_eq!(page.report.unshown.count(UnshownKind::ShapeFill), 1);
        assert_eq!(page.report.unshown.count(UnshownKind::ShapeOutline), 1);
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
        assert_eq!(page.report.unshown.count(UnshownKind::ShapeProperty), 1);
        assert_eq!(page.report.unshown.count(UnshownKind::ShapeFill), 0);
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
        assert_eq!(page.report.unshown.count(UnshownKind::ShapeProperty), 1);
        assert_eq!(page.report.unshown.count(UnshownKind::ShapeFill), 0);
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
        assert_eq!(page.report.unshown.count(UnshownKind::ShapeOutline), 0);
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
        assert_eq!(page.report.unshown.count(UnshownKind::ShapeEffect), 0);
        let shapes = shapes_of(&page.items);
        assert_eq!(shapes.len(), 1, "{shapes:?}");
        assert!(matches!(
            shapes[0].effects.as_slice(),
            [Effect::Shadow { .. }]
        ));
    }

    #[test]
    fn explicit_default_effect_scales_and_reflection_defaults_are_not_losses() {
        let shape = |effects: &str| {
            format!(
                concat!(
                    r#"<wps:wsp><wps:spPr><a:prstGeom prst="rect"><a:avLst/></a:prstGeom>"#,
                    r#"<a:solidFill><a:srgbClr val="00FF00"/></a:solidFill>"#,
                    r#"<a:effectLst>{effects}</a:effectLst></wps:spPr></wps:wsp>"#,
                ),
                effects = effects
            )
        };
        let defaults = concat!(
            r#"<a:outerShdw sx="100000" sy="100000" blurRad="0" kx="0" ky="0">"#,
            r#"<a:srgbClr val="000000"/></a:outerShdw>"#,
            r#"<a:reflection sx="100000" sy="100000" algn="tl" fadeDir="5400000"/>"#,
        );
        let drawing = anchored_wps("", "914400", "457200", "0", "0", &shape(defaults));
        let laid = laid_out(
            &alone(&format!("<w:p><w:r>{drawing}</w:r></w:p>")),
            Faces::carried(),
        )
        .expect("it renders");
        assert_eq!(
            laid.pages[0].report.unshown.count(UnshownKind::ShapeEffect),
            0
        );
        assert_eq!(shapes_of(&laid.pages[0].items)[0].effects.len(), 2);

        let scaled = concat!(
            r#"<a:outerShdw sx="50%" sy="100000">"#,
            r#"<a:srgbClr val="000000"/></a:outerShdw>"#,
        );
        let drawing = anchored_wps("", "914400", "457200", "0", "0", &shape(scaled));
        let laid = laid_out(
            &alone(&format!("<w:p><w:r>{drawing}</w:r></w:p>")),
            Faces::carried(),
        )
        .expect("it renders");
        assert_eq!(
            laid.pages[0].report.unshown.count(UnshownKind::ShapeEffect),
            1
        );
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
        assert_eq!(page.report.unshown.count(UnshownKind::ShapeOutline), 0);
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
        assert!(
            laid.pages[0]
                .report
                .unshown
                .count(UnshownKind::ShapeOutline)
                > 0
        );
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
        assert_eq!(page.report.unshown.count(UnshownKind::ShapeProperty), 0);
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
        assert_eq!(page.report.unshown.count(UnshownKind::ShapeEffect), 0);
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
                page.report.unshown.count(UnshownKind::ShapeEffect),
                1,
                "{shadow}: {:?}",
                page.report.unshown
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
        assert_eq!(page.report.unshown.count(UnshownKind::ShapeGeometry), 1);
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
        assert_eq!(page.report.unshown.count(UnshownKind::ShapeGeometry), 1);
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
        assert_eq!(page.report.unshown.count(UnshownKind::ShapeProperty), 1);
        assert_eq!(page.report.unshown.count(UnshownKind::ShapeFill), 1);
        assert_eq!(page.report.unshown.count(UnshownKind::ShapeGeometry), 0);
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
            r#"margin-top:72pt;mso-position-horizontal-relative:page;mso-position-vertical-relative:page;width:80pt;height:40pt;rotation:90;flip:x;z-index:-1" "#,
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
        assert_eq!(page.report.unshown.drawn(), Vec::<String>::new());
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
        assert_eq!(
            laid.pages[0].report.unshown.count(UnshownKind::MissingPart),
            1
        );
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
        assert_eq!(laid.pages[0].report.unshown.drawn(), Vec::<String>::new());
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
    fn a_header_page_count_that_grows_pushes_the_body_and_settles_the_page_count() {
        let section = concat!(
            r#"<w:sectPr><w:headerReference w:type="default" r:id="rIdHeader"/>"#,
            r#"<w:pgSz w:w="11906" w:h="16838"/>"#,
            r#"<w:pgMar w:top="720" w:right="1440" w:bottom="1440" w:left="1440""#,
            r#" w:header="1000" w:footer="708"/></w:sectPr>"#,
        );
        let mut blocks = String::new();
        for _ in 0..9 {
            blocks.push_str(r#"<w:p><w:r><w:br w:type="page"/></w:r></w:p>"#);
        }
        for line in 0..58 {
            write!(
                blocks,
                r#"<w:p><w:pPr><w:spacing w:before="0" w:after="0" w:line="240" w:lineRule="exact"/></w:pPr><w:r><w:t>line {line}</w:t></w:r></w:p>"#
            )
            .expect("a string is always writable");
        }
        let size = r#"<w:rPr><w:sz w:val="40"/></w:rPr>"#;
        let header = format!(
            r#"<w:hdr><w:p><w:pPr><w:spacing w:before="0" w:after="0"/></w:pPr>
             <w:r>{size}<w:t>{} of </w:t></w:r>
             <w:r>{size}<w:fldChar w:fldCharType="begin"/></w:r>
             <w:r>{size}<w:instrText>NUMPAGES</w:instrText></w:r>
             <w:r>{size}<w:fldChar w:fldCharType="separate"/></w:r>
             <w:r>{size}<w:fldChar w:fldCharType="end"/></w:r></w:p></w:hdr>"#,
            "x".repeat(41)
        );
        let parts = package(&[
            ("word/document.xml", body(&blocks, section).as_bytes()),
            (
                "word/_rels/document.xml.rels",
                relationships(&[("rIdHeader", "header1.xml")]).as_bytes(),
            ),
            ("word/header1.xml", header.as_bytes()),
        ]);
        let laid = laid_out(&parts, Faces::carried()).expect("it renders");
        assert_eq!(laid.pages.len(), 11);
        let header_text: String = laid.pages[10]
            .items
            .iter()
            .filter_map(|item| match item {
                Item::Text(text) => Some(text.text.as_str()),
                _ => None,
            })
            .collect();
        assert!(
            header_text.contains("of11"),
            "the last page's header states the settled total: {header_text:?}"
        );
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
    fn a_background_is_drawn_behind_a_displayed_page_and_named_otherwise() {
        let blocks = concat!(
            r"<w:p><w:r><w:t>One</w:t></w:r></w:p>",
            r#"<w:p><w:r><w:br w:type="page"/></w:r></w:p>"#,
            r"<w:p><w:r><w:t>Two</w:t></w:r></w:p>",
        );
        let settings = r"<w:settings><w:displayBackgroundShape/></w:settings>";
        let cases = [
            (true, r#"<w:background w:color="00FF00"/>"#, true, 0, false),
            (
                false,
                r#"<w:background w:color="00FF00"/>"#,
                false,
                1,
                false,
            ),
            (
                true,
                r#"<w:background w:color="00FF00"><w:drawing/></w:background>"#,
                true,
                0,
                true,
            ),
            (true, r#"<w:background w:color="ZZZZZZ"/>"#, false, 1, false),
            (true, r#"<w:background w:color="auto"/>"#, false, 1, false),
            (
                true,
                r#"<w:background w:themeColor="accent1"/>"#,
                false,
                1,
                false,
            ),
            (
                true,
                r"<w:background><w:pict/></w:background>",
                false,
                1,
                false,
            ),
            (
                true,
                r#"<w:background w:color="00FF00"><w:pict/></w:background>"#,
                true,
                0,
                true,
            ),
            (true, r"<w:background/>", false, 0, false),
        ];
        for (displayed, background, filled, named, form_named) in cases {
            let document = format!(
                "<w:document{}>{background}<w:body>{blocks}{SECTION}</w:body></w:document>",
                missing("")
            );
            let parts = if displayed {
                package(&[
                    ("word/document.xml", document.as_bytes()),
                    ("word/settings.xml", settings.as_bytes()),
                ])
            } else {
                package(&[("word/document.xml", document.as_bytes())])
            };
            let laid = laid_out(&parts, Faces::carried()).expect("it renders");
            assert_eq!(laid.pages.len(), 2);
            for page in &laid.pages {
                let rule = page.items.first().and_then(|item| match item {
                    Item::Rule(rule) => Some(rule),
                    _ => None,
                });
                if filled {
                    let rule = rule.expect("the background fill stands first");
                    assert!(
                        rule.colour[0].abs() < 0.01
                            && (rule.colour[1] - 1.0).abs() < 0.01
                            && rule.colour[2].abs() < 0.01,
                        "the fill is the stated colour: {:?}",
                        rule.colour
                    );
                    assert!(rule.x_pt.abs() < 0.01, "the fill starts at the left edge");
                    assert!(rule.y_pt.abs() < 0.01, "the fill starts at the top edge");
                    assert!(
                        (rule.width_pt - page.geometry.width_pt).abs() < 0.01,
                        "the fill spans the page's width"
                    );
                    assert!(
                        (rule.height_pt - page.geometry.height_pt).abs() < 0.01,
                        "the fill spans the page's height"
                    );
                } else {
                    assert!(rule.is_none(), "no background fill is drawn");
                }
                assert_eq!(page.report.unshown.count(UnshownKind::Background), named);
                assert_eq!(
                    page.report
                        .stated
                        .iter()
                        .any(|line| line.contains("background states a form")),
                    form_named
                );
            }
        }
    }

    #[test]
    fn a_header_taller_than_the_top_margin_pushes_the_body_below_it() {
        let section = SECTION.replace(
            "<w:sectPr>",
            r#"<w:sectPr><w:headerReference w:type="default" r:id="rIdHeader"/>"#,
        );
        let header = format!(
            "<w:hdr>{}</w:hdr>",
            (0..6)
                .map(|line| one_line(&format!("Head {line}")))
                .collect::<String>()
        );
        let parts = package(&[
            (
                "word/document.xml",
                body(&one_line("Body"), &section).as_bytes(),
            ),
            (
                "word/_rels/document.xml.rels",
                relationships(&[("rIdHeader", "header1.xml")]).as_bytes(),
            ),
            ("word/header1.xml", header.as_bytes()),
        ]);
        let laid = laid_out(&parts, Faces::carried()).expect("it renders");
        let lines = lines_of(&laid.pages[0].items);
        let body = lines
            .iter()
            .find(|line| line.text == "Body")
            .expect("the body is drawn");
        let last = lines
            .iter()
            .rev()
            .find(|line| line.text.starts_with("Head"))
            .expect("the header is drawn");
        assert!(
            body.y_pt > last.y_pt,
            "the body starts below the header: {} and {}",
            body.y_pt,
            last.y_pt
        );
        let expected = 72.0_f64.max(708.0 / 20.0 + 6.0 * default_line_height());
        assert!(
            body.y_pt > expected,
            "the header pushes the body past the top margin: {} and {expected}",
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
            !lines.iter().any(|line| line.contains("embedded drawing")),
            "the preview is the page's picture, not a document-level drawing: {lines:?}"
        );
        assert_eq!(
            laid.pages[0].report.unshown.count(UnshownKind::Picture),
            1,
            "the preview is a picture the page cannot draw: {:?}",
            laid.pages[0].report.unshown.drawn()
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
        assert_eq!(laid.pages[0].report.unshown.drawn(), Vec::<String>::new());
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
        assert_eq!(
            laid.pages[0].report.unshown.count(UnshownKind::MissingPart),
            1
        );
        assert_eq!(laid.pages[0].report.unshown.count(UnshownKind::Shape), 0);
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
        assert_eq!(
            dropped.pages[0].report.unshown.count(UnshownKind::Picture),
            1,
            "the nested frame's picture is named on its page: {:?}",
            dropped.pages[0].report.unshown.drawn()
        );
        assert_eq!(
            dropped.pages[0].report.unshown.count(UnshownKind::Drawing),
            0
        );

        // The same frame with the object's preview a vector: the enclosing preview is the object's
        // and is skipped, and the nested raster is drawn. A census that clears its state when it
        // leaves an owner rather than when it enters one loses the enclosing preview to the nested
        // owner and counts it as a drawing.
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
        assert_eq!(
            taken.pages[0].report.unshown.count(UnshownKind::Picture),
            0,
            "the nested raster draws and the object's preview is the object's: {:?}",
            taken.pages[0].report.unshown.drawn()
        );
        assert_eq!(taken.pages[0].report.unshown.count(UnshownKind::Drawing), 0);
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
    fn a_drawing_the_body_names_twice_is_named_on_its_page() {
        // Two drawings place the same vector part the package holds: each picture the page cannot
        // draw is named on the page that holds it, and the part is no document-level line.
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
            laid.pages[0].report.unshown.count(UnshownKind::Picture),
            1,
            "one undrawable picture is one loss on its page"
        );
        assert!(
            laid.unshown.is_empty(),
            "a placed part is not a document-level line: {:?}",
            laid.unshown
        );
    }

    #[test]
    fn a_vector_drawing_named_by_two_anchors_is_named_on_its_page() {
        // Both anchors place the same vector part the package holds: the page names the pictures it
        // cannot draw, and the census does not count the placed part again.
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
        assert_eq!(laid.pages[0].report.unshown.count(UnshownKind::Picture), 1);
        assert!(
            laid.unshown.is_empty(),
            "a placed part is not a document-level line: {:?}",
            laid.unshown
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
            laid.pages[0].report.unshown.drawn(),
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
        assert_eq!(laid.pages[0].report.unshown.drawn(), Vec::<String>::new());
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
        assert_eq!(laid.pages[0].report.unshown.count(UnshownKind::Link), 1);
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
        assert_eq!(laid.pages[0].report.unshown.drawn(), Vec::<String>::new());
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
        assert_eq!(laid.pages[0].report.unshown.count(UnshownKind::Picture), 1);
        assert_eq!(laid.pages[0].report.unshown.count(UnshownKind::Shape), 0);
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
        assert_eq!(laid.pages[0].report.unshown.count(UnshownKind::Link), 1);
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
        assert_eq!(laid.pages[0].report.unshown.count(UnshownKind::Link), 0);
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
        assert_eq!(laid.pages[0].report.unshown.count(UnshownKind::Link), 1);
        assert_eq!(pictures_of(&laid.pages[0].items).len(), 1);
    }

    /// Every text run the page holds, in paint order.
    fn text_items(page: &Page) -> Vec<&Text> {
        page.items
            .iter()
            .filter_map(|item| match item {
                Item::Text(text) => Some(text),
                _ => None,
            })
            .collect()
    }

    /// Every rule the page holds, in paint order.
    fn rule_items(page: &Page) -> Vec<&Rule> {
        page.items
            .iter()
            .filter_map(|item| match item {
                Item::Rule(rule) => Some(rule),
                _ => None,
            })
            .collect()
    }

    /// The horizontal spans the page's rules cover, left to right.
    fn rule_spans(page: &Page) -> Vec<(f64, f64)> {
        let mut spans: Vec<(f64, f64)> = rule_items(page)
            .iter()
            .map(|rule| (rule.x_pt, rule.x_pt + rule.width_pt))
            .collect();
        spans.sort_by(|one, other| one.0.total_cmp(&other.0));
        spans
    }

    /// Assert no two of `spans` paint over one another.
    fn assert_disjoint(spans: &[(f64, f64)], what: &str) {
        for pair in spans.windows(2) {
            assert!(
                pair[1].0 >= pair[0].1 - 0.01,
                "{what}: the dashes do not paint over one another: {:?} over {:?}",
                pair[0],
                pair[1]
            );
        }
    }

    /// Assert that `spans` cover `[left, right]` with no gap wider than `gap`.
    fn assert_covers(spans: &[(f64, f64)], left: f64, right: f64, gap: f64, what: &str) {
        let mut reach = left;
        for &(start, end) in spans {
            assert!(
                start <= reach + gap,
                "{what}: the decoration leaves no gap: {start} after {reach}"
            );
            reach = reach.max(end);
        }
        assert!(
            reach >= right - 0.5,
            "{what}: the decoration reaches the end: {reach} against {right}"
        );
    }

    /// The vertical span of the column separator drawn at `x`, when the page draws one.
    fn separator_span(page: &Page, x: f64) -> Option<(f64, f64)> {
        page.items.iter().find_map(|item| match item {
            Item::Shape(shape) => shape.paths.iter().find_map(|path| {
                let mut left = f64::INFINITY;
                let mut right = f64::NEG_INFINITY;
                let mut top = f64::INFINITY;
                let mut bottom = f64::NEG_INFINITY;
                for segment in &path.segments {
                    let (px, py) = match *segment {
                        page::PathSegment::Move(px, py)
                        | page::PathSegment::Line(px, py)
                        | page::PathSegment::Curve(_, _, _, _, px, py) => (px, py),
                    };
                    left = left.min(px);
                    right = right.max(px);
                    top = top.min(py);
                    bottom = bottom.max(py);
                }
                ((f64::midpoint(left, right) - x).abs() < 0.5).then_some((top, bottom))
            }),
            _ => None,
        })
    }

    /// One single-line paragraph holding `text`.
    fn one_line(text: &str) -> String {
        format!("<w:p><w:r><w:t>{text}</w:t></w:r></w:p>")
    }

    /// One paragraph with `properties` in its `w:pPr` and text split by line breaks.
    fn line_paragraph(properties: &str, lines: &[&str]) -> String {
        let mut out = format!("<w:p><w:pPr>{properties}</w:pPr><w:r>");
        for (at, text) in lines.iter().enumerate() {
            if at > 0 {
                out.push_str("<w:br/>");
            }
            write!(out, "<w:t>{text}</w:t>").expect("a string is always writable");
        }
        out.push_str("</w:r></w:p>");
        out
    }

    /// The height of one default Word line, in points.
    fn default_line_height() -> f64 {
        let metrics = Faces::carried().metrics(&Named::default(), "Alpha", false, false, 10.0);
        word_line_height(metrics)
    }

    /// A section whose body holds `lines` default lines and a little to spare.
    fn section_of_lines(lines: usize) -> String {
        let body = f64::from(u32::try_from(lines).expect("a page holds a handful of lines"))
            * default_line_height()
            + 0.5;
        let height = format!("{:.0}", (body + 144.0) * 20.0);
        format!(
            r#"<w:sectPr><w:pgSz w:w="11906" w:h="{height}"/><w:pgMar w:top="1440" w:right="1440" w:bottom="1440" w:left="1440" w:header="708" w:footer="708"/></w:sectPr>"#
        )
    }

    /// The standard section with two columns `first` and `second` twips wide.
    fn unequal_columns(first: u32, second: u32) -> String {
        SECTION.replace(
            "</w:sectPr>",
            &format!(
                r#"<w:cols w:num="2" w:space="720" w:equalWidth="0"><w:col w:w="{first}"/><w:col w:w="{second}"/></w:cols></w:sectPr>"#
            ),
        )
    }

    /// A two-column section with unequal columns whose body holds `lines` lines of `faces` and a
    /// little to spare.
    fn unequal_two_column_section(faces: &Faces, lines: usize) -> String {
        unequal_two_column_section_with(faces, lines, 5300, 3000)
    }

    /// A two-column section whose columns are `first` and `second` twips wide and whose body holds
    /// `lines` lines of `faces` and a little to spare.
    fn unequal_two_column_section_with(
        faces: &Faces,
        lines: usize,
        first: u32,
        second: u32,
    ) -> String {
        let metrics = faces.metrics(&Named::default(), "a", false, false, 10.0);
        let body = f64::from(u32::try_from(lines).expect("a page holds a handful of lines"))
            * word_line_height(metrics)
            + 0.5;
        let height = format!("{:.0}", (body + 144.0) * 20.0);
        format!(
            r#"<w:sectPr><w:pgSz w:w="11906" w:h="{height}"/><w:pgMar w:top="1440" w:right="1440" w:bottom="1440" w:left="1440" w:header="708" w:footer="708"/><w:cols w:num="2" w:space="720" w:equalWidth="0"><w:col w:w="{first}"/><w:col w:w="{second}"/></w:cols></w:sectPr>"#
        )
    }

    /// `first..=last` numbered words separated by spaces.
    fn numbered_words(first: usize, last: usize) -> String {
        let mut words = String::new();
        for index in first..=last {
            let _ = write!(words, "w{index} ");
        }
        words
    }

    /// A two-column table whose 600 numbered words surround a NUMPAGES field, with `properties`
    /// in the paragraph's `w:pPr` and `middle` between the first words and the field.
    fn page_count_named_remainder(faces: &Faces, properties: &str, middle: &str) -> Laid {
        let two = unequal_two_column_section_with(faces, 20, 5300, 3000);
        let runs = format!(
            concat!(
                r#"<w:pPr>{properties}</w:pPr>"#,
                r#"<w:r><w:t xml:space="preserve">{before}</w:t></w:r>"#,
                "{middle}",
                r#"<w:r><w:fldChar w:fldCharType="begin"/></w:r>"#,
                r"<w:r><w:instrText>NUMPAGES</w:instrText></w:r>",
                r#"<w:r><w:fldChar w:fldCharType="separate"/></w:r>"#,
                r#"<w:r><w:fldChar w:fldCharType="end"/></w:r>"#,
                r#"<w:r><w:t xml:space="preserve">{after}</w:t></w:r>"#,
            ),
            properties = properties,
            before = numbered_words(1, 226),
            middle = middle,
            after = numbered_words(227, 600),
        );
        let table = format!(r"<w:tbl><w:tr><w:tc><w:p>{runs}</w:p></w:tc></w:tr></w:tbl>");
        let parts = package(&[("word/document.xml", body(&table, &two).as_bytes())]);
        laid_out(&parts, faces).expect("it renders")
    }

    /// A two-column table whose first paragraph fills two lines, followed by a field-only
    /// NUMPAGES paragraph and a long third paragraph, with `rpr` on the field's separate run.
    fn field_only_line_reflow(faces: &Faces, rpr: &str) -> Laid {
        let two = unequal_two_column_section_with(faces, 3, 5300, 3000);
        let first = "alpha beta gamma delta epsilon zeta eta theta iota kappa lambda mu nu xi omicron pi rho sigma tau";
        let field = format!(
            concat!(
                r#"<w:r><w:fldChar w:fldCharType="begin"/></w:r>"#,
                r"<w:r><w:instrText>NUMPAGES</w:instrText></w:r>",
                r#"<w:r>{rpr}<w:fldChar w:fldCharType="separate"/></w:r>"#,
                r#"<w:r><w:fldChar w:fldCharType="end"/></w:r>"#,
            ),
            rpr = rpr,
        );
        let last = "one two three four five six seven eight nine ten eleven twelve thirteen fourteen fifteen sixteen seventeen eighteen nineteen twenty";
        let table = format!(
            r"<w:tbl><w:tr><w:tc><w:p><w:r><w:t>{first}</w:t></w:r></w:p><w:p>{field}</w:p><w:p><w:r><w:t>{last}</w:t></w:r></w:p></w:tc></w:tr></w:tbl>"
        );
        let parts = package(&[("word/document.xml", body(&table, &two).as_bytes())]);
        laid_out(&parts, faces).expect("it renders")
    }

    /// The numbering and single decimal list item paragraph holding `text`.
    fn list_item(text: &str) -> (&'static str, String) {
        let numbering = concat!(
            r#"<w:numbering><w:abstractNum w:abstractNumId="0">"#,
            r#"<w:lvl w:ilvl="0"><w:start w:val="1"/><w:numFmt w:val="decimal"/>"#,
            r#"<w:lvlText w:val="%1."/><w:lvlJc w:val="left"/>"#,
            r#"<w:pPr><w:ind w:left="720" w:hanging="360"/></w:pPr></w:lvl>"#,
            r#"</w:abstractNum><w:num w:numId="1"><w:abstractNumId w:val="0"/></w:num></w:numbering>"#,
        );
        let paragraph = numbered_paragraph(0, "1", text);
        (numbering, paragraph)
    }

    /// The words a document draws and the words a split-line report names, in page order.
    fn drawn_and_named_words(laid: &Laid) -> (Vec<String>, Vec<String>) {
        let mut drawn = Vec::new();
        let mut named = Vec::new();
        for page in &laid.pages {
            for item in text_items(page) {
                drawn.extend(item.text.split_whitespace().map(str::to_owned));
            }
            for line in &page.report.stated {
                if let Some((_, rest)) = line.split_once("not continued: ") {
                    named.extend(rest.split_whitespace().map(str::to_owned));
                }
            }
        }
        (drawn, named)
    }

    /// Assert each `w1..=w{count}` word is drawn or named exactly once.
    fn assert_numbered_words_once(drawn: &[String], named: &[String], count: usize) {
        let mut counts: HashMap<&str, usize> = HashMap::new();
        for word in drawn.iter().chain(named) {
            *counts.entry(word.as_str()).or_default() += 1;
        }
        let wrong: Vec<String> = (1..=count)
            .map(|index| format!("w{index}"))
            .filter(|word| counts.get(word.as_str()).copied() != Some(1))
            .collect();
        assert!(
            wrong.is_empty(),
            "each word is drawn or named once: {wrong:?}"
        );
    }

    /// A table whose first column is one vertical merge spanning 81 rows, with `other` naming the
    /// second cell of each row.
    fn vertical_merge_rows(
        first_props: &str,
        first_text: &str,
        other: impl Fn(usize) -> String,
    ) -> String {
        let mut rows = format!(
            r"<w:tr><w:tc><w:tcPr>{first_props}</w:tcPr><w:p><w:r><w:t>{first_text}</w:t></w:r></w:p></w:tc><w:tc><w:p><w:r><w:t>{}</w:t></w:r></w:p></w:tc></w:tr>",
            other(0)
        );
        for index in 1..=80 {
            let _ = write!(
                rows,
                r"<w:tr><w:tc><w:tcPr><w:vMerge/></w:tcPr><w:p/></w:tc><w:tc><w:p><w:r><w:t>{}</w:t></w:r></w:p></w:tc></w:tr>",
                other(index)
            );
        }
        format!(
            r#"<w:tbl><w:tblGrid><w:gridCol w:w="2000"/><w:gridCol w:w="2000"/></w:tblGrid>{rows}</w:tbl>"#
        )
    }

    /// The right edge of the text column on the standard section.
    fn column_right(page: &Page) -> f64 {
        page.geometry.width_pt - 72.0
    }

    #[test]
    fn justified_lines_stretch_to_the_column_except_the_last_while_distributed_stretches_it() {
        let text = "aa bb cc";
        let faces = crate::test_support::font::uniform(text);
        let justified = laid_out(
            &alone(&format!(
                r#"<w:p><w:pPr><w:jc w:val="both"/></w:pPr><w:r><w:t>{text}</w:t></w:r></w:p>"#
            )),
            &faces,
        )
        .expect("it renders");
        let lines = lines_of(&justified.pages[0].items);
        assert_eq!(lines.len(), 1, "{lines:?}");
        assert_eq!(lines[0].text, text);
        let runs = text_items(&justified.pages[0]);
        let last = runs.last().expect("the line holds its last word");
        assert!(
            last.geometry.x_pt + last.width() < column_right(&justified.pages[0]) - 10.0,
            "the last line of a justified paragraph stays at its natural width"
        );
        assert!(
            !justified
                .notes
                .iter()
                .any(|note| note.contains("justifies")),
            "justified text is drawn justified, not noted as left-aligned: {:?}",
            justified.notes
        );

        let distributed = laid_out(
            &alone(&format!(
                r#"<w:p><w:pPr><w:jc w:val="distribute"/></w:pPr><w:r><w:t>{text}</w:t></w:r></w:p>"#
            )),
            &faces,
        )
        .expect("it renders");
        let runs = text_items(&distributed.pages[0]);
        let last = runs.last().expect("the line holds its last word");
        assert!(
            (last.geometry.x_pt + last.width() - column_right(&distributed.pages[0])).abs() < 0.02,
            "a distributed last line reaches the column's right edge: {}",
            last.geometry.x_pt + last.width()
        );
    }

    #[test]
    fn a_justified_paragraph_stretches_every_line_but_the_last() {
        let text = vec!["aaaaaaaaaa"; 40].join(" ");
        let faces = crate::test_support::font::uniform(&text);
        let laid = laid_out(
            &alone(&format!(
                r#"<w:p><w:pPr><w:jc w:val="both"/></w:pPr><w:r><w:t>{text}</w:t></w:r></w:p>"#
            )),
            &faces,
        )
        .expect("it renders");
        let page = &laid.pages[0];
        let right = column_right(page);
        let mut baselines: Vec<f64> = Vec::new();
        for item in text_items(page) {
            if !baselines
                .iter()
                .any(|b| (b - item.geometry.baseline_pt).abs() < 0.01)
            {
                baselines.push(item.geometry.baseline_pt);
            }
        }
        baselines.sort_by(f64::total_cmp);
        assert!(baselines.len() >= 3, "the paragraph wraps: {baselines:?}");
        let ends: Vec<f64> = baselines
            .iter()
            .map(|baseline| {
                text_items(page)
                    .into_iter()
                    .filter(|item| (item.geometry.baseline_pt - baseline).abs() < 0.01)
                    .map(|item| item.geometry.x_pt + item.width())
                    .fold(f64::MIN, f64::max)
            })
            .collect();
        for end in &ends[..ends.len() - 1] {
            assert!(
                (end - right).abs() < 0.02,
                "a justified line reaches the right edge: {end} is not {right}"
            );
        }
        assert!(
            *ends.last().unwrap() < right - 1.0,
            "the last line is not stretched: {}",
            ends.last().unwrap()
        );
    }

    #[test]
    fn right_and_centred_paragraphs_keep_their_alignment() {
        let text = "aa bb";
        let faces = crate::test_support::font::uniform(text);
        let right = laid_out(
            &alone(&format!(
                r#"<w:p><w:pPr><w:jc w:val="right"/></w:pPr><w:r><w:t>{text}</w:t></w:r></w:p>"#
            )),
            &faces,
        )
        .expect("it renders");
        let items = text_items(&right.pages[0]);
        let end = items
            .iter()
            .map(|item| item.geometry.x_pt + item.width())
            .fold(f64::MIN, f64::max);
        assert!(
            (end - column_right(&right.pages[0])).abs() < 0.02,
            "a right-aligned line ends at the right edge: {end}"
        );
        let centred = laid_out(
            &alone(&format!(
                r#"<w:p><w:pPr><w:jc w:val="center"/></w:pPr><w:r><w:t>{text}</w:t></w:r></w:p>"#
            )),
            &faces,
        )
        .expect("it renders");
        let items = text_items(&centred.pages[0]);
        let left = items
            .iter()
            .map(|item| item.geometry.x_pt)
            .fold(f64::MAX, f64::min);
        let right_edge = items
            .iter()
            .map(|item| item.geometry.x_pt + item.width())
            .fold(f64::MIN, f64::max);
        let page = &centred.pages[0];
        let middle = left + right_edge;
        let expected = 72.0 + column_right(page);
        assert!(
            (middle - expected).abs() < 0.02,
            "a centred line is centred in the column: {middle} is not {expected}"
        );
    }

    #[test]
    fn space_before_is_kept_at_the_document_start_and_after_a_section_break_but_dropped_at_a_page_break()
     {
        let first = laid_out(
            &alone(r#"<w:p><w:pPr><w:spacing w:before="200"/></w:pPr><w:r><w:t>Alpha</w:t></w:r></w:p>"#),
            Faces::carried(),
        )
        .expect("it renders");
        let baseline = lines_of(&first.pages[0].items)[0].y_pt;
        assert!(
            (baseline - (first_baseline() + 10.0)).abs() < 0.01,
            "the document's first paragraph keeps its space before: {baseline}"
        );

        let broken = laid_out(
            &alone(concat!(
                r"<w:p><w:r><w:t>One</w:t></w:r></w:p>",
                r#"<w:p><w:pPr><w:pageBreakBefore/><w:spacing w:before="200"/></w:pPr>"#,
                r"<w:r><w:t>Two</w:t></w:r></w:p>",
            )),
            Faces::carried(),
        )
        .expect("it renders");
        assert_eq!(broken.pages.len(), 2);
        let baseline = lines_of(&broken.pages[1].items)[0].y_pt;
        assert!(
            (baseline - first_baseline()).abs() < 0.01,
            "a page break drops the next paragraph's space before: {baseline}"
        );

        let section = concat!(
            r#"<w:p><w:pPr><w:sectPr><w:pgSz w:w="11906" w:h="16838"/>"#,
            r#"<w:pgMar w:top="1440" w:right="1440" w:bottom="1440" w:left="1440"/>"#,
            r"</w:sectPr></w:pPr><w:r><w:t>One</w:t></w:r></w:p>",
            r#"<w:p><w:pPr><w:spacing w:before="200"/></w:pPr><w:r><w:t>Two</w:t></w:r></w:p>"#,
        );
        let sectioned = laid_out(&alone(section), Faces::carried()).expect("it renders");
        assert_eq!(sectioned.pages.len(), 2);
        let baseline = lines_of(&sectioned.pages[1].items)[0].y_pt;
        assert!(
            (baseline - (first_baseline() + 10.0)).abs() < 0.01,
            "a section break keeps the next paragraph's space before: {baseline}"
        );
    }

    #[test]
    fn space_after_and_line_spacing_rules_move_the_lines_they_state() {
        let natural = default_line_height();
        let after = laid_out(
            &alone(concat!(
                r#"<w:p><w:pPr><w:spacing w:after="200"/></w:pPr><w:r><w:t>One</w:t></w:r></w:p>"#,
                r"<w:p><w:r><w:t>Two</w:t></w:r></w:p>",
            )),
            Faces::carried(),
        )
        .expect("it renders");
        let lines = lines_of(&after.pages[0].items);
        assert_eq!(lines.len(), 2);
        assert!(
            (lines[1].y_pt - (lines[0].y_pt + natural + 10.0)).abs() < 0.02,
            "space after separates the paragraphs: {}",
            lines[1].y_pt - lines[0].y_pt
        );

        for (rule, expected) in [
            (r#"w:line="400" w:lineRule="exact""#, 20.0),
            (r#"w:line="200" w:lineRule="exact""#, 10.0),
            (r#"w:line="600" w:lineRule="atLeast""#, 30.0),
            (r#"w:line="480""#, 2.0 * natural),
        ] {
            let laid = laid_out(
                &alone(&line_paragraph(
                    &format!(r"<w:spacing {rule}/>"),
                    &["one", "two"],
                )),
                Faces::carried(),
            )
            .expect("it renders");
            let lines = lines_of(&laid.pages[0].items);
            assert_eq!(lines.len(), 2, "{lines:?}");
            assert!(
                (lines[1].y_pt - lines[0].y_pt - expected).abs() < 0.02,
                "{rule} gives a baseline step of {} not {expected}",
                lines[1].y_pt - lines[0].y_pt
            );
        }
    }

    #[test]
    fn keep_lines_moves_a_paragraph_that_fits_a_page_whole_and_falls_back_when_it_cannot() {
        let filler: String = (0..3)
            .map(|at| one_line(&format!("filler{at}")))
            .collect::<String>();
        let target = line_paragraph("<w:keepLines/>", &["one", "two", "three"]);
        let blocks = format!("{filler}{target}");
        let laid = laid_out(
            &package(&[(
                "word/document.xml",
                body(&blocks, &section_of_lines(5)).as_bytes(),
            )]),
            Faces::carried(),
        )
        .expect("it renders");
        assert_eq!(
            laid.pages.len(),
            2,
            "the kept paragraph moves whole to page two"
        );
        let page_one = lines_of(&laid.pages[0].items);
        let page_two = lines_of(&laid.pages[1].items);
        assert_eq!(page_one.len(), 3, "{page_one:?}");
        assert_eq!(page_two.len(), 3, "{page_two:?}");
        assert_eq!(page_two[0].text, "one");
        assert_eq!(page_two[2].text, "three");

        let impossible = format!(
            "{}{}",
            one_line("filler"),
            line_paragraph("<w:keepLines/>", &["one", "two", "three", "four"])
        );
        let laid = laid_out(
            &package(&[(
                "word/document.xml",
                body(&impossible, &section_of_lines(2)).as_bytes(),
            )]),
            Faces::carried(),
        )
        .expect("it renders");
        assert_eq!(
            laid.pages.len(),
            3,
            "a kept group taller than a page still breaks"
        );
        let all: Vec<String> = laid
            .pages
            .iter()
            .flat_map(|page| lines_of(&page.items))
            .map(|line| line.text)
            .collect();
        assert_eq!(all, ["filler", "one", "two", "three", "four"]);
    }

    #[test]
    fn widow_and_orphan_control_keeps_two_lines_together_and_can_be_turned_off() {
        let filler: String = (0..4)
            .map(|at| one_line(&format!("filler{at}")))
            .collect::<String>();
        let target = line_paragraph("", &["one", "two"]);
        let blocks = format!("{filler}{target}");
        let laid = laid_out(
            &package(&[(
                "word/document.xml",
                body(&blocks, &section_of_lines(5)).as_bytes(),
            )]),
            Faces::carried(),
        )
        .expect("it renders");
        assert_eq!(laid.pages.len(), 2);
        assert_eq!(lines_of(&laid.pages[0].items).len(), 4);
        let page_two = lines_of(&laid.pages[1].items);
        assert_eq!(
            page_two.len(),
            2,
            "the two lines stay together: {page_two:?}"
        );
        assert_eq!(page_two[0].text, "one");

        let filler: String = (0..4)
            .map(|at| one_line(&format!("filler{at}")))
            .collect::<String>();
        let target = line_paragraph(r#"<w:widowControl w:val="0"/>"#, &["one", "two"]);
        let blocks = format!("{filler}{target}");
        let laid = laid_out(
            &package(&[(
                "word/document.xml",
                body(&blocks, &section_of_lines(5)).as_bytes(),
            )]),
            Faces::carried(),
        )
        .expect("it renders");
        assert_eq!(laid.pages.len(), 2);
        assert_eq!(lines_of(&laid.pages[0].items).len(), 5);
        assert_eq!(lines_of(&laid.pages[1].items).len(), 1);
    }

    #[test]
    fn a_keep_next_heading_stays_with_the_first_line_of_the_paragraph_after_it() {
        let filler: String = (0..4)
            .map(|at| one_line(&format!("filler{at}")))
            .collect::<String>();
        let blocks = format!(
            r"{filler}<w:p><w:pPr><w:keepNext/></w:pPr><w:r><w:t>Heading</w:t></w:r></w:p>"
        ) + &one_line("Body");
        let laid = laid_out(
            &package(&[(
                "word/document.xml",
                body(&blocks, &section_of_lines(5)).as_bytes(),
            )]),
            Faces::carried(),
        )
        .expect("it renders");
        assert_eq!(laid.pages.len(), 2);
        let page_one = lines_of(&laid.pages[0].items);
        assert_eq!(
            page_one.len(),
            4,
            "the heading leaves the full first page: {page_one:?}"
        );
        let page_two = lines_of(&laid.pages[1].items);
        assert_eq!(page_two.len(), 2, "{page_two:?}");
        assert_eq!(page_two[0].text, "Heading");
        assert_eq!(page_two[1].text, "Body");
    }

    #[test]
    fn superscript_and_subscript_draw_smaller_raised_and_lowered_in_source_characters() {
        let laid = laid_out(
            &alone(concat!(
                r"<w:p><w:r><w:t>x</w:t></w:r>",
                r#"<w:r><w:rPr><w:vertAlign w:val="superscript"/></w:rPr><w:t>2</w:t></w:r></w:p>"#,
                r"<w:p><w:r><w:t>x</w:t></w:r>",
                r#"<w:r><w:rPr><w:vertAlign w:val="subscript"/></w:rPr><w:t>3</w:t></w:r></w:p>"#,
            )),
            Faces::carried(),
        )
        .expect("it renders");
        let lines = lines_of(&laid.pages[0].items);
        assert_eq!(lines.len(), 2);
        assert_eq!(lines[0].text, "x2");
        assert_eq!(lines[1].text, "x3");
        let items = text_items(&laid.pages[0]);
        let at = |text: &str, skip: usize| {
            *items
                .iter()
                .filter(|item| item.text == text)
                .nth(skip)
                .expect("a run")
        };
        let sup_base = at("x", 0);
        let sup = at("2", 0);
        let sub_origin = at("x", 1);
        let sub = at("3", 0);
        assert!(
            (sup.geometry.size_pt - 6.5).abs() < 0.01,
            "{}",
            sup.geometry.size_pt
        );
        assert!(
            (sub.geometry.size_pt - 6.5).abs() < 0.01,
            "{}",
            sub.geometry.size_pt
        );
        assert!(
            (sup.geometry.baseline_pt - (sup_base.geometry.baseline_pt - 3.0)).abs() < 0.01,
            "superscript rises 0.3 of the size: {}",
            sup_base.geometry.baseline_pt - sup.geometry.baseline_pt
        );
        assert!(
            (sub.geometry.baseline_pt - (sub_origin.geometry.baseline_pt + 1.5)).abs() < 0.01,
            "subscript lowers 0.15 of the size: {}",
            sub.geometry.baseline_pt - sub_origin.geometry.baseline_pt
        );
    }

    #[test]
    fn underline_strikethrough_and_highlight_draw_their_stated_appearance() {
        let laid = laid_out(
            &alone(concat!(
                r#"<w:p><w:r><w:rPr><w:highlight w:val="yellow"/>"#,
                r#"<w:u w:val="double" w:color="FF0000"/><w:strike/></w:rPr>"#,
                r"<w:t>Alpha</w:t></w:r></w:p>",
            )),
            Faces::carried(),
        )
        .expect("it renders");
        let page = &laid.pages[0];
        let items = &page.items;
        let text_at = items
            .iter()
            .position(|item| matches!(item, Item::Text(text) if text.text == "Alpha"))
            .expect("the run is drawn");
        assert!(
            matches!(&items[text_at - 1], Item::Rule(rule) if (rule.colour[0] - 1.0).abs() < 0.01 && (rule.colour[1] - 1.0).abs() < 0.01 && rule.colour[2] < 0.01),
            "the highlight stands behind the run"
        );
        let rules = rule_items(page);
        let red = rules
            .iter()
            .filter(|rule| rule.colour[0] > 0.99 && rule.colour[1] < 0.01 && rule.colour[2] < 0.01)
            .count();
        assert_eq!(
            red, 2,
            "a double underline is two rules in the stated colour"
        );
        assert_eq!(
            rules.len(),
            4,
            "two underline strokes, one strike and one highlight"
        );
    }

    #[test]
    fn a_soft_hyphen_breaks_a_word_with_a_hyphen_and_is_stripped_when_unbroken() {
        let faces = crate::test_support::font::uniform("abcdef-");
        let narrow = r#"<w:ind w:left="4000" w:right="4520"/>"#;
        let laid = laid_out(
            &alone(&format!(
                r"<w:p><w:pPr>{narrow}</w:pPr><w:r><w:t>abc&#173;def</w:t></w:r></w:p>"
            )),
            &faces,
        )
        .expect("it renders");
        let lines = lines_of(&laid.pages[0].items);
        let texts: Vec<String> = lines.iter().map(|line| line.text.clone()).collect();
        assert_eq!(
            texts,
            ["abc-", "def"],
            "the word breaks at the soft hyphen with a hyphen"
        );
        assert!(laid.unshown.is_empty(), "{:?}", laid.unshown);

        let wide = laid_out(
            &alone("<w:p><w:r><w:t>abc&#173;def</w:t></w:r></w:p>"),
            &faces,
        )
        .expect("it renders");
        let lines = lines_of(&wide.pages[0].items);
        assert_eq!(lines.len(), 1);
        assert_eq!(
            lines[0].text, "abcdef",
            "an unbroken soft hyphen is not reported"
        );
        assert!(
            !text_items(&wide.pages[0])
                .iter()
                .any(|item| item.text.contains('\u{AD}')),
            "an unbroken soft hyphen is not drawn"
        );
        assert!(wide.unshown.is_empty(), "{:?}", wide.unshown);
    }

    #[test]
    fn no_break_spaces_stay_in_one_word_and_a_too_wide_word_is_clipped_at_the_column() {
        let text = "aa\u{00A0}bb\u{202F}cc\u{2007}dd\u{2060}ee\u{FEFF}ff";
        let faces = crate::test_support::font::uniform(text);
        let narrow = r#"<w:ind w:left="4000" w:right="4520"/>"#;
        let laid = laid_out(
            &alone(&format!(
                r#"<w:p><w:pPr>{narrow}</w:pPr><w:r><w:rPr><w:u w:val="single"/></w:rPr><w:t>{text}</w:t></w:r></w:p>"#
            )),
            &faces,
        )
        .expect("it renders");
        let page = &laid.pages[0];
        let lines = lines_of(&page.items);
        assert_eq!(
            lines.len(),
            1,
            "no no-break space splits the word: {lines:?}"
        );
        assert_eq!(lines[0].text, text);
        let run = text_items(page)
            .into_iter()
            .find(|item| !item.text.is_empty())
            .expect("the word");
        assert!(run.clip_x.is_some(), "a too-wide word is clipped");
        let (clip_left, clip_right) = run.clip_x.unwrap();
        assert!(clip_right > clip_left);
        assert!(
            run.width() > clip_right - clip_left,
            "the word keeps its full width"
        );
        assert!(
            rule_items(page)
                .iter()
                .all(|rule| rule.x_pt >= clip_left - 0.01
                    && rule.x_pt + rule.width_pt <= clip_right + 0.01),
            "the underline is clipped too"
        );
        assert!(laid.unshown.is_empty(), "{:?}", laid.unshown);
    }

    #[test]
    fn caps_and_small_caps_draw_capitals_and_report_the_source_text() {
        let caps = laid_out(
            &alone(r"<w:p><w:r><w:rPr><w:caps/></w:rPr><w:t>hello</w:t></w:r></w:p>"),
            Faces::carried(),
        )
        .expect("it renders");
        let line = &lines_of(&caps.pages[0].items)[0];
        assert_eq!(line.text, "hello");
        let run = text_items(&caps.pages[0])[0];
        assert_eq!(run.text, "HELLO");
        assert_eq!(run.reported.as_deref(), Some("hello"));

        let small = laid_out(
            &alone(r"<w:p><w:r><w:rPr><w:smallCaps/></w:rPr><w:t>aBc</w:t></w:r></w:p>"),
            Faces::carried(),
        )
        .expect("it renders");
        assert_eq!(lines_of(&small.pages[0].items)[0].text, "aBc");
        let runs = text_items(&small.pages[0]);
        let drawn: Vec<(&str, Option<&str>, f64)> = runs
            .iter()
            .map(|item| {
                (
                    item.text.as_str(),
                    item.reported.as_deref(),
                    item.geometry.size_pt,
                )
            })
            .collect();
        assert_eq!(
            drawn,
            [
                ("A", Some("a"), 8.0),
                ("B", Some("B"), 10.0),
                ("C", Some("c"), 8.0)
            ]
        );
    }

    #[test]
    fn an_undrawable_underline_style_draws_single_and_is_noted() {
        let laid = laid_out(
            &alone(r#"<w:p><w:r><w:rPr><w:u w:val="wave"/></w:rPr><w:t>Alpha</w:t></w:r></w:p>"#),
            Faces::carried(),
        )
        .expect("it renders");
        assert_eq!(rule_items(&laid.pages[0]).len(), 1);
        assert!(
            laid.pages[0].report.notes.contains(
                &vocabulary()
                    .marks
                    .format("render_underline_style", &[("style", "wave")])
            ),
            "{:?}",
            laid.pages[0].report.notes
        );
    }

    #[test]
    fn a_shading_fill_is_drawn_behind_a_run() {
        let laid = laid_out(
            &alone(
                r#"<w:p><w:r><w:rPr><w:shd w:val="clear" w:fill="00FF00"/></w:rPr><w:t>Alpha</w:t></w:r></w:p>"#,
            ),
            Faces::carried(),
        )
        .expect("it renders");
        let page = &laid.pages[0];
        let text_at = page
            .items
            .iter()
            .position(|item| matches!(item, Item::Text(text) if text.text == "Alpha"))
            .expect("the run is drawn");
        assert!(
            matches!(&page.items[text_at - 1], Item::Rule(rule) if rule.colour[0] < 0.01 && (rule.colour[1] - 1.0).abs() < 0.01 && rule.colour[2] < 0.01),
            "the shading fill stands behind the run"
        );
    }

    #[test]
    fn small_caps_wrap_without_losing_the_source_text() {
        let text = vec!["ab"; 120].join(" ");
        let faces = crate::test_support::font::uniform(&format!("ab{}", text.to_uppercase()));
        let laid = laid_out(
            &alone(&format!(
                r"<w:p><w:r><w:rPr><w:smallCaps/></w:rPr><w:t>{text}</w:t></w:r></w:p>"
            )),
            &faces,
        )
        .expect("it renders");
        let lines = lines_of(&laid.pages[0].items);
        assert!(lines.len() > 1, "the text wraps");
        let reported: String = lines
            .iter()
            .map(|line| line.text.replace(' ', ""))
            .collect();
        assert_eq!(reported, text.replace(' ', ""));
    }

    #[test]
    fn a_run_states_letter_spacing_in_twips() {
        let plain = laid_out(
            &alone(r"<w:p><w:r><w:t>ab</w:t></w:r></w:p>"),
            Faces::carried(),
        )
        .expect("it renders");
        let spaced = laid_out(
            &alone(r#"<w:p><w:r><w:rPr><w:spacing w:val="200"/></w:rPr><w:t>ab</w:t></w:r></w:p>"#),
            Faces::carried(),
        )
        .expect("it renders");
        let plain_width = text_items(&plain.pages[0])[0].width();
        let spaced_item = text_items(&spaced.pages[0])[0];
        assert!((spaced_item.style.letter_spacing_pt - 10.0).abs() < 0.01);
        assert!(
            (spaced_item.width() - plain_width - 20.0).abs() < 0.01,
            "letter spacing adds to every character's advance"
        );
    }

    // ── numbering ─────────────────────────────────────────────────────────────────────────────

    fn numbered(blocks: &str, numbering: &str) -> Vec<(String, Vec<u8>)> {
        package(&[
            ("word/document.xml", body(blocks, SECTION).as_bytes()),
            ("word/numbering.xml", numbering.as_bytes()),
        ])
    }

    fn numbered_paragraph(level: usize, num_id: &str, text: &str) -> String {
        format!(
            r#"<w:p><w:pPr><w:numPr><w:ilvl w:val="{level}"/><w:numId w:val="{num_id}"/></w:numPr></w:pPr><w:r><w:t>{text}</w:t></w:r></w:p>"#
        )
    }

    #[test]
    fn numbering_formats_each_placeholder_in_its_level_format() {
        let formats = [
            ("decimal", "%1."),
            ("decimalZero", "%2."),
            ("upperRoman", "%3."),
            ("lowerRoman", "%4."),
            ("upperLetter", "%5."),
            ("lowerLetter", "%6."),
            ("ordinal", "%7."),
            ("hex", "%8."),
            ("bullet", "•"),
        ];
        let mut levels = String::new();
        for (at, (format, text)) in formats.iter().enumerate() {
            write!(
                levels,
                r#"<w:lvl w:ilvl="{at}"><w:start w:val="1"/><w:numFmt w:val="{format}"/><w:lvlText w:val="{text}"/><w:lvlJc w:val="left"/><w:pPr><w:ind w:left="720" w:hanging="360"/></w:pPr></w:lvl>"#
            )
            .expect("a string is always writable");
        }
        let numbering = format!(
            r#"<w:numbering><w:abstractNum w:abstractNumId="0">{levels}</w:abstractNum><w:num w:numId="1"><w:abstractNumId w:val="0"/></w:num></w:numbering>"#
        );
        let blocks: String = (0..formats.len())
            .map(|at| numbered_paragraph(at, "1", "item"))
            .collect();
        let laid = laid_out(&numbered(&blocks, &numbering), Faces::carried()).expect("it renders");
        let markers: Vec<String> = text_items(&laid.pages[0])
            .into_iter()
            .map(|item| item.text.clone())
            .filter(|text| text != "item")
            .collect();
        assert_eq!(
            markers,
            ["1.", "01.", "I.", "i.", "A.", "a.", "1st.", "1.", "•"]
        );
    }

    #[test]
    fn numbering_counts_per_instance_resets_deeper_levels_and_applies_start_overrides() {
        let levels = concat!(
            r#"<w:lvl w:ilvl="0"><w:start w:val="5"/><w:numFmt w:val="decimal"/>"#,
            r#"<w:lvlText w:val="%1."/></w:lvl>"#,
            r#"<w:lvl w:ilvl="1"><w:start w:val="1"/><w:numFmt w:val="decimal"/>"#,
            r#"<w:lvlText w:val="%1.%2"/></w:lvl>"#,
        );
        let numbering = format!(
            r#"<w:numbering><w:abstractNum w:abstractNumId="0">{levels}</w:abstractNum>"#,
        ) + concat!(
            r#"<w:num w:numId="1"><w:abstractNumId w:val="0"/></w:num>"#,
            r#"<w:num w:numId="2"><w:abstractNumId w:val="0"/></w:num>"#,
            r#"<w:num w:numId="3"><w:abstractNumId w:val="0"/>"#,
            r#"<w:lvlOverride w:ilvl="0"><w:startOverride w:val="10"/></w:lvlOverride></w:num>"#,
            r#"<w:num w:numId="4"><w:abstractNumId w:val="0"/>"#,
            r#"<w:lvlOverride w:ilvl="0"><w:startOverride w:val="3"/>"#,
            r#"<w:lvl w:ilvl="0"><w:start w:val="1"/><w:numFmt w:val="upperLetter"/>"#,
            r#"<w:lvlText w:val="%1)"/></w:lvl></w:lvlOverride></w:num></w:numbering>"#,
        );
        let blocks = [
            numbered_paragraph(0, "1", "item"),
            numbered_paragraph(1, "1", "item"),
            numbered_paragraph(1, "1", "item"),
            numbered_paragraph(0, "1", "item"),
            numbered_paragraph(1, "1", "item"),
            numbered_paragraph(0, "2", "item"),
            numbered_paragraph(0, "3", "item"),
            numbered_paragraph(0, "4", "item"),
        ]
        .concat();
        let laid = laid_out(&numbered(&blocks, &numbering), Faces::carried()).expect("it renders");
        let markers: Vec<String> = text_items(&laid.pages[0])
            .into_iter()
            .map(|item| item.text.clone())
            .filter(|text| text != "item")
            .collect();
        assert_eq!(
            markers,
            ["5.", "5.1", "5.2", "6.", "6.1", "5.", "10.", "C)"]
        );
    }

    #[test]
    fn a_paragraph_style_carries_numbering_and_level_indent_and_look_apply_under_direct_indent() {
        let numbering = concat!(
            r#"<w:numbering><w:abstractNum w:abstractNumId="0">"#,
            r#"<w:lvl w:ilvl="0"><w:start w:val="1"/><w:numFmt w:val="decimal"/>"#,
            r#"<w:lvlText w:val="%1."/><w:lvlJc w:val="left"/>"#,
            r#"<w:pPr><w:ind w:left="720" w:hanging="360"/></w:pPr>"#,
            r#"<w:rPr><w:b/><w:color w:val="FF0000"/><w:sz w:val="28"/></w:rPr>"#,
            r#"</w:lvl></w:abstractNum><w:num w:numId="1"><w:abstractNumId w:val="0"/></w:num></w:numbering>"#,
        );
        let styles = concat!(
            r#"<w:styles><w:docDefaults><w:rPrDefault/><w:pPrDefault/></w:docDefaults>"#,
            r#"<w:style w:type="paragraph" w:styleId="Listy">"#,
            r#"<w:pPr><w:numPr><w:ilvl w:val="0"/><w:numId w:val="1"/></w:numPr>"#,
            r#"<w:ind w:left="1000" w:hanging="200"/></w:pPr></w:style></w:styles>"#,
        );
        let blocks = concat!(
            r#"<w:p><w:pPr><w:pStyle w:val="Listy"/></w:pPr><w:r><w:t>Body</w:t></w:r></w:p>"#,
            r#"<w:p><w:pPr><w:pStyle w:val="Listy"/><w:ind w:left="1200"/></w:pPr>"#,
            r"<w:r><w:t>Body</w:t></w:r></w:p>",
        );
        let parts = package(&[
            ("word/document.xml", body(blocks, SECTION).as_bytes()),
            ("word/numbering.xml", numbering.as_bytes()),
            ("word/styles.xml", styles.as_bytes()),
        ]);
        let laid = laid_out(&parts, Faces::carried()).expect("it renders");
        let items = text_items(&laid.pages[0]);
        let markers: Vec<&&Text> = items
            .iter()
            .filter(|item| item.text == "1." || item.text == "2.")
            .collect();
        assert_eq!(markers.len(), 2);
        let marker = markers[0];
        assert!(marker.style.bold, "the level's bold applies to the marker");
        assert!(
            (marker.geometry.size_pt - 14.0).abs() < 0.01,
            "{}",
            marker.geometry.size_pt
        );
        assert!(marker.style.colour[0] > 0.99 && marker.style.colour[1] < 0.01);
        let bodies: Vec<&&Text> = items.iter().filter(|item| item.text == "Body").collect();
        assert_eq!(bodies.len(), 2);
        assert!(
            (bodies[0].geometry.x_pt - (72.0 + 36.0)).abs() < 0.01,
            "the level's left indent outranks the style chain: {}",
            bodies[0].geometry.x_pt
        );
        assert!(
            (bodies[1].geometry.x_pt - (72.0 + 60.0)).abs() < 0.01,
            "the paragraph's own indent outranks the level: {}",
            bodies[1].geometry.x_pt
        );
    }

    #[test]
    fn an_out_of_range_list_level_does_not_overflow_the_renderer() {
        let numbering = concat!(
            r#"<w:numbering><w:abstractNum w:abstractNumId="0">"#,
            r#"<w:lvl w:ilvl="0"><w:start w:val="1"/><w:numFmt w:val="decimal"/>"#,
            r#"<w:lvlText w:val="%1."/></w:lvl>"#,
            r#"</w:abstractNum><w:num w:numId="1"><w:abstractNumId w:val="0"/></w:num></w:numbering>"#,
        );
        let blocks = r#"<w:p><w:pPr><w:numPr><w:ilvl w:val="18446744073709551615"/><w:numId w:val="1"/></w:numPr></w:pPr><w:r><w:t>Body</w:t></w:r></w:p>"#;
        let laid = laid_out(&numbered(blocks, numbering), Faces::carried()).expect("it renders");
        assert!(
            text_items(&laid.pages[0])
                .iter()
                .any(|item| item.text == "Body")
        );
    }

    #[test]
    fn numbering_level_justification_suffix_and_wide_markers_place_the_text_clear_of_the_label() {
        let numbering = concat!(
            r#"<w:numbering><w:abstractNum w:abstractNumId="0">"#,
            r#"<w:lvl w:ilvl="0"><w:start w:val="1"/><w:numFmt w:val="decimal"/>"#,
            r#"<w:lvlText w:val="LONGLABEL %1"/><w:lvlJc w:val="left"/>"#,
            r#"<w:pPr><w:ind w:left="720" w:hanging="360"/></w:pPr></w:lvl>"#,
            r#"<w:lvl w:ilvl="1"><w:start w:val="1"/><w:numFmt w:val="decimal"/>"#,
            r#"<w:lvlText w:val="B"/><w:suff w:val="space"/><w:lvlJc w:val="left"/>"#,
            r#"<w:pPr><w:ind w:left="720" w:hanging="360"/></w:pPr></w:lvl>"#,
            r#"<w:lvl w:ilvl="2"><w:start w:val="1"/><w:numFmt w:val="decimal"/>"#,
            r#"<w:lvlText w:val="C"/><w:suff w:val="nothing"/><w:lvlJc w:val="left"/>"#,
            r#"<w:pPr><w:ind w:left="720" w:hanging="360"/></w:pPr></w:lvl>"#,
            r#"<w:lvl w:ilvl="3"><w:start w:val="1"/><w:numFmt w:val="decimal"/>"#,
            r#"<w:lvlText w:val="D"/><w:lvlJc w:val="right"/>"#,
            r#"<w:pPr><w:ind w:left="720" w:hanging="360"/></w:pPr></w:lvl>"#,
            r#"</w:abstractNum><w:num w:numId="1"><w:abstractNumId w:val="0"/></w:num></w:numbering>"#,
        );
        let blocks = [
            numbered_paragraph(0, "1", "Body"),
            numbered_paragraph(1, "1", "Body"),
            numbered_paragraph(2, "1", "Body"),
            numbered_paragraph(3, "1", "Body"),
        ]
        .concat();
        let laid = laid_out(&numbered(&blocks, numbering), Faces::carried()).expect("it renders");
        let items = text_items(&laid.pages[0]);
        let left = 72.0 + 36.0;
        let marker = |text: &str| {
            *items
                .iter()
                .find(|item| item.text == text)
                .expect("a marker")
        };
        let bodies: Vec<&&Text> = items.iter().filter(|item| item.text == "Body").collect();
        assert_eq!(bodies.len(), 4);
        let long = marker("LONGLABEL 1");
        assert!(
            bodies[0].geometry.x_pt >= long.geometry.x_pt + long.width() - 0.01,
            "a marker wider than the hanging indent pushes the text after it"
        );
        let b = marker("B");
        assert!(
            bodies[1].geometry.x_pt > b.geometry.x_pt + b.width() && bodies[1].geometry.x_pt < left,
            "a space suffix puts the text after the label"
        );
        let c = marker("C");
        assert!(
            (bodies[2].geometry.x_pt - (c.geometry.x_pt + c.width())).abs() < 0.01,
            "no suffix puts the text immediately after the label"
        );
        let d = marker("D");
        assert!(
            (d.geometry.x_pt + d.width() - left).abs() < 0.01,
            "a right-justified marker ends at the text margin: {}",
            d.geometry.x_pt + d.width()
        );
    }

    #[test]
    fn a_language_format_falls_back_to_decimal_and_is_noted_once_per_page() {
        let numbering = concat!(
            r#"<w:numbering><w:abstractNum w:abstractNumId="0">"#,
            r#"<w:lvl w:ilvl="0"><w:start w:val="1"/><w:numFmt w:val="cardinalText"/>"#,
            r#"<w:lvlText w:val="%1."/></w:lvl></w:abstractNum>"#,
            r#"<w:num w:numId="1"><w:abstractNumId w:val="0"/></w:num></w:numbering>"#,
        );
        let blocks = concat!(
            r#"<w:p><w:pPr><w:numPr><w:numId w:val="1"/></w:numPr></w:pPr><w:r><w:t>one</w:t></w:r></w:p>"#,
            r#"<w:p><w:pPr><w:numPr><w:numId w:val="1"/></w:numPr></w:pPr><w:r><w:t>two</w:t></w:r></w:p>"#,
            r#"<w:p><w:pPr><w:pageBreakBefore/><w:numPr><w:numId w:val="1"/></w:numPr></w:pPr>"#,
            r"<w:r><w:t>three</w:t></w:r></w:p>",
            r#"<w:p><w:pPr><w:numPr><w:numId w:val="1"/></w:numPr></w:pPr>"#,
            r"<w:r><w:t>four</w:t></w:r></w:p>",
        );
        let laid = laid_out(&numbered(blocks, numbering), Faces::carried()).expect("it renders");
        assert_eq!(laid.pages.len(), 2);
        let note = vocabulary()
            .marks
            .format("render_numbering_fallback", &[("format", "cardinalText")]);
        for page in &laid.pages {
            assert_eq!(
                page.report
                    .notes
                    .iter()
                    .filter(|line| **line == note)
                    .count(),
                1,
                "one fallback note per format per page: {:?}",
                page.report.notes
            );
        }
    }

    #[test]
    fn section_properties_inside_a_content_control_keep_their_own_section() {
        let first = SECTION
            .replace(r#"w:w="11906" w:h="16838""#, r#"w:w="16838" w:h="11906""#)
            .replace(
                "<w:sectPr>",
                r#"<w:sectPr><w:footerReference w:type="default" r:id="rIdFirst"/>"#,
            );
        let second = SECTION.replace(
            "<w:sectPr>",
            r#"<w:sectPr><w:footerReference w:type="default" r:id="rIdSecond"/>"#,
        );
        let blocks = format!(
            concat!(
                r"<w:sdt><w:sdtContent>",
                r"<w:p><w:pPr>{first}</w:pPr><w:r><w:t>First</w:t></w:r></w:p>",
                r"</w:sdtContent></w:sdt>",
                r"<w:p><w:r><w:t>Second</w:t></w:r></w:p>",
            ),
            first = first
        );
        let parts = package(&[
            ("word/document.xml", body(&blocks, &second).as_bytes()),
            (
                "word/_rels/document.xml.rels",
                relationships(&[("rIdFirst", "footer1.xml"), ("rIdSecond", "footer2.xml")])
                    .as_bytes(),
            ),
            (
                "word/footer1.xml",
                br"<w:ftr><w:p><w:r><w:t>One</w:t></w:r></w:p></w:ftr>",
            ),
            (
                "word/footer2.xml",
                br"<w:ftr><w:p><w:r><w:t>Two</w:t></w:r></w:p></w:ftr>",
            ),
        ]);
        let laid = laid_out(&parts, Faces::carried()).expect("it renders");
        assert_eq!(laid.pages.len(), 2);
        assert!(
            (laid.pages[0].geometry.width_pt - 841.9).abs() < 0.1,
            "the first section keeps its landscape page"
        );
        assert!(
            lines_of(&laid.pages[0].items)
                .iter()
                .any(|line| line.text.contains("One")),
            "the first section keeps its own footer"
        );
        assert!(
            (laid.pages[1].geometry.width_pt - 595.3).abs() < 0.1,
            "the second section keeps its portrait page"
        );
        assert!(
            lines_of(&laid.pages[1].items)
                .iter()
                .any(|line| line.text.contains("Two")),
            "the second section keeps its own footer"
        );
    }

    #[test]
    fn a_parity_section_start_puts_its_content_page_after_the_blank_page() {
        let body_header = r"<w:hdr><w:p><w:r><w:t>BodyHead</w:t></w:r></w:p></w:hdr>";
        let first_header = r"<w:hdr><w:p><w:r><w:t>FirstHead</w:t></w:r></w:p></w:hdr>";
        let first = SECTION;
        let second = SECTION.replace(
            "<w:sectPr>",
            concat!(
                r#"<w:sectPr><w:type w:val="oddPage"/><w:pgNumType w:start="2"/>"#,
                r"<w:titlePg/>",
                r#"<w:headerReference w:type="default" r:id="rIdBody"/>"#,
                r#"<w:headerReference w:type="first" r:id="rIdFirst"/>"#,
            ),
        );
        let blocks = format!(
            r"<w:p><w:pPr>{first}</w:pPr><w:r><w:t>First</w:t></w:r></w:p>	<w:p><w:r><w:t>Content</w:t></w:r></w:p>"
        );
        let parts = package(&[
            ("word/document.xml", body(&blocks, &second).as_bytes()),
            (
                "word/_rels/document.xml.rels",
                relationships(&[("rIdBody", "header1.xml"), ("rIdFirst", "header2.xml")])
                    .as_bytes(),
            ),
            ("word/header1.xml", body_header.as_bytes()),
            ("word/header2.xml", first_header.as_bytes()),
        ]);
        let laid = laid_out(&parts, Faces::carried()).expect("it renders");
        assert_eq!(laid.pages.len(), 3, "the blank parity page stands between");
        let content = &laid.pages[2];
        let text: Vec<String> = lines_of(&content.items)
            .into_iter()
            .map(|line| line.text)
            .collect();
        assert!(text.iter().any(|line| line.contains("Content")), "{text:?}");
        assert!(
            text.iter().any(|line| line.contains("FirstHead")),
            "the content page is the section's first page: {text:?}"
        );
        assert!(
            !text.iter().any(|line| line.contains("BodyHead")),
            "the default header is not the content page's: {text:?}"
        );
        let blank: Vec<String> = lines_of(&laid.pages[1].items)
            .into_iter()
            .map(|line| line.text)
            .collect();
        assert!(
            !blank.iter().any(|line| line.contains("FirstHead")),
            "the blank parity page is not the section's first page: {blank:?}"
        );
        assert!(
            !blank.iter().any(|line| line.contains("BodyHead")),
            "the blank parity page belongs to the previous section: {blank:?}"
        );
    }

    #[test]
    fn a_section_restarting_after_a_parity_page_keeps_its_stated_start() {
        let footer = concat!(
            r"<w:ftr><w:p><w:r><w:t>Page </w:t></w:r>",
            r#"<w:r><w:fldChar w:fldCharType="begin"/></w:r>"#,
            r"<w:r><w:instrText>PAGE</w:instrText></w:r>",
            r#"<w:r><w:fldChar w:fldCharType="separate"/></w:r>"#,
            r#"<w:r><w:fldChar w:fldCharType="end"/></w:r></w:p></w:ftr>"#,
        );
        let first = SECTION;
        let second = SECTION.replace(
            "<w:sectPr>",
            concat!(
                r#"<w:sectPr><w:type w:val="oddPage"/><w:pgNumType w:start="10"/>"#,
                r#"<w:footerReference w:type="default" r:id="rIdFooter"/>"#,
            ),
        );
        let blocks = format!(
            r"<w:p><w:pPr>{first}</w:pPr><w:r><w:t>First</w:t></w:r></w:p><w:p><w:r><w:t>Content</w:t></w:r></w:p>"
        );
        let parts = package(&[
            ("word/document.xml", body(&blocks, &second).as_bytes()),
            (
                "word/_rels/document.xml.rels",
                relationships(&[("rIdFooter", "footer1.xml")]).as_bytes(),
            ),
            ("word/footer1.xml", footer.as_bytes()),
        ]);
        let laid = laid_out(&parts, Faces::carried()).expect("it renders");
        assert_eq!(laid.pages.len(), 3, "the blank parity page stands between");
        let content: Vec<String> = lines_of(&laid.pages[2].items)
            .into_iter()
            .map(|line| line.text)
            .collect();
        assert!(
            content.iter().any(|line| line.contains("Page 10")),
            "the section's stated start is honoured: {content:?}"
        );
    }

    #[test]
    fn a_continuous_multi_column_section_starting_mid_page_draws_separators_and_balances() {
        let first = SECTION;
        let after = SECTION.replace(
            "<w:sectPr>",
            r#"<w:sectPr><w:type w:val="continuous"/><w:cols w:num="2" w:space="720" w:sep="1"/>"#,
        );
        let text = "word ".repeat(60);
        let blocks = format!(
            r"<w:p><w:pPr>{first}</w:pPr><w:r><w:t>Intro</w:t></w:r></w:p><w:p><w:r><w:t>{text}</w:t></w:r></w:p>"
        );
        let parts = package(&[("word/document.xml", body(&blocks, &after).as_bytes())]);
        let laid = laid_out(&parts, Faces::carried()).expect("it renders");
        assert_eq!(laid.pages.len(), 1);
        let page = &laid.pages[0];
        let intro = page
            .items
            .iter()
            .find_map(|item| match item {
                Item::Text(run) if run.text == "Intro" => Some(run.geometry.baseline_pt),
                _ => None,
            })
            .expect("the section before the break");
        let column_two = 72.0 + (595.3 - 144.0 - 36.0) / 2.0 + 36.0;
        let mut left_lines = std::collections::BTreeSet::new();
        let mut right_lines = std::collections::BTreeSet::new();
        for item in &page.items {
            if let Item::Text(run) = item
                && !run.text.trim().is_empty()
                && run.text != "Intro"
            {
                let key = line_key(run.geometry.baseline_pt);
                if run.geometry.x_pt > column_two - 1.0 {
                    right_lines.insert(key);
                } else {
                    left_lines.insert(key);
                }
            }
        }
        assert!(!left_lines.is_empty(), "lines stand in the first column");
        assert!(!right_lines.is_empty(), "lines stand in the second column");
        assert!(
            left_lines.len().abs_diff(right_lines.len()) <= 1,
            "the mid-page columns balance"
        );
        assert!(
            left_lines
                .iter()
                .chain(right_lines.iter())
                .all(|&at| key_baseline(at) > intro - 1.0),
            "the columns start below the preceding section"
        );
        let separator = column_two - 18.0;
        let (top, bottom) =
            separator_span(page, separator).expect("the continuous section draws its separator");
        assert!(
            top > intro - 1.0,
            "the separator starts below the preceding section: {top}"
        );
        assert!(
            (bottom
                - key_baseline(
                    *left_lines
                        .iter()
                        .chain(right_lines.iter())
                        .max()
                        .expect("lines stand")
                ))
            .abs()
                < 20.0,
            "the separator ends at the balanced text height: {bottom}"
        );
    }

    #[test]
    fn a_one_line_continuous_multi_column_section_stays_in_the_first_column() {
        let first = SECTION;
        let after = SECTION.replace(
            "<w:sectPr>",
            r#"<w:sectPr><w:type w:val="continuous"/><w:cols w:num="2" w:space="720"/>"#,
        );
        let blocks = format!(
            r"<w:p><w:pPr>{first}</w:pPr><w:r><w:t>Intro</w:t></w:r></w:p><w:p><w:r><w:t>One line</w:t></w:r></w:p>"
        );
        let parts = package(&[("word/document.xml", body(&blocks, &after).as_bytes())]);
        let laid = laid_out(&parts, Faces::carried()).expect("it renders");
        assert_eq!(laid.pages.len(), 1);
        let column_two = 72.0 + (595.3 - 144.0 - 36.0) / 2.0 + 36.0;
        let lines = lines_of(&laid.pages[0].items);
        let line = lines
            .iter()
            .find(|line| line.text.contains("One"))
            .unwrap_or_else(|| panic!("the one line is drawn: {lines:?}"));
        assert!(
            line.x_pt < column_two - 1.0,
            "the line stays in the first column: {} against {column_two}",
            line.x_pt
        );
    }

    #[test]
    fn a_next_column_section_starts_the_next_column_or_the_next_page() {
        let two = SECTION.replace(
            "<w:sectPr>",
            r#"<w:sectPr><w:cols w:num="2" w:space="720" w:sep="1"/>"#,
        );
        let after_columns = SECTION.replace(
            "<w:sectPr>",
            r#"<w:sectPr><w:type w:val="nextColumn"/><w:cols w:num="2" w:space="720" w:sep="1"/>"#,
        );
        let blocks = format!(
            r"<w:p><w:pPr>{two}</w:pPr><w:r><w:t>Left</w:t></w:r></w:p><w:p><w:r><w:t>Right</w:t></w:r></w:p>"
        );
        let parts = package(&[(
            "word/document.xml",
            body(&blocks, &after_columns).as_bytes(),
        )]);
        let laid = laid_out(&parts, Faces::carried()).expect("it renders");
        assert_eq!(laid.pages.len(), 1, "the next column stays on the page");
        let page = &laid.pages[0];
        let x = |word: &str| {
            page.items
                .iter()
                .find_map(|item| match item {
                    Item::Text(run) if run.text == word => Some(run.geometry.x_pt),
                    _ => None,
                })
                .expect("the word is drawn")
        };
        assert!(
            x("Left") < 100.0,
            "the first section stands in the first column"
        );
        assert!(
            x("Right") > 300.0,
            "the next section starts in the second column"
        );
        let separator = 72.0 + (595.3 - 144.0 - 36.0) / 2.0 + 18.0;
        assert!(
            separator_span(page, separator).is_some(),
            "the next-column section draws its column separator"
        );

        let after_page = SECTION.replace("<w:sectPr>", r#"<w:sectPr><w:type w:val="nextColumn"/>"#);
        let blocks = format!(
            r"<w:p><w:pPr>{SECTION}</w:pPr><w:r><w:t>Above</w:t></w:r></w:p><w:p><w:r><w:t>Below</w:t></w:r></w:p>"
        );
        let parts = package(&[("word/document.xml", body(&blocks, &after_page).as_bytes())]);
        let laid = laid_out(&parts, Faces::carried()).expect("it renders");
        assert_eq!(laid.pages.len(), 2, "a last column starts the next page");
    }

    #[test]
    fn an_explicit_page_break_in_a_planned_paragraph_adds_no_spurious_page() {
        let section = section_of_lines(4);
        let blocks = concat!(
            r#"<w:p><w:pPr><w:jc w:val="both"/><w:widowControl w:val="0"/></w:pPr><w:r>"#,
            r"<w:t>one</w:t><w:br/><w:t>two</w:t><w:br/><w:t>three</w:t>",
            r#"<w:br w:type="page"/><w:t>four</w:t><w:br/><w:t>five</w:t>"#,
            r"</w:r></w:p>",
        );
        let parts = package(&[("word/document.xml", body(blocks, &section).as_bytes())]);
        let laid = laid_out(&parts, Faces::carried()).expect("it renders");
        assert_eq!(
            laid.pages.len(),
            2,
            "only the explicit break turns the page"
        );
        let first: Vec<String> = lines_of(&laid.pages[0].items)
            .into_iter()
            .map(|line| line.text)
            .collect();
        assert_eq!(first, ["one", "two", "three"]);
        let second: Vec<String> = lines_of(&laid.pages[1].items)
            .into_iter()
            .map(|line| line.text)
            .collect();
        assert_eq!(second, ["four", "five"]);
    }

    #[test]
    fn a_keep_next_heading_stays_with_the_first_row_of_a_table() {
        let section = section_of_lines(3);
        let blocks = concat!(
            r"<w:p><w:r><w:t>f1</w:t><w:br/><w:t>f2</w:t></w:r></w:p>",
            r"<w:p><w:pPr><w:keepNext/></w:pPr><w:r><w:t>Head</w:t></w:r></w:p>",
            r#"<w:tbl><w:tblGrid><w:gridCol w:w="9026"/></w:tblGrid>"#,
            r"<w:tr><w:tc><w:p><w:r><w:t>Cell</w:t></w:r></w:p></w:tc></w:tr></w:tbl>",
        );
        let parts = package(&[("word/document.xml", body(blocks, &section).as_bytes())]);
        let laid = laid_out(&parts, Faces::carried()).expect("it renders");
        assert_eq!(laid.pages.len(), 2);
        let first: Vec<String> = lines_of(&laid.pages[0].items)
            .into_iter()
            .map(|line| line.text)
            .collect();
        assert_eq!(first, ["f1", "f2"], "the heading moves off the full page");
        let second: Vec<String> = lines_of(&laid.pages[1].items)
            .into_iter()
            .map(|line| line.text)
            .collect();
        assert!(
            second.iter().any(|line| line.contains("Head")),
            "the heading stays with the table: {second:?}"
        );
        assert!(
            second.iter().any(|line| line.contains("Cell")),
            "the table follows the heading: {second:?}"
        );
    }

    #[test]
    fn caps_and_small_caps_prefixes_match_the_measured_prefixes() {
        let faces = Faces::carried();
        let page = Page::new(595.3, 841.9);
        let text = "aßbBc";
        for (caps, small_caps) in [(true, false), (false, true)] {
            let look = Look {
                font: Font {
                    size: Some(10.0),
                    ..Font::default()
                },
                caps,
                small_caps,
                ..Look::default()
            };
            let prefixes = look.measure_prefixes(&page, faces, text, Direction::Ltr);
            assert_eq!(prefixes.len(), text.chars().count() + 1);
            assert!(prefixes[0].abs() <= page::FIT);
            let mut end = 0;
            for (at, character) in text.chars().enumerate() {
                end += character.len_utf8();
                let measured = look.measure(&page, faces, &text[..end], Direction::Ltr);
                assert!(
                    (prefixes[at + 1] - measured).abs() <= page::FIT,
                    "caps={caps} small_caps={small_caps} at {at}: {} against {measured}",
                    prefixes[at + 1]
                );
            }
            assert!(prefixes[text.chars().count()] > 0.0);
        }
    }

    #[test]
    fn a_paragraph_style_alignment_applies_through_the_style_chain_and_direct_overrides_it() {
        let styles = concat!(
            r#"<w:styles><w:docDefaults><w:pPrDefault><w:pPr><w:jc w:val="center"/></w:pPr></w:pPrDefault></w:docDefaults>"#,
            r#"<w:style w:type="paragraph" w:styleId="Right"><w:pPr><w:jc w:val="right"/></w:pPr></w:style>"#,
            r"</w:styles>",
        );
        let blocks = concat!(
            r"<w:p><w:r><w:t>Centred</w:t></w:r></w:p>",
            r#"<w:p><w:pPr><w:pStyle w:val="Right"/></w:pPr><w:r><w:t>Right</w:t></w:r></w:p>"#,
            r#"<w:p><w:pPr><w:pStyle w:val="Right"/><w:jc w:val="left"/></w:pPr><w:r><w:t>Left</w:t></w:r></w:p>"#,
        );
        let parts = package(&[
            ("word/document.xml", body(blocks, SECTION).as_bytes()),
            ("word/styles.xml", styles.as_bytes()),
        ]);
        let laid = laid_out(&parts, Faces::carried()).expect("it renders");
        let page = &laid.pages[0];
        let position = |word: &str| {
            text_items(page)
                .into_iter()
                .find(|item| item.text == word)
                .map(|item| (item.geometry.x_pt, item.width()))
                .expect("the word is drawn")
        };
        let left = 72.0;
        let right = 72.0 + (595.3 - 144.0);
        let (centred_x, centred_w) = position("Centred");
        assert!(
            (centred_x - (left + (right - left - centred_w) / 2.0)).abs() < 0.5,
            "the default style centres: {centred_x}"
        );
        let (right_x, right_w) = position("Right");
        assert!(
            (right_x + right_w - right).abs() < 0.5,
            "the style chain right-aligns: {right_x}"
        );
        let (left_x, _) = position("Left");
        assert!(
            (left_x - left).abs() < 0.5,
            "a direct alignment overrides the style: {left_x}"
        );
    }

    #[test]
    fn native_no_break_hyphen_draws_a_hyphen_and_never_breaks() {
        let faces = crate::test_support::font::uniform("alpha-beta");
        let narrow = r#"<w:ind w:left="4000" w:right="4326"/>"#;
        let laid = laid_out(
            &alone(&format!(
                r"<w:p><w:pPr>{narrow}</w:pPr><w:r><w:t>alpha</w:t><w:noBreakHyphen/><w:t>beta</w:t></w:r></w:p>"
            )),
            &faces,
        )
        .expect("it renders");
        let lines = lines_of(&laid.pages[0].items);
        assert_eq!(
            lines.len(),
            1,
            "the no-break hyphen offers no line break: {lines:?}"
        );
        assert_eq!(lines[0].text, "alpha-beta");
        assert!(
            !text_items(&laid.pages[0])
                .iter()
                .any(|item| item.text.contains(NO_BREAK_HYPHEN)),
            "the drawn text uses the ordinary hyphen"
        );
        let run = text_items(&laid.pages[0])
            .into_iter()
            .find(|item| !item.text.is_empty())
            .expect("the word is drawn");
        assert_eq!(run.text, "alpha-beta");
        assert!(run.clip_x.is_some(), "the too-wide word is clipped");
    }

    #[test]
    fn native_soft_hyphen_breaks_a_word_with_a_hyphen_and_is_stripped_when_unbroken() {
        let faces = crate::test_support::font::uniform("hyphenation-");
        let narrow = r#"<w:ind w:left="4000" w:right="4106"/>"#;
        let blocks = format!(
            r"<w:p><w:pPr>{narrow}</w:pPr><w:r><w:t>hy</w:t><w:softHyphen/><w:t>phenation</w:t></w:r></w:p>"
        );
        let laid = laid_out(&alone(&blocks), &faces).expect("it renders");
        let lines = lines_of(&laid.pages[0].items);
        let texts: Vec<String> = lines.iter().map(|line| line.text.clone()).collect();
        assert_eq!(texts, ["hy-", "phenation"]);
        let wide = laid_out(
            &alone(r"<w:p><w:r><w:t>hy</w:t><w:softHyphen/><w:t>phenation</w:t></w:r></w:p>"),
            &faces,
        )
        .expect("it renders");
        let lines = lines_of(&wide.pages[0].items);
        assert_eq!(lines.len(), 1);
        assert_eq!(lines[0].text, "hyphenation");
        assert!(
            !text_items(&wide.pages[0])
                .iter()
                .any(|item| item.text.contains('\u{AD}')),
            "an unbroken native soft hyphen is not drawn"
        );
    }

    #[test]
    fn a_clipped_word_that_moves_to_another_column_moves_its_clip() {
        let two = unequal_columns(3000, 5300);
        let word = "abcdefghij".repeat(4);
        let blocks = format!(
            r"<w:p><w:r><w:t>fill</w:t></w:r></w:p><w:p><w:r><w:t>{word}</w:t></w:r></w:p>"
        );
        let faces = crate::test_support::font::uniform(&format!("fill{word}"));
        let parts = package(&[("word/document.xml", body(&blocks, &two).as_bytes())]);
        let laid = laid_out(&parts, &faces).expect("it renders");
        let page = &laid.pages[0];
        let run = text_items(page)
            .into_iter()
            .find(|item| item.text == word)
            .expect("the word is drawn");
        let (left, right) = run.clip_x.expect("the word is clipped");
        assert!(
            (left - 258.0).abs() < 0.5 && (right - 523.0).abs() < 0.5,
            "the clip follows the second column: {left}..{right}"
        );
    }

    #[test]
    fn justified_text_recomputes_slack_when_moved_to_an_unequal_column() {
        let two = unequal_columns(3000, 5300);
        let text = ["aaaaa"; 20].join(" ");
        let blocks = format!(
            r#"<w:p><w:pPr><w:jc w:val="both"/></w:pPr><w:r><w:t>{text}</w:t></w:r></w:p>"#
        );
        let faces = crate::test_support::font::uniform("aaaaa");
        let parts = package(&[("word/document.xml", body(&blocks, &two).as_bytes())]);
        let laid = laid_out(&parts, &faces).expect("it renders");
        let page = &laid.pages[0];
        let right_column: Vec<&Text> = text_items(page)
            .into_iter()
            .filter(|item| item.geometry.x_pt >= 250.0)
            .collect();
        assert!(!right_column.is_empty(), "lines moved to the second column");
        let top = right_column
            .iter()
            .map(|item| item.geometry.baseline_pt)
            .fold(f64::INFINITY, f64::min);
        let first_line: Vec<&&Text> = right_column
            .iter()
            .filter(|item| (item.geometry.baseline_pt - top).abs() < 0.1)
            .collect();
        let left = first_line
            .iter()
            .map(|item| item.geometry.x_pt)
            .fold(f64::INFINITY, f64::min);
        let right = first_line
            .iter()
            .map(|item| item.geometry.x_pt + item.width())
            .fold(f64::NEG_INFINITY, f64::max);
        assert!(
            (left - 258.0).abs() < 0.5,
            "the line starts at the second column: {left}"
        );
        assert!(
            (right - 523.0).abs() < 0.5,
            "the widened slack reaches the second column's right edge: {right}"
        );
    }

    #[test]
    fn a_right_aligned_line_rewrapped_into_a_narrower_column_keeps_its_right_edge() {
        let two = unequal_columns(5300, 3000);
        let text = ["aaaaa"; 200].join(" ");
        let blocks = format!(
            r#"<w:p><w:pPr><w:jc w:val="right"/></w:pPr><w:r><w:t>{text}</w:t></w:r></w:p>"#
        );
        let faces = crate::test_support::font::uniform("aaaaa");
        let parts = package(&[("word/document.xml", body(&blocks, &two).as_bytes())]);
        let laid = laid_out(&parts, &faces).expect("it renders");
        let page = &laid.pages[0];
        let second: Vec<&Text> = text_items(page)
            .into_iter()
            .filter(|item| item.geometry.x_pt >= 373.0)
            .collect();
        assert!(!second.is_empty(), "lines moved to the second column");
        let right = second
            .iter()
            .map(|item| item.geometry.x_pt + item.width())
            .fold(f64::NEG_INFINITY, f64::max);
        assert!(
            (right - 523.0).abs() < 0.5,
            "the right-aligned line ends at the second column's edge: {right}"
        );
    }

    #[test]
    fn a_centered_indented_line_rewrapped_into_a_narrower_column_keeps_its_center() {
        let faces = crate::test_support::font::uniform("az");
        let section = unequal_two_column_section(&faces, 8);
        let filler = line_paragraph("", &["a"; 8]);
        let text = ["aaaaa"; 20].join(" ");
        let trailing = ["zzzzz"; 200].join(" ");
        let blocks = format!(
            r#"{filler}<w:p><w:pPr><w:jc w:val="center"/><w:ind w:firstLine="720"/></w:pPr><w:r><w:t>{text}</w:t></w:r></w:p><w:p><w:r><w:t>{trailing}</w:t></w:r></w:p>"#
        );
        let parts = package(&[("word/document.xml", body(&blocks, &section).as_bytes())]);
        let laid = laid_out(&parts, &faces).expect("it renders");
        let page = &laid.pages[0];
        let mut lines: std::collections::BTreeMap<i64, (f64, f64)> =
            std::collections::BTreeMap::new();
        for item in text_items(page) {
            if item.geometry.x_pt >= 373.0 && item.text == "aaaaa" {
                let entry = lines
                    .entry(line_key(item.geometry.baseline_pt))
                    .or_insert((f64::INFINITY, f64::NEG_INFINITY));
                entry.0 = entry.0.min(item.geometry.x_pt);
                entry.1 = entry.1.max(item.geometry.x_pt + item.width());
            }
        }
        assert!(!lines.is_empty(), "lines moved to the second column");
        let first = lines.keys().copied().min().expect("a line");
        for (key, (left, right)) in lines {
            let middle = f64::midpoint(left, right);
            let expected = if key == first {
                f64::midpoint(373.0 + 36.0, 523.0)
            } else {
                448.0
            };
            assert!(
                (middle - expected).abs() < 0.5,
                "the centered line at baseline {} keeps its box's center: {middle}",
                key_baseline(key)
            );
        }
    }

    #[test]
    fn a_centered_first_line_with_an_indent_centers_its_own_extent() {
        let blocks = r#"<w:p><w:pPr><w:jc w:val="center"/><w:ind w:firstLine="720"/></w:pPr><w:r><w:t>aaa</w:t></w:r></w:p>"#;
        let laid = laid_out(&alone(blocks), Faces::carried()).expect("it renders");
        let page = &laid.pages[0];
        let items = text_items(page);
        let left = items
            .iter()
            .map(|item| item.geometry.x_pt)
            .fold(f64::INFINITY, f64::min);
        let right = items
            .iter()
            .map(|item| item.geometry.x_pt + item.width())
            .fold(f64::NEG_INFINITY, f64::max);
        let middle = f64::midpoint(left, right);
        let column = f64::midpoint(72.0 + 36.0, column_right(page));
        assert!(
            (middle - column).abs() < 0.5,
            "the indented first line is centered in its own box: {middle} against {column}"
        );
    }

    #[test]
    fn a_justified_last_line_rewrapped_into_a_narrower_column_is_not_stretched() {
        let faces = crate::test_support::font::uniform("az");
        let section = unequal_two_column_section(&faces, 8);
        let filler = line_paragraph("", &["a"; 8]);
        let text = ["aaaaa"; 8].join(" ");
        let trailing = ["zzzzz"; 200].join(" ");
        let blocks = format!(
            r#"{filler}<w:p><w:pPr><w:jc w:val="both"/></w:pPr><w:r><w:t>{text}</w:t></w:r></w:p><w:p><w:r><w:t>{trailing}</w:t></w:r></w:p>"#
        );
        let parts = package(&[("word/document.xml", body(&blocks, &section).as_bytes())]);
        let laid = laid_out(&parts, &faces).expect("it renders");
        let page = &laid.pages[0];
        let mut lines: std::collections::BTreeMap<i64, (f64, f64)> =
            std::collections::BTreeMap::new();
        for item in text_items(page) {
            if item.geometry.x_pt >= 373.0 && item.text == "aaaaa" {
                let entry = lines
                    .entry(line_key(item.geometry.baseline_pt))
                    .or_insert((f64::INFINITY, f64::NEG_INFINITY));
                entry.0 = entry.0.min(item.geometry.x_pt);
                entry.1 = entry.1.max(item.geometry.x_pt + item.width());
            }
        }
        assert!(lines.len() >= 2, "the moved line rewrapped: {lines:?}");
        let ends: Vec<f64> = lines.values().map(|(_, right)| *right).collect();
        assert!(
            (ends[0] - 523.0).abs() < 0.5,
            "the earlier line is justified to the column's edge: {}",
            ends[0]
        );
        assert!(
            ends[ends.len() - 1] < 523.0 - 5.0,
            "the paragraph's last line is left alone: {}",
            ends[ends.len() - 1]
        );
    }

    #[test]
    fn a_justified_paragraph_keeps_its_remaining_lines_justified_after_a_rewrap() {
        let faces = crate::test_support::font::uniform("az");
        let section = unequal_two_column_section(&faces, 8);
        let filler = line_paragraph("", &["a"; 8]);
        let text = ["aaaaa"; 80].join(" ");
        let blocks = format!(
            r#"{filler}<w:p><w:pPr><w:jc w:val="both"/></w:pPr><w:r><w:t>{text}</w:t></w:r></w:p>"#
        );
        let parts = package(&[("word/document.xml", body(&blocks, &section).as_bytes())]);
        let laid = laid_out(&parts, &faces).expect("it renders");
        let mut lines: std::collections::BTreeMap<i64, f64> = std::collections::BTreeMap::new();
        for item in text_items(&laid.pages[0]) {
            if item.geometry.x_pt >= 373.0 && item.text == "aaaaa" {
                let right = item.geometry.x_pt + item.width();
                let entry = lines
                    .entry(line_key(item.geometry.baseline_pt))
                    .or_insert(right);
                *entry = entry.max(right);
            }
        }
        assert!(
            lines.len() >= 3,
            "the paragraph wraps after the rewrap: {lines:?}"
        );
        let ends: Vec<f64> = lines.values().copied().collect();
        for (index, end) in ends.iter().enumerate() {
            if index + 1 == ends.len() && laid.pages.len() == 1 {
                assert!(
                    *end < 523.0 - 5.0,
                    "the paragraph's last line stays at its natural width: {end}"
                );
            } else {
                assert!(
                    (end - 523.0).abs() < 0.5,
                    "line {index} keeps the second column's right edge: {end}"
                );
            }
        }
    }

    #[test]
    fn a_strongly_justified_underlined_line_merges_into_one_band() {
        let text = "aa bb";
        let faces = crate::test_support::font::uniform(text);
        let laid = laid_out(
            &alone(&format!(
                r#"<w:p><w:pPr><w:jc w:val="distribute"/></w:pPr><w:r><w:rPr><w:u w:val="single"/></w:rPr><w:t>{text}</w:t></w:r></w:p>"#
            )),
            &faces,
        )
        .expect("it renders");
        let rules = rule_items(&laid.pages[0]);
        assert_eq!(rules.len(), 1, "one underline spans both words: {rules:?}");
        assert!(
            rules[0].width_pt > 200.0,
            "the band crosses the stretched space: {}",
            rules[0].width_pt
        );
    }

    #[test]
    fn a_list_item_after_a_deeper_first_item_uses_its_own_start() {
        let levels = concat!(
            r#"<w:lvl w:ilvl="0"><w:start w:val="5"/><w:numFmt w:val="decimal"/>"#,
            r#"<w:lvlText w:val="%1."/></w:lvl>"#,
            r#"<w:lvl w:ilvl="1"><w:start w:val="1"/><w:numFmt w:val="decimal"/>"#,
            r#"<w:lvlText w:val="%1.%2"/></w:lvl>"#,
        );
        let numbering = format!(
            r#"<w:numbering><w:abstractNum w:abstractNumId="0">{levels}</w:abstractNum><w:num w:numId="1"><w:abstractNumId w:val="0"/></w:num></w:numbering>"#
        );
        let blocks = [
            numbered_paragraph(1, "1", "item"),
            numbered_paragraph(0, "1", "item"),
        ]
        .concat();
        let laid = laid_out(&numbered(&blocks, &numbering), Faces::carried()).expect("it renders");
        let markers: Vec<String> = text_items(&laid.pages[0])
            .into_iter()
            .map(|item| item.text.clone())
            .filter(|text| text != "item")
            .collect();
        assert_eq!(markers, ["5.1", "5."]);
    }

    #[test]
    fn document_stated_formats_are_escaped_in_notes() {
        let section = SECTION.replace(
            "<w:sectPr>",
            r#"<w:sectPr><w:pgNumType w:start="1" w:fmt="bad&#10;fmt"/>"#,
        );
        let numbering = concat!(
            r#"<w:numbering><w:abstractNum w:abstractNumId="0">"#,
            r#"<w:lvl w:ilvl="0"><w:start w:val="1"/><w:numFmt w:val="bad&#10;fmt"/>"#,
            r#"<w:lvlText w:val="%1."/></w:lvl></w:abstractNum>"#,
            r#"<w:num w:numId="1"><w:abstractNumId w:val="0"/></w:num></w:numbering>"#,
        );
        let blocks = numbered_paragraph(0, "1", "item");
        let parts = package(&[
            ("word/document.xml", body(&blocks, &section).as_bytes()),
            ("word/numbering.xml", numbering.as_bytes()),
        ]);
        let laid = laid_out(&parts, Faces::carried()).expect("it renders");
        let page = &laid.pages[0];
        assert!(
            page.report
                .notes
                .iter()
                .all(|note| !note.chars().any(char::is_control)),
            "no note carries a control character: {:?}",
            page.report.notes
        );
        let escaped = "bad\\nfmt";
        for key in ["render_page_number_fallback", "render_numbering_fallback"] {
            let expected = vocabulary().marks.format(key, &[("format", escaped)]);
            assert!(
                page.report.notes.contains(&expected),
                "the {key} note escapes its format: {:?}",
                page.report.notes
            );
        }
    }

    #[test]
    fn a_clipped_word_past_the_page_edge_is_named_as_a_gap() {
        let blocks = concat!(
            r#"<w:p><w:pPr><w:ind w:left="12000" w:right="2000"/></w:pPr>"#,
            r"<w:r><w:t>word</w:t></w:r></w:p>",
        );
        let laid = laid_out(&alone(blocks), Faces::carried()).expect("it renders");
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
            "the clipped word past the page is named: {:?}",
            pages[0].unshown
        );
    }

    #[test]
    fn a_huge_page_number_start_saturates_without_overflow() {
        let section = SECTION.replace(
            "<w:sectPr>",
            concat!(
                r#"<w:sectPr><w:pgNumType w:start="18446744073709551615"/>"#,
                r#"<w:footerReference w:type="default" r:id="rIdFooter"/>"#,
            ),
        );
        let footer = concat!(
            r"<w:ftr><w:p><w:r>",
            r#"<w:fldChar w:fldCharType="begin"/></w:r>"#,
            r"<w:r><w:instrText>PAGE</w:instrText></w:r>",
            r#"<w:r><w:fldChar w:fldCharType="separate"/></w:r>"#,
            r#"<w:r><w:fldChar w:fldCharType="end"/></w:r></w:p></w:ftr>"#,
        );
        let blocks = r#"<w:p><w:r><w:t>One</w:t><w:br w:type="page"/><w:t>Two</w:t></w:r></w:p>"#;
        let parts = package(&[
            ("word/document.xml", body(blocks, &section).as_bytes()),
            (
                "word/_rels/document.xml.rels",
                relationships(&[("rIdFooter", "footer1.xml")]).as_bytes(),
            ),
            ("word/footer1.xml", footer.as_bytes()),
        ]);
        let laid = laid_out(&parts, Faces::carried()).expect("it renders");
        assert_eq!(laid.pages.len(), 2);
        let label = "9223372036854775807";
        for page in &laid.pages {
            assert!(
                lines_of(&page.items)
                    .iter()
                    .any(|line| line.text.contains(label)),
                "the saturated page number is printed: {:?}",
                lines_of(&page.items)
            );
        }
    }

    #[test]
    fn a_multi_column_section_paginates_without_a_spill_page() {
        let two = section_of_lines(10).replace(
            "<w:sectPr>",
            r#"<w:sectPr><w:cols w:num="2" w:space="720"/>"#,
        );
        let text = "alpha beta gamma delta ".repeat(100);
        let blocks = format!("<w:p><w:r><w:t>{text}</w:t></w:r></w:p>");
        let parts = package(&[("word/document.xml", body(&blocks, &two).as_bytes())]);
        let laid = laid_out(&parts, Faces::carried()).expect("it renders");
        let counts: Vec<usize> = laid
            .pages
            .iter()
            .map(|page| lines_of(&page.items).len())
            .collect();
        assert_eq!(laid.pages.len(), 3, "{counts:?}");
        assert_eq!(counts, [20, 20, 10]);
        let xs: Vec<f64> = lines_of(&laid.pages[0].items)
            .into_iter()
            .map(|line| line.x_pt)
            .collect();
        assert!(
            xs.windows(2).all(|pair| pair[0] <= pair[1] + 0.01),
            "the first column is read before the second: {xs:?}"
        );
        let first = "alpha beta gamma delta ".repeat(50);
        let second = "one two three four ".repeat(50);
        let blocks = format!(
            r#"<w:p><w:r><w:t>{first}</w:t><w:br w:type="page"/><w:t>{second}</w:t></w:r></w:p>"#
        );
        let parts = package(&[("word/document.xml", body(&blocks, &two).as_bytes())]);
        let laid = laid_out(&parts, Faces::carried()).expect("it renders");
        let counts: Vec<usize> = laid
            .pages
            .iter()
            .map(|page| lines_of(&page.items).len())
            .collect();
        assert_eq!(laid.pages.len(), 3, "{counts:?}");
        assert_eq!(counts[0], 20, "the page before the explicit break is full");
        assert_eq!(counts[1], 5);
        assert_eq!(counts[2], 19);
    }

    #[test]
    fn a_multi_column_flow_past_the_page_bound_stops_and_names_the_truncation() {
        let two = section_of_lines(1).replace(
            "<w:sectPr>",
            r#"<w:sectPr><w:cols w:num="2" w:space="720"/>"#,
        );
        let lines = vec!["a"; 2002];
        let blocks = line_paragraph("", &lines);
        let parts = package(&[("word/document.xml", body(&blocks, &two).as_bytes())]);
        let laid = laid_out(&parts, Faces::carried()).expect("it renders");
        assert_eq!(laid.pages.len(), vocabulary().render.pages_max);
        assert!(
            laid.unshown
                .contains(&crate::render::finish::truncated_mark()),
            "the pages past the bound are named: {:?}",
            laid.unshown
        );
    }

    #[test]
    fn a_multi_column_section_with_a_line_taller_than_its_body_still_finishes() {
        let two = concat!(
            r#"<w:sectPr><w:pgSz w:w="11906" w:h="400"/>"#,
            r#"<w:pgMar w:top="1440" w:right="1440" w:bottom="1440" w:left="1440"/>"#,
            r#"<w:cols w:num="2" w:space="720"/></w:sectPr>"#,
        );
        let blocks = r#"<w:p><w:pPr><w:rPr><w:sz w:val="400"/></w:rPr></w:pPr><w:r><w:rPr><w:sz w:val="400"/></w:rPr><w:t>Tall</w:t></w:r></w:p>"#;
        let parts = package(&[("word/document.xml", body(blocks, two).as_bytes())]);
        let laid = laid_out(&parts, Faces::carried()).expect("it renders");
        assert!(!laid.pages.is_empty());
        assert!(laid.pages.len() <= vocabulary().render.pages_max);
    }

    #[test]
    fn a_page_break_before_starts_a_page_at_the_top_of_a_column() {
        let two = SECTION.replace(
            "<w:sectPr>",
            r#"<w:sectPr><w:cols w:num="2" w:space="720"/>"#,
        );
        let blocks = concat!(
            r#"<w:p><w:r><w:t>Left</w:t><w:br w:type="column"/></w:r></w:p>"#,
            r#"<w:p><w:pPr><w:pageBreakBefore/></w:pPr><w:r><w:t>Next</w:t></w:r></w:p>"#,
        );
        let parts = package(&[("word/document.xml", body(blocks, &two).as_bytes())]);
        let laid = laid_out(&parts, Faces::carried()).expect("it renders");
        assert_eq!(laid.pages.len(), 2, "a column top is not a page top");
        assert!(
            lines_of(&laid.pages[1].items)
                .iter()
                .any(|line| line.text.contains("Next"))
        );
    }

    #[test]
    fn a_keep_next_paragraph_keeps_its_own_planned_lines() {
        let filler: String = (0..55).map(|at| one_line(&format!("filler{at}"))).collect();
        let target = line_paragraph(
            r#"<w:keepNext/><w:widowControl w:val="0"/>"#,
            &["one", "two", "three"],
        );
        let next = one_line("next");
        let blocks = format!("{filler}{target}{next}");
        let parts = package(&[(
            "word/document.xml",
            body(&blocks, &section_of_lines(57)).as_bytes(),
        )]);
        let laid = laid_out(&parts, Faces::carried()).expect("it renders");
        assert_eq!(
            lines_of(&laid.pages[0].items).len(),
            57,
            "the keep-next paragraph's first lines stay on the page it starts on"
        );
    }
    #[test]
    fn a_multi_column_page_after_an_explicit_page_break_balances_its_lines() {
        let two = section_of_lines(10).replace(
            "<w:sectPr>",
            r#"<w:sectPr><w:cols w:num="2" w:space="720"/>"#,
        );
        let target = line_paragraph(
            "<w:pageBreakBefore/>",
            &["one", "two", "three", "four", "five"],
        );
        let blocks = format!("{}{target}", one_line("Before"));
        let parts = package(&[("word/document.xml", body(&blocks, &two).as_bytes())]);
        let laid = laid_out(&parts, Faces::carried()).expect("it renders");
        assert_eq!(laid.pages.len(), 2);
        let page = &laid.pages[1];
        let middle = 72.0 + (page.geometry.width_pt - 144.0 - 36.0) / 2.0 + 18.0;
        let lines = lines_of(&page.items);
        let left = lines.iter().filter(|line| line.x_pt < middle).count();
        let right = lines.len() - left;
        assert_eq!(lines.len(), 5, "{lines:?}");
        assert!(left.abs_diff(right) <= 1, "{left} against {right}");
    }
    #[test]
    fn a_reflowed_list_item_keeps_its_marker_and_text_apart() {
        let faces = crate::test_support::font::uniform("alpha beta gamma delta 10.");
        let section = unequal_two_column_section(&faces, 8);
        let numbering = concat!(
            r#"<w:numbering><w:abstractNum w:abstractNumId="0">"#,
            r#"<w:lvl w:ilvl="0"><w:start w:val="10"/><w:numFmt w:val="decimal"/>"#,
            r#"<w:lvlText w:val="%1."/><w:lvlJc w:val="right"/>"#,
            r#"<w:pPr><w:ind w:left="720" w:hanging="180"/></w:pPr></w:lvl>"#,
            r#"</w:abstractNum><w:num w:numId="1"><w:abstractNumId w:val="0"/></w:num></w:numbering>"#,
        );
        let filler = line_paragraph("", &["a"; 8]);
        let target = r#"<w:p><w:pPr><w:numPr><w:ilvl w:val="0"/><w:numId w:val="1"/></w:numPr></w:pPr><w:r><w:t>alpha beta gamma delta</w:t></w:r></w:p>"#;
        let blocks = format!("{filler}{target}");
        let parts = package(&[
            ("word/document.xml", body(&blocks, &section).as_bytes()),
            ("word/numbering.xml", numbering.as_bytes()),
        ]);
        let laid = laid_out(&parts, &faces).expect("it renders");
        let items = text_items(&laid.pages[0]);
        let marker = items
            .iter()
            .find(|item| item.text == "10.")
            .expect("the marker");
        let alpha = items
            .iter()
            .find(|item| item.text == "alpha")
            .expect("the word after the marker");
        assert!(
            alpha.geometry.x_pt >= marker.geometry.x_pt + marker.width() - 0.01,
            "the text starts after the marker: {} against {}",
            alpha.geometry.x_pt,
            marker.geometry.x_pt + marker.width()
        );
        let line = lines_of(&laid.pages[0].items)
            .into_iter()
            .find(|line| line.text.contains("alpha"))
            .expect("the reflowed line");
        assert!(
            line.text.starts_with("10. alpha"),
            "the marker and text stay separate in the line: {:?}",
            line.text
        );
    }

    #[test]
    fn unequal_columns_paginate_by_each_columns_width() {
        let two = unequal_columns(5300, 3000);
        let text = vec!["alpha"; 120].join(" ");
        let blocks = format!(r"<w:p><w:r><w:t>{text}</w:t></w:r></w:p>");
        let parts = package(&[("word/document.xml", body(&blocks, &two).as_bytes())]);
        let laid = laid_out(&parts, Faces::carried()).expect("it renders");
        assert_eq!(laid.pages.len(), 1, "the two columns fit one page");
        let lines = lines_of(&laid.pages[0].items);
        let middle = 72.0 + 265.0 + 18.0;
        let left = lines.iter().filter(|line| line.x_pt < middle).count();
        let right = lines.len() - left;
        assert!(left > 0 && right > 0, "{left} against {right}");
        assert!(
            text_items(&laid.pages[0]).iter().all(|item| {
                item.geometry.x_pt + item.width() <= laid.pages[0].geometry.width_pt + 0.5
            }),
            "no run runs past the page"
        );
    }
    const TEST_THEME: &str = concat!(
        r#"<a:theme xmlns:a="http://schemas.openxmlformats.org/drawingml/2006/main">"#,
        r#"<a:themeElements><a:clrScheme name="Test">"#,
        r#"<a:dk1><a:srgbClr val="000000"/></a:dk1>"#,
        r#"<a:lt1><a:srgbClr val="FFFFFF"/></a:lt1>"#,
        r#"<a:accent1><a:srgbClr val="FF0000"/></a:accent1>"#,
        r#"</a:clrScheme></a:themeElements></a:theme>"#,
    );

    #[test]
    fn a_table_style_formats_its_header_row_and_draws_its_fill_and_border() {
        let styles = concat!(
            r#"<w:styles><w:docDefaults><w:rPrDefault/><w:pPrDefault/></w:docDefaults>"#,
            r#"<w:style w:type="table" w:styleId="TableNormal" w:default="true">"#,
            r#"<w:tblPr><w:tblCellMar><w:top w:w="0"/><w:left w:w="108"/><w:bottom w:w="0"/>"#,
            r#"<w:right w:w="108"/></w:tblCellMar></w:tblPr></w:style>"#,
            r#"<w:style w:type="table" w:styleId="Styled"><w:basedOn w:val="TableNormal"/>"#,
            r#"<w:rPr><w:sz w:val="20"/></w:rPr>"#,
            r#"<w:tblStylePr w:type="firstRow"><w:pPr><w:jc w:val="center"/></w:pPr>"#,
            r#"<w:rPr><w:b/><w:sz w:val="40"/><w:color w:val="unused" w:themeColor="accent1"/></w:rPr>"#,
            r#"<w:tcPr><w:shd w:val="clear" w:fill="DDEEFF"/>"#,
            r#"<w:tcBorders><w:bottom w:val="double" w:sz="12"/></w:tcBorders></w:tcPr>"#,
            r#"</w:tblStylePr></w:style></w:styles>"#,
        );
        let table = concat!(
            r#"<w:tbl><w:tblPr><w:tblStyle w:val="Styled"/><w:tblLook w:firstRow="1"/></w:tblPr>"#,
            r#"<w:tblGrid><w:gridCol w:w="4000"/></w:tblGrid>"#,
            r#"<w:tr><w:tc><w:p><w:r><w:t>Head</w:t></w:r></w:p></w:tc></w:tr>"#,
            r#"<w:tr><w:tc><w:p><w:r><w:t>Body</w:t></w:r></w:p></w:tc></w:tr></w:tbl>"#,
        );
        let parts = package(&[
            ("word/document.xml", body(table, SECTION).as_bytes()),
            ("word/styles.xml", styles.as_bytes()),
            ("word/theme/theme1.xml", TEST_THEME.as_bytes()),
        ]);
        let laid = laid_out(&parts, Faces::carried()).expect("it renders");
        let page = &laid.pages[0];
        let items = text_items(page);
        let head = items
            .iter()
            .find(|item| item.text == "Head")
            .expect("the header text is drawn");
        assert!(head.style.bold, "the header run is bold");
        assert!((head.geometry.size_pt - 20.0).abs() < 0.01, "header size");
        assert!(
            (head.style.colour[0] - 1.0).abs() < 0.01
                && head.style.colour[1] < 0.01
                && head.style.colour[2] < 0.01,
            "the theme colour resolved to red: {:?}",
            head.style.colour
        );
        let body = items
            .iter()
            .find(|item| item.text == "Body")
            .expect("the body text is drawn");
        assert!(!body.style.bold, "the body run is not bold");
        assert!((body.geometry.size_pt - 10.0).abs() < 0.01, "body size");
        let fill = page.items.iter().find_map(|item| match item {
            Item::Rule(rule) if same_colour(rule.colour, page::colour(Some("DDEEFF")).unwrap()) => {
                Some(rule)
            }
            _ => None,
        });
        assert!(
            fill.is_some(),
            "the header cell's fill is drawn behind its text"
        );
        let double = page.items.iter().any(|item| match item {
            Item::Shape(shape) => shape.paths.iter().any(|path| {
                path.stroke
                    .as_ref()
                    .is_some_and(|stroke| stroke.compound == page::Compound::Double)
            }),
            _ => false,
        });
        assert!(double, "the header cell's double bottom border is drawn");
    }

    #[test]
    fn a_solid_shading_draws_a_fill_before_the_cell_s_text() {
        let table = concat!(
            r#"<w:tbl><w:tblGrid><w:gridCol w:w="4000"/></w:tblGrid><w:tr><w:tc><w:tcPr>"#,
            r#"<w:shd w:val="solid" w:color="00FF00"/></w:tcPr>"#,
            r#"<w:p><w:r><w:t>Shaded</w:t></w:r></w:p></w:tc></w:tr></w:tbl>"#,
        );
        let parts = package(&[("word/document.xml", body(table, SECTION).as_bytes())]);
        let laid = laid_out(&parts, Faces::carried()).expect("it renders");
        let page = &laid.pages[0];
        let green = page::colour(Some("00FF00")).unwrap();
        let fill_at = page
            .items
            .iter()
            .position(|item| matches!(item, Item::Rule(rule) if same_colour(rule.colour, green)))
            .expect("the solid fill's pattern colour fills the cell");
        let text_at = page
            .items
            .iter()
            .position(|item| matches!(item, Item::Text(text) if text.text == "Shaded"))
            .expect("the text on the shading is drawn");
        assert!(fill_at < text_at, "the fill is drawn before the text");
    }

    #[test]
    fn table_borders_resolve_cell_over_table_heavier_and_tie() {
        let table = concat!(
            r#"<w:tbl><w:tblPr><w:tblBorders>"#,
            r#"<w:top w:val="single" w:sz="4"/><w:left w:val="single" w:sz="4"/>"#,
            r#"<w:bottom w:val="single" w:sz="4"/><w:right w:val="single" w:sz="4"/>"#,
            r#"<w:insideH w:val="single" w:sz="4"/><w:insideV w:val="single" w:sz="4"/>"#,
            r#"</w:tblBorders></w:tblPr><w:tblGrid><w:gridCol w:w="2000"/><w:gridCol w:w="2000"/></w:tblGrid>"#,
            r#"<w:tr><w:tc><w:tcPr><w:tcBorders><w:top w:val="single" w:sz="8" w:color="112233"/>"#,
            r#"<w:right w:val="single" w:sz="16" w:color="FF0000"/></w:tcBorders></w:tcPr>"#,
            r#"<w:p><w:r><w:t>A</w:t></w:r></w:p></w:tc>"#,
            r#"<w:tc><w:tcPr><w:tcBorders><w:left w:val="single" w:sz="4" w:color="0000FF"/></w:tcBorders></w:tcPr>"#,
            r#"<w:p><w:r><w:t>B</w:t></w:r></w:p></w:tc></w:tr>"#,
            r#"<w:tr><w:tc><w:tcPr><w:tcBorders><w:right w:val="single" w:sz="8" w:color="00FF00"/></w:tcBorders></w:tcPr>"#,
            r#"<w:p><w:r><w:t>C</w:t></w:r></w:p></w:tc>"#,
            r#"<w:tc><w:tcPr><w:tcBorders><w:left w:val="single" w:sz="8" w:color="0000FF"/></w:tcBorders></w:tcPr>"#,
            r#"<w:p><w:r><w:t>D</w:t></w:r></w:p></w:tc></w:tr></w:tbl>"#,
        );
        let parts = package(&[("word/document.xml", body(table, SECTION).as_bytes())]);
        let laid = laid_out(&parts, Faces::carried()).expect("it renders");
        let page = &laid.pages[0];
        let rules: Vec<&Rule> = page
            .items
            .iter()
            .filter_map(|item| match item {
                Item::Rule(rule) => Some(rule),
                _ => None,
            })
            .collect();
        let red = page::colour(Some("FF0000")).unwrap();
        let blue = page::colour(Some("0000FF")).unwrap();
        let top_colour = page::colour(Some("112233")).unwrap();
        assert!(
            rules
                .iter()
                .any(|rule| same_colour(rule.colour, red) && (rule.width_pt - 2.0).abs() < 0.01),
            "the heavier cell border wins the shared edge: {rules:?}"
        );
        assert!(
            rules
                .iter()
                .any(|rule| same_colour(rule.colour, blue) && (rule.width_pt - 1.0).abs() < 0.01),
            "an equal-weight tie takes the darker border: {rules:?}"
        );
        assert!(
            rules
                .iter()
                .any(|rule| same_colour(rule.colour, top_colour)
                    && (rule.height_pt - 1.0).abs() < 0.01),
            "the cell's own top border beats the table's: {rules:?}"
        );
    }

    #[test]
    fn double_dashed_and_wave_borders_draw_their_forms_and_name_wave_forms() {
        let table = concat!(
            r#"<w:tbl><w:tblGrid><w:gridCol w:w="4000"/></w:tblGrid><w:tr><w:tc><w:tcPr><w:tcBorders>"#,
            r#"<w:top w:val="double" w:sz="12"/><w:bottom w:val="dashed" w:sz="8"/>"#,
            r#"<w:left w:val="wave" w:sz="8"/><w:right w:val="doubleWave" w:sz="8"/>"#,
            r#"</w:tcBorders></w:tcPr><w:p><w:r><w:t>Forms</w:t></w:r></w:p></w:tc></w:tr></w:tbl>"#,
        );
        let parts = package(&[("word/document.xml", body(table, SECTION).as_bytes())]);
        let laid = laid_out(&parts, Faces::carried()).expect("it renders");
        let page = &laid.pages[0];
        let strokes: Vec<&page::Stroke> = page
            .items
            .iter()
            .filter_map(|item| match item {
                Item::Shape(shape) => shape.paths.first().and_then(|path| path.stroke.as_ref()),
                _ => None,
            })
            .collect();
        assert!(
            strokes.iter().any(|stroke| {
                stroke.compound == page::Compound::Double && stroke.dash.is_none()
            }),
            "the double border draws as a double stroke"
        );
        assert!(
            strokes.iter().any(|stroke| {
                stroke.compound == page::Compound::Single && stroke.dash.is_some()
            }),
            "the dashed border draws with its dash"
        );
        assert!(
            page.report
                .notes
                .iter()
                .any(|note| note.contains("the wave form")),
            "the wave form is named: {:?}",
            page.report.notes
        );
        assert!(
            page.report.notes.iter().any(|note| {
                note.contains("the double wave form")
                    && note.contains("drawn as a double dashed border")
            }),
            "the double wave form is named: {:?}",
            page.report.notes
        );
    }

    #[test]
    fn a_vertical_merge_draws_its_content_once_across_its_rows() {
        let table = concat!(
            r#"<w:tbl><w:tblGrid><w:gridCol w:w="4000"/></w:tblGrid>"#,
            r#"<w:tr><w:tc><w:tcPr><w:vMerge w:val="restart"/></w:tcPr>"#,
            r#"<w:p><w:r><w:t>Merged</w:t></w:r></w:p></w:tc></w:tr>"#,
            r#"<w:tr><w:tc><w:tcPr><w:vMerge/></w:tcPr>"#,
            r#"<w:p><w:r><w:t>Covered</w:t></w:r></w:p></w:tc></w:tr></w:tbl>"#,
        );
        let parts = package(&[("word/document.xml", body(table, SECTION).as_bytes())]);
        let laid = laid_out(&parts, Faces::carried()).expect("it renders");
        let items = text_items(&laid.pages[0]);
        let merged = items.iter().filter(|item| item.text == "Merged").count();
        assert_eq!(merged, 1, "the merged cell's text is drawn once");
        assert!(
            !items.iter().any(|item| item.text == "Covered"),
            "a continued cell is not drawn as a separate cell"
        );
    }

    #[test]
    fn a_vertical_merge_crossing_a_page_break_names_the_split() {
        let section = section_of_lines(3);
        let table = concat!(
            r#"<w:tbl><w:tblGrid><w:gridCol w:w="4000"/></w:tblGrid>"#,
            r#"<w:tr><w:tc><w:tcPr><w:vMerge w:val="restart"/></w:tcPr>"#,
            r#"<w:p><w:r><w:t>one</w:t><w:br/><w:t>two</w:t><w:br/><w:t>three</w:t><w:br/><w:t>four</w:t><w:br/><w:t>five</w:t></w:r></w:p></w:tc></w:tr>"#,
            r#"<w:tr><w:tc><w:tcPr><w:vMerge/></w:tcPr><w:p/></w:tc></w:tr></w:tbl>"#,
        );
        let parts = package(&[("word/document.xml", body(table, &section).as_bytes())]);
        let laid = laid_out(&parts, Faces::carried()).expect("it renders");
        let notes: Vec<&String> = laid
            .pages
            .iter()
            .flat_map(|page| page.report.notes.iter())
            .collect();
        assert!(
            notes
                .iter()
                .any(|note| note.contains("merged cell crosses a page or column boundary")),
            "the split merge is named: {notes:?}"
        );
    }

    #[test]
    fn exact_and_at_least_row_heights_size_and_clip_rows() {
        let line = default_line_height();
        let exact = format!("{:.0}", (line * 20.0).round());
        let table = format!(
            concat!(
                r#"<w:tbl><w:tblGrid><w:gridCol w:w="4000"/></w:tblGrid>"#,
                r#"<w:tr><w:trPr><w:trHeight w:val="600" w:hRule="atLeast"/></w:trPr>"#,
                r#"<w:tc><w:tcPr><w:shd w:val="clear" w:fill="112233"/></w:tcPr>"#,
                r#"<w:p><w:r><w:t>Short</w:t></w:r></w:p></w:tc></w:tr>"#,
                r#"<w:tr><w:trPr><w:trHeight w:val="{exact}" w:hRule="exact"/></w:trPr>"#,
                r#"<w:tc><w:p><w:r><w:t>one</w:t><w:br/><w:t>two</w:t><w:br/><w:t>three</w:t></w:r></w:p></w:tc></w:tr></w:tbl>"#,
            ),
            exact = exact
        );
        let parts = package(&[("word/document.xml", body(&table, SECTION).as_bytes())]);
        let laid = laid_out(&parts, Faces::carried()).expect("it renders");
        let page = &laid.pages[0];
        let fill = page
            .items
            .iter()
            .find_map(|item| match item {
                Item::Rule(rule)
                    if same_colour(rule.colour, page::colour(Some("112233")).unwrap()) =>
                {
                    Some(rule)
                }
                _ => None,
            })
            .expect("the at-least row's fill is drawn");
        assert!(
            fill.height_pt >= 30.0 - 0.01,
            "an at-least row grows to the stated 30 points: {}",
            fill.height_pt
        );
        let items = text_items(page);
        let mut drawn = 0_usize;
        for word in ["one", "two", "three"] {
            drawn += items.iter().filter(|item| item.text == word).count();
        }
        assert!(drawn < 3, "the exact row clips lines: {items:?}");
        let hidden = 3 - drawn;
        let line_note = format!("{hidden} line");
        assert!(
            page.report
                .stated
                .iter()
                .any(|note| note.contains(&line_note) && note.contains("clipped")),
            "the clipped lines are named: {:?}",
            page.report.stated
        );
    }

    #[test]
    fn a_cant_split_row_taller_than_a_page_splits_and_is_named() {
        let section = section_of_lines(2);
        let table = concat!(
            r#"<w:tbl><w:tblGrid><w:gridCol w:w="4000"/></w:tblGrid>"#,
            r#"<w:tr><w:trPr><w:cantSplit/></w:trPr><w:tc><w:p><w:r>"#,
            r#"<w:t>a</w:t><w:br/><w:t>b</w:t><w:br/><w:t>c</w:t><w:br/><w:t>d</w:t><w:br/><w:t>e</w:t><w:br/><w:t>f</w:t></w:r></w:p></w:tc></w:tr></w:tbl>"#,
        );
        let parts = package(&[("word/document.xml", body(table, &section).as_bytes())]);
        let laid = laid_out(&parts, Faces::carried()).expect("it renders");
        assert!(laid.pages.len() >= 2, "the tall row splits across pages");
        let notes: Vec<&String> = laid
            .pages
            .iter()
            .flat_map(|page| page.report.notes.iter())
            .collect();
        assert!(
            notes
                .iter()
                .any(|note| note.contains("may not split is taller than the page")),
            "the forced split is named: {notes:?}"
        );
    }

    #[test]
    fn a_heading_row_repeats_on_the_next_page() {
        let section = section_of_lines(4);
        let table = concat!(
            r#"<w:tbl><w:tblGrid><w:gridCol w:w="4000"/></w:tblGrid>"#,
            r#"<w:tr><w:trPr><w:tblHeader/></w:trPr><w:tc><w:p><w:r><w:t>Header</w:t></w:r></w:p></w:tc></w:tr>"#,
            r#"<w:tr><w:tc><w:p><w:r><w:t>row1</w:t></w:r></w:p></w:tc></w:tr>"#,
            r#"<w:tr><w:tc><w:p><w:r><w:t>row2</w:t></w:r></w:p></w:tc></w:tr>"#,
            r#"<w:tr><w:tc><w:p><w:r><w:t>row3</w:t></w:r></w:p></w:tc></w:tr>"#,
            r#"<w:tr><w:tc><w:p><w:r><w:t>row4</w:t></w:r></w:p></w:tc></w:tr>"#,
            r#"<w:tr><w:tc><w:p><w:r><w:t>row5</w:t></w:r></w:p></w:tc></w:tr></w:tbl>"#,
        );
        let parts = package(&[("word/document.xml", body(table, &section).as_bytes())]);
        let laid = laid_out(&parts, Faces::carried()).expect("it renders");
        assert_eq!(laid.pages.len(), 2, "the table spans two pages");
        for (index, page) in laid.pages.iter().enumerate() {
            let headers = text_items(page)
                .iter()
                .filter(|item| item.text == "Header")
                .count();
            assert_eq!(headers, 1, "page {index} draws its heading once");
        }
    }

    #[test]
    fn cell_margins_valign_and_table_alignment_position_the_table() {
        let table = concat!(
            r#"<w:tbl><w:tblPr><w:jc w:val="center"/></w:tblPr>"#,
            r#"<w:tblGrid><w:gridCol w:w="4000"/></w:tblGrid>"#,
            r#"<w:tr><w:trPr><w:trHeight w:val="600" w:hRule="atLeast"/></w:trPr><w:tc>"#,
            r#"<w:tcPr><w:tcMar><w:left w:w="200"/></w:tcMar><w:vAlign w:val="top"/></w:tcPr>"#,
            r#"<w:p><w:r><w:t>Top</w:t></w:r></w:p></w:tc></w:tr>"#,
            r#"<w:tr><w:trPr><w:trHeight w:val="600" w:hRule="atLeast"/></w:trPr><w:tc>"#,
            r#"<w:tcPr><w:tcMar><w:left w:w="200"/></w:tcMar><w:vAlign w:val="center"/></w:tcPr>"#,
            r#"<w:p><w:r><w:t>Middle</w:t></w:r></w:p></w:tc></w:tr>"#,
            r#"<w:tr><w:trPr><w:trHeight w:val="600" w:hRule="atLeast"/></w:trPr><w:tc>"#,
            r#"<w:tcPr><w:tcMar><w:left w:w="200"/></w:tcMar><w:vAlign w:val="bottom"/></w:tcPr>"#,
            r#"<w:p><w:r><w:t>Bottom</w:t></w:r></w:p></w:tc></w:tr></w:tbl>"#,
        );
        let parts = package(&[("word/document.xml", body(table, SECTION).as_bytes())]);
        let laid = laid_out(&parts, Faces::carried()).expect("it renders");
        let page = &laid.pages[0];
        let column = page.geometry.width_pt - 144.0;
        let table_left = 72.0 + (column - 200.0) / 2.0;
        let items = text_items(page);
        let top = items
            .iter()
            .find(|item| item.text == "Top")
            .expect("top text");
        let middle = items
            .iter()
            .find(|item| item.text == "Middle")
            .expect("middle text");
        let bottom = items
            .iter()
            .find(|item| item.text == "Bottom")
            .expect("bottom text");
        for item in [top, middle, bottom] {
            assert!(
                (item.geometry.x_pt - (table_left + 10.0)).abs() < 0.2,
                "the centred table stands at {table_left} with a ten-point margin: {}",
                item.geometry.x_pt
            );
        }
        assert!(
            top.geometry.baseline_pt < middle.geometry.baseline_pt
                && middle.geometry.baseline_pt < bottom.geometry.baseline_pt,
            "the cell's vertical alignment offsets its content"
        );
        let right = table.replace(r#"<w:jc w:val="center"/>"#, r#"<w:jc w:val="right"/>"#);
        let parts = package(&[("word/document.xml", body(&right, SECTION).as_bytes())]);
        let laid = laid_out(&parts, Faces::carried()).expect("it renders");
        let page = &laid.pages[0];
        let right_left = 72.0 + column - 200.0;
        let top = text_items(page)
            .into_iter()
            .find(|item| item.text == "Top")
            .expect("top text");
        assert!(
            (top.geometry.x_pt - (right_left + 10.0)).abs() < 0.2,
            "the right-aligned table stands at {right_left}: {}",
            top.geometry.x_pt
        );
    }

    #[test]
    fn a_missing_table_style_is_named_and_direct_formatting_is_drawn() {
        let table = concat!(
            r#"<w:tbl><w:tblPr><w:tblStyle w:val="Absent"/></w:tblPr>"#,
            r#"<w:tblGrid><w:gridCol w:w="4000"/></w:tblGrid>"#,
            r#"<w:tr><w:tc><w:tcPr><w:shd w:val="clear" w:fill="778899"/>"#,
            r#"<w:tcBorders><w:top w:val="single" w:sz="8" w:color="445566"/></w:tcBorders>"#,
            r#"</w:tcPr><w:p><w:r><w:t>Direct</w:t></w:r></w:p></w:tc></w:tr></w:tbl>"#,
        );
        let parts = package(&[
            ("word/document.xml", body(table, SECTION).as_bytes()),
            ("word/styles.xml", STYLES.as_bytes()),
        ]);
        let laid = laid_out(&parts, Faces::carried()).expect("it renders");
        let page = &laid.pages[0];
        assert!(
            page.report
                .notes
                .iter()
                .any(|note| { note.contains("Absent") && note.contains("not in the package") }),
            "the missing style is named: {:?}",
            page.report.notes
        );
        assert!(
            page.items.iter().any(|item| matches!(
                item,
                Item::Rule(rule) if same_colour(rule.colour, page::colour(Some("445566")).unwrap())
            )),
            "the cell's direct border is drawn"
        );
        assert!(
            page.items.iter().any(|item| matches!(
                item,
                Item::Rule(rule) if same_colour(rule.colour, page::colour(Some("778899")).unwrap())
            )),
            "the cell's direct shading is drawn"
        );
    }

    #[test]
    fn nested_tables_and_a_table_in_a_text_box_are_drawn() {
        let inner = concat!(
            r#"<w:tbl><w:tblGrid><w:gridCol w:w="1800"/></w:tblGrid>"#,
            r#"<w:tr><w:tc><w:p><w:r><w:t>Nested</w:t></w:r></w:p></w:tc></w:tr></w:tbl>"#,
        );
        let outer = format!(
            concat!(
                r#"<w:tbl><w:tblGrid><w:gridCol w:w="4000"/></w:tblGrid><w:tr><w:tc>"#,
                r#"<w:p><w:r><w:t>Outer</w:t></w:r></w:p>{inner}</w:tc></w:tr></w:tbl>"#,
            ),
            inner = inner
        );
        let boxed_table = concat!(
            r#"<w:tbl><w:tblGrid><w:gridCol w:w="2000"/></w:tblGrid>"#,
            r#"<w:tr><w:tc><w:p><w:r><w:t>Boxed</w:t></w:r></w:p></w:tc></w:tr></w:tbl>"#,
        );
        let text_box = format!(
            concat!(
                r#"<w:p><w:r><w:pict><v:shape style="width:200pt;height:100pt">"#,
                r#"<v:textbox><w:txbxContent>{boxed}</w:txbxContent></v:textbox>"#,
                r#"</v:shape></w:pict></w:r></w:p>"#,
            ),
            boxed = boxed_table
        );
        let blocks = format!("{outer}{text_box}");
        let parts = package(&[("word/document.xml", body(&blocks, SECTION).as_bytes())]);
        let laid = laid_out(&parts, Faces::carried()).expect("it renders");
        let items = text_items(&laid.pages[0]);
        for word in ["Outer", "Nested", "Boxed"] {
            assert!(
                items.iter().any(|item| item.text == word),
                "the {word} text is drawn"
            );
        }
    }

    #[test]
    fn the_simplified_conflict_flag_lets_the_right_and_lower_cell_borders_win() {
        let table = concat!(
            r#"<w:tbl><w:tblGrid><w:gridCol w:w="2000"/><w:gridCol w:w="2000"/></w:tblGrid>"#,
            r#"<w:tr>"#,
            r#"<w:tc><w:tcPr><w:tcBorders><w:right w:val="single" w:sz="16" w:color="FF0000"/>"#,
            r#"<w:bottom w:val="single" w:sz="16" w:color="FF0000"/></w:tcBorders></w:tcPr>"#,
            r#"<w:p><w:r><w:t>A</w:t></w:r></w:p></w:tc>"#,
            r#"<w:tc><w:tcPr><w:tcBorders><w:left w:val="single" w:sz="4" w:color="0000FF"/></w:tcBorders></w:tcPr>"#,
            r#"<w:p><w:r><w:t>B</w:t></w:r></w:p></w:tc></w:tr>"#,
            r#"<w:tr>"#,
            r#"<w:tc><w:tcPr><w:tcBorders><w:top w:val="single" w:sz="4" w:color="00FF00"/></w:tcBorders></w:tcPr>"#,
            r#"<w:p><w:r><w:t>C</w:t></w:r></w:p></w:tc>"#,
            r#"<w:tc><w:p><w:r><w:t>D</w:t></w:r></w:p></w:tc></w:tr></w:tbl>"#,
        );
        let settings =
            r"<w:settings><w:compat><w:useSingleBorderforContiguousCells/></w:compat></w:settings>";
        let parts = package(&[
            ("word/document.xml", body(table, SECTION).as_bytes()),
            ("word/settings.xml", settings.as_bytes()),
        ]);
        let laid = laid_out(&parts, Faces::carried()).expect("it renders");
        let rules: Vec<&Rule> = laid.pages[0]
            .items
            .iter()
            .filter_map(|item| match item {
                Item::Rule(rule) => Some(rule),
                _ => None,
            })
            .collect();
        let red = page::colour(Some("FF0000")).unwrap();
        let blue = page::colour(Some("0000FF")).unwrap();
        let green = page::colour(Some("00FF00")).unwrap();
        assert!(
            rules.iter().any(|rule| same_colour(rule.colour, blue)),
            "the right cell's lighter border wins: {rules:?}"
        );
        assert!(
            rules.iter().any(|rule| same_colour(rule.colour, green)),
            "the lower cell's lighter border wins: {rules:?}"
        );
        assert!(
            rules.iter().all(|rule| !same_colour(rule.colour, red)),
            "the heavier left and upper borders do not win under the simplified rule: {rules:?}"
        );
    }

    #[test]
    fn a_table_nested_past_the_depth_bound_is_named() {
        let max = vocabulary().render.table_depth_max;
        let mut nested = String::from(
            r#"<w:tbl><w:tblGrid><w:gridCol w:w="1000"/></w:tblGrid><w:tr><w:tc><w:p><w:r><w:t>Deep</w:t></w:r></w:p></w:tc></w:tr></w:tbl>"#,
        );
        for _ in 0..=max {
            nested = format!(
                r#"<w:tbl><w:tblGrid><w:gridCol w:w="4000"/></w:tblGrid><w:tr><w:tc><w:p><w:r><w:t>Level</w:t></w:r></w:p>{nested}</w:tc></w:tr></w:tbl>"#
            );
        }
        let parts = package(&[("word/document.xml", body(&nested, SECTION).as_bytes())]);
        let laid = laid_out(&parts, Faces::carried()).expect("it renders");
        let page = &laid.pages[0];
        assert!(
            page.report
                .stated
                .iter()
                .any(|line| line.contains(&format!("deeper than {max} levels"))),
            "the depth bound is named: {:?}",
            page.report.stated
        );
        assert!(
            !text_items(page).iter().any(|item| item.text == "Deep"),
            "the table past the bound is not drawn"
        );
    }

    #[test]
    fn a_heading_row_is_not_repeated_when_the_whole_table_moves_to_the_next_page() {
        let section = section_of_lines(4);
        let paragraph =
            r"<w:p><w:r><w:t>one</w:t><w:br/><w:t>two</w:t><w:br/><w:t>three</w:t></w:r></w:p>";
        let table = concat!(
            r#"<w:tbl><w:tblGrid><w:gridCol w:w="4000"/></w:tblGrid>"#,
            r#"<w:tr><w:trPr><w:tblHeader/></w:trPr><w:tc><w:p><w:r><w:t>Header</w:t></w:r></w:p></w:tc></w:tr>"#,
            r#"<w:tr><w:tc><w:p><w:r><w:t>row1</w:t></w:r></w:p></w:tc></w:tr>"#,
            r#"<w:tr><w:tc><w:p><w:r><w:t>row2</w:t></w:r></w:p></w:tc></w:tr></w:tbl>"#,
        );
        let blocks = format!("{paragraph}{table}");
        let parts = package(&[("word/document.xml", body(&blocks, &section).as_bytes())]);
        let laid = laid_out(&parts, Faces::carried()).expect("it renders");
        assert_eq!(
            laid.pages.len(),
            2,
            "the table moves whole to the second page"
        );
        let headers = text_items(&laid.pages[1])
            .iter()
            .filter(|item| item.text == "Header")
            .count();
        assert_eq!(
            headers, 1,
            "the heading is drawn once on the page it moves to"
        );
    }

    #[test]
    fn an_overlapping_vertical_merge_is_named() {
        let table = concat!(
            r#"<w:tbl><w:tblGrid><w:gridCol w:w="4000"/></w:tblGrid>"#,
            r#"<w:tr><w:tc><w:tcPr><w:vMerge/></w:tcPr><w:p/></w:tc></w:tr></w:tbl>"#,
        );
        let parts = package(&[("word/document.xml", body(table, SECTION).as_bytes())]);
        let laid = laid_out(&parts, Faces::carried()).expect("it renders");
        let page = &laid.pages[0];
        assert!(
            page.report
                .notes
                .iter()
                .any(|note| note.contains("vertically merged cell overlaps")),
            "the overlapping merge is named: {:?}",
            page.report.notes
        );
    }

    #[test]
    fn a_none_border_lets_the_table_border_show_and_nil_suppresses_it() {
        let table = |value: &str| {
            format!(
                concat!(
                    r#"<w:tbl><w:tblPr><w:tblBorders><w:top w:val="single" w:sz="8" w:color="FF0000"/>"#,
                    r#"</w:tblBorders></w:tblPr><w:tblGrid><w:gridCol w:w="4000"/></w:tblGrid>"#,
                    r#"<w:tr><w:tc><w:tcPr><w:tcBorders><w:top w:val="{value}"/></w:tcBorders></w:tcPr>"#,
                    r#"<w:p><w:r><w:t>Cell</w:t></w:r></w:p></w:tc></w:tr></w:tbl>"#
                ),
                value = value
            )
        };
        let red = page::colour(Some("FF0000")).unwrap();
        let count = |value: &str| {
            let parts = package(&[("word/document.xml", body(&table(value), SECTION).as_bytes())]);
            let laid = laid_out(&parts, Faces::carried()).expect("it renders");
            laid.pages[0]
                .items
                .iter()
                .filter(|item| matches!(item, Item::Rule(rule) if same_colour(rule.colour, red)))
                .count()
        };
        assert_eq!(count("none"), 1, "none lets the table border show");
        assert_eq!(count("nil"), 0, "nil suppresses the table border");
    }

    #[test]
    fn a_dashed_border_has_weight_one_however_wide() {
        let table = concat!(
            r#"<w:tbl><w:tblGrid><w:gridCol w:w="2000"/><w:gridCol w:w="2000"/></w:tblGrid>"#,
            r#"<w:tr><w:tc><w:tcPr><w:tcBorders><w:right w:val="single" w:sz="4" w:color="FF0000"/>"#,
            r#"</w:tcBorders></w:tcPr><w:p><w:r><w:t>A</w:t></w:r></w:p></w:tc>"#,
            r#"<w:tc><w:tcPr><w:tcBorders><w:left w:val="dashed" w:sz="16" w:color="0000FF"/>"#,
            r#"</w:tcBorders></w:tcPr><w:p><w:r><w:t>B</w:t></w:r></w:p></w:tc></w:tr></w:tbl>"#,
        );
        let parts = package(&[("word/document.xml", body(table, SECTION).as_bytes())]);
        let laid = laid_out(&parts, Faces::carried()).expect("it renders");
        let red = page::colour(Some("FF0000")).unwrap();
        let blue = page::colour(Some("0000FF")).unwrap();
        let page = &laid.pages[0];
        assert!(
            page.items.iter().any(|item| matches!(
                item,
                Item::Rule(rule) if same_colour(rule.colour, red) && (rule.width_pt - 0.5).abs() < 0.01
            )),
            "the solid border's weight beats the wider dashed border"
        );
        assert!(
            !page.items.iter().any(|item| match item {
                Item::Rule(rule) => same_colour(rule.colour, blue),
                Item::Shape(shape) => shape.paths.iter().any(|path| path
                    .stroke
                    .as_ref()
                    .is_some_and(|stroke| same_colour(stroke.ink.colour, blue))),
                _ => false,
            }),
            "the dashed border does not win"
        );
    }

    #[test]
    fn a_distributed_cell_spreads_its_lines_top_to_bottom() {
        let table = concat!(
            r#"<w:tbl><w:tblGrid><w:gridCol w:w="4000"/></w:tblGrid>"#,
            r#"<w:tr><w:trPr><w:trHeight w:val="600" w:hRule="atLeast"/></w:trPr>"#,
            r#"<w:tc><w:tcPr><w:vAlign w:val="both"/></w:tcPr>"#,
            r#"<w:p><w:r><w:t>one</w:t><w:br/><w:t>two</w:t></w:r></w:p></w:tc></w:tr></w:tbl>"#,
        );
        let parts = package(&[("word/document.xml", body(table, SECTION).as_bytes())]);
        let laid = laid_out(&parts, Faces::carried()).expect("it renders");
        let lines = lines_of(&laid.pages[0].items);
        let one = lines.iter().find(|line| line.text == "one").expect("first");
        let two = lines
            .iter()
            .find(|line| line.text == "two")
            .expect("second");
        assert!(
            two.y_pt - one.y_pt > default_line_height() + 3.0,
            "the distributed lines are spread apart: {one:?} {two:?}"
        );
    }

    #[test]
    fn a_tall_unsplittable_row_with_no_cut_is_named() {
        let section = section_of_lines(2);
        let table = concat!(
            r#"<w:tbl><w:tblGrid><w:gridCol w:w="4000"/></w:tblGrid>"#,
            r#"<w:tr><w:trPr><w:cantSplit/></w:trPr><w:tc><w:p><w:r>"#,
            r#"<w:rPr><w:sz w:val="4000"/></w:rPr><w:t>Tall</w:t></w:r></w:p></w:tc></w:tr></w:tbl>"#,
        );
        let parts = package(&[("word/document.xml", body(table, &section).as_bytes())]);
        let laid = laid_out(&parts, Faces::carried()).expect("it renders");
        assert!(
            laid.pages
                .iter()
                .flat_map(|page| page.report.notes.iter())
                .any(|note| note.contains("may not split is taller than the page")),
            "the forced split is named even with no cuttable band"
        );
    }

    #[test]
    fn a_heading_row_repeats_after_a_column_width_change() {
        let two = unequal_columns(5300, 3000);
        let mut rows = String::from(
            r"<w:tr><w:trPr><w:tblHeader/></w:trPr><w:tc><w:p><w:r><w:t>Header</w:t></w:r></w:p></w:tc><w:tc><w:p><w:r><w:t>Value</w:t></w:r></w:p></w:tc></w:tr>",
        );
        for index in 1..=160 {
            let _ = write!(
                rows,
                r"<w:tr><w:tc><w:p><w:r><w:t>row {index}</w:t></w:r></w:p></w:tc><w:tc><w:p><w:r><w:t>value {index}</w:t></w:r></w:p></w:tc></w:tr>"
            );
        }
        let table = format!(
            r#"<w:tbl><w:tblGrid><w:gridCol w:w="2000"/><w:gridCol w:w="2000"/></w:tblGrid>{rows}</w:tbl>"#
        );
        let parts = package(&[("word/document.xml", body(&table, &two).as_bytes())]);
        let laid = laid_out(&parts, Faces::carried()).expect("it renders");
        assert!(laid.pages.len() >= 2, "the table spans a page");
        for (index, page) in laid.pages.iter().enumerate() {
            let headers = text_items(page)
                .iter()
                .filter(|item| item.text == "Header")
                .count();
            assert_eq!(headers, 1, "page {index} repeats its heading once");
        }
    }

    #[test]
    fn a_merged_cell_resolves_each_row_s_border_segment() {
        let table = concat!(
            r#"<w:tbl><w:tblGrid><w:gridCol w:w="2000"/><w:gridCol w:w="2000"/></w:tblGrid>"#,
            r#"<w:tr><w:tc><w:tcPr><w:tcBorders><w:right w:val="single" w:sz="24" w:color="FF0000"/></w:tcBorders></w:tcPr><w:p><w:r><w:t>a</w:t></w:r></w:p></w:tc>"#,
            r#"<w:tc><w:tcPr><w:vMerge w:val="restart"/><w:tcBorders><w:left w:val="single" w:sz="4" w:color="0000FF"/></w:tcBorders></w:tcPr><w:p><w:r><w:t>b</w:t></w:r></w:p></w:tc></w:tr>"#,
            r#"<w:tr><w:tc><w:p><w:r><w:t>c</w:t></w:r></w:p></w:tc>"#,
            r#"<w:tc><w:tcPr><w:vMerge/></w:tcPr><w:p/></w:tc></w:tr></w:tbl>"#,
        );
        let parts = package(&[("word/document.xml", body(table, SECTION).as_bytes())]);
        let laid = laid_out(&parts, Faces::carried()).expect("it renders");
        let page = &laid.pages[0];
        let red = page::colour(Some("FF0000")).unwrap();
        let blue = page::colour(Some("0000FF")).unwrap();
        let rules: Vec<&page::Rule> = page
            .items
            .iter()
            .filter_map(|item| match item {
                Item::Rule(rule)
                    if same_colour(rule.colour, red) || same_colour(rule.colour, blue) =>
                {
                    Some(rule)
                }
                _ => None,
            })
            .collect();
        assert!(
            rules.iter().any(|rule| same_colour(rule.colour, red)),
            "the row with the heavy neighbour keeps its red segment"
        );
        assert!(
            rules.iter().any(|rule| same_colour(rule.colour, blue)),
            "the other row keeps the merged cell's blue segment"
        );
        assert!(
            rules.iter().all(|rule| rule.height_pt < 15.0),
            "no side bleeds over the whole two-row merge: {rules:?}"
        );
    }

    #[test]
    fn a_huge_grid_span_without_a_grid_is_clamped() {
        let table = concat!(
            r#"<w:tbl><w:tr><w:tc><w:tcPr><w:gridSpan w:val="4000000000"/></w:tcPr>"#,
            r#"<w:p><w:r><w:t>Wide</w:t></w:r></w:p></w:tc></w:tr></w:tbl>"#,
        );
        let parts = package(&[("word/document.xml", body(table, SECTION).as_bytes())]);
        let laid = laid_out(&parts, Faces::carried()).expect("it renders");
        assert!(
            text_items(&laid.pages[0])
                .iter()
                .any(|item| item.text == "Wide")
        );
    }

    #[test]
    fn a_partially_drawn_row_continues_after_a_column_width_change() {
        let two = unequal_columns(5300, 3000);
        let mut paragraphs = String::new();
        for index in 1..=100 {
            let _ = write!(paragraphs, r"<w:p><w:r><w:t>L{index}</w:t></w:r></w:p>");
        }
        let table = format!(
            r#"<w:tbl><w:tblGrid><w:gridCol w:w="2000"/></w:tblGrid><w:tr><w:tc>{paragraphs}</w:tc></w:tr></w:tbl>"#
        );
        let parts = package(&[("word/document.xml", body(&table, &two).as_bytes())]);
        let laid = laid_out(&parts, Faces::carried()).expect("it renders");
        let first = laid
            .pages
            .iter()
            .flat_map(text_items)
            .filter(|item| item.text == "L1")
            .count();
        assert_eq!(first, 1, "the row's first line is not redrawn from its top");
    }

    #[test]
    fn diagonal_cell_borders_draw_both_diagonals() {
        let table = concat!(
            r#"<w:tbl><w:tblGrid><w:gridCol w:w="4000"/></w:tblGrid><w:tr><w:tc><w:tcPr><w:tcBorders>"#,
            r#"<w:tl2br w:val="single" w:sz="12" w:color="FF0000"/>"#,
            r#"<w:tr2bl w:val="single" w:sz="8" w:color="0000FF"/>"#,
            r#"</w:tcBorders></w:tcPr><w:p><w:r><w:t>Diag</w:t></w:r></w:p></w:tc></w:tr></w:tbl>"#,
        );
        let parts = package(&[("word/document.xml", body(table, SECTION).as_bytes())]);
        let laid = laid_out(&parts, Faces::carried()).expect("it renders");
        let page = &laid.pages[0];
        for colour in ["FF0000", "0000FF"] {
            let expected = page::colour(Some(colour)).unwrap();
            let drawn = page.items.iter().any(|item| match item {
                Item::Shape(shape) => shape.paths.iter().any(|path| {
                    let stroke = path
                        .stroke
                        .as_ref()
                        .is_some_and(|stroke| same_colour(stroke.ink.colour, expected));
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
            assert!(drawn, "the {colour} diagonal is drawn");
        }
    }

    #[test]
    fn a_nil_edge_suppresses_an_opposing_border() {
        let table = concat!(
            r#"<w:tbl><w:tblGrid><w:gridCol w:w="2000"/><w:gridCol w:w="2000"/></w:tblGrid>"#,
            r#"<w:tr>"#,
            r#"<w:tc><w:tcPr><w:tcBorders><w:right w:val="single" w:sz="8" w:color="FF0000"/>"#,
            r#"</w:tcBorders></w:tcPr><w:p><w:r><w:t>A</w:t></w:r></w:p></w:tc>"#,
            r#"<w:tc><w:tcPr><w:tcBorders><w:left w:val="nil"/></w:tcBorders></w:tcPr>"#,
            r#"<w:p><w:r><w:t>B</w:t></w:r></w:p></w:tc></w:tr></w:tbl>"#,
        );
        let parts = package(&[("word/document.xml", body(table, SECTION).as_bytes())]);
        let laid = laid_out(&parts, Faces::carried()).expect("it renders");
        let red = page::colour(Some("FF0000")).unwrap();
        assert!(
            !laid.pages[0].items.iter().any(|item| matches!(
                item,
                Item::Rule(rule) if same_colour(rule.colour, red)
            )),
            "the lower cell's nil suppresses the opposing border"
        );
    }

    #[test]
    fn a_simplified_conflict_nil_suppresses_the_earlier_border() {
        let table = concat!(
            r#"<w:tbl><w:tblGrid><w:gridCol w:w="2000"/><w:gridCol w:w="2000"/></w:tblGrid>"#,
            r#"<w:tr>"#,
            r#"<w:tc><w:tcPr><w:tcBorders><w:right w:val="single" w:sz="8" w:color="FF0000"/>"#,
            r#"</w:tcBorders></w:tcPr><w:p><w:r><w:t>A</w:t></w:r></w:p></w:tc>"#,
            r#"<w:tc><w:tcPr><w:tcBorders><w:left w:val="nil"/></w:tcBorders></w:tcPr>"#,
            r#"<w:p><w:r><w:t>B</w:t></w:r></w:p></w:tc></w:tr></w:tbl>"#,
        );
        let settings =
            r"<w:settings><w:compat><w:useSingleBorderforContiguousCells/></w:compat></w:settings>";
        let parts = package(&[
            ("word/document.xml", body(table, SECTION).as_bytes()),
            ("word/settings.xml", settings.as_bytes()),
        ]);
        let laid = laid_out(&parts, Faces::carried()).expect("it renders");
        let red = page::colour(Some("FF0000")).unwrap();
        assert!(
            !laid.pages[0].items.iter().any(|item| matches!(
                item,
                Item::Rule(rule) if same_colour(rule.colour, red)
            )),
            "the lower cell's nil suppresses the earlier border"
        );
    }

    #[test]
    fn a_merged_cell_in_an_exact_height_row_is_clipped_and_named() {
        let table = concat!(
            r#"<w:tbl><w:tblGrid><w:gridCol w:w="4000"/></w:tblGrid>"#,
            r#"<w:tr><w:trPr><w:trHeight w:val="200" w:hRule="exact"/></w:trPr>"#,
            r#"<w:tc><w:tcPr><w:vMerge w:val="restart"/></w:tcPr>"#,
            r#"<w:p><w:r><w:t>one</w:t><w:br/><w:t>two</w:t><w:br/><w:t>three</w:t></w:r></w:p></w:tc></w:tr>"#,
            r#"<w:tr><w:trPr><w:trHeight w:val="200" w:hRule="exact"/></w:trPr>"#,
            r#"<w:tc><w:tcPr><w:vMerge/></w:tcPr><w:p/></w:tc></w:tr></w:tbl>"#,
        );
        let parts = package(&[("word/document.xml", body(table, SECTION).as_bytes())]);
        let laid = laid_out(&parts, Faces::carried()).expect("it renders");
        let page = &laid.pages[0];
        assert!(
            page.report
                .stated
                .iter()
                .any(|note| note.contains("clipped") && note.contains("line")),
            "the merged cell's clipped lines are named: {:?}",
            page.report.stated
        );
    }

    #[test]
    fn a_merged_cell_spanning_an_exact_and_a_growable_row_has_room_for_its_border_halves() {
        let table = concat!(
            r#"<w:tbl><w:tblGrid><w:gridCol w:w="4000"/></w:tblGrid>"#,
            r#"<w:tr><w:trPr><w:trHeight w:val="200" w:hRule="exact"/></w:trPr>"#,
            r#"<w:tc><w:tcPr><w:vMerge w:val="restart"/><w:tcBorders>"#,
            r#"<w:top w:val="single" w:sz="24" w:color="FF0000"/>"#,
            r#"<w:bottom w:val="single" w:sz="24" w:color="FF0000"/>"#,
            r#"</w:tcBorders></w:tcPr><w:p><w:r><w:t>one</w:t><w:br/><w:t>two</w:t></w:r></w:p></w:tc></w:tr>"#,
            r#"<w:tr><w:tc><w:tcPr><w:vMerge/></w:tcPr><w:p/></w:tc></w:tr></w:tbl>"#,
        );
        let parts = package(&[("word/document.xml", body(table, SECTION).as_bytes())]);
        let laid = laid_out(&parts, Faces::carried()).expect("it renders");
        let stated = &laid.pages[0].report.stated;
        assert!(
            !stated.iter().any(|note| note.contains("clipped")),
            "the border halves do not clip the merged cell: {stated:?}"
        );
    }

    #[test]
    fn a_vertical_merge_spanning_a_column_width_change_continues() {
        let two = unequal_columns(5300, 3000);
        let mut lines = String::from("<w:t>Line 1</w:t>");
        for index in 2..=200 {
            let _ = write!(lines, "<w:br/><w:t>Line {index}</w:t>");
        }
        let table = format!(
            concat!(
                r#"<w:tbl><w:tblGrid><w:gridCol w:w="4000"/></w:tblGrid>"#,
                r#"<w:tr><w:tc><w:tcPr><w:vMerge w:val="restart"/></w:tcPr><w:p><w:r>{lines}</w:r></w:p></w:tc></w:tr>"#,
                r#"<w:tr><w:tc><w:tcPr><w:vMerge/></w:tcPr><w:p/></w:tc></w:tr>"#,
                r#"<w:tr><w:tc><w:tcPr><w:vMerge/></w:tcPr><w:p/></w:tc></w:tr>"#,
                r#"<w:tr><w:tc><w:tcPr><w:vMerge/></w:tcPr><w:p/></w:tc></w:tr></w:tbl>"#,
            ),
            lines = lines
        );
        let parts = package(&[("word/document.xml", body(&table, &two).as_bytes())]);
        let laid = laid_out(&parts, Faces::carried()).expect("it renders");
        let drawn: Vec<&str> = laid
            .pages
            .iter()
            .flat_map(text_items)
            .map(|item| item.text.as_str())
            .collect();
        assert!(
            drawn.contains(&"200"),
            "the merged cell's continuation is drawn: {drawn:?}"
        );
        assert!(
            laid.pages.iter().any(|page| page
                .report
                .notes
                .iter()
                .any(|note| note.contains("merged cell crosses a page or column boundary"))),
            "the split merge is named"
        );
    }

    #[test]
    fn a_reflowed_auto_width_row_keeps_every_line_after_a_column_width_change() {
        let two = unequal_columns(5300, 3000);
        let mut words = String::new();
        for index in 1..=1200 {
            let _ = write!(words, "w{index} ");
        }
        let table = format!(
            r"<w:tbl><w:tr><w:tc><w:p><w:r><w:t>{words}</w:t></w:r></w:p></w:tc></w:tr></w:tbl>"
        );
        let parts = package(&[("word/document.xml", body(&table, &two).as_bytes())]);
        let laid = laid_out(&parts, Faces::carried()).expect("it renders");
        let mut seen: std::collections::HashSet<&str> = std::collections::HashSet::new();
        for page in &laid.pages {
            for item in text_items(page) {
                seen.extend(item.text.split_whitespace());
            }
        }
        let missing: Vec<usize> = (1..=1200)
            .filter(|index| !seen.contains(format!("w{index}").as_str()))
            .collect();
        assert!(missing.is_empty(), "the reflow dropped lines: {missing:?}");
    }

    #[test]
    fn a_reflow_into_a_wider_column_draws_each_line_once() {
        let two = unequal_columns(3000, 5300);
        let mut paragraphs = String::new();
        for index in 1..=200 {
            let _ = write!(paragraphs, r"<w:p><w:r><w:t>L{index}</w:t></w:r></w:p>");
        }
        let table = format!(
            r#"<w:tbl><w:tblGrid><w:gridCol w:w="2000"/></w:tblGrid><w:tr><w:tc>{paragraphs}</w:tc></w:tr></w:tbl>"#
        );
        let parts = package(&[("word/document.xml", body(&table, &two).as_bytes())]);
        let laid = laid_out(&parts, Faces::carried()).expect("it renders");
        let mut counts: HashMap<&str, usize> = HashMap::new();
        for page in &laid.pages {
            for item in text_items(page) {
                *counts.entry(item.text.as_str()).or_default() += 1;
            }
        }
        let duplicated: Vec<String> = (1..=200)
            .filter(|index| counts.get(format!("L{index}").as_str()).copied() != Some(1))
            .map(|index| format!("L{index}"))
            .collect();
        assert!(
            duplicated.is_empty(),
            "the wider reflow drew each line once: {duplicated:?}"
        );
    }

    #[test]
    fn a_vertical_merge_spanning_a_column_width_change_does_not_redraw_drawn_rows() {
        let two = unequal_columns(3000, 5300);
        let table = vertical_merge_rows(r#"<w:vMerge w:val="restart"/>"#, "Merged", |index| {
            format!("R{index}")
        });
        let parts = package(&[("word/document.xml", body(&table, &two).as_bytes())]);
        let laid = laid_out(&parts, Faces::carried()).expect("it renders");
        let mut counts: HashMap<&str, usize> = HashMap::new();
        for page in &laid.pages {
            for item in text_items(page) {
                *counts.entry(item.text.as_str()).or_default() += 1;
            }
        }
        assert_eq!(counts.get("Merged").copied(), Some(1));
        let repeated: Vec<String> = (0..=80)
            .filter(|index| counts.get(format!("R{index}").as_str()).copied() != Some(1))
            .map(|index| format!("R{index}"))
            .collect();
        assert!(
            repeated.is_empty(),
            "rows before the continuation are not redrawn: {repeated:?}"
        );
    }

    #[test]
    fn a_reflow_with_multi_cell_rows_keeps_each_line_once() {
        let two = unequal_columns(3000, 5300);
        let mut left = String::new();
        let mut right = String::new();
        for index in 1..=120 {
            let _ = write!(left, r"<w:p><w:r><w:t>A{index}</w:t></w:r></w:p>");
        }
        for index in 1..=60 {
            let _ = write!(
                right,
                r#"<w:p><w:r><w:rPr><w:sz w:val="28"/></w:rPr><w:t>B{index}</w:t></w:r></w:p>"#
            );
        }
        let table = format!(
            r#"<w:tbl><w:tblGrid><w:gridCol w:w="2000"/><w:gridCol w:w="2000"/></w:tblGrid><w:tr><w:tc>{left}</w:tc><w:tc>{right}</w:tc></w:tr></w:tbl>"#
        );
        let parts = package(&[("word/document.xml", body(&table, &two).as_bytes())]);
        let laid = laid_out(&parts, Faces::carried()).expect("it renders");
        let mut counts: HashMap<&str, usize> = HashMap::new();
        for page in &laid.pages {
            for item in text_items(page) {
                *counts.entry(item.text.as_str()).or_default() += 1;
            }
        }
        let repeated: Vec<String> = (1..=120)
            .map(|index| format!("A{index}"))
            .chain((1..=60).map(|index| format!("B{index}")))
            .filter(|word| counts.get(word.as_str()).copied() != Some(1))
            .collect();
        assert!(
            repeated.is_empty(),
            "multi-cell rows keep each line once: {repeated:?}"
        );
    }

    #[test]
    fn a_split_heading_row_is_not_redrawn_after_a_column_width_change() {
        let two = unequal_columns(5300, 3000);
        let mut lines = String::from("<w:t>Head 1</w:t>");
        for index in 2..=200 {
            let _ = write!(lines, "<w:br/><w:t>Head {index}</w:t>");
        }
        let table = format!(
            r#"<w:tbl><w:tblGrid><w:gridCol w:w="4000"/></w:tblGrid><w:tr><w:trPr><w:tblHeader/></w:trPr><w:tc><w:p><w:r>{lines}</w:r></w:p></w:tc></w:tr></w:tbl>"#
        );
        let parts = package(&[("word/document.xml", body(&table, &two).as_bytes())]);
        let laid = laid_out(&parts, Faces::carried()).expect("it renders");
        let heads = laid
            .pages
            .iter()
            .flat_map(text_items)
            .filter(|item| item.text == "Head")
            .count();
        assert_eq!(heads, 200, "the split heading row's lines are drawn once");
    }

    #[test]
    fn a_split_word_continues_once_across_a_column_width_change() {
        let faces = Faces::carried();
        for (first, second) in [(3000, 5300), (5300, 3000)] {
            let two = unequal_two_column_section_with(faces, 20, first, second);
            let word: String = (0..3000)
                .map(|index| char::from_u32(0x4E00 + index).expect("a CJK character"))
                .collect();
            let table = format!(
                r"<w:tbl><w:tr><w:tc><w:p><w:r><w:t>{word} TAIL</w:t></w:r></w:p></w:tc></w:tr></w:tbl>"
            );
            let parts = package(&[("word/document.xml", body(&table, &two).as_bytes())]);
            let laid = laid_out(&parts, faces).expect("it renders");
            let drawn: String = laid
                .pages
                .iter()
                .flat_map(text_items)
                .map(|item| item.text.as_str())
                .collect();
            assert_eq!(
                drawn,
                format!("{word}TAIL"),
                "{first}->{second}: each character is drawn once"
            );
        }
    }

    #[test]
    fn a_soft_hyphenated_word_continues_once_across_a_column_width_change() {
        let faces = Faces::carried();
        for (first, second) in [(3000, 5300), (5300, 3000)] {
            let two = unequal_two_column_section_with(faces, 20, first, second);
            let word = "abc&#173;".repeat(1200);
            let table = format!(
                r"<w:tbl><w:tr><w:tc><w:p><w:r><w:t>{word}</w:t></w:r></w:p></w:tc></w:tr></w:tbl>"
            );
            let parts = package(&[("word/document.xml", body(&table, &two).as_bytes())]);
            let laid = laid_out(&parts, faces).expect("it renders");
            let second_left = 72.0 + f64::from(first) / 20.0 + 36.0;
            let in_second = laid
                .pages
                .iter()
                .flat_map(text_items)
                .any(|item| item.geometry.x_pt >= second_left - 0.5);
            let (drawn_words, named_words) = drawn_and_named_words(&laid);
            let drawn = drawn_words.concat();
            let named = named_words.concat();
            assert!(
                in_second,
                "{first}->{second}: the row continues across the column width change"
            );
            assert!(
                !named.is_empty(),
                "{first}->{second}: the split line names its remainder"
            );
            let letters = drawn
                .chars()
                .chain(named.chars())
                .filter(|character| *character != '-')
                .fold([0_usize; 3], |mut counts, character| {
                    match character {
                        'a' => counts[0] += 1,
                        'b' => counts[1] += 1,
                        'c' => counts[2] += 1,
                        _ => {}
                    }
                    counts
                });
            assert_eq!(
                letters,
                [1200, 1200, 1200],
                "{first}->{second}: each character is drawn or named once"
            );
        }
    }

    #[test]
    fn a_partially_drawn_line_that_cannot_be_continued_names_its_remainder() {
        let faces = Faces::carried();
        let two = unequal_two_column_section_with(faces, 20, 5300, 3000);
        let words = numbered_words(1, 600);
        let cases = [
            (
                "right-aligned",
                r#"<w:pPr><w:jc w:val="right"/></w:pPr>"#,
                "",
            ),
            ("justified", r#"<w:pPr><w:jc w:val="both"/></w:pPr>"#, ""),
            ("decorated", "", r"<w:rPr><w:strike/></w:rPr>"),
        ];
        for (what, paragraph, run) in cases {
            let table = format!(
                r"<w:tbl><w:tr><w:tc><w:p>{paragraph}<w:r>{run}<w:t>{words}</w:t></w:r></w:p></w:tc></w:tr></w:tbl>"
            );
            let parts = package(&[("word/document.xml", body(&table, &two).as_bytes())]);
            let laid = laid_out(&parts, faces).expect("it renders");
            let (drawn, named) = drawn_and_named_words(&laid);
            assert!(
                !named.is_empty(),
                "{what}: the line's remainder is named rather than misplaced"
            );
            assert_numbered_words_once(&drawn, &named, 600);
            if what == "right-aligned" {
                let second_left = 72.0 + 265.0 + 36.0;
                let second_right = second_left + 150.0;
                let lines: Vec<&Text> = laid
                    .pages
                    .iter()
                    .flat_map(text_items)
                    .filter(|text| text.geometry.x_pt >= second_left - 0.5)
                    .collect();
                assert!(
                    lines
                        .iter()
                        .any(|text| (text.geometry.x_pt + text.width() - second_right).abs() < 1.0),
                    "the continuation's right-aligned lines still reach the column's right edge"
                );
            }
        }
    }

    #[test]
    fn a_page_count_in_a_named_reflow_remainder_is_still_drawn() {
        let laid = page_count_named_remainder(Faces::carried(), "", "");
        let (drawn, named) = drawn_and_named_words(&laid);
        assert!(
            !named.is_empty(),
            "the field-bearing line's remainder is named"
        );
        assert_numbered_words_once(&drawn, &named, 600);
        let pages = laid.pages.len() as u64;
        assert!(
            laid.pages.iter().flat_map(text_items).any(|item| item
                .text
                .parse::<u64>()
                .is_ok_and(|number| (1..=pages).contains(&number))),
            "the page count in the named remainder is drawn: {:?}",
            text_items(&laid.pages[0])
                .iter()
                .map(|item| item.text.as_str())
                .collect::<Vec<_>>()
        );
    }

    #[test]
    fn a_tabbed_band_is_not_continued() {
        fn item(text: &str, word: word::WordText) -> Item {
            let mut text = page::fixtures::run(text, None, Direction::Ltr);
            text.word = Some(word);
            Item::Text(text)
        }
        let band = ContentBand {
            top: 0.0,
            bottom: 10.0,
            line: true,
            indices: vec![0],
        };
        let plain = item(
            "alpha",
            word::WordText {
                left_aligned: true,
                ..Default::default()
            },
        );
        assert!(trimmable_band(&[plain], &band, 0.0));
        let tabbed = item(
            "alpha",
            word::WordText {
                left_aligned: true,
                tabbed: true,
                ..Default::default()
            },
        );
        assert!(!trimmable_band(&[tabbed], &band, 0.0));
    }

    #[test]
    fn a_shape_in_a_reflowed_table_cell_is_drawn_once() {
        let faces = Faces::carried();
        let two = unequal_two_column_section_with(faces, 20, 5300, 3000);
        let words = numbered_words(1, 600);
        let table = format!(
            r##"<w:tbl><w:tr><w:tc><w:p><w:r><w:pict><v:shape style="width:120pt;height:40pt" fillcolor="#ffffff"/></w:pict></w:r></w:p><w:p><w:r><w:t>{words}</w:t></w:r></w:p></w:tc></w:tr></w:tbl>"##
        );
        let parts = package(&[("word/document.xml", body(&table, &two).as_bytes())]);
        let laid = laid_out(&parts, faces).expect("it renders");
        let shapes = laid
            .pages
            .iter()
            .flat_map(|page| shapes_of(&page.items))
            .count();
        assert_eq!(
            shapes, 1,
            "the cell's shape is drawn once across the reflow"
        );
        let second_left = 72.0 + 265.0 + 36.0;
        assert!(
            laid.pages
                .iter()
                .flat_map(text_items)
                .any(|text| text.geometry.x_pt >= second_left - 0.5),
            "the row continues across the column width change"
        );
    }

    #[test]
    fn a_partially_drawn_small_caps_line_names_its_source_remainder() {
        fn sharp_s_word(mut index: usize) -> String {
            let mut word = String::new();
            while index > 0 {
                word.push(char::from(
                    b'a' + u8::try_from(index % 26).expect("a letter"),
                ));
                index /= 26;
            }
            word.push('ß');
            word
        }
        let faces = Faces::carried();
        let two = unequal_two_column_section_with(faces, 20, 5300, 3000);
        let source: Vec<String> = (1..=400).map(sharp_s_word).collect();
        let text = source.join(" ");
        let table = format!(
            r"<w:tbl><w:tr><w:tc><w:p><w:r><w:rPr><w:smallCaps/></w:rPr><w:t>{text}</w:t></w:r></w:p></w:tc></w:tr></w:tbl>"
        );
        let parts = package(&[("word/document.xml", body(&table, &two).as_bytes())]);
        let laid = laid_out(&parts, faces).expect("it renders");
        let (drawn, named) = drawn_and_named_words(&laid);
        assert!(
            !named.is_empty(),
            "the small-caps line's remainder is named"
        );
        let normalise = |word: &str| word.to_lowercase().replace('ß', "ss");
        let mut counts: HashMap<String, usize> = HashMap::new();
        for word in drawn.iter().chain(named.iter()) {
            *counts.entry(normalise(word)).or_default() += 1;
        }
        let wrong: Vec<String> = source
            .iter()
            .map(|word| normalise(word))
            .filter(|word| counts.get(word).copied() != Some(1))
            .collect();
        assert!(
            wrong.is_empty(),
            "each source word is drawn or named once: {wrong:?}"
        );
    }

    #[test]
    fn a_vertical_merge_continuation_keeps_its_fill_after_its_text_is_drawn() {
        let two = unequal_columns(3000, 5300);
        let table = vertical_merge_rows(
            r#"<w:vMerge w:val="restart"/><w:shd w:val="clear" w:fill="FF0000"/>"#,
            "M",
            |index| format!("R{index}"),
        );
        let parts = package(&[("word/document.xml", body(&table, &two).as_bytes())]);
        let laid = laid_out(&parts, Faces::carried()).expect("it renders");
        let red = page::colour(Some("FF0000")).expect("red");
        let fills: Vec<&Rule> = laid
            .pages
            .iter()
            .flat_map(|page| rule_items(page))
            .filter(|rule| same_colour(rule.colour, red))
            .collect();
        assert!(
            fills.iter().any(|rule| rule.x_pt > 200.0),
            "the merge's fill continues in the next column: {:?}",
            fills
                .iter()
                .map(|rule| (rule.x_pt, rule.y_pt, rule.height_pt))
                .collect::<Vec<_>>()
        );
    }

    #[test]
    fn a_continuation_column_does_not_redraw_a_split_row_s_top_border() {
        let two = unequal_columns(5300, 3000);
        let mut paragraphs = String::new();
        for index in 1..=200 {
            let _ = write!(paragraphs, r"<w:p><w:r><w:t>L{index}</w:t></w:r></w:p>");
        }
        let table = format!(
            r#"<w:tbl><w:tblGrid><w:gridCol w:w="4000"/></w:tblGrid><w:tr><w:tc><w:tcPr><w:tcBorders><w:top w:val="single" w:sz="24" w:color="FF0000"/></w:tcBorders></w:tcPr>{paragraphs}</w:tc></w:tr></w:tbl>"#
        );
        let parts = package(&[("word/document.xml", body(&table, &two).as_bytes())]);
        let laid = laid_out(&parts, Faces::carried()).expect("it renders");
        let red = page::colour(Some("FF0000")).expect("red");
        let tops: Vec<&Rule> = laid
            .pages
            .iter()
            .flat_map(|page| rule_items(page))
            .filter(|rule| same_colour(rule.colour, red) && rule.height_pt < 5.0)
            .collect();
        assert!(
            tops.iter().any(|rule| rule.x_pt < 100.0),
            "the split row's top border is drawn at the start of the first column"
        );
        assert!(
            tops.iter().all(|rule| rule.x_pt < 100.0),
            "the continuation column does not redraw the row's top border: {tops:?}"
        );
    }

    #[test]
    fn a_drawn_exact_row_is_not_named_clipped_again_on_a_continuation_column() {
        let two = unequal_columns(3000, 5300);
        let mut rows = String::from(
            r#"<w:tr><w:trPr><w:trHeight w:val="200" w:hRule="exact"/></w:trPr><w:tc><w:tcPr><w:vMerge w:val="restart"/></w:tcPr><w:p><w:r><w:t>M</w:t></w:r></w:p></w:tc><w:tc><w:p><w:r><w:t>L1</w:t><w:br/><w:t>L2</w:t><w:br/><w:t>L3</w:t><w:br/><w:t>L4</w:t><w:br/><w:t>L5</w:t></w:r></w:p></w:tc></w:tr>"#,
        );
        for index in 1..=30 {
            let _ = write!(
                rows,
                r"<w:tr><w:tc><w:tcPr><w:vMerge/></w:tcPr><w:p/></w:tc><w:tc><w:p><w:r><w:t>L{index}</w:t><w:br/><w:t>L{index}</w:t><w:br/><w:t>L{index}</w:t><w:br/><w:t>L{index}</w:t><w:br/><w:t>L{index}</w:t></w:r></w:p></w:tc></w:tr>"
            );
        }
        let table = format!(
            r#"<w:tbl><w:tblGrid><w:gridCol w:w="2000"/><w:gridCol w:w="2000"/></w:tblGrid>{rows}</w:tbl>"#
        );
        let parts = package(&[("word/document.xml", body(&table, &two).as_bytes())]);
        let laid = laid_out(&parts, Faces::carried()).expect("it renders");
        let clipped = |page: &Page| {
            page.report
                .stated
                .iter()
                .any(|line| line.contains("clipped"))
        };
        assert!(
            clipped(&laid.pages[0]),
            "the exact row's clipped lines are named on the page that draws it"
        );
        assert!(
            laid.pages.iter().skip(1).all(|page| !clipped(page)),
            "a continuation column does not name the drawn exact row's clipped lines again"
        );
    }

    /// A page-count field standing on a named remainder line at `x` and `order`.
    fn remainder_field(x: f64, order: u32, tabbed: bool) -> Item {
        remainder_field_in(x, order, tabbed, Direction::Ltr)
    }

    /// A page-count field standing on a named remainder line in `direction`.
    fn remainder_field_in(x: f64, order: u32, tabbed: bool, direction: Direction) -> Item {
        let mut text = page::fixtures::run("", None, direction);
        text.geometry.x_pt = x;
        let word = text.word_mut();
        word.line_id = Some(page::fixtures::line(1));
        word.restate_id = Some(page::fixtures::line(1));
        word.restate_order = Some(order);
        word.restate_spaces = usize::from(order > 1);
        word.count = Some(word::Count::Pages);
        word.tabbed = tabbed;
        Item::Text(text)
    }

    /// A decoration rule spanning `start..=end` on the same line.
    fn remainder_rule(x: f64, width: f64, start: u32, end: u32, dash: Option<(f64, f64)>) -> Item {
        Item::Rule(page::Rule {
            x_pt: x,
            y_pt: 101.0,
            width_pt: width,
            height_pt: 0.5,
            colour: [0.0, 0.0, 0.0],
            transform: None,
            restate: Some(word::RuleRestate {
                id: page::fixtures::line(1),
                start_order: Some(start),
                end_order: Some(end),
                start_spaces: 0,
                end_spaces: 0,
                clip: None,
                dash,
            }),
        })
    }

    #[test]
    fn a_kept_field_keeps_its_solid_and_dashed_decorations() {
        let mut flow = Page::new(600.0, 800.0);
        let mut dropped = page::fixtures::run("dropped", None, Direction::Ltr);
        dropped.word = Some(word::WordText {
            restate_order: Some(1),
            ..Default::default()
        });
        let mut items = vec![
            Item::Text(dropped),
            remainder_field(20.0, 2, false),
            remainder_rule(0.0, 30.0, 1, 2, None),
            remainder_rule(20.0, 0.0, 2, 2, Some((0.8, 0.8))),
            remainder_rule(0.0, 10.0, 1, 1, None),
        ];
        let mut band = ContentBand {
            top: 0.0,
            bottom: 10.0,
            line: true,
            indices: (0..items.len()).collect(),
        };
        let mut drop = vec![false; items.len()];
        drop_band_text(&mut items, &mut band, Some(0), &mut drop, 5.0, &mut flow);
        assert_eq!(
            band.indices,
            vec![0, 1, 2, 3, 4],
            "one kept field needs no split rule"
        );
        assert!(drop[0], "the dropped text is dropped");
        assert!(
            !drop[1] && !drop[2] && !drop[3],
            "the field and its decorations stay"
        );
        assert!(drop[4], "a decoration on dropped text is dropped");
        let field_id = match &items[1] {
            Item::Text(text) => {
                assert!((text.geometry.x_pt - 5.0).abs() < 1e-9);
                text.word
                    .as_ref()
                    .and_then(|word| word.restate_id)
                    .expect("a field id")
            }
            _ => panic!("the field"),
        };
        let Item::Rule(solid) = &items[2] else {
            panic!("the solid rule");
        };
        let solid_meta = solid.restate.expect("solid restatement");
        assert!((solid.x_pt - 5.0).abs() < 1e-9);
        assert!(solid.width_pt.abs() < 1e-9);
        assert_eq!(solid_meta.id, field_id);
        assert_eq!(
            (solid_meta.start_order, solid_meta.end_order),
            (Some(2), Some(2))
        );
        let Item::Rule(dashed) = &items[3] else {
            panic!("the dashed placeholder");
        };
        let dashed_meta = dashed.restate.expect("dashed restatement");
        assert_eq!(dashed_meta.id, field_id);
        assert_eq!(dashed_meta.dash, Some((0.8, 0.8)));
    }

    #[test]
    fn a_kept_field_expands_its_dashed_placeholder() {
        let faces = Faces::carried();
        let mut flow = Page::new(600.0, 800.0);
        let mut items = vec![
            remainder_field(20.0, 2, false),
            remainder_rule(20.0, 0.0, 2, 2, Some((0.8, 0.8))),
        ];
        let mut band = ContentBand {
            top: 0.0,
            bottom: 10.0,
            line: true,
            indices: (0..items.len()).collect(),
        };
        let mut drop = vec![false; items.len()];
        drop_band_text(&mut items, &mut band, Some(0), &mut drop, 5.0, &mut flow);
        let field_id = match &items[0] {
            Item::Text(text) => text
                .word
                .as_ref()
                .and_then(|word| word.restate_id)
                .expect("a field id"),
            _ => panic!("the field"),
        };
        flow.items = items;
        flow.restate(faces, 0, "12".to_string());
        let Item::Text(field) = &flow.items[0] else {
            panic!("the restated field");
        };
        let width = field.width();
        assert!(width > 0.0, "the field is shaped");
        assert!(
            flow.items.iter().skip(1).all(|item| matches!(
                item,
                Item::Rule(rule) if rule.restate.is_some_and(|meta| meta.id == field_id && meta.dash.is_none())
            )),
            "the dashed placeholder expands into dashes owned by the field"
        );
        let spans: Vec<(f64, f64)> = flow
            .items
            .iter()
            .skip(1)
            .filter_map(|item| match item {
                Item::Rule(rule) => Some((rule.x_pt, rule.x_pt + rule.width_pt)),
                _ => None,
            })
            .collect();
        assert!(
            spans.len() > 1,
            "the placeholder expands into several dashes"
        );
        assert_disjoint(&spans, "the expanded dashes");
        assert_covers(
            &spans,
            field.geometry.x_pt,
            field.geometry.x_pt + width,
            0.8 + 0.01,
            "the expanded dashes",
        );
    }

    #[test]
    fn multiple_kept_fields_restate_independently() {
        let faces = Faces::carried();
        let mut flow = Page::new(600.0, 800.0);
        let mut items = vec![
            remainder_field(10.0, 2, false),
            remainder_field(50.0, 4, false),
            remainder_rule(0.0, 80.0, 1, 4, None),
        ];
        let mut band = ContentBand {
            top: 0.0,
            bottom: 10.0,
            line: true,
            indices: (0..items.len()).collect(),
        };
        let mut drop = vec![false; items.len()];
        drop_band_text(&mut items, &mut band, Some(0), &mut drop, 5.0, &mut flow);
        assert_eq!(
            band.indices,
            vec![0, 1, 2, 3],
            "the spanning solid rule is split per kept field"
        );
        let expected = [5.0, 45.0];
        let id = |index: usize| match &items[index] {
            Item::Text(text) => {
                assert!((text.geometry.x_pt - expected[index]).abs() < 1e-9);
                text.word
                    .as_ref()
                    .and_then(|word| word.restate_id)
                    .expect("a field id")
            }
            _ => panic!("a field"),
        };
        let first_id = id(0);
        let second_id = id(1);
        assert_ne!(
            first_id, second_id,
            "each kept field restates independently"
        );
        for (index, expected_id) in [(2, first_id), (3, second_id)] {
            let Item::Rule(rule) = &items[index] else {
                panic!("a split rule");
            };
            assert_eq!(rule.restate.expect("rule restatement").id, expected_id);
            assert!((rule.x_pt - expected[index - 2]).abs() < 1e-9);
            assert!(rule.width_pt.abs() < 1e-9);
        }
        flow.items = items;
        flow.restate(faces, 0, "12".to_string());
        let first_width = match &flow.items[0] {
            Item::Text(text) => text.width(),
            _ => panic!("the first field"),
        };
        assert!(first_width > 0.0);
        let Item::Text(second) = &flow.items[1] else {
            panic!("the second field");
        };
        assert!((second.geometry.x_pt - expected[1]).abs() < 1e-9);
        let second_rule_before = match &flow.items[3] {
            Item::Rule(rule) => rule.width_pt,
            _ => panic!("the second rule"),
        };
        assert!(second_rule_before.abs() < 1e-9);
        flow.restate(faces, 1, "3".to_string());
        let second_width = match &flow.items[1] {
            Item::Text(text) => text.width(),
            _ => panic!("the second field"),
        };
        assert!(second_width > 0.0);
        let Item::Rule(second_rule) = &flow.items[3] else {
            panic!("the second rule");
        };
        assert!((second_rule.width_pt - second_width).abs() < 0.01);
    }

    #[test]
    fn zero_gap_kept_fields_do_not_overlap_after_restatement() {
        let faces = Faces::carried();
        for (direction, rightward) in [(Direction::Ltr, true), (Direction::Rtl, false)] {
            let mut flow = Page::new(600.0, 800.0);
            let mut items = vec![
                remainder_field_in(10.0, 2, false, direction),
                remainder_field_in(10.0, 4, false, direction),
                remainder_rule(0.0, 20.0, 1, 4, None),
            ];
            let mut band = ContentBand {
                top: 0.0,
                bottom: 10.0,
                line: true,
                indices: (0..items.len()).collect(),
            };
            let mut drop = vec![false; items.len()];
            drop_band_text(&mut items, &mut band, Some(0), &mut drop, 5.0, &mut flow);
            flow.items = items;
            flow.restate(faces, 0, "12".to_string());
            let first_width = match &flow.items[0] {
                Item::Text(text) => text.width(),
                _ => panic!("the first field"),
            };
            let second_x = match &flow.items[1] {
                Item::Text(text) => text.geometry.x_pt,
                _ => panic!("the second field"),
            };
            let expected = if rightward {
                5.0 + first_width
            } else {
                5.0 - first_width
            };
            assert!(
                (second_x - expected).abs() < 1e-9,
                "{direction:?}: the second field follows the first's growth"
            );
            flow.restate(faces, 1, "3".to_string());
            let (first_left, first_right) = match &flow.items[0] {
                Item::Text(text) => (text.geometry.x_pt, text.geometry.x_pt + text.width()),
                _ => panic!("the first field"),
            };
            let (second_left, second_right) = match &flow.items[1] {
                Item::Text(text) => (text.geometry.x_pt, text.geometry.x_pt + text.width()),
                _ => panic!("the second field"),
            };
            assert!(
                if rightward {
                    second_left >= first_right - 1e-9
                } else {
                    second_right <= first_left + 1e-9
                },
                "{direction:?}: adjacent kept fields do not overlap"
            );
        }
    }

    #[test]
    fn tabbed_kept_fields_keep_their_line_and_places() {
        let faces = Faces::carried();
        let mut flow = Page::new(600.0, 800.0);
        flow.restate_line(
            page::fixtures::line(1),
            word::RestateLayout::new(word::RestateAlign::Right, Direction::Ltr, 0.0, 0.0, 0.0, 0),
        );
        let mut items = vec![
            remainder_field(10.0, 2, true),
            remainder_field(50.0, 4, true),
            remainder_rule(0.0, 80.0, 1, 4, None),
        ];
        let mut band = ContentBand {
            top: 0.0,
            bottom: 10.0,
            line: true,
            indices: (0..items.len()).collect(),
        };
        let mut drop = vec![false; items.len()];
        drop_band_text(&mut items, &mut band, Some(0), &mut drop, 5.0, &mut flow);
        assert_eq!(
            band.indices,
            vec![0, 1, 2, 3],
            "the spanning rule is split per field"
        );
        let expected = [10.0, 50.0];
        let id = |index: usize| match &items[index] {
            Item::Text(text) => {
                assert!((text.geometry.x_pt - expected[index]).abs() < 1e-9);
                text.word
                    .as_ref()
                    .and_then(|word| word.restate_id)
                    .expect("a field id")
            }
            _ => panic!("a field"),
        };
        assert_eq!(id(0), page::fixtures::line(1));
        assert_eq!(id(1), page::fixtures::line(1));
        flow.items = items;
        flow.restate(faces, 0, "12".to_string());
        let (first_width, first_x) = match &flow.items[0] {
            Item::Text(text) => (text.width(), text.geometry.x_pt),
            _ => panic!("the first field"),
        };
        assert!(first_width > 0.0);
        assert!((first_x - (expected[0] - first_width)).abs() < 1e-9);
        let Item::Text(second) = &flow.items[1] else {
            panic!("the second field");
        };
        assert!((second.geometry.x_pt - expected[1]).abs() < 1e-9);
        flow.restate(faces, 1, "3".to_string());
        let (second_width, second_x) = match &flow.items[1] {
            Item::Text(text) => (text.width(), text.geometry.x_pt),
            _ => panic!("the second field"),
        };
        assert!(second_width > 0.0);
        assert!((second_x - (expected[1] - second_width)).abs() < 1e-9);
        let Item::Rule(second_rule) = &flow.items[3] else {
            panic!("the second rule");
        };
        assert!((second_rule.width_pt - second_width).abs() < 0.01);
    }

    #[test]
    fn a_kept_page_count_on_a_right_aligned_line_keeps_the_content_edge() {
        let laid = page_count_named_remainder(Faces::carried(), r#"<w:jc w:val="right"/>"#, "");
        let count = laid
            .pages
            .iter()
            .flat_map(text_items)
            .find(|item| item.text.parse::<u64>().is_ok())
            .expect("the page count in the named remainder is drawn");
        assert!(
            (count.geometry.x_pt - 373.0).abs() < 0.5,
            "the kept count stays at the content edge: {}",
            count.geometry.x_pt
        );
    }

    #[test]
    fn a_list_marker_line_remainder_is_named() {
        let faces = Faces::carried();
        let two = unequal_two_column_section_with(faces, 1, 3000, 5300);
        let (numbering, blocks) = list_item(&numbered_words(1, 600));
        let table = format!(r"<w:tbl><w:tr><w:tc>{blocks}</w:tc></w:tr></w:tbl>");
        let parts = package(&[
            ("word/document.xml", body(&table, &two).as_bytes()),
            ("word/numbering.xml", numbering.as_bytes()),
        ]);
        let laid = laid_out(&parts, faces).expect("it renders");
        let (drawn, named) = drawn_and_named_words(&laid);
        assert!(
            !named.is_empty(),
            "the list-marker line's remainder is named"
        );
        assert_numbered_words_once(&drawn, &named, 600);
    }

    #[test]
    fn a_list_marker_line_is_tabbed() {
        let faces = Faces::carried();
        let (numbering, blocks) = list_item("alpha beta");
        let laid = laid_out(&numbered(&blocks, numbering), faces).expect("it renders");
        let paragraph = text_items(&laid.pages[0])
            .into_iter()
            .find(|item| item.text.contains("alpha"))
            .expect("the paragraph's words are drawn");
        assert!(
            paragraph.word.as_ref().is_some_and(|word| word.tabbed),
            "the paragraph run on a list-marker line is tabbed"
        );
    }

    #[test]
    fn a_page_count_in_a_field_only_line_is_not_redrawn_after_a_column_width_change() {
        let laid = field_only_line_reflow(Faces::carried(), "");
        let counts: Vec<&Text> = laid
            .pages
            .iter()
            .flat_map(text_items)
            .filter(|item| !item.text.is_empty() && item.text.chars().all(|c| c.is_ascii_digit()))
            .collect();
        assert_eq!(
            counts.len(),
            1,
            "the page count is drawn once: {:?}",
            counts
                .iter()
                .map(|item| item.text.as_str())
                .collect::<Vec<_>>()
        );
        let second_left = 72.0 + 265.0 + 36.0;
        assert!(
            counts[0].geometry.x_pt < second_left - 0.5,
            "the page count stays in the first column: {}",
            counts[0].geometry.x_pt
        );
        assert!(
            laid.pages
                .iter()
                .flat_map(text_items)
                .any(|text| text.geometry.x_pt >= second_left - 0.5),
            "the row continues across the column width change"
        );
    }

    #[test]
    fn a_decorated_page_count_in_a_field_only_line_leaves_no_restate_rule() {
        let laid =
            field_only_line_reflow(Faces::carried(), r#"<w:rPr><w:u w:val="single"/></w:rPr>"#);
        let second_left = 72.0 + 265.0 + 36.0;
        let mut stray = Vec::new();
        let mut drawn = false;
        for rule in laid.pages.iter().flat_map(rule_items) {
            if rule.restate.is_none() {
                continue;
            }
            if rule.x_pt >= second_left - 0.5 {
                stray.push(rule);
            } else {
                drawn = true;
            }
        }
        assert!(drawn, "the field's underline is drawn in the first column");
        assert!(
            stray.is_empty(),
            "the dropped field leaves no restate decoration in the continuation column: {stray:?}"
        );
    }

    #[test]
    fn a_tabbed_kept_page_count_keeps_its_tab_stop() {
        let laid = page_count_named_remainder(
            Faces::carried(),
            r#"<w:jc w:val="right"/><w:tabs><w:tab w:val="left" w:pos="3000"/></w:tabs>"#,
            r"<w:r><w:tab/></w:r>",
        );
        let count = laid
            .pages
            .iter()
            .flat_map(text_items)
            .find(|item| item.text.parse::<u64>().is_ok())
            .expect("the page count in the named remainder is drawn");
        assert!(
            (count.geometry.x_pt + count.width() - 523.0).abs() < 0.5,
            "the kept count keeps its tab stop: {}",
            count.geometry.x_pt + count.width()
        );
    }
}
