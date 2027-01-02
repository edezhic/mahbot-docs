//! The Word (`.docx`/`.docm`) reader: a WordprocessingML walk that keeps the layout,
//! the tracked changes and the non-body parts a reader needs.
//!
//! [`super`] owns the ZIP plumbing and the other two OOXML families; this module is
//! the whole Word half. The body, headers and footers, footnotes and endnotes and the
//! comments all go through the same walker, so a marker means the same thing wherever
//! it appears.
//!
//! Every label and mark this walk prints is listed once in the engine's vocabulary
//! (`docx_marks`), and `every_docx_mark_the_reader_writes_is_in_the_shared_list` checks this
//! reader's own output against it. An equation's mark is the exception: no `docx_marks` entry
//! states it, so it lives in `marks` with the sentences the engine states for itself. A chart's
//! field labels (`Title:`, `Text:`, `Label:`) and the bare `Chart:` of a part naming no kind are
//! deliberately not refusal patterns: they are ordinary words a document's own text can carry.
//!
//! A footnote or endnote is numbered in the document's stated format, start value and restart
//! rule, as the page renderer numbers it. An `eachPage` restart is applied where the document
//! records a page break (`w:br w:type="page"`, `w:lastRenderedPageBreak` and
//! `w:pPr/w:pageBreakBefore`): a reading does not paginate, so a document that restarts each page
//! and records no break restarts nothing here, and its numbers may differ from the page's.
//!
//! # Invariants
//!
//! - **No panics of its own.** A reader error, an element nested past
//!   [`max_element_depth`] or a part that will not parse degrades: the body makes the
//!   package [`DocOutcome::Unreadable`] and every other part is skipped and named. A chunk
//!   that is not valid UTF-8 is the exception, because it costs itself alone: the walk goes
//!   on past it and the part names the hole ([`crate::support::step`]).
//! - **Every name is the one [`crate::names`] resolves for it** ([`Elem`] asks that rule), and each
//!   walk reads a name only in the namespace it reads that name in.
//! - **One sink stack**: text lands in the innermost open sink, so a cell or a text box
//!   renders into its own buffer and is placed into the enclosing flow as one block.
//! - **The walk's bookkeeping is bounded rather than document-decided**: table geometry
//!   is clamped to [`max_table_columns`], a field marker is built from the head of its
//!   instruction, and a part is looked up by name rather than by scanning.

use super::chart;
use super::{
    DocOutcome, OleAttrs, PictureCapture, SkippedImages, append_entity, bound_unreadable,
    cell_annotation, cell_token, deliver_pictures, discard_artifacts, ensure_out_dir,
    field_mark_value, malformed, named_object_line, part_malformed_note, relationships_noted,
    resolve_part, scan_names_in, unopened_parts, unreadable,
};
use crate::names::Scopes;
use crate::package::content_types::ContentTypes;
use crate::package::rels::{Relationship, related_part, targets};
use crate::package::{Entry, Package, PartSource};
use crate::reading::output::{labeled_block, lines_of, note, text_lines};
use crate::reading::pictures::{self, Place, Placement};
use crate::support::{
    Ending, Step, attr, counted, mark, one_line, part_directory, reader_position, rels_part_for,
    step, truncate, unescaped_x_string,
};
use crate::symbols::FaceStatement;
use crate::vocabulary::Family;
use quick_xml::Reader;
use quick_xml::events::{BytesStart, Event};
use std::collections::{HashMap, HashSet};
use std::fmt::Write as _;
use std::io::{Read, Seek};
use std::path::Path;
use std::rc::Rc;

/// Maximum element nesting the walk enters. The walk recurses — one stack frame per
/// level — on a blocking thread with a small stack, so a crafted package must not
/// be able to exhaust it.
fn max_element_depth() -> usize {
    crate::vocabulary::vocabulary().limits.xml_element_depth_max
}

/// The most columns a table may be laid out over: the geometry the document asks for
/// decides how much the walk allocates per column, so it is clamped where a
/// `w:gridSpan`/`w:gridBefore` is read and where a cell is placed.
fn max_table_columns() -> usize {
    crate::vocabulary::vocabulary()
        .limits
        .docx_table_columns_max
}

use crate::numbering::{NoteNumbering, NoteOverrides, NoteRestart};
pub(crate) use crate::package::family::DOCX_BODY_PART;
use crate::package::family::{
    DOCX_BASE, DOCX_CHARTS_PREFIX, DOCX_DIAGRAMS_PREFIX, DOCX_EMBEDDINGS_PREFIX, DOCX_MEDIA_PREFIX,
    DOCX_NUMBERING_PART, DOCX_RELS_PART, DOCX_SETTINGS_PART, DOCX_STYLES_PART, REL_NUMBERING,
    REL_STYLES,
};

/// The most `w:basedOn` links followed: a document-controlled chain must not decide
/// how long the walk looks.
fn max_style_chain() -> usize {
    crate::vocabulary::vocabulary().limits.docx_style_chain_max
}

/// A field instruction is reported up to this length — a runaway instruction must not
/// dominate the text.
fn max_field_instruction_chars() -> usize {
    crate::vocabulary::vocabulary().engine.field_mark_chars_max
}

/// A link's address is reported up to this length — it is document-controlled.
fn max_link_target_chars() -> usize {
    crate::vocabulary::vocabulary().limits.link_target_chars_max
}

type Xml<'a> = Reader<&'a [u8]>;

/// The walker's only fault: the part being read is not usable.
struct Fault;

/// One element reduced to what the walk needs: the namespace it is in, its local name and its
/// attributes, all owned so nothing borrows the event buffer while the walker mutates itself.
struct Elem {
    /// The conventional prefix of the element's namespace, or `None` when it is in no namespace or
    /// in one the vocabulary does not state. A walk reads a name only in the namespace it reads that
    /// name in.
    namespace: Option<&'static str>,
    /// The element's local name.
    name: String,
    /// Each attribute's conventional name — its namespace's prefix and its local name, or the local
    /// name alone for an attribute in no namespace — and its value.
    attrs: Vec<(String, String)>,
    /// The byte offset of the element's opening `<`.
    start: usize,
    /// The byte offset just past the element's opening tag.
    open_end: usize,
}

impl Elem {
    /// The element with its namespace and its attributes' names resolved through the part's scopes;
    /// an unreadable value reads as empty rather than costing the part.
    fn of(event: &BytesStart<'_>, scopes: &Scopes, start: usize, open_end: usize) -> Self {
        Self {
            namespace: scopes.namespace(event.name().as_ref()),
            name: event.local_name().as_ref().to_owned(),
            attrs: event
                .attributes()
                .with_checks(false)
                .flatten()
                .map(|attribute| {
                    (
                        scopes.attribute(attribute.key.as_ref()),
                        crate::support::value(&attribute).unwrap_or_default(),
                    )
                })
                .collect(),
            start,
            open_end,
        }
    }

    /// Whether the element is in the namespace `prefix` names.
    fn in_namespace(&self, prefix: &str) -> bool {
        self.namespace == Some(prefix)
    }

    /// The value of the attribute of the conventional name `name` (`w:val`, `r:id`, or a bare name
    /// for an attribute in no namespace).
    fn attr(&self, name: &str) -> Option<&str> {
        self.attrs
            .iter()
            .find(|(key, _)| key == name)
            .map(|(_, value)| value.as_str())
    }
}

/// One picture element the walk met, with the spans the writer addresses and splits around.
#[derive(Clone, Debug)]
pub(crate) struct PictureSpan {
    /// The enclosing drawing, pict or object.
    pub(crate) carrier: (usize, usize),
    /// The closed inner `pic` or `shape` element, when the picture sits in one.
    pub(crate) inner: Option<(usize, usize)>,
    /// The picture's own markup: its inner element when closed, else its blip or imagedata tag.
    pub(crate) own: (usize, usize),
    /// The media part the picture resolves to, or `None` when its relationship does not resolve.
    pub(crate) part: Option<String>,
    /// The innermost open inner element's start while the walk is in progress.
    inner_start: Option<usize>,
}

struct OpenPictureCarrier {
    start: usize,
    open_end: usize,
    first_picture: usize,
    inners: Vec<OpenPictureInner>,
}

struct OpenPictureInner {
    start: usize,
    first_picture: usize,
}

/// One XML event with every borrow resolved.
enum Ev {
    Start(Elem),
    Empty(Elem),
    /// Character data, with entity references already resolved.
    Text(String),
    /// The element's closing tag: its opening `<` and the byte just past its `>`.
    End {
        start: usize,
        end: usize,
    },
    Eof,
    /// An event that contributes nothing (CDATA, comments, declarations).
    Skip,
    /// The part can no longer be read, with the fault the reader found.
    Fault(String),
}

/// Read the next event, resolving text, entity references and errors into owned values. The scope
/// stack follows every start, empty and end event, so an element's name is read in the namespace
/// its own declarations and its ancestors state.
fn event(reader: &mut Xml<'_>, buffer: &mut Vec<u8>, scopes: &mut Scopes, walk: &mut Ending) -> Ev {
    let start = reader_position(reader);
    match step(reader, buffer) {
        Step::Event(event) => {
            let fault = scopes.advance(&event).err();
            match &event {
                Event::Start(start_elem) => {
                    // A declaration the reader cannot unescape leaves the scope unknown, so no name
                    // below it can be resolved: the part is named with the fault rather than read as
                    // one holding nothing. A part past the depth bound is answered by the walk's own
                    // bound, one level on.
                    if let Some(fault) = fault
                        && let Some(reason) = crate::support::scope_fault(&fault)
                    {
                        return Ev::Fault(reason);
                    }
                    Ev::Start(Elem::of(start_elem, scopes, start, reader_position(reader)))
                }
                Event::Empty(start_elem) => {
                    if let Some(fault) = fault
                        && let Some(reason) = crate::support::scope_fault(&fault)
                    {
                        return Ev::Fault(reason);
                    }
                    Ev::Empty(Elem::of(start_elem, scopes, start, reader_position(reader)))
                }
                Event::End(_) => Ev::End {
                    start,
                    end: reader_position(reader),
                },
                Event::Text(text) => Ev::Text(text.xml10_content().into_owned()),
                Event::GeneralRef(reference) => {
                    let mut text = String::new();
                    append_entity(&mut text, reference);
                    Ev::Text(text)
                }
                // A part cut short — inside a tag, or at an element boundary — states what it
                // reached: the walk ends there, and the caller names the cut with the part.
                Event::Eof => {
                    if crate::support::cut_short(false, scopes, walk.lost_chunk) {
                        walk.cut = true;
                    }
                    Ev::Eof
                }
                _ => Ev::Skip,
            }
        }
        Step::LostChunk => {
            walk.lost_chunk = true;
            Ev::Skip
        }
        Step::Cut => {
            walk.cut = true;
            Ev::Eof
        }
        Step::Malformed(reason) => Ev::Fault(reason),
    }
}

/// Which dispatch table [`Word::content`] uses for a container's children.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Ctx {
    Flow,
    ParagraphProps,
    /// `w:pPr/w:rPr` — the paragraph mark's own formatting.
    MarkProps,
    RunProps,
    TableProps,
    RowProps,
    CellProps,
    SectionProps,
    /// An unknown child of a property container: it is not body text, and
    /// recursing into it as one would turn `w:tabs/w:tab` into a tab.
    Ignored,
}

/// One rendered block: its text and the parts whose text it delivered. A block placed into another
/// carries them; one the walk drops takes them with it, so a chart or diagram never leaves both the
/// reading and the report.
#[derive(Default)]
struct Sink {
    text: String,
    described: Vec<String>,
    /// Where this sink's own hidden close mark ends, when its last output was a hidden region.
    hidden_close: Option<usize>,
}

/// One header or footer story part as the reading reads it: what it rendered, whether it shows
/// anything (rendered text or a picture), and the picture count before it was read.
struct StoryRead {
    rendered: Result<Sink, Fault>,
    picture_start: usize,
    has_text: bool,
    shown: bool,
}

/// One open `w:p`: the markers printed at its end and the heading it is given.
#[derive(Default)]
struct Para {
    marks: Vec<String>,
    /// The `w:outlineLvl` the paragraph states, clamped to 0..=9 — 9 is the schema's body
    /// text, which overrides what its style says.
    outline: Option<usize>,
    style: Option<String>,
}

/// The symbol face a run resolves to, with the table family its name folds to.
#[derive(Clone)]
struct CachedSymbol {
    face: String,
    family: Option<&'static str>,
}

/// The symbol face a run resolves to, cached after its first text node.
#[derive(Default)]
enum RunSymbol {
    #[default]
    Unknown,
    Known(Option<CachedSymbol>),
}

/// A VML shape's stated rotation and flips from its `style` attribute (`rotation:90;flip:x`).
fn vml_transform(style: &str) -> Option<(f64, bool, bool)> {
    let mut rotation = None;
    let mut flip_h = false;
    let mut flip_v = false;
    for part in style.split(';') {
        let Some((name, value)) = part.split_once(':') else {
            continue;
        };
        match name.trim() {
            "rotation" => {
                rotation = value
                    .trim()
                    .parse::<f64>()
                    .ok()
                    .filter(|value| value.is_finite());
            }
            "flip" => match value.trim() {
                "x" => flip_h = true,
                "y" => flip_v = true,
                "xy" | "yx" => {
                    flip_h = true;
                    flip_v = true;
                }
                _ => {}
            },
            _ => {}
        }
    }
    (rotation.is_some() || flip_h || flip_v).then_some((rotation.unwrap_or(0.0), flip_h, flip_v))
}

/// Whether an element inside an embedded object starts a preview picture of its own.
fn object_picture_container(elem: &Elem) -> bool {
    matches!(
        (elem.namespace, elem.name.as_str()),
        (Some("w"), "drawing" | "pict") | (Some("v"), "shape")
    )
}

/// Whether the walk treats the element as a picture carrier: a drawing, a VML pict or an embedded
/// object.
fn is_picture_carrier(elem: &Elem) -> bool {
    matches!(
        (elem.namespace, elem.name.as_str()),
        (Some("w"), "drawing" | "pict" | "object")
            | (Some("o"), "OLEObject")
            | (Some("p"), "oleObj")
    )
}

/// Record the program, control flag and relationship identifier an OLE object element states.
fn read_ole_attrs(elem: &Elem, attrs: &mut OleAttrs) {
    if elem.name == "OLEObject" || elem.name == "oleObj" {
        attrs.read_attrs(
            elem.attr("ProgID").or_else(|| elem.attr("progId")),
            elem.attr("Type"),
            elem.attr("r:id"),
        );
    }
}

#[expect(
    clippy::struct_excessive_bools,
    reason = "each flag states one independent fact about the walk"
)]
struct Word {
    /// The relationships of the part being walked: relationship id -> the part it targets.
    /// One map, not a scan per reference, reset to each part's own list on entry.
    rel_targets: HashMap<String, String>,
    /// The directory the part sits in: relationship targets and chart references resolve
    /// against it.
    base: String,
    footnotes: Notes,
    endnotes: Notes,
    comments: Notes,
    /// The note numbering the settings part states, before any section overrides it.
    base_footnote_numbering: NoteNumbering,
    base_endnote_numbering: NoteNumbering,
    /// Each section's footnote and endnote properties, in document order.
    section_props: Vec<SectionNoteProps>,
    /// The section being read.
    section_index: usize,
    footnote_numbering: NoteNumbering,
    endnote_numbering: NoteNumbering,
    /// The `w:rStyle` the run being read names.
    run_style: Option<String>,
    /// The run's own `w:rPr/w:vanish`, when its properties state one.
    run_vanish: Option<bool>,
    /// The legacy symbol face the run being read names through `w:rFonts`, when it names one.
    run_font: Option<String>,
    /// Whether the run's own `w:rFonts` states a face at all, so an ordinary face suppresses an
    /// inherited symbol face.
    run_font_explicit: bool,
    /// The symbol face the run being read resolves to, cached after the first text node so a run's
    /// style chains and table context are walked once per run.
    run_symbol: RunSymbol,
    /// The `w14:paraId` of the last paragraph read, which identifies a comment's entry in
    /// `commentsExtended.xml`.
    current_para_id: Option<String>,
    /// Comment paragraph id -> the paragraph id of the comment it answers.
    comment_para_parents: HashMap<String, String>,
    /// Whether a section boundary was read and the note counters wait to restart after the
    /// paragraph carrying it.
    section_pending: bool,
    /// The styles part, read once: a style id names a heading through it.
    styles: Styles,
    /// Text sinks; text goes to the last one, and so do the chart parts it shows.
    buffers: Vec<Sink>,
    /// The open `w:p`s, innermost last, with their end markers and headings.
    paras: Vec<Para>,
    /// Open tables, innermost last, so a nested table works.
    tables: Vec<Table>,
    /// Open cells, innermost last.
    cells: Vec<Cell>,
    /// Open fields, innermost last.
    fields: Vec<Field>,
    /// Comment ids whose range was opened in this part; a range does not run between parts.
    comment_ranges: HashSet<String>,
    /// Move range markers still open in this part, by their `w:id`.
    move_ranges: HashMap<String, MoveRange>,
    /// Every chart part the package holds, read once so a chart prints where it sits.
    charts: HashMap<String, chart::ChartRead>,
    /// The chart parts already printed in place: the package's census leaves them out.
    described: HashSet<String>,
    /// The number the next chart block the document prints carries.
    next_chart: usize,
    /// The identity of the run's `w:rPr` `rPrChange`, when it carries one.
    run_revised: Option<usize>,
    /// Header and footer parts the body's section properties reference, with their variants.
    headers: PartRefs,
    footers: PartRefs,
    /// Whether section properties are collected — the body part only.
    collect_sections: bool,
    /// How many `w:txbxContent` blocks are open.
    text_boxes: usize,
    /// How many tables the package opened, and how many had no rows and were not rendered: a
    /// `Table N:` label counts their difference, so labels are unique across the package.
    tables_opened: usize,
    tables_empty: usize,
    /// Whether the walk in progress is rendered: a duplicate copy the walk skips contributes
    /// no text, raises no marker and counts no revision.
    counting: bool,
    /// Whether the walk logs the byte span and identity of every revision element it records.
    collect_addressing: bool,
    /// The tracked changes seen, for the summary line.
    revisions: Revisions,
    /// The fault the part's reader found, when it stopped on one: what a reading names a part it
    /// cannot parse by.
    fault: Option<String>,
    /// How the part being walked is ending, and what it lost on the way: one cut short delivers what
    /// it states, one holding a chunk that is not valid UTF-8 delivers what stands around it, and the
    /// caller names either with the part.
    walk: Ending,
    /// The namespace scopes of the part being walked.
    scopes: Scopes,
    /// The notes the walk raised about parts it could not read: a peripheral part that is present
    /// but not readable XML is named with its own name and the fault, rather than vanishing.
    notes: Vec<String>,
    /// The text the package's vector drawings carry, read once per media part.
    vector: super::VectorTexts,
    /// The diagram data parts read so far, keyed by part, so a diagram's text prints where it sits.
    diagrams: super::DiagramCache,
    /// One set per open drawing anchor, so a drawing's two references to one media part print its
    /// text once.
    anchors: Vec<HashSet<String>>,
    /// Each open drawing anchor's `wp:docPr` name, the name a chart in that drawing prints under.
    anchor_names: Vec<Option<String>>,
    /// The picture placements the walk met, in reader order.
    pictures: Vec<Placement>,
    /// The open drawing anchors' picture captures, innermost last.
    picture_captures: Vec<PictureCapture>,
    /// The picture spans the walk met, in walk order.
    picture_spans: Vec<PictureSpan>,
    /// The picture carriers currently open, innermost last.
    picture_carriers: Vec<OpenPictureCarrier>,
    /// The kept note and comment definitions the walk met, with their byte spans.
    kept_definitions: Vec<(usize, usize)>,
    /// The story being walked: the body, a header, a footer, a note or a comment.
    story: String,
    /// How many pictures the current story has met, for a picture's order inside it.
    story_position: usize,
    /// The embedded object parts named where they sit, so the census leaves them out.
    named_objects: HashSet<String>,
    /// The package's content-type declarations, for an embedded object that names no program.
    content_types: ContentTypes,
    /// The closing tag the walk just consumed, while addressing spans are being collected.
    last_end: Option<(usize, usize)>,
    /// The byte length of the part being walked.
    part_len: usize,
    /// The comment definitions the walk accepted, with their byte spans.
    comment_spans: Vec<CommentSpan>,
    /// The note and comment definitions the reading shows, with their byte spans, while addressing.
    definition_spans: Vec<DefinitionSpan>,
    /// The collected containers currently open, innermost last.
    container_stack: Vec<usize>,
    /// The elements currently open, innermost last, by opening-tag offset.
    element_stack: Vec<usize>,
    /// Whether the walk records every complete comment definition, not only the ones the reading shows.
    collect_all_comments: bool,
    /// Whether the walk records the `mc:AlternateContent` branches it does not select.
    collect_alternate: bool,
    /// The spans of the `mc:AlternateContent` branches the walk did not select.
    alternate_excluded: Vec<(usize, usize)>,
    /// The spans of the `mc:AlternateContent` branches the walk discarded without walking.
    alternate_discarded: Vec<(usize, usize)>,
}

impl Word {
    /// A walker over the parts `rels` names, with those parts and the chart parts already read.
    /// `notes` carries what the caller could not read before the walk began — the package's own
    /// relationship list — so every part a reading could not read is named in one list.
    #[expect(
        clippy::too_many_lines,
        reason = "the walker's loaded state is built in one place"
    )]
    fn new<A: PartSource>(
        rels: &[Relationship],
        archive: &mut A,
        charts: HashMap<String, chart::ChartRead>,
        mut notes: Vec<String>,
        vector: super::VectorTexts,
    ) -> Self {
        // The notes parts are named by relationship kind, so each is resolved
        // from the list before the list becomes the id lookup the walk needs.
        let footnotes_part = notes_part(rels, NoteKind::Footnote);
        let endnotes_part = notes_part(rels, NoteKind::Endnote);
        let comments_part = notes_part(rels, NoteKind::Comment);
        let styles = Styles::load(rels, archive, &mut notes);
        // The numbering part is not read for content — this reading does not show list numbering —
        // but a part that is present and not read whole, or that nests past the depth bound, is
        // named rather than vanishing while the page view names the same bytes.
        let numbering = related_part(
            rels,
            DOCX_BASE,
            |kind| kind.ends_with(REL_NUMBERING),
            DOCX_NUMBERING_PART,
        );
        if let Some(xml) = archive.read(&numbering).bytes()
            && let Some(line) = crate::support::scan_part(&numbering, &xml)
        {
            notes.push(line);
        }
        let settings_part = related_part(
            rels,
            DOCX_BASE,
            |kind| kind.ends_with("/settings"),
            DOCX_SETTINGS_PART,
        );
        let (base_footnote_numbering, base_endnote_numbering) =
            archive.read(&settings_part).bytes().map_or_else(
                || (NoteNumbering::new(true), NoteNumbering::new(false)),
                |xml| settings_numbering(&xml),
            );
        let comment_para_parents = comment_para_parents(rels, archive, &mut notes);
        let footnotes = Notes::load(
            NoteKind::Footnote,
            &footnotes_part,
            archive,
            base_footnote_numbering.start,
        );
        let endnotes = Notes::load(
            NoteKind::Endnote,
            &endnotes_part,
            archive,
            base_endnote_numbering.start,
        );
        let comments = Notes::load(NoteKind::Comment, &comments_part, archive, 1);
        let mut diagrams = super::DiagramCache::default();
        diagrams.load_rels(archive, rels, DOCX_BASE, &mut notes);
        Self {
            rel_targets: targets(rels),
            base: DOCX_BASE.to_owned(),
            footnotes,
            endnotes,
            comments,
            footnote_numbering: base_footnote_numbering.clone(),
            endnote_numbering: base_endnote_numbering.clone(),
            base_footnote_numbering,
            base_endnote_numbering,
            section_props: Vec::new(),
            section_index: 0,
            run_style: None,
            run_vanish: None,
            run_font: None,
            run_font_explicit: false,
            run_symbol: RunSymbol::Unknown,
            current_para_id: None,
            comment_para_parents,
            section_pending: false,
            styles,
            buffers: Vec::new(),
            paras: Vec::new(),
            tables: Vec::new(),
            cells: Vec::new(),
            fields: Vec::new(),
            comment_ranges: HashSet::new(),
            move_ranges: HashMap::new(),
            charts,
            described: HashSet::new(),
            next_chart: 1,
            run_revised: None,
            headers: PartRefs::default(),
            footers: PartRefs::default(),
            collect_sections: false,
            text_boxes: 0,
            tables_opened: 0,
            tables_empty: 0,
            counting: true,
            collect_addressing: false,
            revisions: Revisions::default(),
            fault: None,
            walk: Ending::default(),
            scopes: Scopes::new(),
            notes,
            vector,
            diagrams,
            anchors: Vec::new(),
            anchor_names: Vec::new(),
            pictures: Vec::new(),
            picture_captures: Vec::new(),
            picture_spans: Vec::new(),
            picture_carriers: Vec::new(),
            kept_definitions: Vec::new(),
            story: mark("word_body").to_owned(),
            story_position: 0,
            named_objects: HashSet::new(),
            content_types: ContentTypes::load(archive),
            last_end: None,
            part_len: 0,
            comment_spans: Vec::new(),
            definition_spans: Vec::new(),
            container_stack: Vec::new(),
            element_stack: Vec::new(),
            collect_all_comments: false,
            collect_alternate: false,
            alternate_excluded: Vec::new(),
            alternate_discarded: Vec::new(),
        }
    }

    fn notes(&self, kind: NoteKind) -> &Notes {
        match kind {
            NoteKind::Footnote => &self.footnotes,
            NoteKind::Endnote => &self.endnotes,
            NoteKind::Comment => &self.comments,
        }
    }

    fn notes_mut(&mut self, kind: NoteKind) -> &mut Notes {
        match kind {
            NoteKind::Footnote => &mut self.footnotes,
            NoteKind::Endnote => &mut self.endnotes,
            NoteKind::Comment => &mut self.comments,
        }
    }

    fn rel(&self, id: &str) -> Option<&str> {
        self.rel_targets.get(id).map(String::as_str)
    }

    fn push_str(&mut self, s: &str) {
        if let Some(sink) = self.buffers.last_mut() {
            sink.text.push_str(s);
        }
    }

    /// End the current line: a newline unless the sink is empty or already ends with one.
    fn end_line(&mut self) {
        if let Some(sink) = self.buffers.last_mut()
            && !sink.text.is_empty()
            && !sink.text.ends_with('\n')
        {
            sink.text.push('\n');
        }
    }

    /// Append a nested rendered block on a line of its own, carrying the parts it delivered into the
    /// enclosing sink.
    fn block(&mut self, text: &str, described: Vec<String>) {
        self.end_line();
        self.push_str(text);
        self.end_line();
        if let Some(sink) = self.buffers.last_mut() {
            sink.described.extend(described);
        }
    }

    /// Walk a drawing anchor, deduplicating the media parts its references name and recording the
    /// picture it places.
    fn anchor(&mut self, reader: &mut Xml<'_>, level: usize, empty: bool) -> Result<(), Fault> {
        if empty {
            return Ok(());
        }
        self.anchors.push(HashSet::new());
        self.anchor_names.push(None);
        self.picture_captures.push(PictureCapture::default());
        let result = self.flow(reader, level, false);
        self.anchors.pop();
        self.anchor_names.pop();
        if let Some(capture) = self.picture_captures.pop() {
            self.finish_word_picture(capture);
        }
        result
    }

    /// Record the picture a drawing anchor stated, when it names one.
    fn finish_word_picture(&mut self, capture: PictureCapture) {
        if capture.part.is_none() {
            return;
        }
        self.story_position += 1;
        let position = self.story_position;
        let extent = capture.extent.clone();
        if let Some(placement) = capture.placement(
            Place::Story {
                story: self.story.clone(),
                position,
            },
            extent,
        ) {
            self.pictures.push(placement);
        }
    }

    /// Finish the current capture and open another, so one anchor can hold several pictures.
    fn reset_word_picture(&mut self) {
        if self
            .picture_captures
            .last()
            .is_some_and(|capture| capture.part.is_some())
        {
            let previous = self.picture_captures.pop().unwrap_or_default();
            self.finish_word_picture(previous);
            self.picture_captures.push(PictureCapture::default());
        }
    }

    /// Read one picture-related element of a drawing anchor.
    fn capture_picture(&mut self, elem: &Elem) {
        if matches!(
            (elem.namespace, elem.name.as_str()),
            (Some("a"), "blip") | (Some("v"), "imagedata" | "shape")
        ) {
            self.reset_word_picture();
        }
        let part = match (elem.namespace, elem.name.as_str()) {
            (Some("a"), "blip") => elem
                .attr("r:embed")
                .and_then(|id| self.rel(id))
                .map(|target| resolve_part(&self.base, target)),
            (Some("v"), "imagedata") => elem
                .attr("r:id")
                .or_else(|| elem.attr("o:relid"))
                .and_then(|id| self.rel(id))
                .map(|target| resolve_part(&self.base, target)),
            _ => None,
        };
        let is_picture = matches!(
            (elem.namespace, elem.name.as_str()),
            (Some("a"), "blip") | (Some("v"), "imagedata")
        );
        if is_picture && self.picture_captures.last().is_some() {
            self.record_picture_span(elem, part.clone());
        }
        let crop = match (elem.namespace, elem.name.as_str()) {
            (Some("a"), "srcRect") => Some(pictures::crop_from_src_rect(
                elem.attr("l"),
                elem.attr("t"),
                elem.attr("r"),
                elem.attr("b"),
            )),
            (Some("v"), "imagedata") => Some(pictures::crop_from_vml(
                elem.attr("cropleft"),
                elem.attr("croptop"),
                elem.attr("cropright"),
                elem.attr("cropbottom"),
            )),
            _ => None,
        };
        let transform = match (elem.namespace, elem.name.as_str()) {
            (Some("a"), "xfrm") => Some((
                pictures::rotation_from_attr(elem.attr("rot")),
                pictures::flip_from_attr(elem.attr("flipH")),
                pictures::flip_from_attr(elem.attr("flipV")),
            )),
            (Some("v"), "shape") => elem.attr("style").and_then(vml_transform),
            _ => None,
        };
        let extent = match (elem.namespace, elem.name.as_str()) {
            (Some("wp"), "extent") | (Some("a"), "ext") => {
                pictures::extent_points(elem.attr("cx"), elem.attr("cy"))
            }
            (Some("v"), "shape") => elem.attr("style").and_then(crate::support::vml_extent),
            _ => None,
        };
        let Some(capture) = self.picture_captures.last_mut() else {
            return;
        };
        if let Some(part) = part {
            capture.part = Some(part);
        }
        if let Some(crop) = crop {
            capture.crop = crop;
        }
        if let Some((rotation_deg, flip_h, flip_v)) = transform {
            capture.transform.rotation_deg = rotation_deg;
            capture.transform.flip_h = flip_h;
            capture.transform.flip_v = flip_v;
        }
        if let Some(points) = extent {
            capture.extent.points = Some(points);
        }
    }

    /// Walk an embedded object: its kind is named where it sits, its embedded part is marked as
    /// named, and its preview picture is delivered as an ordinary picture without its text entering
    /// the document.
    fn object(
        &mut self,
        reader: &mut Xml<'_>,
        _level: usize,
        empty: bool,
        elem: &Elem,
    ) -> Result<(), Fault> {
        let mut attrs = OleAttrs::default();
        read_ole_attrs(elem, &mut attrs);
        if empty {
            self.name_word_object(&attrs);
            return Ok(());
        }
        let counting = self.counting;
        self.counting = false;
        self.picture_captures.push(PictureCapture::default());
        let mut buffer = Vec::new();
        let mut nested = 0_usize;
        let mut inners: Vec<Option<usize>> = Vec::new();
        let mut fault = None;
        loop {
            match event(reader, &mut buffer, &mut self.scopes, &mut self.walk) {
                Ev::Start(elem) => {
                    if object_picture_container(&elem) {
                        self.reset_word_picture();
                    }
                    inners.push(self.begin_picture_inner_element(&elem));
                    read_ole_attrs(&elem, &mut attrs);
                    self.capture_picture(&elem);
                    nested += 1;
                }
                Ev::Empty(elem) => {
                    if object_picture_container(&elem) {
                        self.reset_word_picture();
                    }
                    read_ole_attrs(&elem, &mut attrs);
                    self.capture_picture(&elem);
                }
                Ev::End { start, end } => {
                    if nested == 0 {
                        self.last_end = Some((start, end));
                        break;
                    }
                    nested -= 1;
                    if let Some(Some(inner_start)) = inners.pop() {
                        self.finish_picture_inner(inner_start, Some(end));
                    }
                }
                Ev::Eof => break,
                Ev::Fault(reason) => {
                    fault = Some(reason);
                    break;
                }
                Ev::Text(_) | Ev::Skip => {}
            }
            buffer.clear();
        }
        self.counting = counting;
        let capture = self.picture_captures.pop().unwrap_or_default();
        if let Some(reason) = fault {
            return Err(self.faulted(reason));
        }
        self.name_word_object(&attrs);
        if capture.part.is_some() {
            self.finish_word_picture(capture);
        }
        Ok(())
    }

    /// Name one embedded object where it sits and mark its embedded part as named.
    fn name_word_object(&mut self, attrs: &OleAttrs) {
        self.push_object_line(attrs, false);
    }

    /// The part one relationship id names in the part being walked.
    fn object_part(&self, rel_id: Option<&str>) -> Option<String> {
        rel_id
            .and_then(|id| self.rel(id))
            .map(|target| resolve_part(&self.base, target))
    }

    /// Print one embedded object's line where it sits and mark its part as named.
    fn push_object_line(&mut self, attrs: &OleAttrs, fragment: bool) {
        let part = self.object_part(attrs.rel_id.as_deref());
        let line = named_object_line(
            attrs,
            fragment,
            part.as_deref(),
            &self.content_types,
            &mut self.named_objects,
            None,
        );
        self.block(&line, Vec::new());
    }

    /// Name an ActiveX control where it sits.
    fn control_object(
        &mut self,
        reader: &mut Xml<'_>,
        level: usize,
        empty: bool,
        elem: &Elem,
    ) -> Result<(), Fault> {
        let attrs = OleAttrs {
            prog_id: None,
            control: true,
            rel_id: elem.attr("r:id").map(str::to_owned),
        };
        self.push_object_line(&attrs, false);
        self.ignored(reader, level, empty)
    }

    /// Name a document fragment included by reference where it sits.
    fn fragment_object(
        &mut self,
        reader: &mut Xml<'_>,
        level: usize,
        empty: bool,
        elem: &Elem,
    ) -> Result<(), Fault> {
        let attrs = OleAttrs {
            rel_id: elem.attr("r:id").map(str::to_owned),
            ..OleAttrs::default()
        };
        self.push_object_line(&attrs, true);
        self.ignored(reader, level, empty)
    }

    /// Print the text a vector drawing reference carries where the drawing sits.
    fn vector_reference(&mut self, elem: &Elem) {
        if self.anchors.is_empty() {
            return;
        }
        let Some(part) = elem
            .attr("r:embed")
            .or_else(|| elem.attr("r:id"))
            .or_else(|| elem.attr("o:relid"))
            .and_then(|id| self.rel(id))
            .map(|target| resolve_part(&self.base, target))
        else {
            return;
        };
        if let Some(seen) = self.anchors.last_mut()
            && !seen.insert(part.clone())
        {
            return;
        }
        let mut lines = Vec::new();
        if self.vector.push(&part, &mut self.notes, &mut lines) {
            self.block(&lines.join("\n"), Vec::new());
        }
    }

    /// Print the text a SmartArt diagram's data model carries where the diagram sits.
    fn diagram(&mut self, elem: &Elem) {
        let (part, read) = super::diagram_at(
            elem.attr("r:dm").map(str::to_owned),
            |id| self.rel(id).map(|target| resolve_part(&self.base, target)),
            &self.diagrams,
        );
        let described = super::diagram_described_part(part.as_deref(), &read)
            .into_iter()
            .collect();
        let text = super::diagram_section_lines(&read).join("\n");
        self.block(&text, described);
    }

    /// Append run text. Text between a field's `begin` and its `separate` is that field's
    /// instruction, which the marker reports instead; the field holds it until it closes, so
    /// a field that never closes cannot swallow the rest of the flow.
    fn push_text(&mut self, text: &str) {
        if let Some(field) = self.fields.last_mut()
            && field.pending
        {
            field.held.push_str(text);
            return;
        }
        self.push_str(text);
    }

    /// Count one element as a tracked change, unless the walk is a duplicate copy; answers the
    /// address-log index when the element was logged.
    fn record(&mut self, elem: &Elem) -> Option<usize> {
        self.revisions
            .record(elem, self.counting, self.collect_addressing)
    }

    fn begin_picture_carrier(&mut self, elem: &Elem, empty: bool, ctx: Ctx) -> Option<usize> {
        if ctx != Ctx::Flow || empty || !is_picture_carrier(elem) {
            return None;
        }
        self.picture_carriers.push(OpenPictureCarrier {
            start: elem.start,
            open_end: elem.open_end,
            first_picture: self.picture_spans.len(),
            inners: Vec::new(),
        });
        Some(elem.start)
    }

    fn finish_picture_carrier(&mut self, start: usize) {
        let Some(frame) = self.picture_carriers.pop() else {
            return;
        };
        if frame.start != start {
            return;
        }
        let end = self.last_end.map_or(frame.open_end, |(_, end)| end);
        let first = frame.first_picture.min(self.picture_spans.len());
        for span in &mut self.picture_spans[first..] {
            if span.carrier.0 == start {
                span.carrier = (start, end);
            }
        }
    }

    fn begin_picture_inner(&mut self, elem: &Elem, empty: bool, ctx: Ctx) -> Option<usize> {
        if ctx != Ctx::Flow || empty {
            return None;
        }
        self.begin_picture_inner_element(elem)
    }

    fn begin_picture_inner_element(&mut self, elem: &Elem) -> Option<usize> {
        if !matches!(elem.name.as_str(), "pic" | "shape") {
            return None;
        }
        let carrier = self.picture_carriers.last_mut()?;
        let start = elem.start;
        carrier.inners.push(OpenPictureInner {
            start,
            first_picture: self.picture_spans.len(),
        });
        Some(start)
    }

    fn finish_picture_inner(&mut self, start: usize, end: Option<usize>) {
        let Some(carrier) = self.picture_carriers.last_mut() else {
            return;
        };
        let Some(inner) = carrier.inners.pop() else {
            return;
        };
        if inner.start != start {
            return;
        }
        let Some(end) = end else {
            return;
        };
        let carrier_start = carrier.start;
        let first = inner.first_picture.min(self.picture_spans.len());
        for span in &mut self.picture_spans[first..] {
            if span.carrier.0 == carrier_start && span.inner_start == Some(start) {
                span.inner = Some((start, end));
                span.own = (start, end);
                span.inner_start = None;
            }
        }
    }

    fn record_picture_span(&mut self, elem: &Elem, part: Option<String>) {
        let Some(carrier) = self.picture_carriers.last() else {
            return;
        };
        let inner_start = carrier.inners.last().map(|inner| inner.start);
        self.picture_spans.push(PictureSpan {
            carrier: (carrier.start, carrier.open_end),
            inner: None,
            own: (elem.start, elem.open_end),
            part,
            inner_start,
        });
    }

    /// Walk the body part, whose own content is the answer. The body's relationships are the
    /// package's, set when the walker was built.
    fn body(&mut self, xml: &[u8]) -> Option<String> {
        self.section_props = section_note_props(xml);
        self.section_index = 0;
        mark("word_body").clone_into(&mut self.story);
        self.story_position = 0;
        self.apply_section_numbering();
        let footnote = self.footnote_numbering.clone();
        self.footnotes.reset(&footnote);
        let endnote = self.endnote_numbering.clone();
        self.endnotes.reset(&endnote);
        let sink = self.read_part(xml, true).ok()?;
        self.finish_walk(DOCX_BODY_PART, true);
        self.described.extend(sink.described);
        Some(sink.text)
    }

    /// The fault the part's reader found, when it stopped on one.
    fn fault(&self) -> Option<&str> {
        self.fault.as_deref()
    }

    /// Reset the walker for another addressing walk, keeping the parts it loaded once.
    fn reset_walk(&mut self, body_rels: &HashMap<String, String>) {
        self.rel_targets.clone_from(body_rels);
        DOCX_BASE.clone_into(&mut self.base);
        self.footnotes
            .reset_walk(self.base_footnote_numbering.start);
        self.endnotes.reset_walk(self.base_endnote_numbering.start);
        self.comments.reset_walk(1);
        self.section_props.clear();
        self.section_index = 0;
        self.footnote_numbering = self.base_footnote_numbering.clone();
        self.endnote_numbering = self.base_endnote_numbering.clone();
        self.run_style = None;
        self.run_vanish = None;
        self.run_font = None;
        self.run_font_explicit = false;
        self.run_symbol = RunSymbol::Unknown;
        self.current_para_id = None;
        self.section_pending = false;
        self.buffers.clear();
        self.paras.clear();
        self.tables.clear();
        self.cells.clear();
        self.fields.clear();
        self.comment_ranges.clear();
        self.move_ranges.clear();
        self.described.clear();
        self.next_chart = 1;
        self.run_revised = None;
        self.headers = PartRefs::default();
        self.footers = PartRefs::default();
        self.collect_sections = false;
        self.text_boxes = 0;
        self.tables_opened = 0;
        self.tables_empty = 0;
        self.counting = true;
        self.collect_addressing = true;
        self.revisions = Revisions::default();
        self.fault = None;
        self.walk = Ending::default();
        self.scopes = Scopes::new();
        self.notes.clear();
        self.anchors.clear();
        self.pictures.clear();
        self.picture_captures.clear();
        self.picture_spans.clear();
        self.picture_carriers.clear();
        self.kept_definitions.clear();
        mark("word_body").clone_into(&mut self.story);
        self.story_position = 0;
        self.named_objects.clear();
        self.last_end = None;
        self.part_len = 0;
        self.comment_spans.clear();
        self.definition_spans.clear();
        self.container_stack.clear();
        self.element_stack.clear();
        self.collect_all_comments = false;
        self.alternate_excluded.clear();
        self.alternate_discarded.clear();
    }

    /// The notes the walk raised about parts it could not read.
    fn part_notes(&self) -> &[String] {
        &self.notes
    }

    /// Record the fault the part's reader found and answer the walker's one fault.
    fn faulted(&mut self, reason: String) -> Fault {
        self.fault = Some(reason);
        Fault
    }
    /// Consume the children of the element just opened without descending into them, so the scopes
    /// stay balanced: the part is read down to the depth bound, and what stands below it is named by
    /// [`Self::note_depth`] rather than walked.
    fn skip_children(&mut self, reader: &mut Xml<'_>) -> Result<(), Fault> {
        let mut buffer = Vec::new();
        let mut depth = 0usize;
        loop {
            match event(reader, &mut buffer, &mut self.scopes, &mut self.walk) {
                Ev::Start(_) => depth += 1,
                Ev::End { .. } if depth == 0 => return Ok(()),
                Ev::End { .. } => depth -= 1,
                Ev::Eof => return Ok(()),
                Ev::Fault(reason) => return Err(self.faulted(reason)),
                Ev::Empty(_) | Ev::Text(_) | Ev::Skip => {}
            }
            buffer.clear();
        }
    }
    /// Note the part as one nested past the bound, when the walk just ended read it down to it.
    fn note_depth(&mut self, part: &str) {
        crate::support::note_depth(&mut self.notes, &self.scopes, part);
    }

    /// Name what the walk of `part` lost at its end.
    fn note_ending(&mut self, part: &str) {
        self.walk.report(&mut self.notes, part);
    }

    /// Finish a part walk: note its depth and ending on success, or the fault it stopped on.
    fn finish_walk(&mut self, part: &str, ok: bool) {
        if ok {
            self.note_depth(part);
            self.note_ending(part);
        } else if let Some(reason) = self.fault.as_deref() {
            self.notes.push(part_malformed_note(part, reason));
        }
    }

    /// Enter the story part `part`: its directory and relationship lookup are set together,
    /// so a reference in it resolves the way that part's own relationships spell it.
    fn enter_story_part<A: PartSource>(&mut self, archive: &mut A, part: &str) {
        // The part names its own notes, comments and charts nowhere else: a list that cannot be read
        // is named rather than left to the conventional names.
        let rels = relationships_noted(archive, &rels_part_for(part), &mut self.notes).or_default();
        let base = part_directory(part);
        self.diagrams
            .load_rels(archive, &rels, base, &mut self.notes);
        base.clone_into(&mut self.base);
        self.rel_targets = targets(&rels);
    }

    fn read_part(&mut self, xml: &[u8], collect_sections: bool) -> Result<Sink, Fault> {
        self.reset_part();
        self.part_len = xml.len();
        self.collect_sections = collect_sections;
        let mut reader = Reader::from_reader(xml);
        // The part's own top level is a block like any other: a field it left open is
        // reported at its end.
        let result = self.render_block(&mut reader, 0);
        self.collect_sections = false;
        match result {
            Ok(mut sink) => {
                self.close_dangling_move_ranges(&mut sink);
                Ok(sink)
            }
            Err(fault) => Err(fault),
        }
    }

    /// Read one header or footer story part from `xml` with the reading's own rule for whether a
    /// story part shows: rendered text or a picture.
    fn read_story_part(&mut self, xml: &[u8], header: bool) -> StoryRead {
        if header {
            mark("word_header")
        } else {
            mark("word_footer")
        }
        .clone_into(&mut self.story);
        self.story_position = 0;
        let picture_start = self.pictures.len();
        let rendered = self.read_part(xml, false);
        let has_text = rendered
            .as_ref()
            .is_ok_and(|sink| !sink.text.trim().is_empty());
        let shown = has_text || self.pictures.len() > picture_start;
        StoryRead {
            rendered,
            picture_start,
            has_text,
            shown,
        }
    }

    /// Drop what the part read left open: its tables, paragraph marks, fields and comment
    /// ranges belong to that part's rendering.
    fn reset_part(&mut self) {
        self.paras.clear();
        self.tables.clear();
        self.cells.clear();
        self.fields.clear();
        self.comment_ranges.clear();
        self.move_ranges.clear();
        self.definition_spans.clear();
        self.picture_spans.clear();
        self.picture_carriers.clear();
        self.kept_definitions.clear();
        self.container_stack.clear();
        self.element_stack.clear();
        self.last_end = None;
        self.revisions.reset_moves();
        self.text_boxes = 0;
        self.anchors.clear();
        self.scopes = Scopes::new();
        self.fault = None;
        self.walk = Ending::default();
    }

    /// Read a container's children until the element's matching `End`.
    fn content(&mut self, reader: &mut Xml<'_>, level: usize, ctx: Ctx) -> Result<(), Fault> {
        // Past the bound the content below is left out and the part is named for it: descending
        // would grow the walk's own stack by one frame per element the document states.
        if level >= max_element_depth() {
            return self.skip_children(reader);
        }
        let mut buffer = Vec::new();
        loop {
            match event(reader, &mut buffer, &mut self.scopes, &mut self.walk) {
                Ev::Start(elem) => {
                    self.record(&elem);
                    self.element(reader, level + 1, ctx, &elem, false)?;
                }
                Ev::Empty(elem) => {
                    let _ = self.record(&elem);
                    self.element(reader, level + 1, ctx, &elem, true)?;
                }
                Ev::End { start, end } => {
                    self.last_end = Some((start, end));
                    return Ok(());
                }
                Ev::Eof => return Ok(()),
                Ev::Fault(reason) => return Err(self.faulted(reason)),
                // Character data belongs to `w:t`/`w:delText`/`w:instrText` alone.
                Ev::Text(_) | Ev::Skip => {}
            }
            buffer.clear();
        }
    }

    fn element(
        &mut self,
        reader: &mut Xml<'_>,
        level: usize,
        ctx: Ctx,
        elem: &Elem,
        empty: bool,
    ) -> Result<(), Fault> {
        let xml_parent = self.element_stack.last().copied();
        let container = self.begin_container(elem, empty, xml_parent);
        let address = self
            .revisions
            .addresses
            .len()
            .checked_sub(1)
            .filter(|&index| self.revisions.addresses[index].start == elem.start);
        self.last_end = None;
        if !empty {
            self.element_stack.push(elem.start);
        }
        let carrier = self.begin_picture_carrier(elem, empty, ctx);
        let inner = self.begin_picture_inner(elem, empty, ctx);
        let result = self.element_inner(reader, level, ctx, elem, empty);
        if let Some(start) = inner {
            self.finish_picture_inner(start, self.last_end.map(|(_, end)| end));
        }
        if let Some(start) = carrier {
            self.finish_picture_carrier(start);
        }
        if !empty {
            self.element_stack.pop();
        }
        if let Some(index) = container {
            self.finish_container(index, elem, empty);
        }
        if let Some(index) = address {
            self.finish_revision_address(index, elem, empty);
        }
        result
    }

    fn begin_container(
        &mut self,
        elem: &Elem,
        empty: bool,
        xml_parent: Option<usize>,
    ) -> Option<usize> {
        if !self.collect_addressing || !self.counting || !elem.in_namespace("w") {
            return None;
        }
        let kind = ContainerKind::of(&elem.name)?;
        let index = self.revisions.containers.len();
        let parent = self.container_stack.last().copied();
        self.revisions.containers.push(ContainerAddress {
            kind,
            start: elem.start,
            open_end: elem.open_end,
            end: elem.open_end,
            close_at: None,
            self_closing: empty,
            parent,
            xml_parent,
        });
        self.container_stack.push(index);
        Some(index)
    }

    fn finish_container(&mut self, index: usize, elem: &Elem, empty: bool) {
        if self.container_stack.last() == Some(&index) {
            self.container_stack.pop();
        }
        let Some(container) = self.revisions.containers.get_mut(index) else {
            return;
        };
        if empty {
            return;
        }
        if let Some((close_start, end)) = self.last_end {
            container.close_at = Some(close_start);
            container.end = end;
        } else {
            container.end = elem.open_end;
        }
    }

    fn finish_revision_address(&mut self, index: usize, elem: &Elem, empty: bool) {
        if !self.collect_addressing {
            return;
        }
        let Some(address) = self.revisions.addresses.get_mut(index) else {
            return;
        };
        address.open_end = elem.open_end;
        if empty {
            address.end = elem.open_end;
            address.close_at = None;
            address.self_closing = true;
        } else if let Some((close_start, end)) = self.last_end {
            address.end = end;
            address.close_at = Some(close_start);
            address.self_closing = false;
        } else {
            address.end = elem.open_end;
        }
    }

    fn element_inner(
        &mut self,
        reader: &mut Xml<'_>,
        level: usize,
        ctx: Ctx,
        elem: &Elem,
        empty: bool,
    ) -> Result<(), Fault> {
        // A property change is a formatting revision, and most also raise the marker of the
        // thing whose formatting changed. A foreign element is neither, whatever it is called.
        if elem.in_namespace("w") && is_property_change(&elem.name) {
            self.change_marker(ctx, &elem.name);
            return self.ignored(reader, level, empty);
        }
        if ctx == Ctx::RunProps && elem.in_namespace("w") {
            match elem.name.as_str() {
                "vanish" => {
                    self.run_vanish = Some(on_stated(elem));
                    return self.ignored(reader, level, empty);
                }
                "rStyle" => {
                    self.run_style = elem
                        .attr("w:val")
                        .map(str::trim)
                        .filter(|style| !style.is_empty())
                        .map(str::to_owned);
                    self.run_symbol = RunSymbol::Unknown;
                    return self.ignored(reader, level, empty);
                }
                "rFonts" => {
                    if let Some(statement) =
                        crate::symbols::rfonts_statement(|name| elem.attr(name))
                    {
                        self.run_font = match statement {
                            crate::symbols::FaceStatement::Symbol(face) => Some(face),
                            crate::symbols::FaceStatement::Ordinary => None,
                        };
                        self.run_font_explicit = true;
                        self.run_symbol = RunSymbol::Unknown;
                    }
                    return self.ignored(reader, level, empty);
                }
                _ => {}
            }
        }
        match ctx {
            Ctx::TableProps => self.table_props(reader, level, elem, empty),
            Ctx::Ignored | Ctx::RunProps => self.ignored(reader, level, empty),
            Ctx::Flow => self.body_element(reader, level, elem, empty),
            Ctx::ParagraphProps => self.paragraph_props(reader, level, elem, empty),
            Ctx::MarkProps => self.mark_props(reader, level, elem, empty),
            Ctx::RowProps => self.row_props(reader, level, elem, empty),
            Ctx::CellProps => self.cell_props(reader, level, elem, empty),
            Ctx::SectionProps => self.section_props(reader, level, elem, empty),
        }
    }

    fn ignored(&mut self, reader: &mut Xml<'_>, level: usize, empty: bool) -> Result<(), Fault> {
        if empty {
            Ok(())
        } else {
            self.content(reader, level + 1, Ctx::Ignored)
        }
    }

    /// Consume content the walk does not render — the duplicate half of a text box, or a construct
    /// read only to be dropped.
    fn discarded(&mut self, reader: &mut Xml<'_>, level: usize, empty: bool) -> Result<(), Fault> {
        let counting = self.counting;
        self.counting = false;
        let result = self.ignored(reader, level, empty);
        self.counting = counting;
        result
    }

    fn flow(&mut self, reader: &mut Xml<'_>, level: usize, empty: bool) -> Result<(), Fault> {
        if empty {
            Ok(())
        } else {
            self.content(reader, level + 1, Ctx::Flow)
        }
    }

    /// One `w:p`: its content, the heading at the start of the paragraph's own line, then its
    /// paragraph-mark markers and the line end. An empty element is already over — reading a
    /// matching `End` would take the enclosing element's.
    fn paragraph(&mut self, reader: &mut Xml<'_>, level: usize, empty: bool) -> Result<(), Fault> {
        if empty {
            self.end_line();
            return Ok(());
        }
        let start = self.buffers.last().map_or(0, |sink| sink.text.len());
        self.paras.push(Para::default());
        let result = self.content(reader, level + 1, Ctx::Flow);
        let para = self.paras.pop().unwrap_or_default();
        // The mark opens the first line the paragraph really printed — the line a block it
        // holds opens, or the text after a leading break — and a heading that printed only
        // whitespace gets none.
        if let Some(heading) = self.heading_level(&para)
            && let Some(sink) = self.buffers.last_mut().map(|sink| &mut sink.text)
            && let Some(at) = sink[start..]
                .find(|character: char| !character.is_whitespace())
                .map(|offset| start + offset)
        {
            sink.insert_str(at, &note("docx_heading", &[("n", &heading.to_string())]));
        }
        for mark in para.marks {
            self.push_str(&mark);
        }
        self.end_line();
        if self.section_pending {
            self.advance_section();
        }
        result
    }

    /// One `w:r`: its content, wrapped in the hidden mark when its properties state it hidden.
    fn run(&mut self, reader: &mut Xml<'_>, level: usize, empty: bool) -> Result<(), Fault> {
        if empty {
            return Ok(());
        }
        let start = self.buffers.last().map_or(0, |sink| sink.text.len());
        let continues = self
            .buffers
            .last()
            .is_some_and(|sink| sink.hidden_close == Some(start));
        // A run nested inside this one — a text box's own runs — must not clear this run's state.
        let outer = (
            self.run_style.take(),
            self.run_vanish.take(),
            self.run_font.take(),
            self.run_font_explicit,
            std::mem::take(&mut self.run_symbol),
        );
        self.run_font_explicit = false;
        let result = self.content(reader, level + 1, Ctx::Flow);
        if self.run_is_hidden()
            && let Some(sink) = self.buffers.last_mut()
            && sink.text.len() > start
        {
            let open = mark("docx_hidden_open");
            let close = mark("docx_hidden_close");
            if continues {
                // An adjacent hidden run continues the region: the previous close mark ends where
                // this run begins, so the two share one pair.
                let cut = start - close.len();
                sink.text.replace_range(cut..start, "");
                sink.text.push_str(close);
            } else {
                sink.text.insert_str(start, open);
                sink.text.push_str(close);
            }
            sink.hidden_close = Some(sink.text.len());
        }
        self.run_style = outer.0;
        self.run_vanish = outer.1;
        self.run_font = outer.2;
        self.run_font_explicit = outer.3;
        self.run_symbol = outer.4;
        result
    }

    /// Whether the run being read is hidden: its own `w:vanish` wins outright; otherwise the
    /// character, paragraph and table style levels combine by the format's toggle rule, with the
    /// document default standing where no level states one.
    fn run_is_hidden(&self) -> bool {
        if let Some(vanish) = self.run_vanish {
            return vanish;
        }
        let para_style = self.paras.last().and_then(|para| para.style.as_deref());
        let table = self.tables.last();
        let table_style = table.and_then(|table| table.style.as_deref());
        let cell = table
            .filter(|table| table.shape.is_some())
            .and_then(|table| self.table_cell_context(table));
        self.styles
            .vanish(self.run_style.as_deref(), para_style, table_style, cell)
    }

    /// The cell place in `table` whose conditional style regions a run in it resolves against.
    fn table_cell_context(&self, table: &Table) -> Option<TableCellContext> {
        let shape = table.shape.as_ref()?;
        let cell = self.cells.last()?;
        let row = table.rows.len();
        let col = cell.column.saturating_sub(1);
        let (origin_row, row_span) = shape.merges.get(&(row, col)).copied().unwrap_or((row, 1));
        let (base_row_band, base_col_band) = self.styles.table_bands(table.style.as_deref());
        Some(TableCellContext {
            row: origin_row,
            row_span,
            col,
            col_span: cell.span.max(1),
            rows: shape.rows.max(table.rows.len().saturating_add(1)),
            columns: shape.columns.max(table.columns).max(table.grid).max(1),
            look: table.look,
            row_band: table.row_band.or(base_row_band).unwrap_or(1).max(1),
            col_band: table.col_band.or(base_col_band).unwrap_or(1).max(1),
        })
    }

    /// The heading level `para` states: its own `w:outlineLvl` — where the schema's body-text
    /// value suppresses the style entirely — or else the level its style chain names.
    fn heading_level(&self, para: &Para) -> Option<usize> {
        match para.outline {
            Some(outline) => outline_heading(outline),
            None => self.styles.level(para.style.as_deref()),
        }
    }

    /// The legacy symbol face the run being read draws in: its own `w:rFonts` when that states a
    /// face, else the run's character style chain, its paragraph style chain, its table style and the
    /// document default.
    fn run_symbol_face(&mut self) -> Option<CachedSymbol> {
        if let RunSymbol::Known(face) = &self.run_symbol {
            return face.clone();
        }
        let computed = if self.run_font_explicit {
            self.run_font.clone()
        } else {
            let para_style = self.paras.last().and_then(|para| para.style.as_deref());
            let table = self.tables.last();
            let table_style = table.and_then(|table| table.style.as_deref());
            let cell = table
                .filter(|table| table.shape.is_some())
                .and_then(|table| self.table_cell_context(table));
            self.styles
                .symbol_face(self.run_style.as_deref(), para_style, table_style, cell)
        };
        let resolved = computed.map(|face| CachedSymbol {
            family: crate::symbols::symbols().family(&face),
            face,
        });
        self.run_symbol = RunSymbol::Known(resolved.clone());
        resolved
    }

    /// Append run text, mapping the slot codes of a legacy symbol face the run draws in.
    fn push_run_text(&mut self, text: &str) {
        if let Some(symbol) = self.run_symbol_face() {
            let table = crate::symbols::symbols();
            self.push_text(&table.reading_run_in(&symbol.face, symbol.family, text));
        } else {
            self.push_text(text);
        }
    }

    /// The character data of a `w:t`/`w:delText`; a `w:t` inside `w:del` is deleted text.
    fn run_text(&mut self, reader: &mut Xml<'_>, level: usize) -> Result<(), Fault> {
        let mut buffer = Vec::new();
        loop {
            match event(reader, &mut buffer, &mut self.scopes, &mut self.walk) {
                Ev::Text(text) => self.push_run_text(&text),
                Ev::Start(elem) => {
                    self.record(&elem);
                    self.element(reader, level, Ctx::Ignored, &elem, false)?;
                }
                Ev::Empty(elem) => {
                    let _ = self.record(&elem);
                    self.element(reader, level, Ctx::Ignored, &elem, true)?;
                }
                Ev::End { start, end } => {
                    self.last_end = Some((start, end));
                    return Ok(());
                }
                Ev::Eof => return Ok(()),
                Ev::Fault(reason) => return Err(self.faulted(reason)),
                Ev::Skip => {}
            }
            buffer.clear();
        }
    }

    /// Read one equation subtree and print what it says: an inline `m:oMath` where it stands, and a
    /// display `m:oMathPara` on a line of its own. An equation whose own text was cut at the
    /// character bound prints the mark that says so.
    fn equation(&mut self, reader: &mut Xml<'_>, elem: &Elem, empty: bool) -> Result<(), Fault> {
        // The walker keeps only local names, so the tree states no prefix: what the reading prints
        // does not depend on the one the part spells an element with.
        let start = crate::math::Element::with(
            String::new(),
            elem.name.clone(),
            elem.attrs
                .iter()
                .map(|(name, value)| (name.clone(), value.clone()))
                .collect(),
        );
        let engine = &crate::vocabulary::vocabulary().engine;
        let parsed = if empty {
            crate::math::Parsed::whole(start)
        } else {
            let parsed = crate::math::read(
                reader,
                start,
                engine.math_depth_max,
                engine.math_elements_max,
            );
            // The equation's own reader consumed its subtree, the closing tag included, so the
            // scope frame the walk opened for the equation closes before the next event.
            self.scopes.consumed();
            let parsed = parsed.ok_or(Fault)?;
            // The equation's reader walks its bytes itself, so a hole it went on past is the part's
            // own loss: it is named with the part, as every other hole the walk meets is.
            self.walk.lost_chunk |= parsed.lost_chunk;
            parsed
        };
        let printed = crate::math::printed(
            &parsed.element,
            parsed.cut,
            engine.math_chars_max,
            self.tail(),
        );
        let display = printed.display;
        for line in printed.lines {
            if display {
                self.block(&line, Vec::new());
            } else {
                self.push_text(&line);
            }
        }
        Ok(())
    }

    /// The text the paragraph being read holds so far, which decides whether an equation's mark needs
    /// a space before it.
    fn tail(&self) -> &str {
        match self.fields.last() {
            Some(field) if field.pending => &field.held,
            _ => self.buffers.last().map_or("", |sink| sink.text.as_str()),
        }
    }

    #[expect(
        clippy::too_many_lines,
        reason = "one dispatch over body elements and the containers that hold them"
    )]
    fn body_element(
        &mut self,
        reader: &mut Xml<'_>,
        level: usize,
        elem: &Elem,
        empty: bool,
    ) -> Result<(), Fault> {
        // A name is read only in the namespace this walk reads it in: WordprocessingML, a chart
        // reference (`c:chart`, `cx:chart`) and math. A known name in another namespace (`a:p`,
        // `a:t`, `a:tbl`) is a plain container, exactly as the page view reads it, so the reading
        // and the page never disagree about a name. A foreign container's children are still
        // walked, so a real `w:t` inside it reads.
        match (elem.namespace, elem.name.as_str()) {
            (Some("w"), "p") => {
                if let Some(id) = elem.attr("w14:paraId") {
                    self.current_para_id = Some(id.to_owned());
                }
                self.paragraph(reader, level, empty)
            }
            (Some("w"), "r") => self.run(reader, level, empty),
            (Some("w"), "t" | "delText") => {
                if empty {
                    Ok(())
                } else {
                    self.run_text(reader, level)
                }
            }
            (Some("w"), "tab" | "br" | "cr" | "noBreakHyphen" | "softHyphen" | "sym") => {
                if elem.name == "br" && elem.attr("w:type").map(str::trim) == Some("page") {
                    self.restart_notes_at_page();
                }
                self.leaf_text(elem);
                self.ignored(reader, level, empty)
            }
            (Some("w"), "lastRenderedPageBreak") => {
                self.restart_notes_at_page();
                self.ignored(reader, level, empty)
            }
            (Some("w"), "tbl") => self.table(reader, level, empty),
            (Some("w"), "tr") if !self.tables.is_empty() => self.row(reader, level, empty),
            (Some("w"), "tc") if !self.tables.is_empty() => self.cell(reader, level, empty),
            (Some("w"), "pPr") => self.props(reader, level, Ctx::ParagraphProps, empty),
            (Some("w"), "rPr") => self.run_props(reader, level, empty),
            (Some("w"), "tblPr") => self.props(reader, level, Ctx::TableProps, empty),
            (Some("w"), "tblGrid") => self.table_grid(reader, level, empty),
            // The row's own properties, and the table-property exceptions Word writes beside
            // `w:trPr` rather than inside it: the row reports both.
            (Some("w"), "trPr" | "tblPrEx") => self.props(reader, level, Ctx::RowProps, empty),
            (Some("w"), "tcPr") => self.props(reader, level, Ctx::CellProps, empty),
            (Some("w"), "sectPr") => self.props(reader, level, Ctx::SectionProps, empty),
            (Some("w"), "ins" | "del" | "moveTo" | "moveFrom") => {
                self.revision(reader, level, elem, empty)
            }
            (Some("w"), "moveFromRangeStart" | "moveToRangeStart") => {
                self.open_move_range(elem);
                let result = self.ignored(reader, level, empty);
                if !empty
                    && let Some((_, end)) = self.last_end
                    && let Some(range) = self
                        .move_ranges
                        .values_mut()
                        .find(|range| range.start_span.0 == elem.start)
                {
                    range.start_span = (elem.start, end);
                    range.content_start = end;
                }
                result
            }
            (Some("w"), "moveFromRangeEnd" | "moveToRangeEnd") => {
                self.close_move_range(elem);
                let result = self.ignored(reader, level, empty);
                if !empty
                    && let Some((_, end)) = self.last_end
                    && let Some(address) =
                        self.revisions
                            .move_addresses
                            .iter_mut()
                            .rev()
                            .find(|address| {
                                address
                                    .end_span
                                    .is_some_and(|(start, _)| start == elem.start)
                            })
                {
                    address.end_span = Some((elem.start, end));
                }
                result
            }
            (Some("w"), "footnoteReference") => {
                self.note_reference(elem, NoteKind::Footnote);
                self.ignored(reader, level, empty)
            }
            (Some("w"), "endnoteReference") => {
                self.note_reference(elem, NoteKind::Endnote);
                self.ignored(reader, level, empty)
            }
            (Some("w"), "commentRangeStart" | "commentRangeEnd" | "commentReference") => {
                self.comment_marker(elem);
                self.ignored(reader, level, empty)
            }
            (Some("w"), "fldSimple") => self.simple_field(reader, level, elem, empty),
            (Some("w"), "fldChar") => {
                self.field_char(elem);
                self.ignored(reader, level, empty)
            }
            (Some("w"), "instrText") => self.instr_text(reader, level, empty),
            // `w:delInstrText` is part of a deleted field instruction and `w:numberingChange`
            // names a list change: neither is text, and the `w:sdt` placeholder properties hold
            // no content either.
            (Some("w"), "delInstrText" | "numberingChange" | "sdtPr" | "sdtEndPr") => {
                self.ignored(reader, level, empty)
            }
            (Some("w"), "txbxContent") => self.text_box(reader, level, empty),
            (Some("w"), "hyperlink") => self.hyperlink(reader, level, elem, empty),
            // An equation is read as what it says rather than as its text runs glued together: the
            // subtree is read into the shared equation tree and printed in the linear form
            // `crate::math` states, marked so an agent can tell an equation from prose.
            (Some("m"), "oMath" | "oMathPara") => self.equation(reader, elem, empty),
            (Some("wp"), "docPr") => {
                if let Some(name) = elem
                    .attr("name")
                    .map(|name| unescaped_x_string(name).trim().to_owned())
                    .filter(|name| !name.is_empty())
                    && let Some(slot) = self.anchor_names.last_mut()
                {
                    *slot = Some(crate::support::sentence_value(name));
                }
                self.ignored(reader, level, empty)
            }
            (Some("c" | "cx"), "chart") => {
                self.chart(elem);
                self.ignored(reader, level, empty)
            }
            (Some("w"), "drawing" | "pict") => self.anchor(reader, level, empty),
            (Some("w"), "object") | (Some("o"), "OLEObject") | (Some("p"), "oleObj") => {
                self.object(reader, level, empty, elem)
            }
            (Some("w"), "control") => self.control_object(reader, level, empty, elem),
            (Some("w"), "altChunk") => self.fragment_object(reader, level, empty, elem),
            (Some("wp"), "extent") | (Some("a"), "srcRect" | "ext") => {
                self.capture_picture(elem);
                self.ignored(reader, level, empty)
            }
            (Some("a"), "xfrm") | (Some("v"), "shape") => {
                self.capture_picture(elem);
                self.flow(reader, level, empty)
            }
            (Some("a"), "blip") => {
                self.capture_picture(elem);
                self.vector_reference(elem);
                self.flow(reader, level, empty)
            }
            (Some("asvg"), "svgBlip") => {
                self.vector_reference(elem);
                self.ignored(reader, level, empty)
            }
            (Some("v"), "imagedata") => {
                self.capture_picture(elem);
                self.vector_reference(elem);
                self.ignored(reader, level, empty)
            }

            (Some("dgm"), "relIds") => {
                self.diagram(elem);
                self.ignored(reader, level, empty)
            }
            (Some("mc"), "AlternateContent") => self.alternate_content(reader, level, empty),
            // Everything else is a plain container (`w:document`, `w:body`, `w:r`, `w:smartTag`,
            // `w:sdt`, `w:drawing`, `w:pict`, the bookmarks, …): its children are body content.
            _ => self.flow(reader, level, empty),
        }
    }

    /// The text a leaf run element contributes: `w:softHyphen` is a formatting mark with nothing
    /// readable, a tab is a tab, a line break is a line end, and `w:sym` is a symbol code read
    /// through the legacy symbol table.
    fn leaf_text(&mut self, elem: &Elem) {
        match elem.name.as_str() {
            "tab" => self.push_str("\t"),
            "br" | "cr" => self.end_line(),
            "noBreakHyphen" => self.push_run_text("-"),
            "sym" => {
                let face = elem.attr("w:font").unwrap_or_default().trim();
                let code = crate::symbols::parse_sym_code(elem.attr("w:char"));
                let text = crate::symbols::reading_text(face, code);
                self.push_str(&text);
            }
            _ => {}
        }
    }

    /// `w:hyperlink`: the link's content as flow, with the address it points at shown after the
    /// link's own text. A picture-only link still shows its address — the link is a way to reach
    /// something — and one whose address cannot be established reads as its text alone.
    fn hyperlink(
        &mut self,
        reader: &mut Xml<'_>,
        level: usize,
        elem: &Elem,
        empty: bool,
    ) -> Result<(), Fault> {
        let address = self.link_address(elem);
        let start = self.buffers.last().map_or(0, |sink| sink.text.len());
        let result = self.flow(reader, level, empty);
        if let (Some(address), Some(sink)) =
            (address, self.buffers.last_mut().map(|sink| &mut sink.text))
        {
            // The mark opens the line after the link's content: a space after its text, and a
            // line of its own after a block the link holds. A link the flow printed nothing in
            // front of needs neither.
            let spans_lines = sink.len() > start && sink[start..].contains('\n');
            if !sink.is_empty() && !sink.ends_with('\n') {
                sink.push(if spans_lines { '\n' } else { ' ' });
            }
            let link = crate::vocabulary::vocabulary()
                .marks
                .format("docx_link", &[("address", address.as_str())]);
            let _ = write!(sink, "{link}");
        }
        result
    }

    /// The address a `w:hyperlink` points at: the relationship target as the document spells it —
    /// never resolved against the part's directory, which would mangle an external URL — plus the
    /// anchor Word appends when a link names both. An anchor alone is a link inside the document; a
    /// relationship id the part's own `.rels` does not establish names no address at all, not
    /// `internal` either. The relationships are the walked part's, rebound by
    /// [`Self::enter_story_part`].
    fn link_address(&self, elem: &Elem) -> Option<String> {
        let anchor = elem
            .attr("w:anchor")
            .map(str::trim)
            .filter(|anchor| !anchor.is_empty())
            .map(|anchor| one_line(anchor.to_owned()));
        let Some(id) = elem.attr("r:id") else {
            return anchor.map(|_| "internal".to_owned());
        };
        let target = self.rel(id).map(str::trim)?;
        if target.is_empty() {
            return None;
        }
        let mut address = one_line(target.to_owned());
        if let Some(anchor) = anchor {
            let _ = write!(address, "#{anchor}");
        }
        Some(truncate(&address, max_link_target_chars()))
    }

    /// The chart a `c:chart` reference names, printed where the drawing holding it sits — in the
    /// body, a header or a footer, or a note. The reference resolves through the walked part's
    /// relationships and directory, so a chart any of them shows is described.
    fn chart(&mut self, elem: &Elem) {
        let Some(part) = elem
            .attr("r:id")
            .and_then(|id| self.rel(id))
            .map(|target| resolve_part(&self.base, target))
        else {
            return;
        };
        let name = self.anchor_names.last().and_then(Clone::clone);
        let (lines, described) = chart::lines_from(self.next_chart, &self.charts, &[(part, name)]);
        if !lines.is_empty() {
            self.next_chart += 1;
            self.block(&lines.join("\n"), described);
        }
    }

    fn props(
        &mut self,
        reader: &mut Xml<'_>,
        level: usize,
        ctx: Ctx,
        empty: bool,
    ) -> Result<(), Fault> {
        if empty {
            Ok(())
        } else {
            self.content(reader, level + 1, ctx)
        }
    }

    /// `w:tblPr`: the table style, look and band sizes the table names.
    fn table_props(
        &mut self,
        reader: &mut Xml<'_>,
        level: usize,
        elem: &Elem,
        empty: bool,
    ) -> Result<(), Fault> {
        if elem.in_namespace("w") {
            match elem.name.as_str() {
                "tblStyle" => {
                    if let Some(style) = elem
                        .attr("w:val")
                        .map(str::trim)
                        .filter(|style| !style.is_empty())
                        && let Some(table) = self.tables.last_mut()
                    {
                        table.style = Some(style.to_owned());
                    }
                }
                "tblLook" => {
                    let look =
                        crate::support::TableLook::of(elem.attr("w:val"), |name, default| {
                            elem.attr(name)
                                .map_or(default, crate::support::TableLook::flag_on)
                        });
                    if let Some(table) = self.tables.last_mut() {
                        table.look = look;
                    }
                }
                "tblStyleRowBandSize" => {
                    if let Some(table) = self.tables.last_mut() {
                        table.row_band = band_size(elem);
                    }
                }
                "tblStyleColBandSize" => {
                    if let Some(table) = self.tables.last_mut() {
                        table.col_band = band_size(elem);
                    }
                }
                _ => {}
            }
            if let Some(style) = self.tables.last().and_then(|table| table.style.clone())
                && self
                    .tables
                    .last()
                    .is_some_and(|table| table.shape.is_none())
                && self.styles.table_has_conditional_vanish(Some(&style))
            {
                let shape = table_shape(reader, &self.scopes);
                if let Some(table) = self.tables.last_mut() {
                    table.shape = Some(shape);
                }
            }
        }
        self.ignored(reader, level, empty)
    }

    /// `w:pPr`: the paragraph mark's formatting, the heading the paragraph states, and the
    /// section properties a paragraph can carry.
    fn paragraph_props(
        &mut self,
        reader: &mut Xml<'_>,
        level: usize,
        elem: &Elem,
        empty: bool,
    ) -> Result<(), Fault> {
        if !elem.in_namespace("w") {
            return self.ignored(reader, level, empty);
        }
        match elem.name.as_str() {
            "pStyle" => {
                if let Some(para) = self.paras.last_mut() {
                    para.style = elem
                        .attr("w:val")
                        .map(str::trim)
                        .filter(|style| !style.is_empty())
                        .map(str::to_owned);
                }
            }
            "outlineLvl" => {
                if let Some(para) = self.paras.last_mut() {
                    para.outline = outline_level(elem);
                }
            }
            "pageBreakBefore" => {
                if on_stated(elem) {
                    self.restart_notes_at_page();
                }
            }
            "rPr" => return self.props(reader, level, Ctx::MarkProps, empty),
            "sectPr" if self.text_boxes == 0 => {
                self.section_pending = true;
                return self.props(reader, level, Ctx::SectionProps, empty);
            }
            _ => {}
        }
        self.ignored(reader, level, empty)
    }

    /// `w:pPr/w:rPr`: an insertion or deletion here is the paragraph mark's own, marked at the
    /// paragraph's end.
    fn mark_props(
        &mut self,
        reader: &mut Xml<'_>,
        level: usize,
        elem: &Elem,
        empty: bool,
    ) -> Result<(), Fault> {
        if !elem.in_namespace("w") {
            return self.ignored(reader, level, empty);
        }
        if let Some(id) = self.revisions.last_identity() {
            match elem.name.as_str() {
                "ins" => self.para_mark("docx_para_mark_ins", id),
                "del" => self.para_mark("docx_para_mark_del", id),
                "moveTo" => self.para_mark("docx_para_mark_moved_here", id),
                "moveFrom" => self.para_mark("docx_para_mark_moved_away", id),
                _ => {}
            }
        }
        self.ignored(reader, level, empty)
    }

    /// A run's own `w:rPr`: an `rPrChange` inside it marks the run's formatting just before its
    /// text.
    fn run_props(&mut self, reader: &mut Xml<'_>, level: usize, empty: bool) -> Result<(), Fault> {
        self.run_revised = None;
        let result = self.props(reader, level, Ctx::RunProps, empty);
        if let Some(id) = self.run_revised.take() {
            self.push_str(&note("docx_format_run", &[("n", &id.to_string())]));
        }
        result
    }

    /// `w:trPr`: the row's own revision, and the `w:gridBefore` skipping grid columns.
    fn row_props(
        &mut self,
        reader: &mut Xml<'_>,
        level: usize,
        elem: &Elem,
        empty: bool,
    ) -> Result<(), Fault> {
        if !elem.in_namespace("w") {
            return self.ignored(reader, level, empty);
        }
        match elem.name.as_str() {
            "ins" | "moveTo" => {
                if let Some(id) = self.revisions.last_identity() {
                    self.row_mark(Mark::Inserted(id));
                }
            }
            "del" | "moveFrom" => {
                if let Some(id) = self.revisions.last_identity() {
                    self.row_mark(Mark::Deleted(id));
                }
            }
            "gridBefore" => {
                if let Some(table) = self.tables.last_mut() {
                    table.column = table
                        .column
                        .saturating_add(numeric_attr(elem, max_table_columns()))
                        .min(max_table_columns());
                }
            }
            // Neither schema gives a row's mark properties (`w:rPr` is a child of `w:pPr` alone),
            // so a stray producer's `w:rPr` here is read and dropped whole.
            "rPr" => return self.discarded(reader, level, empty),
            _ => {}
        }
        self.ignored(reader, level, empty)
    }

    fn cell_props(
        &mut self,
        reader: &mut Xml<'_>,
        level: usize,
        elem: &Elem,
        empty: bool,
    ) -> Result<(), Fault> {
        if !elem.in_namespace("w") {
            return self.ignored(reader, level, empty);
        }
        let restart = elem.attr("w:val") == Some("restart");
        match elem.name.as_str() {
            "gridSpan" => {
                if let Some(cell) = self.cells.last_mut() {
                    cell.span = numeric_attr(elem, max_table_columns()).max(1);
                }
            }
            "vMerge" => {
                if let Some(cell) = self.cells.last_mut() {
                    cell.merge = if restart {
                        Merge::Restart
                    } else {
                        Merge::Continue
                    };
                }
            }
            "hMerge" => {
                if let Some(cell) = self.cells.last_mut() {
                    cell.hmerge = if restart {
                        Merge::Restart
                    } else {
                        Merge::Continue
                    };
                }
            }
            "cellIns" => {
                if let Some(id) = self.revisions.last_identity() {
                    self.cell_mark(Mark::Inserted(id));
                }
            }
            "cellDel" => {
                if let Some(id) = self.revisions.last_identity() {
                    self.cell_mark(Mark::Deleted(id));
                }
            }
            "cellMerge" => {
                if let Some(id) = self.revisions.last_identity() {
                    self.cell_mark(Mark::MergeRevised(id));
                }
            }
            _ => {}
        }
        self.ignored(reader, level, empty)
    }

    /// `w:sectPr`: record the header/footer parts it names, and mark a `sectPrChange`. A section
    /// inside a text box is the box's own layout, so it names no parts.
    fn section_props(
        &mut self,
        reader: &mut Xml<'_>,
        level: usize,
        elem: &Elem,
        empty: bool,
    ) -> Result<(), Fault> {
        if !elem.in_namespace("w") {
            return self.ignored(reader, level, empty);
        }
        match elem.name.as_str() {
            "headerReference" => self.reference_part(elem, true),
            "footerReference" => self.reference_part(elem, false),
            _ => {}
        }
        self.ignored(reader, level, empty)
    }

    /// Recompute the effective note numbering from the base settings and the current section's
    /// properties.
    fn apply_section_numbering(&mut self) {
        let props = self
            .section_props
            .get(self.section_index)
            .cloned()
            .unwrap_or_default();
        self.footnote_numbering = self.base_footnote_numbering.clone();
        props.footnote.apply(&mut self.footnote_numbering);
        self.endnote_numbering = self.base_endnote_numbering.clone();
        props.endnote.apply(&mut self.endnote_numbering);
    }

    /// Advance past a paragraph's `w:sectPr` to the next section: recompute its note numbering and
    /// restart the counters there when the section says so. Only the body part has sections.
    fn advance_section(&mut self) {
        self.section_pending = false;
        if !self.collect_sections {
            return;
        }
        self.section_index += 1;
        self.apply_section_numbering();
        if self.footnote_numbering.restart == NoteRestart::EachSect {
            let numbering = self.footnote_numbering.clone();
            self.footnotes.reset(&numbering);
        }
        if self.endnote_numbering.restart == NoteRestart::EachSect {
            let numbering = self.endnote_numbering.clone();
            self.endnotes.reset(&numbering);
        }
        if self
            .section_props
            .get(self.section_index)
            .is_some_and(|props| props.new_page)
        {
            self.restart_notes_at_page();
        }
    }

    /// Best effort page restart: the reading does no pagination, so only a page break the document
    /// records restarts the counters here, and never inside a box the page renderer does not paginate.
    fn restart_notes_at_page(&mut self) {
        if !self.counting
            || !self.collect_sections
            || self.text_boxes > 0
            || !self.tables.is_empty()
        {
            return;
        }
        if self.footnote_numbering.restart == NoteRestart::EachPage {
            let numbering = self.footnote_numbering.clone();
            self.footnotes.reset(&numbering);
        }
        if self.endnote_numbering.restart == NoteRestart::EachPage {
            let numbering = self.endnote_numbering.clone();
            self.endnotes.reset(&numbering);
        }
    }

    /// Open a move range marker: remember the sink and offset its content starts at.
    fn open_move_range(&mut self, elem: &Elem) {
        let Some(id) = elem.attr("w:id") else {
            return;
        };
        let depth = self.buffers.len();
        let start = self.buffers.last().map_or(0, |sink| sink.text.len());
        self.move_ranges.insert(
            id.to_owned(),
            MoveRange {
                to: elem.name == "moveToRangeStart",
                depth,
                start,
                start_span: (elem.start, elem.open_end),
                content_start: elem.open_end,
                author: elem.attr("w:author").map(str::to_owned),
                identity: self.revisions.last_identity(),
            },
        );
    }

    /// Close a move range marker: a range that brackets content no wrapper marks is drawn as that
    /// half of the move and counted as one, as the page draws it.
    fn close_move_range(&mut self, elem: &Elem) {
        let Some(id) = elem.attr("w:id") else {
            return;
        };
        let Some(range) = self.move_ranges.remove(id) else {
            return;
        };
        let end_span = (elem.start, elem.open_end);
        let mut counted = false;
        if self.buffers.len() == range.depth {
            let end = self.buffers.last().map_or(0, |sink| sink.text.len());
            if let Some(sink) = self.buffers.last_mut()
                && let Some(inserted) = wrap_move_range(&range, sink, end)
            {
                counted = true;
                for other in self.move_ranges.values_mut() {
                    if other.depth == range.depth && other.start >= range.start {
                        other.start += inserted;
                    }
                }
            }
        }
        if counted {
            tally_move_range(self.counting, &mut self.revisions, &range);
        }
        if self.collect_addressing
            && self.counting
            && let Some(identity) = range.identity
        {
            self.revisions.move_addresses.push(MoveRangeAddress {
                identity,
                half: if range.to {
                    MoveHalf::To
                } else {
                    MoveHalf::From
                },
                start_span: range.start_span,
                end_span: Some(end_span),
                content_start: range.content_start,
                content_end: elem.start,
                counted,
            });
        }
    }

    /// A move range marker the part never closed still marks the content after its start to the
    /// part's end, as the page draws an active range to the part's end.
    fn close_dangling_move_ranges(&mut self, sink: &mut Sink) {
        let all: Vec<MoveRange> = self.move_ranges.drain().map(|(_, range)| range).collect();
        if self.collect_addressing && self.counting {
            for range in all.iter().filter(|range| range.depth != 1) {
                if let Some(identity) = range.identity {
                    self.revisions.move_addresses.push(MoveRangeAddress {
                        identity,
                        half: if range.to {
                            MoveHalf::To
                        } else {
                            MoveHalf::From
                        },
                        start_span: range.start_span,
                        end_span: None,
                        content_start: range.content_start,
                        content_end: range.content_start,
                        counted: false,
                    });
                }
            }
        }
        let mut ranges: Vec<MoveRange> = all.into_iter().filter(|range| range.depth == 1).collect();
        ranges.sort_by_key(|one| std::cmp::Reverse(one.start));
        let mut wrapped = false;
        for range in ranges {
            let end = sink
                .text
                .len()
                .saturating_sub(usize::from(sink.text.ends_with('\n')));
            let counted = if wrapped {
                false
            } else {
                let counted = wrap_move_range(&range, sink, end).is_some();
                if counted {
                    tally_move_range(self.counting, &mut self.revisions, &range);
                    wrapped = true;
                }
                counted
            };
            if self.collect_addressing
                && self.counting
                && let Some(identity) = range.identity
            {
                self.revisions.move_addresses.push(MoveRangeAddress {
                    identity,
                    half: if range.to {
                        MoveHalf::To
                    } else {
                        MoveHalf::From
                    },
                    start_span: range.start_span,
                    end_span: None,
                    content_start: range.content_start,
                    content_end: self.part_len,
                    counted,
                });
            }
        }
    }

    fn numbering(&self, kind: NoteKind) -> NoteNumbering {
        match kind {
            NoteKind::Footnote => self.footnote_numbering.clone(),
            NoteKind::Endnote => self.endnote_numbering.clone(),
            NoteKind::Comment => NoteNumbering::new(true),
        }
    }

    /// The marker a property change raises on the thing whose formatting changed. A copy the walk
    /// is not rendering raises none.
    fn change_marker(&mut self, ctx: Ctx, name: &str) {
        if !self.counting {
            return;
        }
        let Some(id) = self.revisions.last_identity() else {
            return;
        };
        match ctx {
            Ctx::RunProps => self.run_revised = Some(id),
            Ctx::MarkProps | Ctx::ParagraphProps => {
                self.para_mark("docx_format_paragraph", id);
            }
            // A paragraph carries its section's mark at its own end; the document's last section
            // is carried by no paragraph.
            Ctx::SectionProps => self.section_mark(id),
            Ctx::TableProps => self.table_mark(id),
            Ctx::RowProps => self.row_mark(Mark::FormatRevised(id)),
            Ctx::CellProps => self.cell_mark(Mark::FormatRevised(id)),
            // The one property change a table holds outside `w:tblPr`: a `w:tblGridChange`
            // written beside its `w:tblGrid` is still that table's.
            _ if name == "tblGridChange" => self.table_mark(id),
            _ => {}
        }
    }

    fn table_mark(&mut self, id: usize) {
        if let Some(table) = self.tables.last_mut() {
            table.format_revised.get_or_insert(id);
        }
    }

    /// The marker a section's revision carries: at the end of the paragraph whose properties hold
    /// the section, or — for the document's own last section — in the flow where it was read.
    fn section_mark(&mut self, id: usize) {
        if self.paras.is_empty() {
            self.push_str(&note("docx_format_section", &[("n", &id.to_string())]));
        } else {
            self.para_mark("docx_format_section", id);
        }
    }

    /// The marker a paragraph mark carries, at the end of the paragraph being read.
    fn para_mark(&mut self, key: &str, id: usize) {
        if let Some(para) = self.paras.last_mut() {
            para.marks.push(note(key, &[("n", &id.to_string())]));
        }
    }

    fn row_mark(&mut self, mark: Mark) {
        if let Some(table) = self.tables.last_mut() {
            table.row_marks.push(mark);
        }
    }

    fn cell_mark(&mut self, mark: Mark) {
        if let Some(cell) = self.cells.last_mut() {
            cell.marks.push(mark);
        }
    }

    /// One `w:tbl`: buffered in its own record and appended to the enclosing sink when it closes.
    fn table(&mut self, reader: &mut Xml<'_>, level: usize, empty: bool) -> Result<(), Fault> {
        if empty {
            return Ok(());
        }
        // The number is taken when the table opens, so a nested table is numbered after the one
        // holding it.
        let style = self.styles.default_table.clone();
        let shape = self
            .styles
            .table_has_conditional_vanish(style.as_deref())
            .then(|| table_shape(reader, &self.scopes));
        self.tables.push(Table {
            number: self.tables_opened + 1 - self.tables_empty,
            style,
            shape,
            ..Table::default()
        });
        self.tables_opened += 1;
        let result = self.content(reader, level + 1, Ctx::Flow);
        self.finish_table();
        result
    }

    /// Close the innermost table: render its label and rows and append them with the chart parts
    /// they show. A table with no rows has nothing to say, and its number passes on.
    fn finish_table(&mut self) {
        let Some(table) = self.tables.pop() else {
            return;
        };
        if table.rows.is_empty() {
            self.tables_empty += 1;
            return;
        }
        let columns = table.columns.max(table.grid);
        let rows = counted(table.rows.len(), mark("table_row_noun"));
        let columns = counted(columns, mark("table_column_noun"));
        let mut text = if let Some(rev) = table.format_revised {
            note(
                "block_table_summary_revised",
                &[
                    ("n", &table.number.to_string()),
                    ("rev", &rev.to_string()),
                    ("rows", &rows),
                    ("columns", &columns),
                ],
            )
        } else {
            note(
                "block_table_summary",
                &[
                    ("n", &table.number.to_string()),
                    ("rows", &rows),
                    ("columns", &columns),
                ],
            )
        };
        for row in &table.rows {
            text.push('\n');
            text.push_str(row);
        }
        self.block(&text, table.described);
    }

    fn table_grid(&mut self, reader: &mut Xml<'_>, level: usize, empty: bool) -> Result<(), Fault> {
        if empty {
            return Ok(());
        }
        let mut buffer = Vec::new();
        let mut columns = 0;
        loop {
            match event(reader, &mut buffer, &mut self.scopes, &mut self.walk) {
                Ev::Start(elem) => {
                    self.record(&elem);
                    if self.grid_child(&elem) {
                        columns += 1;
                    }
                    self.element(reader, level + 1, Ctx::Ignored, &elem, false)?;
                }
                Ev::Empty(elem) => {
                    let _ = self.record(&elem);
                    if self.grid_child(&elem) {
                        columns += 1;
                    }
                    self.element(reader, level + 1, Ctx::Ignored, &elem, true)?;
                }
                Ev::End { start, end } => {
                    self.last_end = Some((start, end));
                    break;
                }
                Ev::Eof => break,
                Ev::Fault(reason) => return Err(self.faulted(reason)),
                Ev::Text(_) | Ev::Skip => {}
            }
            buffer.clear();
        }
        if let Some(table) = self.tables.last_mut() {
            table.grid = columns.min(max_table_columns());
        }
        Ok(())
    }

    /// One `w:tblGrid` child: a `w:gridCol` widens the declared grid, and a `w:tblGridChange` marks
    /// the table revised. Returns whether the child is a column.
    fn grid_child(&mut self, elem: &Elem) -> bool {
        if !elem.in_namespace("w") {
            return false;
        }
        match elem.name.as_str() {
            "gridCol" => true,
            "tblGridChange" => {
                if let Some(id) = self.revisions.last_identity() {
                    self.table_mark(id);
                }
                false
            }
            _ => false,
        }
    }

    /// One `w:tr`: reset the column counter, read the cells, then render the row's line.
    fn row(&mut self, reader: &mut Xml<'_>, level: usize, empty: bool) -> Result<(), Fault> {
        if let Some(table) = self.tables.last_mut() {
            table.column = 1;
            table.hmerge = None;
            table.cells.clear();
            table.row_marks.clear();
            table.next_merges.clear();
        }
        let result = if empty {
            Ok(())
        } else {
            self.content(reader, level + 1, Ctx::Flow)
        };
        if let Some(table) = self.tables.last_mut() {
            let cells = table.cells.join(" | ");
            let mut line = if table.row_marks.is_empty() {
                note(
                    "block_table_row",
                    &[
                        ("n", &(table.rows.len() + 1).to_string()),
                        ("cells", &cells),
                    ],
                )
            } else {
                // A row the document marked twice in two ways still names each change once.
                table.row_marks.sort();
                table.row_marks.dedup();
                let names: Vec<String> = table.row_marks.iter().map(|mark| mark.text()).collect();
                let names: Vec<&str> = names.iter().map(String::as_str).collect();
                note(
                    "block_table_row_marks",
                    &[
                        ("n", &(table.rows.len() + 1).to_string()),
                        ("marks", &names.join(", ")),
                        ("cells", &cells),
                    ],
                )
            };
            if cells.is_empty() {
                let trimmed = line.trim_end().len();
                line.truncate(trimmed);
            }
            table.rows.push(line);
            table.previous_merges = std::mem::take(&mut table.next_merges);
        }
        result
    }

    /// One `w:tc`: read its content into its own sink, then place it in the table's geometry. A
    /// self-closing cell holds no content and is placed as an empty cell like any other.
    fn cell(&mut self, reader: &mut Xml<'_>, level: usize, empty: bool) -> Result<(), Fault> {
        let column = self.tables.last().map_or(1, |table| table.column);
        self.cells.push(Cell {
            column,
            span: 1,
            ..Cell::default()
        });
        let rendered = if empty {
            Ok(Sink::default())
        } else {
            self.render_block(reader, level)
        };
        // The cell is popped whatever happened: a fault must not leave it on the stack.
        let cell = self.cells.pop().unwrap_or_default();
        let rendered = rendered?;
        if let Some(table) = self.tables.last_mut() {
            table.place(cell, &rendered);
        }
        Ok(())
    }

    /// A run-level revision (`w:ins`/`w:del`/`w:moveTo`/`w:moveFrom`): its content, wrapped in its
    /// markers. A wrapper that produced no text still prints its open and close markers.
    fn revision(
        &mut self,
        reader: &mut Xml<'_>,
        level: usize,
        elem: &Elem,
        empty: bool,
    ) -> Result<(), Fault> {
        let Some(id) = self.revisions.last_identity() else {
            return if empty {
                Ok(())
            } else {
                self.content(reader, level + 1, Ctx::Flow)
            };
        };
        let n = id.to_string();
        let (open_key, close_key) = match elem.name.as_str() {
            "ins" => ("docx_ins_open", "docx_ins_close"),
            "del" => ("docx_del_open", "docx_del_close"),
            "moveTo" => ("docx_moved_here_open", "docx_moved_here_close"),
            _ => ("docx_moved_away_open", "docx_moved_away_close"),
        };
        let open = note(open_key, &[("n", &n)]);
        let close = note(close_key, &[("n", &n)]);
        if empty {
            self.push_str(&open);
            self.push_str(&close);
            return Ok(());
        }
        let before = self.buffers.last().map_or(0, |sink| sink.text.len());
        let result = self.content(reader, level + 1, Ctx::Flow);
        if let Some(sink) = self.buffers.last_mut().map(|sink| &mut sink.text) {
            sink.insert_str(before, &open);
            sink.push_str(&close);
        }
        result
    }

    /// `w:footnoteReference`/`w:endnoteReference`: the note's number where it is anchored. A
    /// reference inside hidden text is hidden with it and is not numbered.
    fn note_reference(&mut self, elem: &Elem, kind: NoteKind) {
        if self.run_is_hidden() {
            return;
        }
        let Some(id) = elem.attr("w:id").map(crate::numbering::note_id) else {
            return;
        };
        let numbering = self.numbering(kind);
        let number = self.notes_mut(kind).reference(&id, &numbering);
        let marker = note_marker(kind.marker(), number.as_deref(), "");
        self.push_str(&marker);
    }

    /// A comment's range or point marker. A comment whose range was opened is
    /// not reported again at its point reference.
    fn comment_marker(&mut self, elem: &Elem) {
        let Some(id) = elem
            .attr("w:id")
            .map(crate::numbering::note_id)
            .filter(|id| crate::numbering::keeps_comment_id(id))
        else {
            return;
        };
        let suffix = match elem.name.as_str() {
            "commentRangeStart" => {
                self.comment_ranges.insert(id.clone());
                " starts"
            }
            "commentRangeEnd" => " ends",
            _ if self.comment_ranges.contains(&id) => return,
            _ => "",
        };
        let numbering = self.numbering(NoteKind::Comment);
        let number = self.notes_mut(NoteKind::Comment).reference(&id, &numbering);
        let marker = note_marker(NoteKind::Comment.marker(), number.as_deref(), suffix);
        self.push_str(&marker);
    }

    /// `w:fldSimple`: its instruction's marker, then its cached result.
    fn simple_field(
        &mut self,
        reader: &mut Xml<'_>,
        level: usize,
        elem: &Elem,
        empty: bool,
    ) -> Result<(), Fault> {
        let marker = elem
            .attr("w:instr")
            .map_or_else(|| mark("field_empty").to_owned(), field_marker);
        self.push_str(&marker);
        self.flow(reader, level, empty)
    }

    /// A complex field's `w:fldChar`: its instruction is reported at the
    /// `separate`, or when the field closes without one.
    fn field_char(&mut self, elem: &Elem) {
        match elem.attr("w:fldCharType") {
            Some("begin") => self.fields.push(Field {
                pending: true,
                ..Field::default()
            }),
            Some("separate") => {
                let Some(field) = self.fields.last_mut() else {
                    return;
                };
                field.pending = false;
                // What was held back was the field's own code, which the marker
                // reports instead of the text.
                field.held.clear();
                let marker = field_marker(&field.instr);
                self.push_str(&marker);
            }
            Some("end") => {
                let Some(field) = self.fields.pop() else {
                    return;
                };
                if field.pending {
                    self.close_field(&field);
                }
            }
            _ => {}
        }
    }

    /// Report a field that closed without a `separate`: its marker, then the
    /// text it was holding.
    fn close_field(&mut self, field: &Field) {
        let marker = field_marker(&field.instr);
        self.push_str(&marker);
        self.push_str(&field.held);
    }

    /// Report the fields a flow left open. A `w:fldChar begin` without its
    /// `separate` or its `end` must not go on swallowing the flow's text as its instruction.
    fn close_fields(&mut self) {
        for field in std::mem::take(&mut self.fields) {
            if field.pending {
                self.close_field(&field);
            }
        }
    }

    /// `w:instrText`: one piece of the open field's instruction. Word splits a
    /// single instruction across runs, so the pieces are concatenated and only
    /// collapsed when the field is reported.
    fn instr_text(&mut self, reader: &mut Xml<'_>, level: usize, empty: bool) -> Result<(), Fault> {
        if empty {
            return Ok(());
        }
        let mut buffer = Vec::new();
        let mut text = String::new();
        loop {
            match event(reader, &mut buffer, &mut self.scopes, &mut self.walk) {
                Ev::Text(piece) => text.push_str(&piece),
                Ev::Start(_) => self.ignored(reader, level + 1, false)?,
                Ev::End { .. } | Ev::Eof => break,
                Ev::Fault(reason) => return Err(self.faulted(reason)),
                Ev::Empty(_) | Ev::Skip => {}
            }
            buffer.clear();
        }
        if let Some(field) = self.fields.last_mut() {
            field.instr.push_str(&text);
        }
        Ok(())
    }

    /// `w:txbxContent`: rendered as an indented `[text box]` block in the
    /// enclosing flow.
    fn text_box(&mut self, reader: &mut Xml<'_>, level: usize, empty: bool) -> Result<(), Fault> {
        if empty {
            return Ok(());
        }
        self.text_boxes += 1;
        let inner = self.render_block(reader, level);
        self.text_boxes = self.text_boxes.saturating_sub(1);
        let inner = inner?;
        let text = inner.text.trim_end();
        if text.trim().is_empty() {
            return Ok(());
        }
        self.block(
            &text_lines(mark("docx_text_box"), &lines_of(text)),
            inner.described,
        );
        Ok(())
    }

    /// `mc:AlternateContent`: a text box is written twice, as an `mc:Choice`
    /// and as the `mc:Fallback` beside it. The first choice that renders
    /// anything wins; the fallback is read only when none of them renders
    /// anything at all.
    fn alternate_content(
        &mut self,
        reader: &mut Xml<'_>,
        level: usize,
        empty: bool,
    ) -> Result<(), Fault> {
        if empty {
            return Ok(());
        }
        let mut buffer = Vec::new();
        let mut choice: Option<Sink> = None;
        let mut fallback: Option<Sink> = None;
        let mut choice_span: Option<(usize, usize)> = None;
        let mut fallback_span: Option<(usize, usize)> = None;
        let mut branch_spans: Vec<(usize, usize)> = Vec::new();
        // Every copy holds the same content, so only the copy the walk keeps
        // counts its revisions: a copy that turned out to render nothing is
        // rolled back before the next one is read, and at the end when no copy
        // rendered anything.
        let base = self.revisions.mark();
        loop {
            match event(reader, &mut buffer, &mut self.scopes, &mut self.walk) {
                // Every choice and fallback is consumed at the depth a child of
                // this element has. A later one carries the text of one that had
                // none, and the fallback speaks only when no choice rendered
                // anything: Word writes the same content in each copy.
                Ev::Start(elem) if elem.in_namespace("mc") && elem.name == "Choice" => {
                    let start = elem.start;
                    if renders_nothing(choice.as_ref()) {
                        self.revisions.rollback(&base);
                        choice = Some(self.render_block(reader, level + 1)?);
                        choice_span = Some((start, reader_position(reader)));
                    } else {
                        self.discarded(reader, level + 1, false)?;
                        if self.collect_alternate {
                            self.alternate_discarded
                                .push((start, reader_position(reader)));
                        }
                    }
                    branch_spans.push((start, reader_position(reader)));
                }
                Ev::Start(elem) if elem.in_namespace("mc") && elem.name == "Fallback" => {
                    let start = elem.start;
                    if renders_nothing(fallback.as_ref()) && renders_nothing(choice.as_ref()) {
                        self.revisions.rollback(&base);
                        fallback = Some(self.render_block(reader, level + 1)?);
                        fallback_span = Some((start, reader_position(reader)));
                    } else {
                        self.discarded(reader, level + 1, false)?;
                        if self.collect_alternate {
                            self.alternate_discarded
                                .push((start, reader_position(reader)));
                        }
                    }
                    branch_spans.push((start, reader_position(reader)));
                }
                Ev::Start(_) => self.discarded(reader, level + 1, false)?,
                Ev::End { .. } | Ev::Eof => break,
                Ev::Fault(reason) => return Err(self.faulted(reason)),
                Ev::Text(_) | Ev::Empty(_) | Ev::Skip => {}
            }
            buffer.clear();
        }
        // The copy that carries the text: the choice that rendered something, or
        // the fallback beside it.
        let (kept, kept_span) = if renders_nothing(choice.as_ref()) {
            (fallback, fallback_span)
        } else {
            (choice, choice_span)
        };
        let selected = match &kept {
            Some(sink) if !renders_nothing(Some(sink)) => kept_span,
            _ => None,
        };
        if self.collect_alternate {
            for span in branch_spans {
                if Some(span) != selected {
                    self.alternate_excluded.push(span);
                }
            }
        }
        match kept {
            Some(sink) if !renders_nothing(Some(&sink)) => {
                let Sink {
                    text, described, ..
                } = sink;
                self.block(text.trim(), described);
            }
            // Nothing is rendered at all, so no copy's revisions are part of the
            // document's text either.
            _ => self.revisions.rollback(&base),
        }
        Ok(())
    }

    /// Render the element at `level` into its own sink and return the text: a
    /// cell, a text box, a note definition, or a whole part (whose top level
    /// sits below its document element). The block is a text flow of its own,
    /// so a field it left open is closed with it.
    fn render_block(&mut self, reader: &mut Xml<'_>, level: usize) -> Result<Sink, Fault> {
        self.buffers.push(Sink::default());
        let result = self.content(reader, level + 1, Ctx::Flow);
        self.close_fields();
        // The sink pushed above is the one popped: a nested block always pops
        // its own, fault or not, so the stack cannot grow past this block.
        let sink = self.buffers.pop().unwrap_or_default();
        result.map(|()| sink)
    }

    /// Record a header/footer reference: the part it names, and the variant it
    /// was named under. A part serving several variants is read once and keeps
    /// them all, and the parts are held in first-encounter order with a position
    /// index, so a package that names its parts a million times costs one lookup
    /// per reference rather than a scan of everything named before it.
    fn reference_part(&mut self, elem: &Elem, header: bool) {
        if !self.collect_sections || self.text_boxes > 0 {
            return;
        }
        let label = match elem.attr("w:type") {
            Some("first") => mark("word_variant_first_page"),
            Some("even") => mark("word_variant_even_pages"),
            _ => mark("word_variant_default"),
        };
        let Some(target) = elem
            .attr("r:id")
            .and_then(|id| self.rel(id))
            .map(str::to_owned)
        else {
            return;
        };
        let part = resolve_part(&self.base, &target);
        let list = if header {
            &mut self.headers
        } else {
            &mut self.footers
        };
        list.record(part, label);
    }

    /// Render the parts the body's section properties reference, then read and
    /// render the notes parts: the blocks that follow the body text.
    fn extra_sections<R: Read + Seek>(&mut self, archive: &mut Package<R>) -> Vec<String> {
        let headers = std::mem::take(&mut self.headers);
        let footers = std::mem::take(&mut self.footers);
        let mut blocks = self.part_blocks(archive, &headers.parts, true);
        blocks.extend(self.part_blocks(archive, &footers.parts, false));
        for kind in [NoteKind::Footnote, NoteKind::Endnote, NoteKind::Comment] {
            self.read_definitions(kind, archive);
            blocks.extend(self.note_blocks(kind));
        }
        blocks
    }

    /// The blocks of the parts `refs` names, in first-encounter order. A part
    /// that is missing, unreadable or empty costs only itself; the ordinal
    /// appears only when more than one story is emitted.
    fn part_blocks<A: PartSource>(
        &mut self,
        archive: &mut A,
        refs: &[PartRef],
        header: bool,
    ) -> Vec<String> {
        let mut rendered: Vec<(&[&'static str], String, usize)> = Vec::new();
        let mut ranges: Vec<(usize, usize, usize)> = Vec::new();
        let mut stories = 0_usize;
        for entry in refs {
            let Some(xml) = archive.read(&entry.part).bytes() else {
                continue;
            };
            self.enter_story_part(archive, &entry.part);
            // A part that shows nothing shows nothing of its revisions either.
            let mark = self.revisions.mark();
            let StoryRead {
                rendered: read,
                picture_start,
                has_text,
                shown,
            } = self.read_story_part(&xml, header);
            let ok = read.is_ok();
            self.finish_walk(&entry.part, ok);
            if let Ok(sink) = read {
                if has_text {
                    self.described.extend(sink.described);
                } else {
                    self.revisions.rollback(&mark);
                }
                if shown {
                    stories += 1;
                    if has_text {
                        rendered.push((&entry.labels, sink.text, stories));
                    }
                    if self.pictures.len() > picture_start {
                        ranges.push((picture_start, self.pictures.len(), stories));
                    }
                }
            } else {
                // A part that is present but not readable XML is named with its own name and the
                // fault the reader found, rather than passing for a part the package does not
                // hold.
                self.revisions.rollback(&mark);
                if shown {
                    stories += 1;
                    ranges.push((picture_start, self.pictures.len(), stories));
                }
            }
        }
        let name = if header {
            mark("word_header")
        } else {
            mark("word_footer")
        };
        let numbered = stories > 1;
        let story_label = |ordinal: usize| {
            if numbered {
                note(
                    "docx_story_numbered",
                    &[("story", name), ("n", &ordinal.to_string())],
                )
            } else {
                name.to_owned()
            }
        };
        for (start, end, ordinal) in ranges {
            let story = story_label(ordinal);
            for placement in &mut self.pictures[start..end] {
                if let Place::Story { story: current, .. } = &mut placement.place {
                    current.clone_from(&story);
                }
            }
        }
        rendered
            .into_iter()
            .map(|(labels, text, ordinal)| {
                let variants = labels.join(", ");
                if variants.is_empty() {
                    return labeled_block(&story_label(ordinal), &text);
                }
                let header = if numbered {
                    note(
                        "docx_story_numbered_variants",
                        &[
                            ("story", name),
                            ("n", &ordinal.to_string()),
                            ("variants", &variants),
                        ],
                    )
                } else {
                    note(
                        "docx_story_variants",
                        &[("story", name), ("variants", &variants)],
                    )
                };
                text_lines(&header, &lines_of(&text))
            })
            .collect()
    }

    /// Walk a notes part, rendering every definition it holds into its own
    /// buffer. A part that is missing is skipped, and so is whatever the part before it left open;
    /// a part that is present but not readable XML is named with its own name and the fault.
    fn read_definitions<R: Read + Seek>(&mut self, kind: NoteKind, archive: &mut Package<R>) {
        // The part is read here rather than held since the body was walked: one
        // notes part at a time is resident, like every other part.
        let part = self.notes(kind).part.clone();
        let xml = match archive.read(&part).unwrap_or(Entry::Unreadable) {
            Entry::Bytes(xml) => xml,
            Entry::Missing => return,
            Entry::Unreadable => {
                self.notes.push(crate::support::part_unreadable_note(&part));
                return;
            }
        };
        // A definition's drawing names its chart through the notes part's own
        // relationships, against the part's own directory.
        self.enter_story_part(archive, &part);
        let ok = self.definitions_part(xml.as_slice(), kind).is_ok();
        self.finish_walk(&part, ok);
    }

    /// Set up the walker and run the reading's definitions pass over `xml`.
    fn definitions_part(&mut self, xml: &[u8], kind: NoteKind) -> Result<(), Fault> {
        self.reset_part();
        self.part_len = xml.len();
        kind.label().clone_into(&mut self.story);
        self.story_position = 0;
        let mut reader = Reader::from_reader(xml);
        self.definitions(&mut reader, 0, kind)
    }

    /// The definitions of a notes part, in part order.
    fn definitions(
        &mut self,
        reader: &mut Xml<'_>,
        level: usize,
        kind: NoteKind,
    ) -> Result<(), Fault> {
        if level >= max_element_depth() {
            return self.skip_children(reader);
        }
        let mut buffer = Vec::new();
        loop {
            match event(reader, &mut buffer, &mut self.scopes, &mut self.walk) {
                Ev::Start(elem) if elem.in_namespace("w") && elem.name == kind.element() => {
                    self.definition(reader, level + 1, kind, &elem, false)?;
                }
                Ev::Empty(elem) if elem.in_namespace("w") && elem.name == kind.element() => {
                    self.definition(reader, level + 1, kind, &elem, true)?;
                }
                Ev::Start(_) => self.definitions(reader, level + 1, kind)?,
                Ev::End { .. } | Ev::Eof => return Ok(()),
                Ev::Fault(reason) => return Err(self.faulted(reason)),
                Ev::Text(_) | Ev::Empty(_) | Ev::Skip => {}
            }
            buffer.clear();
        }
    }

    /// Number one note definition's story and rewrite the pictures captured in it to that story.
    fn number_story_pictures(
        &mut self,
        kind: NoteKind,
        id: &str,
        picture_start: usize,
    ) -> (String, usize) {
        let numbering = self.numbering(kind);
        let (number, order) = self.notes_mut(kind).number(id, &numbering);
        let story = note(
            "docx_story_numbered",
            &[("story", kind.label()), ("n", &number)],
        );
        self.label_story_pictures(&story, picture_start);
        (number, order)
    }

    /// Rewrite the pictures captured since `picture_start` to the story `story` names.
    fn label_story_pictures(&mut self, story: &str, picture_start: usize) {
        for placement in &mut self.pictures[picture_start..] {
            if let Place::Story { story: current, .. } = &mut placement.place {
                story.clone_into(current);
            }
        }
    }

    /// One `w:footnote`/`w:endnote`/`w:comment`. A notes part's separator and
    /// continuationSeparator entries are not shown, and neither is a definition
    /// that renders nothing and that the flow never references.
    fn definition(
        &mut self,
        reader: &mut Xml<'_>,
        level: usize,
        kind: NoteKind,
        elem: &Elem,
        empty: bool,
    ) -> Result<(), Fault> {
        let id = crate::numbering::note_id(elem.attr("w:id").unwrap_or_default());
        let author = elem
            .attr("w:author")
            .map(str::trim)
            .filter(|author| !author.is_empty())
            .map(str::to_owned);
        if !keeps_definition(kind, &id, elem.attr("w:type")) {
            return self.ignored(reader, level, empty);
        }
        self.move_ranges.clear();
        self.revisions.reset_moves();
        let mark = self.revisions.mark();
        self.current_para_id = None;
        self.story_position = 0;
        let picture_start = self.pictures.len();
        self.last_end = None;
        let rendered = if empty {
            Sink::default()
        } else {
            self.element_stack.push(elem.start);
            let rendered = match self.render_block(reader, level) {
                Ok(mut rendered) => {
                    self.close_dangling_move_ranges(&mut rendered);
                    Ok(rendered)
                }
                // The fault drops the definition with the rest of the part, so
                // the revisions read out of it are not the document's either.
                Err(fault) => {
                    self.revisions.rollback(&mark);
                    Err(fault)
                }
            };
            self.element_stack.pop();
            rendered?
        };
        let end_span = self.last_end.take();
        let para_id = self.current_para_id.take();
        let text = rendered.text.trim_end().to_owned();
        // A definition the flow never references is shown only when it has text:
        // an empty one would be a label with nothing under it, while a referenced
        // one must appear or its anchor would name a note with no block.
        let shown = !text.trim().is_empty() || self.notes(kind).referenced.contains(&id);
        let complete = empty || end_span.is_some() || !self.walk.cut;
        self.kept_definitions
            .push((elem.start, end_span.map_or(elem.open_end, |(_, end)| end)));
        if self.collect_addressing && shown {
            self.definition_spans.push(DefinitionSpan {
                kind,
                id: id.clone(),
                para_id: para_id.clone(),
                start: elem.start,
                end: end_span.map_or(elem.open_end, |(_, end)| end),
            });
        }
        if self.collect_addressing
            && kind == NoteKind::Comment
            && (shown || (self.collect_all_comments && complete))
        {
            self.comment_spans.push(CommentSpan {
                id: id.clone(),
                author: author.clone(),
                para_id: para_id.clone(),
                start: elem.start,
                open_end: elem.open_end,
                end: end_span.map_or(elem.open_end, |(_, end)| end),
                close_at: end_span.map(|(close_start, _)| close_start),
                self_closing: empty,
            });
        }
        if !shown {
            // One that is not shown contributes no revision either, and its pictures get a story
            // named by the definition id without taking a displayed note number. Addressing keeps
            // its containers so the writer can still address the paragraphs of an empty definition.
            if self.collect_all_comments {
                self.revisions.rollback_keeping_containers(&mark);
            } else {
                self.revisions.rollback(&mark);
            }
            if self.pictures.len() > picture_start {
                let story = note(
                    "docx_story_numbered",
                    &[("story", kind.label()), ("n", &format!("#{id}"))],
                );
                self.label_story_pictures(&story, picture_start);
            }
            return Ok(());
        }
        self.described.extend(rendered.described);
        let (number, order) = self.number_story_pictures(kind, &id, picture_start);
        let notes = self.notes_mut(kind);
        notes.defs.push(Definition {
            id,
            author,
            text,
            number,
            order,
            para_id,
        });
        Ok(())
    }

    /// The `Footnote`/`Endnote`/`Comment` blocks of a notes part: in reference order, then part
    /// order for the definitions nothing references. A comment's replies follow it depth-first.
    fn note_blocks(&self, kind: NoteKind) -> Vec<String> {
        let notes = self.notes(kind);
        let mut defs: Vec<&Definition> = notes.defs.iter().collect();
        defs.sort_by_key(|definition| definition.order);
        let defs = if kind == NoteKind::Comment {
            self.comment_order(&defs)
        } else {
            defs
        };
        let comment_numbers: HashMap<&str, &str> = if kind == NoteKind::Comment {
            notes
                .defs
                .iter()
                .filter_map(|definition| {
                    definition
                        .para_id
                        .as_deref()
                        .map(|para| (para, definition.number.as_str()))
                })
                .collect()
        } else {
            HashMap::new()
        };
        defs.into_iter()
            .map(|definition| {
                let mut extras: Vec<String> = Vec::new();
                if let Some(author) = &definition.author {
                    extras.push(author.clone());
                }
                let reply = (kind == NoteKind::Comment)
                    .then(|| {
                        definition
                            .para_id
                            .as_deref()
                            .and_then(|para| self.comment_para_parents.get(para))
                            .and_then(|parent| comment_numbers.get(parent.as_str()))
                    })
                    .flatten();
                if let Some(parent) = reply {
                    extras.push(note("docx_comment_reply", &[("n", parent)]));
                } else if !notes.referenced.contains(&definition.id) {
                    extras.push(mark("docx_not_referenced").to_owned());
                }
                let n = definition.number.as_str();
                let header = if extras.is_empty() {
                    note("docx_note_block", &[("story", kind.label()), ("n", n)])
                } else {
                    note(
                        "docx_note_block_extras",
                        &[
                            ("story", kind.label()),
                            ("n", n),
                            ("extras", &extras.join(", ")),
                        ],
                    )
                };
                // A definition with no text is still a block: its anchor points
                // at it.
                if definition.text.is_empty() {
                    return header;
                }
                text_lines(&header, &lines_of(&definition.text))
            })
            .collect()
    }

    /// A comment's definitions in the order its blocks print: each parent followed by its
    /// replies, recursively, while roots keep their reference-then-part order.
    fn comment_order<'a>(&self, defs: &[&'a Definition]) -> Vec<&'a Definition> {
        comment_order_indices(
            defs.iter().map(|definition| definition.para_id.as_deref()),
            &self.comment_para_parents,
        )
        .into_iter()
        .map(|index| defs[index])
        .collect()
    }

    /// The `Unaccepted tracked changes: …` line, when the document carries any.
    fn revision_summary(&self) -> Option<String> {
        let tallies = self.revisions.tallies;
        let mut parts: Vec<String> = Vec::new();
        for (count, noun) in [
            (tallies.insertions, mark("docx_tally_insertion")),
            (tallies.deletions, mark("docx_tally_deletion")),
            (tallies.moves(), mark("docx_tally_move")),
            (tallies.formatting, mark("docx_tally_formatting")),
        ] {
            if count > 0 {
                parts.push(counted(count, noun));
            }
        }
        if parts.is_empty() {
            return None;
        }
        let tallies = parts.join(", ");
        Some(if self.revisions.authors.is_empty() {
            note("docx_tracked_changes", &[("tallies", &tallies)])
        } else {
            note(
                "docx_tracked_changes_authors",
                &[
                    ("tallies", &tallies),
                    ("list", &self.revisions.authors.join(", ")),
                ],
            )
        })
    }
}

/// A reading walk the writer shares with the reading to address revisions, comment definitions,
/// story parts and their reading order, alternate-content branches and the table and picture
/// decisions those walks make: the writer resolves the spans this session returns with its own byte
/// surgery, but every semantic decision — which elements count, their identities, duplicate-copy
/// rollback, depth bound, story order and numbering, table numbering, picture placement and comment
/// numbering — is the reading walk's own.
pub(crate) struct AddressSession {
    word: Word,
    body_rels: HashMap<String, String>,
}

/// The part of a Word package an addressing walk reads, and how its reading selects branches.
#[derive(Clone, Copy)]
pub(crate) enum AddressPart {
    Body,
    HeaderFooter,
    Definitions(NoteKind),
}

/// The `mc:AlternateContent` branch spans a reading part did not use, with the pictures and kept
/// note definitions the walk met.
pub(crate) struct AlternateBranches {
    /// Every branch the reading did not select, for content it counts only in the selected copy.
    pub(crate) unselected: Vec<(usize, usize)>,
    /// Every branch the reading discarded without walking, whose pictures it never captures.
    pub(crate) discarded: Vec<(usize, usize)>,
    /// The pictures the walk met, in reading order, discarded branches excluded and unresolved
    /// pictures included.
    pub(crate) pictures: Vec<PictureSpan>,
    /// The kept note or comment definitions a notes part holds, when the part is one.
    pub(crate) definitions: Option<Vec<(usize, usize)>>,
    /// The notes the walk raised about parts it could not read.
    pub(crate) notes: Vec<String>,
}

/// The parts a reading walks for a document's stories, in the reading's own order.
pub(crate) struct StoryParts {
    pub(crate) headers: Vec<String>,
    pub(crate) footers: Vec<String>,
    pub(crate) footnotes: String,
    pub(crate) endnotes: String,
    pub(crate) comments: String,
}

/// The stories a reading shows, in the reading's own order, with the parts the walk resolved, a
/// note or comment definition's byte span inside its part, and the notes the walk raised about
/// parts it could not read.
pub(crate) struct StoryIndex {
    pub(crate) parts: StoryParts,
    pub(crate) headers: Vec<String>,
    pub(crate) footers: Vec<String>,
    pub(crate) footnotes: Vec<(String, (usize, usize))>,
    pub(crate) endnotes: Vec<(String, (usize, usize))>,
    pub(crate) comments: Vec<(String, (usize, usize))>,
    pub(crate) notes: Vec<String>,
}

/// Order comment items so each reply follows its parent, recursively, while roots keep their own
/// order. `parents` maps a paragraph id to the paragraph id of its parent comment.
fn comment_order_indices<'a>(
    para_ids: impl Iterator<Item = Option<&'a str>>,
    parents: &HashMap<String, String>,
) -> Vec<usize> {
    let para_ids: Vec<Option<&str>> = para_ids.collect();
    let index_by_para: HashMap<&str, usize> = para_ids
        .iter()
        .enumerate()
        .filter_map(|(index, para)| para.map(|para| (para, index)))
        .collect();
    let parent_of: Vec<Option<usize>> = para_ids
        .iter()
        .enumerate()
        .map(|(index, para)| {
            para.and_then(|para| parents.get(para))
                .and_then(|parent| index_by_para.get(parent.as_str()).copied())
                .filter(|parent| *parent != index)
        })
        .collect();
    crate::support::depth_first_by_parent(&parent_of)
        .into_iter()
        .map(|(index, _)| index)
        .collect()
}

#[derive(Clone, Copy)]
struct AddressStart {
    revisions: usize,
    containers: usize,
    moves: usize,
    comments: usize,
    tally: Tallies,
}

impl AddressSession {
    /// Start an addressing walk over a package's Word parts, loading the parts the reading walk
    /// itself loads so duplicate copies, definitions, charts, diagrams and depth are decided by
    /// the same state.
    #[must_use]
    pub(crate) fn new<A: PartSource>(archive: &mut A, rels: &[Relationship]) -> Self {
        let charts = chart::read_charts(archive, DOCX_CHARTS_PREFIX, false);
        let vector = super::VectorTexts::load(archive, DOCX_MEDIA_PREFIX);
        let mut word = Word::new(rels, archive, charts, Vec::new(), vector);
        word.collect_addressing = true;
        word.collect_alternate = true;
        Self {
            word,
            body_rels: targets(rels),
        }
    }

    /// The `mc:AlternateContent` branch spans the reading does not use in the part `kind` names.
    #[must_use]
    pub(crate) fn alternate_branches<A: PartSource>(
        &mut self,
        archive: &mut A,
        part: &str,
        xml: &[u8],
        kind: AddressPart,
    ) -> AlternateBranches {
        match kind {
            AddressPart::Body => {
                let _ = self.word.read_part(xml, false);
            }
            AddressPart::HeaderFooter => {
                self.word.enter_story_part(archive, part);
                let ok = self.word.read_part(xml, false).is_ok();
                self.word.finish_walk(part, ok);
            }
            AddressPart::Definitions(kind) => {
                self.word.enter_story_part(archive, part);
                let ok = self.walk_definitions_part(xml, kind).is_ok();
                self.word.finish_walk(part, ok);
            }
        }
        AlternateBranches {
            unselected: std::mem::take(&mut self.word.alternate_excluded),
            discarded: std::mem::take(&mut self.word.alternate_discarded),
            pictures: std::mem::take(&mut self.word.picture_spans),
            definitions: matches!(kind, AddressPart::Definitions(_))
                .then(|| std::mem::take(&mut self.word.kept_definitions)),
            notes: std::mem::take(&mut self.word.notes),
        }
    }

    /// Walk a notes part through the reading's definitions pass, setting up the walker the way
    /// every definitions walk does.
    fn walk_definitions_part(&mut self, xml: &[u8], kind: NoteKind) -> Result<(), Fault> {
        self.word.definitions_part(xml, kind)
    }

    /// The notes the walk raised about parts it could not read.
    #[must_use]
    pub(crate) fn take_notes(&mut self) -> Vec<String> {
        std::mem::take(&mut self.word.notes)
    }

    /// Refresh the ids a notes part defines after the part changed, keeping the state this
    /// session loaded once.
    pub(crate) fn refresh_definitions(&mut self, kind: NoteKind, xml: &[u8]) {
        self.word.notes_mut(kind).defined = definition_ids(xml, kind).into_iter().collect();
    }

    /// Refresh the comment reply parents after the extended comments part changed.
    pub(crate) fn refresh_comment_parents(&mut self, xml: Option<&[u8]>) {
        let notes = &mut self.word.notes;
        self.word.comment_para_parents = xml.map_or_else(HashMap::new, |xml| {
            comment_para_parents_from_xml(
                xml,
                crate::package::family::DOCX_COMMENTS_EXTENDED_PART,
                notes,
            )
        });
    }

    /// Refresh the document's relationships after one was added or removed, keeping the package
    /// state this session already loaded.
    pub(crate) fn refresh_relationships(&mut self, rels: &[Relationship]) {
        self.body_rels = targets(rels);
        self.word.rel_targets.clone_from(&self.body_rels);
    }

    /// Walk a notes part through the reading's definitions pass, answering the kept definition
    /// spans without reading the part's relationships.
    #[cfg(test)]
    #[must_use]
    pub(crate) fn kept_definitions(&mut self, xml: &[u8], kind: NoteKind) -> Vec<(usize, usize)> {
        let _ = self.walk_definitions_part(xml, kind);
        std::mem::take(&mut self.word.kept_definitions)
    }

    /// Return the walker to its starting state so another part or document can be walked with
    /// the parts this session already loaded.
    pub(crate) fn reset(&mut self) {
        self.word.reset_walk(&self.body_rels);
    }

    fn address_start(&self) -> AddressStart {
        AddressStart {
            revisions: self.word.revisions.addresses.len(),
            containers: self.word.revisions.containers.len(),
            moves: self.word.revisions.move_addresses.len(),
            comments: self.word.comment_spans.len(),
            tally: self.word.revisions.tallies,
        }
    }

    fn take_addresses(&self, start: AddressStart) -> PartAddresses {
        let containers = self.word.revisions.containers[start.containers..]
            .iter()
            .map(|container| ContainerAddress {
                parent: container
                    .parent
                    .and_then(|parent| parent.checked_sub(start.containers)),
                ..*container
            })
            .collect();
        let tally = self.word.revisions.tallies.since(start.tally);
        PartAddresses {
            revisions: self.word.revisions.addresses[start.revisions..].to_vec(),
            containers,
            moves: self.word.revisions.move_addresses[start.moves..].to_vec(),
            comments: self.word.comment_spans[start.comments..].to_vec(),
            tally: RevisionCounts {
                insertions: tally.insertions,
                deletions: tally.deletions,
                moves: tally.moves(),
                formatting: tally.formatting,
            },
        }
    }

    /// Walk the body part, answering what it addressed; `None` when the reading walk refuses the
    /// body as unreadable or malformed.
    #[must_use]
    pub(crate) fn walk_body(&mut self, xml: &[u8]) -> Option<PartAddresses> {
        let start = self.address_start();
        self.word.body(xml)?;
        Some(self.take_addresses(start))
    }

    /// Walk a header or footer part, answering what it addressed.
    #[must_use]
    pub(crate) fn walk_story<A: PartSource>(
        &mut self,
        archive: &mut A,
        part: &str,
        xml: &[u8],
        header: bool,
    ) -> PartAddresses {
        let start = self.address_start();
        let checkpoint = self.word.revisions.mark();
        self.word.enter_story_part(archive, part);
        mark(if header { "word_header" } else { "word_footer" }).clone_into(&mut self.word.story);
        self.word.story_position = 0;
        if let Ok(sink) = self.word.read_part(xml, false) {
            self.word.finish_walk(part, true);
            if sink.text.trim().is_empty() {
                self.word.revisions.rollback(&checkpoint);
            }
        } else {
            self.word.revisions.rollback(&checkpoint);
            self.word.finish_walk(part, false);
        }
        self.take_addresses(start)
    }

    /// Walk a footnotes, endnotes or comments part, answering what it addressed.
    #[must_use]
    pub(crate) fn walk_definitions<A: PartSource>(
        &mut self,
        archive: &mut A,
        part: &str,
        xml: &[u8],
        kind: NoteKind,
    ) -> PartAddresses {
        self.walk_definitions_with(archive, part, xml, kind, false)
    }

    /// Walk one comments part through the reading walk's own definitions pass, reusing the
    /// package state this session already loaded and answering the definitions and containers it
    /// addressed.
    #[must_use]
    pub(crate) fn comment_definitions_in<A: PartSource>(
        &mut self,
        archive: &mut A,
        xml: &[u8],
        part: &str,
    ) -> PartAddresses {
        self.walk_definitions_with(archive, part, xml, NoteKind::Comment, true)
    }

    fn walk_definitions_with<A: PartSource>(
        &mut self,
        archive: &mut A,
        part: &str,
        xml: &[u8],
        kind: NoteKind,
        collect_all_comments: bool,
    ) -> PartAddresses {
        let start = self.address_start();
        self.word.enter_story_part(archive, part);
        let saved = self.word.collect_all_comments;
        if collect_all_comments {
            self.word.collect_all_comments = true;
        }
        let ok = self.walk_definitions_part(xml, kind).is_ok();
        self.word.finish_walk(part, ok);
        self.word.collect_all_comments = saved;
        self.take_addresses(start)
    }

    /// Parse one comments part through the reading walk's own definitions pass.
    #[cfg(test)]
    #[must_use]
    pub(crate) fn comment_definitions(xml: &[u8]) -> PartAddresses {
        let mut archive = crate::package::EmptyArchive;
        let mut session = Self::new(&mut archive, &[]);
        session.comment_definitions_in(
            &mut archive,
            xml,
            crate::package::family::DOCX_COMMENTS_PART,
        )
    }

    /// The parts the last body walk named, in the reading's own order: the header and footer parts
    /// its sections reference, and the notes parts its relationships name.
    #[must_use]
    pub(crate) fn current_story_parts(&self) -> StoryParts {
        StoryParts {
            headers: self.header_parts(),
            footers: self.footer_parts(),
            footnotes: self.word.footnotes.part.clone(),
            endnotes: self.word.endnotes.part.clone(),
            comments: self.word.comments.part.clone(),
        }
    }

    /// Why the last walk was refused, when it was.
    #[must_use]
    pub(crate) fn fault(&self) -> Option<&str> {
        self.word.fault()
    }

    /// Whether the last walk stopped on a fault or a cut-short part; a walk that reached the depth
    /// bound still answers what it read, and notes the bound.
    #[must_use]
    pub(crate) fn walk_faulted(&self) -> bool {
        self.word.fault().is_some() || self.word.walk.cut || self.word.walk.lost_chunk
    }

    /// The header parts the body's section properties named, in first-encounter order.
    #[must_use]
    pub(crate) fn header_parts(&self) -> Vec<String> {
        self.word
            .headers
            .parts
            .iter()
            .map(|entry| entry.part.clone())
            .collect()
    }

    /// The footer parts the body's section properties named, in first-encounter order.
    #[must_use]
    pub(crate) fn footer_parts(&self) -> Vec<String> {
        self.word
            .footers
            .parts
            .iter()
            .map(|entry| entry.part.clone())
            .collect()
    }

    /// The parts a reading walks for `body`'s stories: the body's own references in the reading's
    /// own order, and the notes parts its relationships name. `None` when the body is unreadable.
    pub(crate) fn story_parts(&mut self, body: &[u8]) -> Option<StoryParts> {
        self.reset();
        self.word.body(body)?;
        Some(self.current_story_parts())
    }

    /// The stories the reading shows for `body`, in the reading's own order: the header and footer
    /// parts that show text or a picture, and the note and comment definitions the reading shows.
    pub(crate) fn story_index<A: PartSource>(
        &mut self,
        archive: &mut A,
        body: &[u8],
    ) -> Option<StoryIndex> {
        let parts = self.story_parts(body)?;
        let mut notes = Vec::new();
        let headers = self.shown_story_parts(archive, &parts.headers, true, &mut notes);
        let footers = self.shown_story_parts(archive, &parts.footers, false, &mut notes);
        let footnotes =
            self.shown_definitions(archive, &parts.footnotes, NoteKind::Footnote, &mut notes);
        let endnotes =
            self.shown_definitions(archive, &parts.endnotes, NoteKind::Endnote, &mut notes);
        let comments =
            self.shown_definitions(archive, &parts.comments, NoteKind::Comment, &mut notes);
        notes.extend(self.take_notes());
        Some(StoryIndex {
            parts,
            headers,
            footers,
            footnotes,
            endnotes,
            comments,
            notes,
        })
    }

    /// The header or footer parts that show anything by the reading's own rule: rendered text or a
    /// picture.
    fn shown_story_parts<A: PartSource>(
        &mut self,
        archive: &mut A,
        parts: &[String],
        header: bool,
        notes: &mut Vec<String>,
    ) -> Vec<String> {
        let mut shown = Vec::new();
        for part in parts {
            let xml = match archive.read(part) {
                Entry::Bytes(bytes) => bytes,
                Entry::Missing => continue,
                Entry::Unreadable => {
                    notes.push(archive.unreadable_note(part));
                    continue;
                }
            };
            self.word.enter_story_part(archive, part);
            let StoryRead {
                rendered,
                shown: visible,
                ..
            } = self.word.read_story_part(&xml, header);
            let ok = rendered.is_ok();
            self.word.finish_walk(part, ok);
            if visible {
                shown.push(part.clone());
            }
        }
        shown
    }

    /// The note or comment definitions the reading shows in `part`, in the reading's own order.
    fn shown_definitions<A: PartSource>(
        &mut self,
        archive: &mut A,
        part: &str,
        kind: NoteKind,
        notes: &mut Vec<String>,
    ) -> Vec<(String, (usize, usize))> {
        let xml = match archive.read(part) {
            Entry::Bytes(bytes) => bytes,
            Entry::Missing => return Vec::new(),
            Entry::Unreadable => {
                notes.push(archive.unreadable_note(part));
                return Vec::new();
            }
        };
        self.word.enter_story_part(archive, part);
        let ok = self.word.definitions_part(xml.as_slice(), kind).is_ok();
        self.word.finish_walk(part, ok);
        self.ordered_definition_spans(kind)
            .into_iter()
            .map(|span| (part.to_string(), (span.start, span.end)))
            .collect()
    }

    /// The definition spans of `kind` the reading shows, ordered as its `note_blocks` orders them:
    /// by the reading's own number order, with a comment's replies following their parent.
    fn ordered_definition_spans(&self, kind: NoteKind) -> Vec<DefinitionSpan> {
        let mut spans: Vec<DefinitionSpan> = self
            .word
            .definition_spans
            .iter()
            .filter(|span| span.kind == kind)
            .cloned()
            .collect();
        let numbers = &self.word.notes(kind).numbers;
        spans.sort_by_key(|span| {
            numbers
                .get(&span.id)
                .map_or(usize::MAX, |(_, order)| *order)
        });
        if kind != NoteKind::Comment {
            return spans;
        }
        comment_order_indices(
            spans.iter().map(|span| span.para_id.as_deref()),
            &self.word.comment_para_parents,
        )
        .into_iter()
        .map(|index| spans[index].clone())
        .collect()
    }

    /// The revision identities handed out so far.
    #[must_use]
    pub(crate) fn revision_total(&self) -> usize {
        self.word.revisions.next
    }

    /// Each shown comment definition's id, under its one-based position among the reading's shown
    /// comments.
    #[must_use]
    pub(crate) fn comment_numbers(&self) -> HashMap<String, usize> {
        self.ordered_definition_spans(NoteKind::Comment)
            .into_iter()
            .enumerate()
            .map(|(index, span)| (span.id, index + 1))
            .collect()
    }
}

/// A table being read: the rows already rendered, the geometry of the row being read, and the
/// vertical merges reaching into it.
#[derive(Default)]
struct Table {
    rows: Vec<String>,
    number: usize,
    /// The column count, widened by the widest column covered.
    columns: usize,
    /// The `w:tblGrid/w:gridCol` children, at most [`max_table_columns`]: the declared grid
    /// decides nothing but the label.
    grid: usize,
    column: usize,
    /// The vertical merges started in the row before: origin row and column, and the span they
    /// cover.
    previous_merges: Vec<(usize, usize, usize)>,
    /// The vertical merges started in the row being read.
    next_merges: Vec<(usize, usize, usize)>,
    cells: Vec<String>,
    row_marks: Vec<Mark>,
    hmerge: Option<usize>,
    format_revised: Option<usize>,
    /// The parts a cell of this table delivered: a chart or diagram a cell holds is described where
    /// the table prints, unless the cell is a merge continuation.
    described: Vec<String>,
    /// The table style the table names, or the document's default table style.
    style: Option<String>,
    /// The look flags `w:tblLook` states.
    look: crate::support::TableLook,
    /// The table's own row and column band sizes.
    row_band: Option<usize>,
    col_band: Option<usize>,
    /// The table's geometry, read ahead when its style states conditional hidden regions so a cell
    /// knows which regions apply to it.
    shape: Option<TableShape>,
}

/// The table's total rows and columns, and the vertical merge each merged cell belongs to.
#[derive(Clone, Default)]
struct TableShape {
    rows: usize,
    columns: usize,
    /// The origin row and total row span of each cell in a vertical merge, by its (row, column).
    merges: HashMap<(usize, usize), (usize, usize)>,
}

/// The cell place a table style's conditional regions resolve against.
#[derive(Clone, Copy)]
struct TableCellContext {
    row: usize,
    row_span: usize,
    col: usize,
    col_span: usize,
    rows: usize,
    columns: usize,
    look: crate::support::TableLook,
    row_band: usize,
    col_band: usize,
}

/// The geometry a look-ahead scan reads: total rows and columns, and the vertical merge each
/// merged cell belongs to, with the renderer's start-column-and-span matching.
#[derive(Default)]
struct ShapeScan {
    tbl_depth: usize,
    rows: usize,
    grid: usize,
    max_columns: usize,
    row_cursor: usize,
    row_max: usize,
    in_row_props: bool,
    in_cell: bool,
    in_cell_props: bool,
    cell_col: usize,
    cell_span: usize,
    cell_vmerge: Option<Merge>,
    skip_depth: usize,
    previous_merges: Vec<(usize, usize, usize)>,
    next_merges: Vec<(usize, usize, usize)>,
    spans: HashMap<(usize, usize), usize>,
    cells: HashMap<(usize, usize), (usize, usize)>,
}

impl ShapeScan {
    fn open_row(&mut self) {
        self.rows += 1;
        self.row_cursor = 0;
        self.row_max = 0;
        self.in_row_props = false;
        self.next_merges.clear();
    }

    fn close_row(&mut self) {
        self.max_columns = self.max_columns.max(self.row_max);
        self.row_cursor = 0;
        self.row_max = 0;
        self.in_row_props = false;
        self.previous_merges = std::mem::take(&mut self.next_merges);
    }

    fn open_cell(&mut self) {
        self.in_cell = true;
        self.in_cell_props = false;
        self.cell_col = self.row_cursor;
        self.cell_span = 1;
        self.cell_vmerge = None;
    }

    fn close_cell(&mut self) {
        if !self.in_cell {
            return;
        }
        let row = self.rows.saturating_sub(1);
        let col = self.cell_col;
        let span = self.cell_span.max(1).min(max_table_columns());
        match self.cell_vmerge {
            Some(Merge::Restart) => {
                self.spans.insert((row, col), 1);
                self.cells.insert((row, col), (row, col));
                self.next_merges.push((row, col, span));
            }
            Some(Merge::Continue) => {
                if let Some((origin_row, origin_col, _)) = self
                    .previous_merges
                    .iter()
                    .find(|(_, origin_col, origin_span)| *origin_col == col && *origin_span == span)
                    .copied()
                {
                    *self.spans.entry((origin_row, origin_col)).or_insert(1) += 1;
                    self.cells.insert((row, col), (origin_row, origin_col));
                    self.next_merges.push((origin_row, origin_col, span));
                }
            }
            None | Some(Merge::None) => {}
        }
        self.row_cursor = self.row_cursor.saturating_add(span);
        self.row_max = self.row_max.max(self.row_cursor);
        self.in_cell = false;
        self.in_cell_props = false;
        self.cell_span = 1;
        self.cell_vmerge = None;
    }

    fn empty_row(&mut self) {
        self.open_row();
        self.close_row();
    }

    fn set_grid_before(&mut self, elem: &Elem) {
        let skipped = elem
            .attr("w:val")
            .and_then(|value| value.trim().parse::<usize>().ok())
            .unwrap_or(0);
        self.row_cursor = self
            .row_cursor
            .saturating_add(skipped)
            .min(max_table_columns().saturating_sub(1));
    }

    fn set_cell_span(&mut self, elem: &Elem) {
        self.cell_span = elem
            .attr("w:val")
            .and_then(|value| value.trim().parse::<usize>().ok())
            .unwrap_or(1)
            .clamp(1, max_table_columns());
    }

    fn set_vmerge(&mut self, elem: &Elem) {
        self.cell_vmerge = Some(if elem.attr("w:val") == Some("restart") {
            Merge::Restart
        } else {
            Merge::Continue
        });
    }

    fn finish(self) -> TableShape {
        let mut merges = HashMap::new();
        for (key, (origin_row, origin_col)) in self.cells {
            let span = self
                .spans
                .get(&(origin_row, origin_col))
                .copied()
                .unwrap_or(1);
            merges.insert(key, (origin_row, span));
        }
        TableShape {
            rows: self.rows,
            columns: self
                .grid
                .max(self.max_columns)
                .max(1)
                .min(max_table_columns()),
            merges,
        }
    }
}

/// The total rows and columns of the table open around `reader`, and its vertical merges: a clone
/// of the reader walks to the table's end without disturbing the main walk.
#[expect(
    clippy::too_many_lines,
    reason = "one look-ahead walk of a table's rows, cells, properties and skipped columns"
)]
fn table_shape(reader: &Xml<'_>, scopes: &Scopes) -> TableShape {
    let mut scan = reader.clone();
    let mut scan_scopes = scopes.clone();
    let mut buffer = Vec::new();
    let mut state = ShapeScan {
        tbl_depth: 1,
        ..ShapeScan::default()
    };
    loop {
        match step(&mut scan, &mut buffer) {
            Step::Event(event) => {
                let fault = scan_scopes.advance(&event);
                match &event {
                    Event::Start(start) => {
                        let elem = Elem::of(start, &scan_scopes, 0, 0);
                        if state.skip_depth > 0 {
                            state.skip_depth += 1;
                        } else if elem.in_namespace("w") && is_property_change(&elem.name) {
                            state.skip_depth = 1;
                        } else if elem.in_namespace("w") {
                            match elem.name.as_str() {
                                "tbl" => state.tbl_depth += 1,
                                "tr" if state.tbl_depth == 1 => state.open_row(),
                                "trPr" if state.tbl_depth == 1 => state.in_row_props = true,
                                "tc" if state.tbl_depth == 1 => state.open_cell(),
                                "tcPr" if state.tbl_depth == 1 && state.in_cell => {
                                    state.in_cell_props = true;
                                }
                                "gridBefore" if state.tbl_depth == 1 && state.in_row_props => {
                                    state.set_grid_before(&elem);
                                }
                                "gridSpan" if state.tbl_depth == 1 && state.in_cell_props => {
                                    state.set_cell_span(&elem);
                                }
                                "vMerge" if state.tbl_depth == 1 && state.in_cell_props => {
                                    state.set_vmerge(&elem);
                                }
                                "gridCol" if state.tbl_depth == 1 => state.grid += 1,
                                _ => {}
                            }
                        }
                    }
                    Event::Empty(start) => {
                        let elem = Elem::of(start, &scan_scopes, 0, 0);
                        if state.skip_depth == 0
                            && fault.is_ok()
                            && elem.in_namespace("w")
                            && !is_property_change(&elem.name)
                        {
                            match elem.name.as_str() {
                                "tr" if state.tbl_depth == 1 => state.empty_row(),
                                "tc" if state.tbl_depth == 1 => {
                                    state.open_cell();
                                    state.close_cell();
                                }
                                "gridBefore" if state.tbl_depth == 1 && state.in_row_props => {
                                    state.set_grid_before(&elem);
                                }
                                "gridSpan" if state.tbl_depth == 1 && state.in_cell_props => {
                                    state.set_cell_span(&elem);
                                }
                                "vMerge" if state.tbl_depth == 1 && state.in_cell_props => {
                                    state.set_vmerge(&elem);
                                }
                                "gridCol" if state.tbl_depth == 1 => state.grid += 1,
                                _ => {}
                            }
                        }
                    }
                    Event::End(end) => {
                        let namespace = scan_scopes.namespace(end.name().as_ref());
                        let local = end.local_name();
                        if state.skip_depth > 0 {
                            state.skip_depth -= 1;
                            buffer.clear();
                            continue;
                        }
                        if namespace == Some("w") {
                            if state.tbl_depth == 1 {
                                match local.as_ref() {
                                    "trPr" => state.in_row_props = false,
                                    "tcPr" => state.in_cell_props = false,
                                    "tc" => state.close_cell(),
                                    "tr" => state.close_row(),
                                    "tbl" => break,
                                    _ => {}
                                }
                            } else if local.as_ref() == "tbl" {
                                state.tbl_depth = state.tbl_depth.saturating_sub(1);
                            }
                        }
                    }
                    Event::Eof => break,
                    _ => {}
                }
            }
            Step::Cut | Step::Malformed(_) => break,
            Step::LostChunk => {}
        }
        buffer.clear();
    }
    state.finish()
}

impl Table {
    /// Place the cell that just closed: annotate it, advance the running column, and leave the
    /// row's vertical merge state for the row below.
    fn place(&mut self, cell: Cell, rendered: &Sink) {
        let row = self.rows.len() + 1;
        // One cell's span was clamped where it was read, but a row's cells add up: the running
        // column is document-controlled arithmetic too, so the range is clamped here — never past
        // [`max_table_columns`].
        let column = cell.column.min(max_table_columns());
        let span = cell.span.max(1).min(max_table_columns() + 1 - column);
        // A continuation is not a value of its own: it names the cell whose value it carries,
        // and that value is not repeated.
        let mut holds_value = true;
        let mut origin: Option<(usize, usize)> = None;
        match cell.merge {
            Merge::Restart => {
                self.next_merges.push((row, column, span));
            }
            Merge::Continue => {
                if let Some((origin_row, origin_column, _)) = self
                    .previous_merges
                    .iter()
                    .find(|(_, start, width)| *start == column && *width == span)
                    .copied()
                {
                    origin = Some((origin_row, origin_column));
                    self.next_merges.push((origin_row, origin_column, span));
                }
                holds_value = origin.is_none();
            }
            Merge::None => match cell.hmerge {
                Merge::Restart => self.hmerge = Some(column),
                Merge::Continue => {
                    origin = self.hmerge.map(|origin| (row, origin));
                    holds_value = origin.is_none();
                }
                Merge::None => {}
            },
        }
        // The annotations read in one fixed order, whatever order the properties raising them
        // were written in: the merge a cell continues, the columns it spans, then its own marks.
        let mut notes: Vec<String> = Vec::new();
        if let Some((origin_row, origin_column)) = origin {
            notes.push(cell_annotation(
                "table_cell_part_of",
                &[
                    ("r", &origin_row.to_string()),
                    ("c", &origin_column.to_string()),
                ],
            ));
        }
        if span > 1 {
            notes.push(cell_annotation(
                "table_cell_spans",
                &[
                    ("a", &column.to_string()),
                    ("b", &(column + span - 1).to_string()),
                ],
            ));
        }
        let mut marks = cell.marks;
        marks.sort();
        marks.dedup();
        notes.extend(marks.iter().map(|mark| mark.text()));
        // A row is one line, so a cell's own line ends are spelled as spaces. A continuation
        // shows no value, and so none of the parts that value's content names either.
        let value = if holds_value {
            self.described.extend(rendered.described.iter().cloned());
            rendered.text.trim().replace('\n', " ")
        } else {
            String::new()
        };
        let token = cell_token(column, &value, &notes);
        self.cells.push(token);
        self.column = column + span;
        self.columns = self.columns.max(column + span - 1);
    }
}

/// A revision a table's row or one of its cells carries, in the fixed order a line's annotations
/// read in.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
enum Mark {
    Inserted(usize),
    Deleted(usize),
    MergeRevised(usize),
    FormatRevised(usize),
}

impl Mark {
    fn text(self) -> String {
        let (key, id) = match self {
            Self::Inserted(id) => ("docx_mark_inserted", id),
            Self::Deleted(id) => ("docx_mark_deleted", id),
            Self::MergeRevised(id) => ("docx_mark_merge_revised", id),
            Self::FormatRevised(id) => ("docx_mark_formatting_revised", id),
        };
        note(key, &[("n", &id.to_string())])
    }
}

/// The cell being read.
#[derive(Default)]
struct Cell {
    column: usize,
    /// The column span, from `w:tcPr/w:gridSpan`, at most [`max_table_columns`].
    span: usize,
    merge: Merge,
    /// `w:tcPr/w:hMerge`, the Transitional schema's horizontal merge: Word 2003 XML writes it
    /// where the later output writes `w:gridSpan`.
    hmerge: Merge,
    marks: Vec<Mark>,
}

/// A merge state, vertical or horizontal: `w:vMerge w:val="restart"` opens a merge, and a bare
/// `w:vMerge` continues the one above — the transitional `w:hMerge` reads the same way.
#[derive(Default, Clone, Copy, PartialEq, Eq)]
enum Merge {
    #[default]
    None,
    Restart,
    Continue,
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum NoteKind {
    Footnote,
    Endnote,
    Comment,
}

impl NoteKind {
    pub(crate) fn element(self) -> &'static str {
        match self {
            Self::Footnote => "footnote",
            Self::Endnote => "endnote",
            Self::Comment => "comment",
        }
    }

    fn label(self) -> &'static str {
        match self {
            Self::Footnote => mark("word_footnote"),
            Self::Endnote => mark("word_endnote"),
            Self::Comment => mark("word_comment"),
        }
    }

    /// The kind's own word: the one inside a reference marker, and the name its shared entry is
    /// keyed by (see [`crate::vocabulary::docx_peripheral_part`]).
    fn marker(self) -> &'static str {
        match self {
            Self::Footnote => mark("docx_note_kind_footnote"),
            Self::Endnote => mark("docx_note_kind_endnote"),
            Self::Comment => mark("docx_note_kind_comment"),
        }
    }
}

/// The part holding one kind of notes: the one the relationship list names by type, or the
/// conventional name the kind's shared entry carries.
fn notes_part(rels: &[Relationship], kind: NoteKind) -> String {
    let entry = crate::vocabulary::docx_peripheral_part(kind.marker());
    let conventional = entry
        .part
        .as_deref()
        .expect("a note kind's shared entry names its conventional part");
    related_part(
        rels,
        DOCX_BASE,
        |kind| kind.ends_with(&entry.rel),
        conventional,
    )
}

/// The document's default footnote and endnote numbering, from `w:footnotePr`/`w:endnotePr` in
/// `word/settings.xml`.
fn settings_numbering(xml: &[u8]) -> (NoteNumbering, NoteNumbering) {
    let mut footnotes = NoteNumbering::new(true);
    let mut endnotes = NoteNumbering::new(false);
    let mut reader = Reader::from_reader(xml);
    let mut buffer = Vec::new();
    let mut scopes = Scopes::new();
    let mut walk = Ending::default();
    let mut open: Option<(NoteKind, usize)> = None;
    loop {
        match event(&mut reader, &mut buffer, &mut scopes, &mut walk) {
            Ev::Start(elem) => {
                if let Some((kind, depth)) = open.as_mut() {
                    *depth += 1;
                    let numbering = match kind {
                        NoteKind::Footnote => &mut footnotes,
                        NoteKind::Endnote => &mut endnotes,
                        NoteKind::Comment => continue,
                    };
                    numbering.apply(&elem.name, elem.attr("w:val"));
                } else if elem.in_namespace("w") && elem.name == "footnotePr" {
                    open = Some((NoteKind::Footnote, 0));
                } else if elem.in_namespace("w") && elem.name == "endnotePr" {
                    open = Some((NoteKind::Endnote, 0));
                }
            }
            Ev::Empty(elem) => {
                if let Some((kind, _)) = open.as_ref() {
                    let numbering = match kind {
                        NoteKind::Footnote => &mut footnotes,
                        NoteKind::Endnote => &mut endnotes,
                        NoteKind::Comment => continue,
                    };
                    numbering.apply(&elem.name, elem.attr("w:val"));
                }
            }
            Ev::End { .. } => {
                if let Some((_, depth)) = open.as_mut() {
                    if *depth == 0 {
                        open = None;
                    } else {
                        *depth -= 1;
                    }
                }
            }
            Ev::Eof | Ev::Fault(_) => break,
            Ev::Text(_) | Ev::Skip => {}
        }
        buffer.clear();
    }
    (footnotes, endnotes)
}

/// One section's note properties: its footnote and endnote overrides, and whether the section
/// starts a page (a `nextPage`, `oddPage` or `evenPage` section, the default when it states no
/// type).
#[derive(Clone)]
struct SectionNoteProps {
    footnote: NoteOverrides,
    endnote: NoteOverrides,
    new_page: bool,
}

impl Default for SectionNoteProps {
    fn default() -> Self {
        Self {
            footnote: NoteOverrides::default(),
            endnote: NoteOverrides::default(),
            new_page: true,
        }
    }
}

/// Whether a section's `w:type` starts a page: only `continuous` and `nextColumn` do not.
fn section_new_page(elem: &Elem) -> bool {
    !matches!(
        elem.attr("w:val").map(str::trim),
        Some("continuous" | "nextColumn")
    )
}

/// Each `w:sectPr` of the body in document order, with the `w:footnotePr` and `w:endnotePr`
/// properties it states.
fn section_note_props(xml: &[u8]) -> Vec<SectionNoteProps> {
    let mut sections: Vec<SectionNoteProps> = Vec::new();
    let mut reader = Reader::from_reader(xml);
    let mut buffer = Vec::new();
    let mut scopes = Scopes::new();
    let mut walk = Ending::default();
    let mut depth = 0usize;
    let mut section: Option<usize> = None;
    let mut note: Option<(NoteKind, usize)> = None;
    // A `w:sectPr` inside a text box or a property-change copy is not a section the walk reads:
    // the scan skips it too and later sections keep their own properties.
    let mut text_box: Option<usize> = None;
    let mut change: Option<usize> = None;
    loop {
        match event(&mut reader, &mut buffer, &mut scopes, &mut walk) {
            Ev::Start(elem) => {
                depth += 1;
                if change.is_none() {
                    if text_box.is_none() && elem.in_namespace("w") && elem.name == "txbxContent" {
                        text_box = Some(depth);
                    } else if elem.in_namespace("w") && is_property_change(&elem.name) {
                        change = Some(depth);
                    } else if let Some((kind, at)) = note
                        && depth == at + 1
                        && elem.in_namespace("w")
                    {
                        apply_section_override(&mut sections, kind, &elem);
                    } else if let Some(at) = section
                        && depth == at + 1
                        && elem.in_namespace("w")
                    {
                        match elem.name.as_str() {
                            "footnotePr" => note = Some((NoteKind::Footnote, depth)),
                            "endnotePr" => note = Some((NoteKind::Endnote, depth)),
                            "type" => set_section_type(&mut sections, &elem),
                            _ => {}
                        }
                    } else if text_box.is_none()
                        && section.is_none()
                        && elem.in_namespace("w")
                        && elem.name == "sectPr"
                    {
                        sections.push(SectionNoteProps::default());
                        section = Some(depth);
                    }
                }
            }
            Ev::Empty(elem) => {
                if change.is_none() {
                    let at = depth + 1;
                    if let Some((kind, note_depth)) = note
                        && at == note_depth + 1
                        && elem.in_namespace("w")
                    {
                        apply_section_override(&mut sections, kind, &elem);
                    } else if let Some(section_depth) = section
                        && at == section_depth + 1
                        && elem.in_namespace("w")
                    {
                        if elem.name == "type" {
                            set_section_type(&mut sections, &elem);
                        }
                    } else if text_box.is_none()
                        && section.is_none()
                        && elem.in_namespace("w")
                        && elem.name == "sectPr"
                    {
                        sections.push(SectionNoteProps::default());
                    }
                }
            }
            Ev::End { .. } => {
                if change.is_some_and(|at| at == depth) {
                    change = None;
                }
                if note.is_some_and(|(_, at)| at == depth) {
                    note = None;
                }
                if section.is_some_and(|at| at == depth) {
                    section = None;
                }
                if text_box.is_some_and(|at| at == depth) {
                    text_box = None;
                }
                depth = depth.saturating_sub(1);
            }
            Ev::Eof | Ev::Fault(_) => break,
            Ev::Text(_) | Ev::Skip => {}
        }
        buffer.clear();
    }
    sections
}

/// Record the `w:type` of the section being scanned.
fn set_section_type(sections: &mut [SectionNoteProps], elem: &Elem) {
    if let Some(props) = sections.last_mut() {
        props.new_page = section_new_page(elem);
    }
}

/// Apply one `w:footnotePr`/`w:endnotePr` child to the section being scanned.
fn apply_section_override(sections: &mut [SectionNoteProps], kind: NoteKind, elem: &Elem) {
    let Some(props) = sections.last_mut() else {
        return;
    };
    let overrides = match kind {
        NoteKind::Footnote => &mut props.footnote,
        NoteKind::Endnote => &mut props.endnote,
        NoteKind::Comment => return,
    };
    overrides.apply_element(&elem.name, elem.attr("w:val"));
}

/// The comment replies `word/commentsExtended.xml` states, by the paragraph id of the reply and
/// the paragraph id of the comment it answers.
fn comment_para_parents<A: PartSource>(
    rels: &[Relationship],
    archive: &mut A,
    notes: &mut Vec<String>,
) -> HashMap<String, String> {
    let part = related_part(
        rels,
        DOCX_BASE,
        |kind| kind.ends_with("/commentsExtended"),
        "word/commentsExtended.xml",
    );
    let Some(xml) = archive.read(&part).bytes() else {
        return HashMap::new();
    };
    comment_para_parents_from_xml(&xml, &part, notes)
}

/// The comment reply parents an extended comments part states.
fn comment_para_parents_from_xml(
    xml: &[u8],
    part: &str,
    notes: &mut Vec<String>,
) -> HashMap<String, String> {
    match crate::support::scan_names_in_checked(
        xml,
        part,
        &["w15"],
        "commentEx",
        |scopes, event| {
            let paragraph_id = crate::support::attr(scopes, event, "w15:paraId")?;
            let parent = crate::support::attr(scopes, event, "w15:paraIdParent");
            Some((paragraph_id, parent))
        },
    ) {
        Ok((entries, lines)) => {
            notes.extend(lines);
            entries
                .into_iter()
                .filter_map(|(para, parent)| parent.map(|parent| (para, parent)))
                .collect()
        }
        Err(line) => {
            notes.push(line);
            HashMap::new()
        }
    }
}

/// One notes part: the definitions it holds, the numbering its references
/// assigned, and the ids it defines at all.
#[derive(Default)]
struct Notes {
    /// The part's definitions, in part order, once rendered.
    defs: Vec<Definition>,
    /// The ids this part defines, with the entries the walk skips left out, so
    /// a reference to one of those can say `?`.
    defined: HashSet<String>,
    /// Definition id -> the text it is numbered with and the order it was assigned in.
    numbers: HashMap<String, (String, usize)>,
    /// The ids a reference named, as opposed to a definition alone.
    referenced: HashSet<String>,
    /// The next free counter value in the current section.
    next: i64,
    /// The next assignment order, which keeps definitions in reference then part order however
    /// a restart rule makes their numbers repeat.
    order: usize,
    /// The part the definitions live in, read up front for the ids it defines
    /// and again, after the body, for the definitions themselves.
    part: String,
}

impl Notes {
    /// Note the ids `part` defines, so a reference in the body can say `?` and
    /// be numbered; the definitions themselves are read after the body.
    fn load<A: PartSource>(kind: NoteKind, part: &str, archive: &mut A, start: i64) -> Self {
        let mut notes = Self {
            part: part.to_owned(),
            next: start,
            ..Self::default()
        };
        if let Some(xml) = archive.read(part).bytes() {
            notes.defined = definition_ids(&xml, kind).into_iter().collect();
        }
        notes
    }

    /// The number `id` is displayed under at a reference: the one it already
    /// has, or the next free one. `None` when the part defines no such entry, so
    /// a reference to nothing can say `?`.
    fn reference(&mut self, id: &str, numbering: &NoteNumbering) -> Option<String> {
        if !self.defined.contains(id) {
            return None;
        }
        self.referenced.insert(id.to_owned());
        Some(self.number(id, numbering).0)
    }

    /// The number `id` is displayed under, assigning the next free one when it
    /// has none yet — a definition nothing references is numbered in part order.
    fn number(&mut self, id: &str, numbering: &NoteNumbering) -> (String, usize) {
        if let Some(number) = self.numbers.get(id) {
            return number.clone();
        }
        let display = numbering.text(self.next);
        self.next = self.next.saturating_add(1);
        let order = self.order;
        self.order += 1;
        self.numbers.insert(id.to_owned(), (display.clone(), order));
        (display, order)
    }

    /// Restart the counter at the section boundary.
    fn reset(&mut self, numbering: &NoteNumbering) {
        self.next = numbering.start;
    }

    /// Forget the definitions and numbers a walk assigned, keeping the ids the part defines.
    fn reset_walk(&mut self, start: i64) {
        self.defs.clear();
        self.numbers.clear();
        self.referenced.clear();
        self.next = start;
        self.order = 0;
    }
}

/// One `w:footnote`/`w:endnote`/`w:comment`, rendered and numbered.
struct Definition {
    id: String,
    /// `w:author`, which only comments carry.
    author: Option<String>,
    text: String,
    number: String,
    /// The order the definition was numbered in: reference order, then part order.
    order: usize,
    /// The `w14:paraId` of the comment's own paragraph, which names its reply parent.
    para_id: Option<String>,
}

/// Whether a definition survives into the report: a note's type must be absent
/// or `normal` (a note part's separator entries are not text), and its id must
/// not be negative.
fn keeps_definition(kind: NoteKind, id: &str, type_attr: Option<&str>) -> bool {
    if kind == NoteKind::Comment {
        return crate::numbering::keeps_comment_id(id);
    }
    crate::numbering::keeps_note_definition(id, type_attr)
}

/// The spans of the note or comment definitions a notes part keeps, by the reading's own rule.
#[cfg(test)]
pub(crate) fn kept_definition_spans(xml_text: &str, kind: NoteKind) -> Vec<(usize, usize)> {
    let mut archive = crate::package::EmptyArchive;
    let mut session = AddressSession::new(&mut archive, &[]);
    session.kept_definitions(xml_text.as_bytes(), kind)
}

/// The picture spans of `xml` with an explicit relationship map, for tests that walk a fragment.
#[cfg(test)]
pub(crate) fn picture_spans_with_rels(
    xml: &str,
    rels: &HashMap<String, String>,
    kind: AddressPart,
) -> Vec<PictureSpan> {
    let mut archive = crate::package::EmptyArchive;
    let mut session = AddressSession::new(&mut archive, &[]);
    session.word.rel_targets = rels.clone();
    session.word.base = DOCX_BASE.to_owned();
    match kind {
        AddressPart::Body | AddressPart::HeaderFooter => {
            let _ = session.word.read_part(xml.as_bytes(), false);
        }
        AddressPart::Definitions(kind) => {
            let _ = session.walk_definitions_part(xml.as_bytes(), kind);
        }
    }
    std::mem::take(&mut session.word.picture_spans)
}

/// The ids a notes part defines, with the entries the walk skips left out.
///
/// A hole in the part is named by the walk that reads its definitions, which reads the same bytes:
/// this scan has no part to name ([`scan_names_in`]).
fn definition_ids(xml: &[u8], kind: NoteKind) -> Vec<String> {
    scan_names_in(xml, &["w"], kind.element(), |scopes, event| {
        let id = crate::numbering::note_id(&attr(scopes, event, "w:id")?);
        let type_attr = attr(scopes, event, "w:type");
        keeps_definition(kind, &id, type_attr.as_deref()).then_some(id)
    })
    .map_or_default(|(ids, _)| ids)
}

/// A header or footer part the body references, with every variant that named it.
struct PartRef {
    part: String,
    /// The variants that named the part, in the order they named it.
    labels: Vec<&'static str>,
}

/// The parts one kind of reference named: the parts in the order they were
/// first named, and where each of them sits. A package is free to name a part
/// a million times, so a naming costs one lookup rather than a scan of
/// everything named before it.
#[derive(Default)]
struct PartRefs {
    parts: Vec<PartRef>,
    /// A part's position in [`Self::parts`].
    index: HashMap<String, usize>,
}

impl PartRefs {
    /// Note that `part` was named under `label`: once, however many times it
    /// was named, with every variant that named it.
    fn record(&mut self, part: String, label: &'static str) {
        if let Some(&position) = self.index.get(&part) {
            let labels = &mut self.parts[position].labels;
            if !labels.contains(&label) {
                labels.push(label);
            }
            return;
        }
        self.index.insert(part.clone(), self.parts.len());
        self.parts.push(PartRef {
            part,
            labels: vec![label],
        });
    }
}

/// The package's styles part: what each style says about itself, read once so a
/// paragraph's `w:pStyle` resolves to a heading through its `w:basedOn` chain and a run's
/// `w:rStyle` to hidden text.
#[derive(Default)]
struct Styles {
    /// Style id -> the style's head: its outline level, its name, the style
    /// it is based on and whether it states hidden text.
    defs: HashMap<String, StyleDef>,
    /// The document default `w:docDefaults/w:rPrDefault/w:rPr/w:vanish`.
    default_vanish: Option<bool>,
    /// The document default `w:docDefaults/w:rPrDefault/w:rPr/w:rFonts` symbol-face statement.
    default_symbol_face: Option<FaceStatement>,
    /// The paragraph style a paragraph that names none is drawn in.
    default_paragraph: Option<String>,
    /// The table style a table that names none is drawn in.
    default_table: Option<String>,
}

/// The parts of one `w:style` that name a heading or hidden text.
#[derive(Default)]
struct StyleDef {
    /// The `w:pPr/w:outlineLvl` the style states, clamped to 0..=9.
    outline: Option<usize>,
    /// The `w:name` the style carries.
    name: Option<String>,
    /// The `w:basedOn` style id the chain continues through.
    based_on: Option<String>,
    /// Whether the style is a paragraph style, the only kind [`Styles::level`] reads.
    paragraph: bool,
    /// Whether the style is a table style.
    table: bool,
    /// Whether the style is the default of its type.
    default: bool,
    /// The style's own `w:rPr/w:vanish`, when it states one.
    vanish: Option<bool>,
    /// The style's own `w:rPr/w:rFonts` symbol-face statement.
    symbol_face: Option<FaceStatement>,
    /// The hidden state each `w:tblStylePr` region states, by its `w:type`.
    regions: HashMap<String, Option<bool>>,
    /// The symbol-face statement each `w:tblStylePr` region states.
    symbol_regions: HashMap<String, FaceStatement>,
    /// The table style's row and column band sizes.
    row_band: Option<usize>,
    col_band: Option<usize>,
}

impl Styles {
    /// Read the styles part the body's relationships name, or the conventional one. A part
    /// that is missing or is not a stylesheet is empty by design: a paragraph then reads as its
    /// own outline level or style id says, so a package that lost its styles reads as a
    /// document without headings rather than as one that could not be read.
    ///
    /// A part cut short delivers the styles it reached and the cut is named with the part; one that is
    /// present but not readable XML is named with what stopped its walk; a missing part is not named.
    fn load<A: PartSource>(
        rels: &[Relationship],
        archive: &mut A,
        notes: &mut Vec<String>,
    ) -> Self {
        let part = related_part(
            rels,
            DOCX_BASE,
            |kind| kind.ends_with(REL_STYLES),
            DOCX_STYLES_PART,
        );
        match archive.read(&part) {
            Entry::Bytes(xml) => match Self::parse(&xml) {
                Ok((styles, walk)) => {
                    walk.report(notes, &part);
                    styles
                }
                Err(fault) => {
                    crate::support::note_fault(notes, &part, &fault);
                    Self::default()
                }
            },
            Entry::Missing | Entry::Unreadable => Self::default(),
        }
    }

    /// Parse a styles part: one scan that keeps the style it is inside and
    /// collects each style as it closes.
    ///
    /// # Errors
    ///
    /// The part is not readable XML, with the fault the reader found, or it nests past the depth
    /// bound: either way the walk stops and the caller names the part. A part cut short answers the
    /// styles it reached and says so, so the caller can name the cut with the part; so does one
    /// holding a chunk that is not valid UTF-8, whose styles around it are read.
    fn parse(xml: &[u8]) -> Result<(Self, Ending), crate::names::Fault> {
        let mut styles = Self::default();
        let mut scan = StyleScan::default();
        let mut reader = Reader::from_reader(xml);
        let mut buffer = Vec::new();
        let mut scopes = Scopes::new();
        let mut walk = Ending::default();
        loop {
            let event = match step(&mut reader, &mut buffer) {
                Step::Event(event) => event,
                Step::LostChunk => {
                    walk.lost_chunk = true;
                    continue;
                }
                // A part cut inside a tag is a cut: the styles it reached are delivered, as they are
                // for a part that ends at an element boundary.
                Step::Cut => {
                    walk.cut = true;
                    styles.default_vanish = scan.default_vanish;
                    styles.default_symbol_face = scan.default_symbol_face;
                    return Ok((styles, walk));
                }
                Step::Malformed(reason) => {
                    return Err(crate::names::Fault::Malformed(reason));
                }
            };
            scopes.advance(&event)?;
            if let Some(closed) = scan.note(&event, &scopes) {
                if closed.1.default {
                    if closed.1.paragraph {
                        styles.default_paragraph = Some(closed.0.clone());
                    } else if closed.1.table {
                        styles.default_table = Some(closed.0.clone());
                    }
                }
                styles.defs.insert(closed.0, closed.1);
            }
            if matches!(event, Event::Eof) {
                break;
            }
            buffer.clear();
        }
        if crate::support::cut_short(false, &scopes, walk.lost_chunk) {
            walk.cut = true;
        }
        styles.default_vanish = scan.default_vanish;
        styles.default_symbol_face = scan.default_symbol_face;
        Ok((styles, walk))
    }

    /// The heading level `style` names: what the style itself states — the
    /// outline level it carries, its name, its own id — else what the style it is
    /// based on states, up to [`max_style_chain`]. An id the package does not
    /// define still names a heading through its own spelling (`Heading1`, with no
    /// styles part at all).
    fn level(&self, style: Option<&str>) -> Option<usize> {
        let mut id = style?;
        for _ in 0..max_style_chain() {
            let Some(style) = self.defs.get(id) else {
                return heading_name_level(id);
            };
            if !style.paragraph {
                return None;
            }
            if let Some(outline) = style.outline {
                return outline_heading(outline);
            }
            if let Some(level) = style.name.as_deref().and_then(heading_name_level) {
                return Some(level);
            }
            if let Some(level) = heading_name_level(id) {
                return Some(level);
            }
            id = style.based_on.as_deref()?;
        }
        None
    }

    /// The hidden state a run inherits: the character, paragraph and table style levels combine by
    /// the format's toggle rule (the effective value is true when an odd number of levels state
    /// true), and the document default stands where no level states the property. A style's own
    /// `w:basedOn` chain is one level, whose nearest statement wins.
    fn vanish(
        &self,
        run_style: Option<&str>,
        para_style: Option<&str>,
        table_style: Option<&str>,
        table_cell: Option<TableCellContext>,
    ) -> bool {
        let levels = [
            self.table_vanish(table_style, table_cell),
            self.chain_vanish(para_style.or(self.default_paragraph.as_deref())),
            self.chain_vanish(run_style),
        ];
        let mut stated = false;
        let mut hidden = false;
        for level in levels.into_iter().flatten() {
            stated = true;
            hidden ^= level;
        }
        if stated {
            hidden
        } else {
            self.default_vanish.unwrap_or(false)
        }
    }

    /// The hidden state `style` states through its `w:basedOn` chain, up to [`max_style_chain`].
    fn chain_vanish(&self, style: Option<&str>) -> Option<bool> {
        self.chain_value(style, |style| style.vanish.as_ref())
    }

    /// The hidden state a table style's chain states: its whole-table properties and region, then
    /// the conditional regions the cell's place enables, based-on first.
    fn table_vanish(&self, style: Option<&str>, cell: Option<TableCellContext>) -> Option<bool> {
        self.table_value(
            style,
            cell,
            |def| def.vanish.as_ref(),
            |def, region| def.regions.get(region).and_then(Option::as_ref),
        )
    }

    /// The legacy symbol face a run inherits: its character style chain, then its paragraph style
    /// chain (or the default paragraph style), then its table style chain, then the document
    /// default. An ordinary `w:rFonts` in an earlier layer stops a symbol face below it.
    fn symbol_face(
        &self,
        run_style: Option<&str>,
        para_style: Option<&str>,
        table_style: Option<&str>,
        table_cell: Option<TableCellContext>,
    ) -> Option<String> {
        match self
            .chain_symbol_face(run_style)
            .or_else(|| self.chain_symbol_face(para_style.or(self.default_paragraph.as_deref())))
            .or_else(|| self.table_symbol_face(table_style, table_cell))
            .or_else(|| self.default_symbol_face.clone())?
        {
            FaceStatement::Symbol(face) => Some(face),
            FaceStatement::Ordinary => None,
        }
    }

    /// The symbol-face statement `style` states through its `w:basedOn` chain.
    fn chain_symbol_face(&self, style: Option<&str>) -> Option<FaceStatement> {
        self.chain_value(style, |style| style.symbol_face.as_ref())
    }

    /// The symbol-face statement a table style's chain states: its whole-table properties and
    /// region, then the conditional regions the cell's place enables, based-on first.
    fn table_symbol_face(
        &self,
        style: Option<&str>,
        cell: Option<TableCellContext>,
    ) -> Option<FaceStatement> {
        self.table_value(
            style,
            cell,
            |def| def.symbol_face.as_ref(),
            |def, region| def.symbol_regions.get(region),
        )
    }

    /// The first value `pick` states along `style`'s `w:basedOn` chain.
    fn chain_value<T: Clone>(
        &self,
        style: Option<&str>,
        pick: impl Fn(&StyleDef) -> Option<&T>,
    ) -> Option<T> {
        let mut id = style?;
        for _ in 0..max_style_chain() {
            let style = self.defs.get(id)?;
            if let Some(value) = pick(style) {
                return Some(value.clone());
            }
            id = style.based_on.as_deref()?;
        }
        None
    }

    /// The last value a table style chain states through its whole-table properties, region, and
    /// the conditional regions the cell's place enables, based-on first.
    fn table_value<T: Clone>(
        &self,
        style: Option<&str>,
        cell: Option<TableCellContext>,
        own: impl for<'a> Fn(&'a StyleDef) -> Option<&'a T>,
        region: impl for<'a, 'b> Fn(&'a StyleDef, &'b str) -> Option<&'a T>,
    ) -> Option<T> {
        let chain = self.table_chain(style);
        let mut value = None;
        for def in &chain {
            if let Some(stated) = own(def) {
                value = Some(stated.clone());
            }
            if let Some(stated) = region(def, "wholeTable") {
                value = Some(stated.clone());
            }
        }
        if let Some(cell) = cell {
            for enabled in crate::support::conditional_regions(
                cell.look,
                cell.row,
                cell.row_span,
                cell.col,
                cell.col_span,
                cell.rows,
                cell.columns,
                cell.row_band,
                cell.col_band,
            ) {
                for def in &chain {
                    if let Some(stated) = region(def, enabled) {
                        value = Some(stated.clone());
                    }
                }
            }
        }
        value
    }

    /// The table style's `basedOn` chain, based-on first.
    fn table_chain(&self, style: Option<&str>) -> Vec<&StyleDef> {
        let mut ids: Vec<&str> = Vec::new();
        let mut id = style;
        for _ in 0..max_style_chain() {
            let Some(current) = id else {
                break;
            };
            let Some(def) = self.defs.get(current) else {
                break;
            };
            if !def.table || ids.contains(&current) {
                break;
            }
            ids.push(current);
            id = def.based_on.as_deref();
        }
        ids.into_iter()
            .rev()
            .filter_map(|id| self.defs.get(id))
            .collect()
    }

    /// Whether a table style states any conditional region's hidden state.
    fn table_has_conditional_vanish(&self, style: Option<&str>) -> bool {
        self.table_chain(style).iter().any(|def| {
            def.regions
                .iter()
                .any(|(region, value)| region != "wholeTable" && value.is_some())
        })
    }

    /// The row and column band sizes a table style's chain states, based-on first.
    fn table_bands(&self, style: Option<&str>) -> (Option<usize>, Option<usize>) {
        let mut row_band = None;
        let mut col_band = None;
        for def in self.table_chain(style) {
            if def.row_band.is_some() {
                row_band = def.row_band;
            }
            if def.col_band.is_some() {
                col_band = def.col_band;
            }
        }
        (row_band, col_band)
    }
}

/// The state a styles-part scan is inside: the style it opened, its definition
/// as the part states it, and which of its own property containers are open (an
/// outline level under a run's properties is no heading, and a paragraph mark's
/// `w:pPr/w:rPr/w:vanish` is no run's).
#[expect(
    clippy::struct_excessive_bools,
    reason = "each flag states one enclosing element of the styles part"
)]
#[derive(Default)]
struct StyleScan {
    current: Option<(String, StyleDef)>,
    paragraph_props: bool,
    table_props: bool,
    run_props: bool,
    region: Option<String>,
    defaults: bool,
    default_rpr_default: bool,
    default_run_props: bool,
    default_vanish: Option<bool>,
    default_symbol_face: Option<FaceStatement>,
}

impl StyleScan {
    /// Note one event of the styles part, returning the style a close completed.
    fn note(&mut self, event: &Event, scopes: &Scopes) -> Option<(String, StyleDef)> {
        match event {
            Event::Start(event) => self.element(&Elem::of(event, scopes, 0, 0), false),
            Event::Empty(event) => self.element(&Elem::of(event, scopes, 0, 0), true),
            Event::End(event) => match (
                scopes.namespace(event.name().as_ref()),
                event.local_name().as_ref(),
            ) {
                (Some("w"), "pPr") => {
                    self.paragraph_props = false;
                    None
                }
                (Some("w"), "tblPr") => {
                    self.table_props = false;
                    None
                }
                (Some("w"), "rPr") => {
                    self.run_props = false;
                    self.default_run_props = false;
                    None
                }
                (Some("w"), "rPrDefault") => {
                    self.default_rpr_default = false;
                    None
                }
                (Some("w"), "docDefaults") => {
                    self.defaults = false;
                    None
                }
                (Some("w"), "tblStylePr") => {
                    self.region = None;
                    self.run_props = false;
                    None
                }
                (Some("w"), "style") => {
                    self.paragraph_props = false;
                    self.table_props = false;
                    self.run_props = false;
                    self.region = None;
                    self.current.take()
                }
                _ => None,
            },
            _ => None,
        }
    }

    /// Note one element: what a style states about itself, and where its own
    /// properties begin. `Some` when the element is a style that closed itself. An element in a
    /// namespace the vocabulary does not state states nothing about a style, whatever its name.
    #[expect(
        clippy::too_many_lines,
        reason = "one match arm per style element in a single styles-part walk"
    )]
    fn element(&mut self, elem: &Elem, empty: bool) -> Option<(String, StyleDef)> {
        if !elem.in_namespace("w") {
            return None;
        }
        match elem.name.as_str() {
            "style" => {
                // Paragraph, character and table styles are the ones a paragraph, run or table
                // can name.
                let kind = elem.attr("w:type").map_or("paragraph", str::trim);
                let accepted = matches!(kind, "paragraph" | "character" | "table");
                self.current = elem
                    .attr("w:styleId")
                    .map(str::trim)
                    .filter(|id| !id.is_empty() && accepted)
                    .map(|id| {
                        (
                            id.to_owned(),
                            StyleDef {
                                paragraph: kind == "paragraph",
                                table: kind == "table",
                                default: matches!(elem.attr("w:default"), Some("1" | "true")),
                                ..StyleDef::default()
                            },
                        )
                    });
                if empty {
                    return self.current.take();
                }
            }
            "tblStylePr"
                if !empty && self.current.as_ref().is_some_and(|(_, style)| style.table) =>
            {
                self.region = elem.attr("w:type").map(|region| match region {
                    "wholeTbl" => "wholeTable".to_owned(),
                    other => other.to_owned(),
                });
            }
            "docDefaults" if !empty => self.defaults = true,
            "rPrDefault" if !empty && self.defaults => self.default_rpr_default = true,
            "pPr" if !empty => self.paragraph_props = self.current.is_some(),
            "tblPr"
                if !empty
                    && self.current.as_ref().is_some_and(|(_, style)| style.table)
                    && self.region.is_none() =>
            {
                self.table_props = true;
            }
            "tblStyleRowBandSize" if self.table_props => {
                if let Some((_, style)) = self.current.as_mut() {
                    style.row_band = band_size(elem);
                }
            }
            "tblStyleColBandSize" if self.table_props => {
                if let Some((_, style)) = self.current.as_mut() {
                    style.col_band = band_size(elem);
                }
            }
            "rPr" if !empty => {
                if self.default_rpr_default {
                    self.default_run_props = true;
                } else if self.current.is_some() && !self.paragraph_props {
                    self.run_props = true;
                }
            }
            "rFonts" if self.default_run_props => {
                if let Some(stated) = rfonts_symbol_face(elem) {
                    self.default_symbol_face = Some(stated);
                }
            }
            "rFonts" if self.run_props => {
                if let Some(stated) = rfonts_symbol_face(elem)
                    && let Some((_, style)) = self.current.as_mut()
                {
                    if let Some(region) = &self.region {
                        style.symbol_regions.insert(region.clone(), stated);
                    } else {
                        style.symbol_face = Some(stated);
                    }
                }
            }
            // The two statements only count inside the style's own properties.
            "outlineLvl" if self.paragraph_props => {
                if let Some((_, style)) = self.current.as_mut() {
                    style.outline = outline_level(elem);
                }
            }
            "vanish" if self.default_run_props => {
                self.default_vanish = Some(on_stated(elem));
            }
            "vanish" if self.run_props => {
                if let Some((_, style)) = self.current.as_mut() {
                    if let Some(region) = &self.region {
                        style.regions.insert(region.clone(), Some(on_stated(elem)));
                    } else {
                        style.vanish = Some(on_stated(elem));
                    }
                }
            }
            "name" => {
                if let Some((_, style)) = self.current.as_mut() {
                    style.name = style_value(elem);
                }
            }
            "basedOn" => {
                if let Some((_, style)) = self.current.as_mut() {
                    style.based_on = style_value(elem);
                }
            }
            _ => {}
        }
        None
    }
}

/// The symbol-face statement a `w:rFonts` makes: `None` when it states no face at all.
fn rfonts_symbol_face(elem: &Elem) -> Option<FaceStatement> {
    crate::symbols::rfonts_statement(|name| elem.attr(name))
}

/// The level a `w:outlineLvl` states, clamped to the schema's 0..=9 — where 9 is
/// body text. A value that is no number states nothing rather than reading as the
/// first level.
fn outline_level(elem: &Elem) -> Option<usize> {
    elem.attr("w:val")
        .and_then(|value| value.trim().parse().ok())
        .map(|value: usize| value.min(9))
}

/// A table style's band size: a positive `w:val`, or none when unstated.
fn band_size(elem: &Elem) -> Option<usize> {
    elem.attr("w:val")
        .and_then(|value| value.trim().parse().ok())
        .filter(|value: &usize| *value > 0)
}

/// The heading level an outline value states, or `None` for the schema's
/// body-text value (9): the paragraph is no heading, whatever its style says.
fn outline_heading(outline: usize) -> Option<usize> {
    (outline < 9).then_some(outline + 1)
}

/// Whether an ST_OnOff element (`w:vanish`, `w:pageBreakBefore`) states on: only `0`, `false` and
/// `off` state it is not, as the writer's own reader reads the same token.
fn on_stated(elem: &Elem) -> bool {
    !matches!(elem.attr("w:val"), Some("0" | "false" | "off"))
}

/// The trimmed, non-empty `w:val` a `w:name`/`w:basedOn` carries.
fn style_value(elem: &Elem) -> Option<String> {
    elem.attr("w:val")
        .map(str::trim)
        .filter(|value| !value.is_empty())
        .map(str::to_owned)
}

/// The level a heading name states: `heading` (ASCII-case-insensitive), optional
/// spaces, then the number 1..=9.
fn heading_name_level(text: &str) -> Option<usize> {
    let trimmed = text.trim();
    let (head, tail) = trimmed.split_at_checked("heading".len())?;
    if !head.eq_ignore_ascii_case("heading") {
        return None;
    }
    let level = tail.trim_start_matches(' ').parse().ok()?;
    (1..=9).contains(&level).then_some(level)
}

/// One open complex field.
#[derive(Default)]
struct Field {
    /// The instruction pieces collected so far.
    instr: String,
    /// Whether the instruction has not been reported yet — i.e. the field is
    /// still between its `begin` and its `separate`, where its content is the
    /// instruction and not text.
    pending: bool,
    /// The text held back while the field is pending, released by
    /// `Word::close_field` when the field turns out to have no `separate`.
    held: String,
}

/// The marker for a field: `[field PAGE]`. Runs split an instruction mid-token, so it is folded
/// and capped by [`field_mark_value`]: the instruction is document-controlled, so it is never
/// collapsed in full first.
fn field_marker(instruction: &str) -> String {
    let capped = field_mark_value(instruction, max_field_instruction_chars());
    if capped.is_empty() {
        mark("field_empty").to_owned()
    } else {
        note("field", &[("instruction", &capped)])
    }
}

/// The tracked changes a document carries, for its summary line and the identity of each revision.
/// One revision element's byte span and identity, for a writer that resolves it.
#[derive(Clone, Copy)]
pub(crate) struct RevisionAddress {
    /// The byte offset of the element's opening `<`.
    pub(crate) start: usize,
    /// The byte offset just past the element's opening tag.
    pub(crate) open_end: usize,
    /// The byte offset just past the element's closing tag, or past its opening tag when empty.
    pub(crate) end: usize,
    /// The byte offset of the element's closing tag, when it has one.
    pub(crate) close_at: Option<usize>,
    /// Whether the element was written self-closing.
    pub(crate) self_closing: bool,
    /// The revision's conventional element name.
    pub(crate) name: &'static str,
    /// What resolving the revision does to its content.
    pub(crate) kind: RevisionKind,
    /// The identity the reading prints; `0` for a move range end, which shares its start's.
    pub(crate) identity: usize,
}

/// A WordprocessingML container the reading walk entered, with the byte span it covered.
#[derive(Clone, Copy)]
pub(crate) struct ContainerAddress {
    pub(crate) kind: ContainerKind,
    pub(crate) start: usize,
    pub(crate) open_end: usize,
    pub(crate) end: usize,
    pub(crate) close_at: Option<usize>,
    pub(crate) self_closing: bool,
    /// The index of the enclosing collected container in this part's address list, when there is
    /// one.
    pub(crate) parent: Option<usize>,
    /// The opening-tag offset of the element's immediate XML parent, collected or not.
    pub(crate) xml_parent: Option<usize>,
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum ContainerKind {
    Paragraph,
    Run,
    Row,
    Cell,
    ParagraphProperties,
    RunProperties,
    RowProperties,
    CellProperties,
    TableProperties,
    TablePropertiesException,
    TableGrid,
    SectionProperties,
}

impl ContainerKind {
    fn of(local: &str) -> Option<Self> {
        Some(match local {
            "p" => Self::Paragraph,
            "r" => Self::Run,
            "tr" => Self::Row,
            "tc" => Self::Cell,
            "pPr" => Self::ParagraphProperties,
            "rPr" => Self::RunProperties,
            "trPr" => Self::RowProperties,
            "tcPr" => Self::CellProperties,
            "tblPr" => Self::TableProperties,
            "tblPrEx" => Self::TablePropertiesException,
            "tblGrid" => Self::TableGrid,
            "sectPr" => Self::SectionProperties,
            _ => return None,
        })
    }
}

/// One move range the reading walk paired: the two markers it matched, the content they bracket
/// and whether the reading wrapped and counted that content as a move half.
#[derive(Clone, Copy)]
pub(crate) struct MoveRangeAddress {
    pub(crate) identity: usize,
    pub(crate) half: MoveHalf,
    pub(crate) start_span: (usize, usize),
    pub(crate) end_span: Option<(usize, usize)>,
    pub(crate) content_start: usize,
    pub(crate) content_end: usize,
    pub(crate) counted: bool,
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum MoveHalf {
    From,
    To,
}

/// One note or comment definition the reading shows, with its byte span.
#[derive(Clone)]
pub(crate) struct DefinitionSpan {
    kind: NoteKind,
    id: String,
    para_id: Option<String>,
    start: usize,
    end: usize,
}

/// One comment definition the reading walk's definitions pass accepted, with its byte span.
#[derive(Clone)]
pub(crate) struct CommentSpan {
    pub(crate) id: String,
    pub(crate) author: Option<String>,
    pub(crate) para_id: Option<String>,
    pub(crate) start: usize,
    pub(crate) open_end: usize,
    pub(crate) end: usize,
    pub(crate) close_at: Option<usize>,
    pub(crate) self_closing: bool,
}

/// One part's addressing data: the reading walk's own spans for revisions, containers, paired
/// move ranges and comment definitions.
#[derive(Default)]
pub(crate) struct PartAddresses {
    pub(crate) revisions: Vec<RevisionAddress>,
    pub(crate) containers: Vec<ContainerAddress>,
    pub(crate) moves: Vec<MoveRangeAddress>,
    pub(crate) comments: Vec<CommentSpan>,
    pub(crate) tally: RevisionCounts,
}

/// The revisions one walked part carries, counted by the reading walk's own rule.
#[derive(Clone, Copy, Default)]
pub(crate) struct RevisionCounts {
    pub(crate) insertions: usize,
    pub(crate) deletions: usize,
    pub(crate) moves: usize,
    pub(crate) formatting: usize,
}

/// How a revision resolves.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum RevisionKind {
    Insertion,
    Deletion,
    Move,
    Formatting,
}

#[derive(Default)]
struct Revisions {
    /// One tally per kind of change.
    tallies: Tallies,
    /// The `w:author` of each revision, in document order, deduplicated: the
    /// list and the set share one allocation per author.
    authors: Vec<Rc<str>>,
    /// The authors already in [`Self::authors`], so a package with a revision
    /// per author does not scan them all for each revision it records.
    seen_authors: HashSet<Rc<str>>,
    /// The last identity handed out; the next revision takes the value after it.
    next: usize,
    /// The identity of the revision element most recently recorded.
    last: Option<usize>,
    /// The state that gives the two halves of one move a single identity.
    moves: MoveState,
    /// The revision elements logged for a writer, in walk order.
    addresses: Vec<RevisionAddress>,
    /// The WordprocessingML containers the walk entered, with their byte spans.
    containers: Vec<ContainerAddress>,
    /// The move ranges the walk paired, with their byte spans.
    move_addresses: Vec<MoveRangeAddress>,
}

/// Move pairing state: which range markers and wrappers belong to one move.
#[derive(Clone, Default)]
struct MoveState {
    /// Range identities by the `w:name` a range start states.
    named: HashMap<String, usize>,
    /// Nameless range starts waiting for their other half.
    pending_from_ranges: Vec<usize>,
    pending_to_ranges: Vec<usize>,
    /// Wrappers outside any range, waiting for their other half.
    pending_from_wrappers: Vec<usize>,
    pending_to_wrappers: Vec<usize>,
    /// Open range starts in the part, by `w:id`: which half and which move.
    open: HashMap<String, (bool, usize)>,
}

/// Wrap the text from `range.start` to `end` in the move half's markers, answering the length of
/// the opening marker inserted, or `None` when the range holds no text or already holds a wrapper.
fn wrap_move_range(range: &MoveRange, sink: &mut Sink, end: usize) -> Option<usize> {
    let identity = range.identity?;
    let n = identity.to_string();
    let (open_key, close_key) = if range.to {
        ("docx_moved_here_open", "docx_moved_here_close")
    } else {
        ("docx_moved_away_open", "docx_moved_away_close")
    };
    let open = note(open_key, &[("n", &n)]);
    let close = note(close_key, &[("n", &n)]);
    let segment = sink.text.get(range.start..end)?;
    if segment.trim().is_empty() || has_move_wrapper(segment) {
        return None;
    }
    sink.text.insert_str(range.start, &open);
    let close_at = sink.text.len() - usize::from(sink.text.ends_with('\n'));
    sink.text.insert_str(close_at, &close);
    Some(open.len())
}

/// Whether a segment already carries a move wrapper, so an outer range does not wrap it again.
fn has_move_wrapper(segment: &str) -> bool {
    ["docx_moved_away_open", "docx_moved_here_open"]
        .into_iter()
        .any(|key| {
            let template = mark(key);
            let prefix = template
                .split_once("{n}")
                .map_or(template, |(head, _)| head);
            segment.contains(prefix)
        })
}

/// Count one move range half and remember its author.
fn tally_move_range(counting: bool, revisions: &mut Revisions, range: &MoveRange) {
    if !counting {
        return;
    }
    revisions.author(range.author.as_deref());
    if range.to {
        revisions.tallies.move_to_ranges += 1;
    } else {
        revisions.tallies.move_from_ranges += 1;
    }
}

/// One open move range marker: the sink and offset its content starts at, which half of the move
/// it marks and the author it names.
struct MoveRange {
    to: bool,
    depth: usize,
    start: usize,
    start_span: (usize, usize),
    content_start: usize,
    author: Option<String>,
    identity: Option<usize>,
}

/// One tally per kind of tracked change.
#[derive(Clone, Copy, Default)]
struct Tallies {
    insertions: usize,
    deletions: usize,
    /// The `w:moveTo` elements seen.
    moved_here: usize,
    /// The `w:moveFrom` elements seen.
    moved_away: usize,
    /// The `w:moveFromRangeStart` elements seen: Word brackets every move with
    /// one pair of range marks, so this is the move count itself rather than a
    /// count of the marks inside it.
    move_ranges: usize,
    /// The move halves a range marker brackets with no `w:moveFrom`/`w:moveTo` wrapper inside it.
    move_from_ranges: usize,
    move_to_ranges: usize,
    formatting: usize,
}

impl Tallies {
    /// The counts gained since `before`, field by field, so the move rule is applied once to the
    /// part's own delta.
    fn since(self, before: Self) -> Self {
        Self {
            insertions: self.insertions.saturating_sub(before.insertions),
            deletions: self.deletions.saturating_sub(before.deletions),
            moved_here: self.moved_here.saturating_sub(before.moved_here),
            moved_away: self.moved_away.saturating_sub(before.moved_away),
            move_ranges: self.move_ranges.saturating_sub(before.move_ranges),
            move_from_ranges: self
                .move_from_ranges
                .saturating_sub(before.move_from_ranges),
            move_to_ranges: self.move_to_ranges.saturating_sub(before.move_to_ranges),
            formatting: self.formatting.saturating_sub(before.formatting),
        }
    }

    /// The move count: one moved range is one move, whatever marks it carries. A producer
    /// that brackets a move with no range marks leaves the content marks to count instead,
    /// and `w:moveTo` decides it where `w:moveFrom` is only the fallback. The tally covers
    /// the whole document.
    fn moves(&self) -> usize {
        crate::support::moves_tally(
            self.moved_here,
            self.moved_away,
            self.move_ranges,
            self.move_from_ranges,
            self.move_to_ranges,
        )
    }
}

/// Where a copy of an `mc:AlternateContent` may have to give its revisions
/// back: the tallies are values, the authors are only ever appended, and the
/// move pairing state is small, so a discarded copy costs a checkpoint rather
/// than a copy of the accumulator.
#[derive(Clone)]
struct RevisionsMark {
    tallies: Tallies,
    authors: usize,
    next: usize,
    last: Option<usize>,
    moves: MoveState,
    addresses: usize,
    containers: usize,
    move_addresses: usize,
}

/// The property-change elements: each holds the properties that applied before
/// a revision of the thing whose container it sits in. They are named one by
/// one rather than matched by their `Change` suffix, which also catches
/// `w:numberingChange` — a list-numbering change, which this reader leaves
/// alone like the rest of list numbering.
fn is_property_change(name: &str) -> bool {
    property_change_props(name).is_some()
}

/// The properties element a property-change element restores on reject.
pub(crate) fn property_change_props(name: &str) -> Option<&'static str> {
    let local = name.rsplit_once(':').map_or(name, |(_, local)| local);
    Some(match local {
        "rPrChange" => "w:rPr",
        "pPrChange" => "w:pPr",
        "tblPrChange" => "w:tblPr",
        "tblPrExChange" => "w:tblPrEx",
        "tblGridChange" => "w:tblGrid",
        "trPrChange" => "w:trPr",
        "tcPrChange" => "w:tcPr",
        "sectPrChange" => "w:sectPr",
        _ => return None,
    })
}

fn revision_name(name: &str) -> Option<&'static str> {
    match name {
        "ins" => Some("w:ins"),
        "del" => Some("w:del"),
        "moveTo" => Some("w:moveTo"),
        "moveFrom" => Some("w:moveFrom"),
        "moveFromRangeStart" => Some("w:moveFromRangeStart"),
        "moveFromRangeEnd" => Some("w:moveFromRangeEnd"),
        "moveToRangeStart" => Some("w:moveToRangeStart"),
        "moveToRangeEnd" => Some("w:moveToRangeEnd"),
        "cellIns" => Some("w:cellIns"),
        "cellDel" => Some("w:cellDel"),
        "cellMerge" => Some("w:cellMerge"),
        "rPrChange" => Some("w:rPrChange"),
        "pPrChange" => Some("w:pPrChange"),
        "tblPrChange" => Some("w:tblPrChange"),
        "tblPrExChange" => Some("w:tblPrExChange"),
        "tblGridChange" => Some("w:tblGridChange"),
        "trPrChange" => Some("w:trPrChange"),
        "tcPrChange" => Some("w:tcPrChange"),
        "sectPrChange" => Some("w:sectPrChange"),
        _ => None,
    }
}

fn revision_kind(name: &str) -> RevisionKind {
    if matches!(name, "ins" | "cellIns") {
        RevisionKind::Insertion
    } else if matches!(name, "del" | "cellDel") {
        RevisionKind::Deletion
    } else if matches!(
        name,
        "moveTo"
            | "moveFrom"
            | "moveFromRangeStart"
            | "moveFromRangeEnd"
            | "moveToRangeStart"
            | "moveToRangeEnd"
    ) {
        RevisionKind::Move
    } else {
        RevisionKind::Formatting
    }
}

impl Revisions {
    /// Count one element when it is a revision, give it an identity and remember who made it;
    /// answers the address-log index when `collect` is set and the element was logged.
    fn record(&mut self, elem: &Elem, counting: bool, collect: bool) -> Option<usize> {
        self.last = None;
        if !counting || !elem.in_namespace("w") {
            return None;
        }
        let name = elem.name.as_str();
        let conventional = revision_name(name)?;
        let id = match conventional {
            "w:ins" | "w:cellIns" => {
                self.tallies.insertions += 1;
                self.allocate()
            }
            "w:del" | "w:cellDel" => {
                self.tallies.deletions += 1;
                self.allocate()
            }
            "w:moveTo" | "w:moveFrom" => {
                if conventional == "w:moveTo" {
                    self.tallies.moved_here += 1;
                } else {
                    self.tallies.moved_away += 1;
                }
                self.move_wrapper(conventional == "w:moveTo")
            }
            "w:moveFromRangeStart" | "w:moveToRangeStart" => {
                if conventional == "w:moveFromRangeStart" {
                    self.tallies.move_ranges += 1;
                }
                self.move_range_start(conventional == "w:moveToRangeStart", elem)
            }
            "w:moveFromRangeEnd" | "w:moveToRangeEnd" => {
                if let Some(id) = elem.attr("w:id") {
                    self.moves.open.remove(id);
                }
                return self.log(elem, conventional, revision_kind(name), 0, collect);
            }
            "w:cellMerge" => {
                self.tallies.formatting += 1;
                self.allocate()
            }
            _ if is_property_change(name) => {
                self.tallies.formatting += 1;
                self.allocate()
            }
            _ => return None,
        };
        self.author(elem.attr("w:author"));
        self.last = Some(id);
        self.log(elem, conventional, revision_kind(name), id, collect)
    }

    fn log(
        &mut self,
        elem: &Elem,
        name: &'static str,
        kind: RevisionKind,
        identity: usize,
        collect: bool,
    ) -> Option<usize> {
        if !collect {
            return None;
        }
        self.addresses.push(RevisionAddress {
            start: elem.start,
            open_end: elem.open_end,
            end: elem.open_end,
            close_at: None,
            self_closing: false,
            name,
            kind,
            identity,
        });
        Some(self.addresses.len().saturating_sub(1))
    }

    /// The identity of the revision element most recently recorded.
    fn last_identity(&self) -> Option<usize> {
        self.last
    }

    /// The next revision identity.
    fn allocate(&mut self) -> usize {
        self.next += 1;
        self.next
    }

    /// Forget the moves a part read: a move never spans two stories.
    fn reset_moves(&mut self) {
        self.moves = MoveState::default();
    }

    /// The identity of one half of a move wrapper: the range it sits in, or the other wrapper by
    /// order.
    fn move_wrapper(&mut self, to: bool) -> usize {
        let open = self
            .moves
            .open
            .values()
            .filter(|(open_to, _)| *open_to == to)
            .map(|(_, id)| *id)
            .max()
            .or_else(|| self.moves.open.values().map(|(_, id)| *id).max());
        if let Some(id) = open {
            return id;
        }
        let paired = if to {
            self.moves.pending_from_wrappers.pop()
        } else {
            self.moves.pending_to_wrappers.pop()
        };
        if let Some(id) = paired {
            return id;
        }
        let id = self.allocate();
        if to {
            self.moves.pending_to_wrappers.push(id);
        } else {
            self.moves.pending_from_wrappers.push(id);
        }
        id
    }

    /// The identity of one half of a move range pair: the other half by `w:name` when stated,
    /// else by order.
    fn move_range_start(&mut self, to: bool, elem: &Elem) -> usize {
        let name = elem
            .attr("w:name")
            .map(str::trim)
            .filter(|name| !name.is_empty());
        let id = if let Some(name) = name {
            if let Some(&id) = self.moves.named.get(name) {
                id
            } else {
                let id = self.allocate();
                self.moves.named.insert(name.to_owned(), id);
                id
            }
        } else {
            let paired = if to {
                self.moves.pending_from_ranges.pop()
            } else {
                self.moves.pending_to_ranges.pop()
            };
            if let Some(id) = paired {
                id
            } else {
                let id = self.allocate();
                if to {
                    self.moves.pending_to_ranges.push(id);
                } else {
                    self.moves.pending_from_ranges.push(id);
                }
                id
            }
        };
        if let Some(range_id) = elem.attr("w:id") {
            self.moves.open.insert(range_id.to_owned(), (to, id));
        }
        id
    }

    /// Remember the author a revision names, once.
    fn author(&mut self, author: Option<&str>) {
        // The set is asked before anything is allocated: a revision repeating an
        // author costs a lookup, and only a new one is allocated — once, shared
        // by the list and the set.
        let Some(author) = author.map(str::trim).filter(|author| !author.is_empty()) else {
            return;
        };
        if self.seen_authors.contains(author) {
            return;
        }
        let author: Rc<str> = Rc::from(author);
        self.seen_authors.insert(Rc::clone(&author));
        self.authors.push(author);
    }

    /// A checkpoint a copy of an `mc:AlternateContent` can be rolled back to.
    fn mark(&self) -> RevisionsMark {
        RevisionsMark {
            tallies: self.tallies,
            authors: self.authors.len(),
            next: self.next,
            last: self.last,
            moves: self.moves.clone(),
            addresses: self.addresses.len(),
            containers: self.containers.len(),
            move_addresses: self.move_addresses.len(),
        }
    }

    /// Undo what was recorded since `mark`: the revisions of a copy the walk
    /// did not keep are not the document's.
    fn rollback(&mut self, mark: &RevisionsMark) {
        self.rollback_keeping_containers(mark);
        self.containers.truncate(mark.containers);
    }

    /// Undo revisions since `mark` while keeping the container spans recorded in between.
    fn rollback_keeping_containers(&mut self, mark: &RevisionsMark) {
        self.tallies = mark.tallies;
        self.next = mark.next;
        self.last = mark.last;
        self.moves = mark.moves.clone();
        self.addresses.truncate(mark.addresses);
        self.move_addresses.truncate(mark.move_addresses);
        for author in self.authors.drain(mark.authors..) {
            self.seen_authors.remove(&author);
        }
    }
}

/// `[footnote 1]`, `[comment 2 ends]`, `[comment ?]`: the kind, the numbered
/// reference (or `?` for a reference the part does not define) and a suffix.
fn note_marker(kind: &str, number: Option<&str>, suffix: &str) -> String {
    let (key, n) = match suffix {
        " starts" => (
            "docx_comment_reference_starts",
            number.map_or_else(|| "?".to_owned(), str::to_owned),
        ),
        " ends" => (
            "docx_comment_reference_ends",
            number.map_or_else(|| "?".to_owned(), str::to_owned),
        ),
        _ => match number {
            Some(number) => ("docx_note_reference", number.to_owned()),
            None => ("docx_note_reference_unknown", String::new()),
        },
    };
    note(key, &[("kind", kind), ("n", &n)])
}

/// Whether a rendered copy produced nothing at all: the walk then reads the copy
/// beside it instead.
fn renders_nothing(sink: Option<&Sink>) -> bool {
    sink.is_none_or(|sink| sink.text.trim().is_empty())
}

/// A property element's numeric attribute value, `0` when absent or unreadable
/// and at most `max`: the value is document-controlled, so it never decides how
/// much the walk allocates.
fn numeric_attr(elem: &Elem, max: usize) -> usize {
    elem.attr("w:val")
        .and_then(|value| value.parse().ok())
        .unwrap_or(0)
        .min(max)
}

/// Extract the readable content and the embedded images of a `.docx`/`.docm`
/// ZIP package.
#[must_use]
pub(crate) fn convert_docx(bytes: &[u8], out_dir: &Path) -> DocOutcome {
    let Ok(mut archive) = Package::open(bytes) else {
        return unreadable(Family::Docx);
    };
    let out_dir_existed = out_dir.exists();
    let outcome = convert_docx_package(&mut archive, out_dir);
    if let Some(error) = archive.fault() {
        discard_artifacts(&outcome, out_dir, out_dir_existed);
        return bound_unreadable(Family::Docx, error);
    }
    outcome
}

/// [`convert_docx`] over a package already opened under both bounds.
fn convert_docx_package<R: Read + Seek>(archive: &mut Package<R>, out_dir: &Path) -> DocOutcome {
    let Some(body_xml) = archive
        .read(DOCX_BODY_PART)
        .unwrap_or(Entry::Unreadable)
        .bytes()
    else {
        return unreadable(Family::Docx);
    };
    // A package that names no parts conventionally has no headers and no notes, so a relationship
    // list that declares nothing costs nothing but those; one whose walk stopped on a fault is named
    // with the part and the fault rather than passed off as a list that names nothing.
    let mut notes = Vec::new();
    let rels = relationships_noted(archive, DOCX_RELS_PART, &mut notes).or_default();

    let charts = chart::read_charts(archive, DOCX_CHARTS_PREFIX, false);
    let vector = super::VectorTexts::load(archive, DOCX_MEDIA_PREFIX);
    let mut word = Word::new(&rels, archive, charts, notes, vector);
    let Some(body) = word.body(&body_xml) else {
        return match word.fault() {
            Some(reason) => malformed(DOCX_BODY_PART, reason),
            None => unreadable(Family::Docx),
        };
    };
    // The body's bytes are done with: the peripheral parts are read one at a
    // time from here, so nothing large stays resident beside them.
    drop(body_xml);
    // The peripheral parts are read before the summary is built: a revision in a
    // header or a footnote is a revision of the document too.
    let blocks = word.extra_sections(archive);

    let mut notes = word.part_notes().to_vec();
    let description = super::description(archive, &mut notes);
    let mut sections: Vec<String> = Vec::new();
    if let Some(summary) = word.revision_summary() {
        // The summary leads, with a blank line after it.
        sections.push(format!("{summary}\n"));
    }
    let body = body.trim();
    if !body.is_empty() {
        sections.push(body.to_owned());
    }
    sections.extend(blocks);
    ensure_out_dir(out_dir);

    let mut unshown = unopened_parts(
        archive,
        DOCX_CHARTS_PREFIX,
        Some(DOCX_DIAGRAMS_PREFIX),
        DOCX_EMBEDDINGS_PREFIX,
        None, // a Word package has no chart sheets
        &word.described,
        &word.named_objects,
        &mut notes,
    );
    let mut skipped = SkippedImages::default();
    let (images, statements) = deliver_pictures(
        archive,
        &word.vector,
        &word.pictures,
        out_dir,
        &mut skipped,
        &mut unshown,
        &mut notes,
    );
    if let Some(block) = pictures::block(&statements) {
        sections.push(block);
    }
    let page_text = !sections.is_empty();
    if let Some(description) = description {
        sections.insert(0, description);
    }
    let text = sections.join("\n").trim().to_owned();
    notes.extend(skipped.notes());
    DocOutcome::text(text, images, notes, unshown).with_page_text(page_text)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::reading::ooxml::test_fixtures::{COLUMN_CHART, DOCX_BODY, zip_fixture};

    /// The namespaces a Word part is written with: the body's own, the relationship one, the
    /// markup-compatibility and VML ones, and the drawing, chart, diagram and math ones a picture,
    /// a chart or an equation needs.
    const NAMESPACES: &str = concat!(
        r#"xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main" "#,
        r#"xmlns:r="http://schemas.openxmlformats.org/officeDocument/2006/relationships" "#,
        r#"xmlns:mc="http://schemas.openxmlformats.org/markup-compatibility/2006" "#,
        r#"xmlns:wps="http://schemas.microsoft.com/office/word/2010/wordprocessingShape" "#,
        r#"xmlns:v="urn:schemas-microsoft-com:vml" "#,
        r#"xmlns:wp="http://schemas.openxmlformats.org/drawingml/2006/wordprocessingDrawing" "#,
        r#"xmlns:a="http://schemas.openxmlformats.org/drawingml/2006/main" "#,
        r#"xmlns:c="http://schemas.openxmlformats.org/drawingml/2006/chart" "#,
        r#"xmlns:dgm="http://schemas.openxmlformats.org/drawingml/2006/diagram" "#,
        r#"xmlns:cx="http://schemas.microsoft.com/office/drawing/2014/chartex" "#,
        r#"xmlns:m="http://schemas.openxmlformats.org/officeDocument/2006/math""#,
    );

    /// A `word/document.xml` part around `body`.
    fn document(body: &str) -> String {
        format!("<w:document {NAMESPACES}><w:body>{body}</w:body></w:document>")
    }

    /// A `word/_rels/document.xml.rels` part around `entries`.
    fn rels(entries: &str) -> String {
        format!(
            "<Relationships xmlns=\"http://schemas.openxmlformats.org/package/2006/relationships\">{entries}</Relationships>"
        )
    }

    /// A relationship entry of the usual shape.
    fn rel(id: &str, kind: &str, target: &str) -> String {
        let base = "http://schemas.openxmlformats.org/officeDocument/2006/relationships";
        format!(r#"<Relationship Id="{id}" Type="{base}/{kind}" Target="{target}"/>"#)
    }

    /// `part` with the namespaces a Word part declares, when it declares none: a part's names are
    /// resolved through its own declarations, so a fixture that states none names nothing.
    fn declared(part: &str) -> String {
        if part.contains("xmlns") {
            return part.to_owned();
        }
        match part.find('>') {
            Some(at) => format!("{} {NAMESPACES}{}", &part[..at], &part[at..]),
            None => part.to_owned(),
        }
    }

    /// A package with one body and, optionally, other parts.
    fn package(body: &str, parts: &[(&str, &str)]) -> Vec<u8> {
        let document = document(body);
        let declared: Vec<(&str, String)> = parts
            .iter()
            .map(|(path, xml)| (*path, declared(xml)))
            .collect();
        let mut entries: Vec<(&str, &[u8])> = vec![("word/document.xml", document.as_bytes())];
        entries.extend(declared.iter().map(|(path, xml)| (*path, xml.as_bytes())));
        zip_fixture(&entries)
    }

    /// The text `convert_docx` reads out of `bytes`.
    fn text_of(bytes: &[u8]) -> String {
        let dir = tempfile::tempdir().expect("tempdir");
        match convert_docx(bytes, dir.path()) {
            DocOutcome::Text { text, .. } => text,
            _ => panic!("expected a Text outcome for a well-formed docx"),
        }
    }

    /// An equation's own reader consumes its subtree, the closing tag included, so the walk closes
    /// the equation's scope frame by hand: a body holding more equations than the depth bound allows
    /// is read whole, and a declaration an equation states does not stay in scope for the paragraph
    /// after it.
    #[test]
    fn equations_do_not_grow_the_walk_s_depth() {
        let equations = max_element_depth() * 2;
        let mut body = String::new();
        for number in 0..equations {
            write!(
                body,
                r"<w:p><m:oMath><m:r><m:t>{number}</m:t></m:r></m:oMath></w:p>"
            )
            .expect("writing to a string cannot fail");
        }
        // The `w:` name after the equation in the same paragraph resolves only if the declaration the
        // equation states is still in scope.
        let leaked = r#"<w:p><m:oMath xmlns:x="http://schemas.openxmlformats.org/wordprocessingml/2006/main"><m:r><m:t>eq</m:t></m:r></m:oMath><x:r><x:t>leaked</x:t></x:r></w:p>"#;
        let dir = tempfile::tempdir().expect("tempdir");
        let DocOutcome::Text { text, notes, .. } =
            convert_docx(&package(&format!("{body}{leaked}"), &[]), dir.path())
        else {
            panic!("a body of equations is readable");
        };
        assert_eq!(
            text.lines().count(),
            equations + 1,
            "every equation is read: {text:?}"
        );
        assert!(
            text.contains(&(equations - 1).to_string()),
            "the last equation is read: {text:?}"
        );
        assert!(
            !text.contains("leaked"),
            "an equation's declaration does not outlive it: {text:?}"
        );
        assert!(notes.is_empty(), "no bound is reached: {notes:?}");
    }

    #[test]
    fn docx_reads_an_equation_as_what_it_says() {
        // The equation's own markup states a numerator over a denominator; the reading prints that,
        // rather than the glued `a+b2` the runs' characters would spell.
        let body = concat!(
            r#"<w:p><w:r><w:t>Value </w:t></w:r>"#,
            r#"<m:oMath><m:f><m:num><m:r><m:t>a+b</m:t></m:r></m:num>"#,
            r#"<m:den><m:r><m:t>2</m:t></m:r></m:den></m:f></m:oMath>"#,
            r#"<w:r><w:t> is</w:t></w:r></w:p>"#,
        );
        assert_eq!(
            text_of(&package(body, &[])),
            r"Value [equation: \frac{a+b}{2}] is"
        );
    }

    #[test]
    fn docx_prints_a_display_equation_on_its_own_line() {
        let body = concat!(
            r#"<w:p><m:oMathPara><m:oMath><m:r><m:t>a</m:t></m:r></m:oMath>"#,
            r#"<m:oMath><m:r><m:t>b</m:t></m:r></m:oMath></m:oMathPara></w:p>"#,
        );
        assert_eq!(text_of(&package(body, &[])), "[equation: a]\n[equation: b]");
    }

    #[test]
    fn docx_does_not_read_a_drawingml_paragraph_as_a_word_one() {
        // A drawingml `a:p`/`a:t` is a chart part's paragraph, not a body paragraph: a name is read
        // only in the namespace the body walk reads it in, so the page view and the reading agree
        // that the body holds one paragraph, not two.
        let body = concat!(
            r#"<w:p><w:r><w:t>Shown</w:t></w:r></w:p>"#,
            r#"<a:p><a:r><a:t>Hidden</a:t></a:r></a:p>"#,
        );
        assert_eq!(text_of(&package(body, &[])), "Shown");
    }

    #[test]
    fn docx_extracts_paragraphs_and_media() {
        let bytes = zip_fixture(&[
            ("word/document.xml", DOCX_BODY),
            ("word/media/pic.png", b"\x89PNG\r\n\x1a\nfake image bytes"),
            // A directory entry is not media: skipping it must not produce a
            // "skipped embedded image media" note (asserted by `notes.is_empty`).
            ("word/media/", b""),
        ]);
        let dir = tempfile::tempdir().expect("tempdir");
        let DocOutcome::Text {
            text,
            images,
            notes,
            ..
        } = convert_docx(&bytes, dir.path())
        else {
            panic!("expected Text outcome for a well-formed docx");
        };
        assert_eq!(
            text,
            "First paragraph\nSecond paragraph\nPictures:\n  pic.png: no place"
        );
        assert_eq!(images, vec![dir.path().join("pic.png")]);
        assert!(notes.is_empty(), "{notes:?}");
        assert_eq!(
            std::fs::read(&images[0]).expect("read written image"),
            b"\x89PNG\r\n\x1a\nfake image bytes"
        );
    }

    /// A media entry a package embeds that this pipeline cannot produce an image
    /// from is named as what it is, never as an unconvertible image.
    #[test]
    fn docx_reports_media_it_cannot_convert() {
        let bytes = zip_fixture(&[
            ("word/document.xml", DOCX_BODY),
            (
                "word/media/diagram.emf",
                b"EMF bytes this stack cannot decode",
            ),
            (
                "word/media/vector.wmf",
                b"WMF bytes this stack cannot decode",
            ),
        ]);
        let dir = tempfile::tempdir().expect("tempdir");
        let DocOutcome::Text {
            images,
            notes,
            unshown,
            ..
        } = convert_docx(&bytes, dir.path())
        else {
            panic!("expected Text outcome for a well-formed docx");
        };
        assert!(images.is_empty(), "an undecodable entry yields no image");
        // A metafile is a drawing, not an image this pipeline cannot convert:
        // the report names what it is rather than what it is not.
        assert_eq!(unshown.lines(), ["2 embedded drawing(s) not shown"]);
        assert!(notes.is_empty(), "the report carries the whole loss");
    }

    /// The parts a reading opens nothing in are named by count: the charts it cannot draw,
    /// the diagrams whose data parts it does not reach, and the embedded objects. A sibling
    /// part that is none of them is not counted, and the data workbook a chart keeps beside
    /// the objects is the chart's own.
    #[test]
    fn docx_reports_the_parts_its_reading_does_not_open() {
        let bytes = zip_fixture(&[
            ("word/document.xml", DOCX_BODY),
            ("word/diagrams/data1.xml", b"<dgm:dataModel/>"),
            ("word/diagrams/layout1.xml", b"<dgm:layoutDef/>"),
            ("word/embeddings/oleObject1.bin", b"OLE bytes"),
            (
                "word/embeddings/Microsoft_Excel_Worksheet1.xlsx",
                b"chart data workbook",
            ),
            ("word/charts/chart1.xml", b"<chart/>"),
            ("word/charts/chartEx1.xml", b"<chartEx/>"),
            (
                "word/charts/_rels/chart1.xml.rels",
                br#"<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships"><Relationship Id="rId1" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/package" Target="../embeddings/Microsoft_Excel_Worksheet1.xlsx"/><Relationship Id="rId2" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/package" Target="../embeddings/Microsoft_Excel_Worksheet9.xlsx"/></Relationships>"#,
            ),
        ]);
        let dir = tempfile::tempdir().expect("tempdir");
        let DocOutcome::Text { notes, unshown, .. } = convert_docx(&bytes, dir.path()) else {
            panic!("expected Text outcome for a well-formed docx");
        };
        assert_eq!(
            unshown.lines(),
            [
                "2 chart(s) not shown",
                "1 diagram(s) not shown",
                "1 embedded object part(s) not shown",
            ]
        );
        assert!(
            notes.is_empty(),
            "the report carries the whole loss: {notes:?}"
        );
    }

    /// A chart is described where the drawing sits, in the body or in a story the
    /// package prints beside it; one whose story is dropped, or that sits in a
    /// merge continuation the reading shows no value of, stays a loss the census names.
    #[test]
    fn docx_describes_a_chart_where_it_sits_and_keeps_the_ones_it_cannot() {
        let body = r#"<w:p><w:r><w:t>Before</w:t></w:r></w:p><w:p><w:drawing><wp:inline><a:graphic><a:graphicData><c:chart r:id="rId1"/></a:graphicData></a:graphic></wp:inline></w:drawing></w:p><w:p><w:r><w:t>After</w:t></w:r></w:p>"#;
        let document_rels = rels(&rel("rId1", "chart", "charts/chart1.xml"));
        let body_chart = package(
            body,
            &[
                ("word/_rels/document.xml.rels", &document_rels),
                ("word/charts/chart1.xml", COLUMN_CHART),
            ],
        );
        let header_body = r#"<w:p><w:r><w:t>Body</w:t></w:r></w:p><w:sectPr><w:headerReference w:type="default" r:id="rId1"/></w:sectPr>"#;
        let header = r#"<w:hdr><w:p><w:drawing><wp:inline><a:graphic><a:graphicData><c:chart r:id="rId1"/></a:graphicData></a:graphic></wp:inline></w:drawing></w:p></w:hdr>"#;
        let header_document_rels = rels(&rel("rId1", "header", "header1.xml"));
        let header_chart_rels = rels(&rel("rId1", "chart", "charts/chart1.xml"));
        let header_chart = package(
            header_body,
            &[
                ("word/_rels/document.xml.rels", &header_document_rels),
                ("word/header1.xml", header),
                ("word/_rels/header1.xml.rels", &header_chart_rels),
                ("word/charts/chart1.xml", COLUMN_CHART),
            ],
        );

        let merged_body = r#"<w:p><w:r><w:t>Body</w:t></w:r></w:p><w:tbl><w:tblGrid><w:gridCol/></w:tblGrid><w:tr><w:tc><w:tcPr><w:vMerge w:val="restart"/></w:tcPr><w:p><w:r><w:t>Origin</w:t></w:r></w:p></w:tc></w:tr><w:tr><w:tc><w:tcPr><w:vMerge/></w:tcPr><w:p><w:drawing><wp:inline><a:graphic><a:graphicData><c:chart r:id="rId1"/></a:graphicData></a:graphic></wp:inline></w:drawing></w:p></w:tc></w:tr></w:tbl>"#;
        let document_rels = rels(&rel("rId1", "chart", "charts/chart1.xml"));
        let merged = package(
            merged_body,
            &[
                ("word/_rels/document.xml.rels", &document_rels),
                ("word/charts/chart1.xml", COLUMN_CHART),
            ],
        );

        let cases: Vec<(&str, Vec<u8>, &str, &[&str])> = vec![
            (
                "a body chart",
                body_chart,
                "Before\n\
                 Chart 1 (column chart):\n  \
                 Title: Sales\n  \
                 Series \"Revenue\": Jan: 10, Feb: 20; name: Sheet1!$B$1\n  \
                 the values shown are the last values the chart used\n\
                 After",
                &[],
            ),
            (
                "a header chart",
                header_chart,
                "Body\n\
                 Header (default):\n  \
                 Chart 1 (column chart):\n    \
                 Title: Sales\n    \
                 Series \"Revenue\": Jan: 10, Feb: 20; name: Sheet1!$B$1\n    \
                 the values shown are the last values the chart used",
                &[],
            ),
            (
                "a chart in a merge continuation",
                merged,
                "Body\nTable 1: 2 rows, 1 column\n  R1: C1: Origin\n  R2: C1 (part of R1C1):",
                &["1 chart(s) not shown"],
            ),
        ];
        for (label, bytes, expected, expected_unshown) in cases {
            let dir = tempfile::tempdir().expect("tempdir");
            let DocOutcome::Text {
                text,
                notes,
                unshown,
                ..
            } = convert_docx(&bytes, dir.path())
            else {
                panic!("{label}: expected Text outcome for a well-formed docx");
            };
            assert_eq!(text, expected, "{label}");
            assert_eq!(unshown.lines(), expected_unshown, "{label}");
            if expected_unshown.is_empty() {
                assert!(
                    notes.is_empty(),
                    "{label}: a described chart is no loss: {notes:?}"
                );
            }
        }
    }

    /// A story part nested past the bound is read down to it and named, exactly as the page view
    /// draws it down to the bound and names it.
    #[test]
    fn docx_reads_a_story_down_to_the_bound_and_names_it() {
        let header = format!(
            r"<w:hdr><w:p><w:r><w:t>Shallow</w:t></w:r></w:p>{}{}</w:hdr>",
            "<w:p>".repeat(max_element_depth()),
            "</w:p>".repeat(max_element_depth()),
        );
        let document_rels = rels(&rel("rId1", "header", "header1.xml"));
        let bytes = package(
            r#"<w:p><w:r><w:t>Body</w:t></w:r></w:p><w:sectPr><w:headerReference w:type="default" r:id="rId1"/></w:sectPr>"#,
            &[
                ("word/_rels/document.xml.rels", &document_rels),
                ("word/header1.xml", &header),
            ],
        );
        let dir = tempfile::tempdir().expect("tempdir");
        let DocOutcome::Text { text, notes, .. } = convert_docx(&bytes, dir.path()) else {
            panic!("a story nested past the bound is still read");
        };
        assert!(
            text.contains("Shallow"),
            "the content above the bound is read: {text:?}"
        );
        assert_eq!(notes, [crate::support::too_deep_note("word/header1.xml")]);
    }

    /// A relationship list that is not readable XML is named with its part and the fault: the
    /// reading falls back to the conventional part names, and says why rather than passing the
    /// package off as one that names none of its parts.
    #[test]
    fn docx_names_a_relationship_list_it_cannot_read() {
        let rels_part = r#"<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships"><!x</Relationships>"#;
        let bytes = package(
            r"<w:p><w:r><w:t>Body</w:t></w:r></w:p>",
            &[("word/_rels/document.xml.rels", rels_part)],
        );
        let dir = tempfile::tempdir().expect("tempdir");
        let DocOutcome::Text { text, notes, .. } = convert_docx(&bytes, dir.path()) else {
            panic!("the body is readable");
        };
        assert!(text.contains("Body"), "{text:?}");
        assert_eq!(notes.len(), 1, "{notes:?}");
        assert!(
            notes[0].contains("word/_rels/document.xml.rels"),
            "the part is named: {notes:?}"
        );
    }

    /// The parts the reading does not read for content are still walked: one nested past the bound,
    /// one cut short and one that is not readable XML are each named with their part and what
    /// stopped the walk, never dropped in silence.
    #[test]
    fn docx_names_a_styles_or_numbering_part_it_cannot_read() {
        let deep = format!(
            "<w:styles>{}{}",
            "<w:x>".repeat(max_element_depth()),
            "</w:x>".repeat(max_element_depth()),
        );
        let bytes = package(
            r"<w:p><w:r><w:t>Body</w:t></w:r></w:p>",
            &[
                ("word/styles.xml", &deep),
                ("word/numbering.xml", "<w:numbering><w:lvl"),
            ],
        );
        let dir = tempfile::tempdir().expect("tempdir");
        let DocOutcome::Text { text, notes, .. } = convert_docx(&bytes, dir.path()) else {
            panic!("the body is readable");
        };
        assert!(text.contains("Body"), "{text:?}");
        assert_eq!(
            notes,
            [
                crate::support::too_deep_note("word/styles.xml"),
                crate::support::part_cut_note("word/numbering.xml"),
            ]
        );

        // A part that states a fault no cut explains is named with the fault, not with a cut.
        let malformed = "<w:numbering></w:lvl>";
        let bytes = package(
            r"<w:p><w:r><w:t>Body</w:t></w:r></w:p>",
            &[("word/numbering.xml", malformed)],
        );
        let DocOutcome::Text { notes, .. } = convert_docx(&bytes, dir.path()) else {
            panic!("the body is readable");
        };
        let line = crate::support::scan_part("word/numbering.xml", malformed.as_bytes())
            .expect("an end tag that closes no start is named");
        assert_eq!(notes, [line]);
    }

    /// A table is one block: a labelled header, one line per row, one token per
    /// cell. A `gridSpan` names the columns a cell covers with or without a
    /// `vMerge`, and a `vMerge` continuation names its origin instead of
    /// repeating a value stored in it.
    #[test]
    fn docx_renders_table_rows_cells_and_merges() {
        let cases = [
            (
                "a spanning start and a vertical continuation",
                r#"<w:p><w:r><w:t>Before</w:t></w:r></w:p><w:tbl>
<w:tblGrid><w:gridCol/><w:gridCol/><w:gridCol/></w:tblGrid>
<w:tr>
<w:tc><w:tcPr><w:vMerge w:val="restart"/><w:gridSpan w:val="2"/></w:tcPr><w:p><w:r><w:t>Merged</w:t></w:r></w:p></w:tc>
<w:tc><w:p><w:r><w:t>X</w:t></w:r></w:p></w:tc>
</w:tr>
<w:tr>
<w:tc><w:tcPr><w:vMerge/></w:tcPr><w:p/></w:tc>
<w:tc><w:tcPr><w:vMerge/></w:tcPr><w:p/></w:tc>
<w:tc><w:p><w:r><w:t>Y</w:t></w:r></w:p></w:tc>
</w:tr>
</w:tbl>"#,
                "Before\n\
                 Table 1: 2 rows, 3 columns\n  \
                 R1: C1 (spans C1-C2): Merged | C3: X\n  \
                 R2: C1: | C2: | C3: Y",
            ),
            (
                "a horizontal merge with no vertical one",
                r#"<w:tbl><w:tblGrid><w:gridCol/><w:gridCol/><w:gridCol/></w:tblGrid>
<w:tr><w:tc><w:tcPr><w:gridSpan w:val="2"/></w:tcPr><w:p><w:r><w:t>Merged header</w:t></w:r></w:p></w:tc>
<w:tc><w:p><w:r><w:t>Third</w:t></w:r></w:p></w:tc></w:tr>
</w:tbl>"#,
                "Table 1: 1 row, 3 columns\n  R1: C1 (spans C1-C2): Merged header | C3: Third",
            ),
            (
                "a continuation that stored its own value",
                r#"<w:tbl><w:tblGrid><w:gridCol/></w:tblGrid>
<w:tr><w:tc><w:tcPr><w:vMerge w:val="restart"/></w:tcPr><w:p><w:r><w:t>Merged</w:t></w:r></w:p></w:tc></w:tr>
<w:tr><w:tc><w:tcPr><w:vMerge/></w:tcPr><w:p><w:r><w:t>Merged</w:t></w:r></w:p></w:tc></w:tr>
</w:tbl>"#,
                "Table 1: 2 rows, 1 column\n  \
                 R1: C1: Merged\n  \
                 R2: C1 (part of R1C1):",
            ),
            (
                "a self-closing empty cell between two cells",
                r"<w:tbl><w:tblGrid><w:gridCol/><w:gridCol/><w:gridCol/></w:tblGrid>
<w:tr><w:tc><w:p><w:r><w:t>A</w:t></w:r></w:p></w:tc><w:tc/><w:tc><w:p><w:r><w:t>C</w:t></w:r></w:p></w:tc></w:tr>
</w:tbl>",
                "Table 1: 1 row, 3 columns\n  R1: C1: A | C2: | C3: C",
            ),
        ];
        for (label, body, expected) in cases {
            assert_eq!(text_of(&package(body, &[])), expected, "{label}");
        }
    }

    /// The geometry a package asks for is clamped, so a `w:gridSpan` or a
    /// `w:gridBefore` of four billion columns cannot decide how much the walk
    /// allocates — and a row's cells add up, so the running column is clamped as
    /// well: a row of wide cells sizes the merge map no more than one wide cell.
    #[test]
    fn docx_bounds_the_geometry_a_row_of_wide_cells_adds_up_to() {
        let clamped = r#"<w:tbl><w:tblGrid><w:gridCol/></w:tblGrid>
<w:tr><w:tc><w:tcPr><w:gridSpan w:val="4000000000"/></w:tcPr><w:p><w:r><w:t>A</w:t></w:r></w:p></w:tc></w:tr>
<w:tr><w:trPr><w:gridBefore w:val="4000000000"/></w:trPr><w:tc><w:p><w:r><w:t>B</w:t></w:r></w:p></w:tc></w:tr>
</w:tbl>"#;
        let cell = |text: &str| {
            format!(
                r#"<w:tc><w:tcPr><w:gridSpan w:val="4000000000"/></w:tcPr>\
<w:p><w:r><w:t>{text}</w:t></w:r></w:p></w:tc>"#
            )
        };
        let wide_row = format!(
            "<w:tbl><w:tr>{}{}{}{}</w:tr></w:tbl>",
            cell("A"),
            cell("B"),
            cell("C"),
            cell("D")
        );
        let cases = [
            (
                "a four-billion-column span and gridBefore",
                clamped,
                "Table 1: 2 rows, 256 columns\n  \
                 R1: C1 (spans C1-C256): A\n  \
                 R2: C256: B",
            ),
            (
                "a row of wide cells that add up",
                wide_row.as_str(),
                "Table 1: 1 row, 256 columns\n  \
                 R1: C1 (spans C1-C256): A | C256: B | C256: C | C256: D",
            ),
        ];
        for (label, body, expected) in cases {
            assert_eq!(text_of(&package(body, &[])), expected, "{label}");
        }
    }

    /// A table nested in a cell is numbered after the table that holds it, and
    /// is folded onto that cell's line: the row-per-line shape has no room for
    /// a table inside a row.
    #[test]
    fn docx_numbers_a_nested_table_after_the_one_that_holds_it() {
        let body = r"<w:tbl><w:tblGrid><w:gridCol/></w:tblGrid>
<w:tr><w:tc>
<w:p><w:r><w:t>outer</w:t></w:r></w:p>
<w:tbl><w:tblGrid><w:gridCol/></w:tblGrid>
<w:tr><w:tc><w:p><w:r><w:t>inner</w:t></w:r></w:p></w:tc></w:tr>
</w:tbl>
</w:tc></w:tr>
</w:tbl>";
        assert_eq!(
            text_of(&package(body, &[])),
            "Table 1: 1 row, 1 column\n  \
             R1: C1: outer Table 2: 1 row, 1 column   R1: C1: inner"
        );
    }

    /// A row's own revision is an annotation on the row line, and it is a
    /// tracked change like any other: the summary counts it.
    #[test]
    fn docx_marks_inserted_and_deleted_rows() {
        let body = r#"<w:tbl><w:tblGrid><w:gridCol/></w:tblGrid>
<w:tr><w:trPr><w:ins w:author="Ivan Petrov"/></w:trPr><w:tc><w:p><w:r><w:t>A</w:t></w:r></w:p></w:tc></w:tr>
<w:tr><w:trPr><w:del w:author="Anna"/></w:trPr><w:tc><w:p><w:r><w:t>B</w:t></w:r></w:p></w:tc></w:tr>
</w:tbl>"#;
        assert_eq!(
            text_of(&package(body, &[])),
            "Unaccepted tracked changes: 1 insertion, 1 deletion \
             (authors: Ivan Petrov, Anna).\n\n\
             Table 1: 2 rows, 1 column\n  \
             R1 (inserted 1): C1: A\n  \
             R2 (deleted 2): C1: B"
        );
    }

    /// A table's, a cell's and a row's own revisions are annotations in the fixed
    /// order and in the place the revised thing shows, and a deleted cell keeps
    /// its text — that is what the marker is for.
    #[test]
    fn docx_annotates_cells_and_a_revised_table() {
        let cases = [
            (
                "a revised table and a revised cell",
                r#"<w:tbl>
<w:tblPr><w:tblPrChange w:author="Anna"/></w:tblPr>
<w:tblGrid><w:gridCol/><w:gridCol/></w:tblGrid>
<w:tr>
<w:tc><w:tcPr><w:cellIns/><w:cellDel/><w:cellMerge/></w:tcPr><w:p><w:r><w:t>C</w:t></w:r></w:p></w:tc>
<w:tc><w:tcPr><w:tcPrChange w:author="Anna"/></w:tcPr><w:p/></w:tc>
</w:tr>
</w:tbl>"#,
                "Unaccepted tracked changes: 1 insertion, 1 deletion, 3 formatting changes \
                 (authors: Anna).\n\n\
                 Table 1 (formatting revised 1): 1 row, 2 columns\n  \
                 R1: C1 (inserted 2, deleted 3, merge revised 4): C | C2 (formatting revised 5):",
            ),
            (
                "a row property exception beside the row's own change",
                r#"<w:tbl><w:tblGrid><w:gridCol/></w:tblGrid>
<w:tr><w:tblPrEx><w:tblPrExChange w:author="QA"/></w:tblPrEx><w:tc><w:p><w:r><w:t>A</w:t></w:r></w:p></w:tc></w:tr>
<w:tr><w:trPr><w:trPrChange w:author="QA"/></w:trPr><w:tblPrEx><w:tblPrExChange w:author="QA"/></w:tblPrEx><w:tc><w:p><w:r><w:t>B</w:t></w:r></w:p></w:tc></w:tr>
</w:tbl>"#,
                "Unaccepted tracked changes: 3 formatting changes (authors: QA).\n\n\
                 Table 1: 2 rows, 1 column\n  \
                 R1 (formatting revised 1): C1: A\n  \
                 R2 (formatting revised 2, formatting revised 3): C1: B",
            ),
            (
                "a revised grid",
                r#"<w:tbl><w:tblGrid><w:gridCol/><w:tblGridChange w:author="QA"/></w:tblGrid>
<w:tr><w:tc><w:p><w:r><w:t>A</w:t></w:r></w:p></w:tc></w:tr>
</w:tbl>"#,
                "Unaccepted tracked changes: 1 formatting change (authors: QA).\n\n\
                 Table 1 (formatting revised 1): 1 row, 1 column\n  R1: C1: A",
            ),
        ];
        for (label, body, expected) in cases {
            assert_eq!(text_of(&package(body, &[])), expected, "{label}");
        }
    }

    /// Every variant named is read and labelled, the part serving two variants
    /// is read once, and each is numbered only because more than one is
    /// emitted. A body with no text of its own is not a document with no text:
    /// what the headers read is the text.
    #[test]
    fn docx_reads_header_and_footer_variants_and_a_field() {
        let body = r#"<w:p><w:r><w:t>Body text</w:t></w:r></w:p><w:sectPr>
<w:headerReference w:type="default" r:id="rId1"/>
<w:headerReference w:type="first" r:id="rId2"/>
<w:headerReference w:type="default" r:id="rId1"/>
<w:footerReference w:type="even" r:id="rId3"/>
</w:sectPr>"#;
        let document_rels = rels(&format!(
            "{}{}{}",
            rel("rId1", "header", "header1.xml"),
            rel("rId2", "header", "header2.xml"),
            rel("rId3", "footer", "footer1.xml"),
        ));
        let header1 = r"<w:hdr><w:p><w:r><w:t>Company</w:t></w:r></w:p></w:hdr>";
        let header2 = r"<w:hdr><w:p><w:r><w:t>Draft</w:t></w:r></w:p></w:hdr>";
        let footer = r#"<w:ftr><w:p><w:r><w:t xml:space="preserve">Page </w:t></w:r>\
<w:r><w:fldSimple w:instr=" PAGE "/></w:r>\
<w:r><w:t xml:space="preserve"> 5</w:t></w:r></w:p></w:ftr>"#;
        let variants = package(
            body,
            &[
                ("word/_rels/document.xml.rels", &document_rels),
                ("word/header1.xml", header1),
                ("word/header2.xml", header2),
                ("word/footer1.xml", footer),
            ],
        );

        let only_header_body =
            r#"<w:p/><w:sectPr><w:headerReference w:type="default" r:id="rId1"/></w:sectPr>"#;
        let only_header = package(
            only_header_body,
            &[
                (
                    "word/_rels/document.xml.rels",
                    &rels(&rel("rId1", "header", "header1.xml")),
                ),
                (
                    "word/header1.xml",
                    r"<w:hdr><w:p><w:r><w:t>Only here</w:t></w:r></w:p></w:hdr>",
                ),
            ],
        );

        let cases: Vec<(&str, Vec<u8>, &str)> = vec![
            (
                "every header and footer variant, each read once",
                variants,
                "Body text\n\
                 Header 1 (default):\n  Company\n\
                 Header 2 (first page):\n  Draft\n\
                 Footer (even pages):\n  Page [field PAGE] 5",
            ),
            (
                "a body whose only text is in a header",
                only_header,
                "Header (default):\n  Only here",
            ),
        ];
        for (label, bytes, expected) in cases {
            assert_eq!(text_of(&bytes), expected, "{label}");
        }
    }

    #[test]
    fn docx_numbers_picture_only_header_stories() {
        let body = r#"<w:p><w:r><w:t>Body</w:t></w:r></w:p><w:sectPr><w:headerReference w:type="default" r:id="rId1"/><w:headerReference w:type="first" r:id="rId2"/><w:headerReference w:type="even" r:id="rId3"/></w:sectPr>"#;
        let header = |rel_id: &str| {
            format!(
                r#"<w:hdr><w:p><w:r><w:pict><v:shape style="width:72pt;height:36pt"><v:imagedata r:id="{rel_id}"/></v:shape></w:pict></w:r></w:p></w:hdr>"#
            )
        };
        let broken = r#"<w:hdr><w:p><w:r><w:pict><v:shape><v:imagedata r:id="rId1"/></v:shape></w:pict></w:r></w:p><w:p></w:r></w:hdr>"#;
        let document_rels = rels(&format!(
            "{}{}{}",
            rel("rId1", "header", "header1.xml"),
            rel("rId2", "header", "header2.xml"),
            rel("rId3", "header", "header3.xml"),
        ));
        let header_rels = rels(&rel("rId1", "image", "media/pic.png"));
        let first = declared(&header("rId1"));
        let second = declared(&header("rId1"));
        let third = declared(broken);
        let png = crate::test_support::build::png();
        let bytes = zip_fixture(&[
            ("word/document.xml", document(body).as_bytes()),
            ("word/_rels/document.xml.rels", document_rels.as_bytes()),
            ("word/header1.xml", first.as_bytes()),
            ("word/header2.xml", second.as_bytes()),
            ("word/header3.xml", third.as_bytes()),
            ("word/_rels/header1.xml.rels", header_rels.as_bytes()),
            ("word/_rels/header2.xml.rels", header_rels.as_bytes()),
            ("word/_rels/header3.xml.rels", header_rels.as_bytes()),
            ("word/media/pic.png", png.as_slice()),
        ]);
        let dir = tempfile::tempdir().expect("tempdir");
        let DocOutcome::Text { text, notes, .. } = convert_docx(&bytes, dir.path()) else {
            panic!("expected a Text outcome");
        };
        assert!(text.contains("Header 1, position 1"), "{text}");
        assert!(text.contains("Header 2, position 1"), "{text}");
        assert!(text.contains("Header 3, position 1"), "{text}");
        assert!(
            notes.iter().any(|note| note.contains("not readable XML")),
            "the faulted header is named: {notes:?}"
        );
    }

    /// An unreferenced picture-only note definition gets a distinct story without taking a
    /// displayed note number from a later unreferenced definition.
    #[test]
    fn docx_unreferenced_picture_only_note_does_not_shift_note_numbers() {
        let body = r"<w:p><w:r><w:t>Body</w:t></w:r></w:p>";
        let footnotes = r#"<w:footnotes>\
<w:footnote w:id="20"><w:p><w:r><w:pict><v:shape style="width:72pt;height:36pt"><v:imagedata r:id="rId1"/></v:shape></w:pict></w:r></w:p></w:footnote>\
<w:footnote w:id="21"><w:p><w:r><w:t>Visible unreferenced note.</w:t></w:r></w:p></w:footnote>\
</w:footnotes>"#;
        let document_rels = rels(&format!(
            "{}{}",
            rel("rId1", "image", "media/pic.png"),
            rel("rId2", "footnotes", "footnotes.xml"),
        ));
        let footnote_rels = rels(&rel("rId1", "image", "media/pic.png"));
        let bytes = zip_fixture(&[
            ("word/document.xml", document(body).as_bytes()),
            ("word/_rels/document.xml.rels", document_rels.as_bytes()),
            ("word/footnotes.xml", declared(footnotes).as_bytes()),
            ("word/_rels/footnotes.xml.rels", footnote_rels.as_bytes()),
            (
                "word/media/pic.png",
                crate::test_support::build::png().as_slice(),
            ),
        ]);
        let dir = tempfile::tempdir().expect("tempdir");
        let DocOutcome::Text { text, .. } = convert_docx(&bytes, dir.path()) else {
            panic!("expected a Text outcome");
        };
        assert!(
            text.contains("Footnote 1 (not referenced in the text):\n  Visible unreferenced note."),
            "the visible note is numbered first: {text}"
        );
        assert!(text.contains("Footnote #20, position 1"), "{text}");
    }

    /// A VML shape's extent is stated only when both sides are non-negative finite lengths.
    #[test]
    fn vml_extent_rejects_negative_dimensions() {
        assert_eq!(crate::support::vml_extent("width:-72pt;height:36pt"), None);
        assert_eq!(crate::support::vml_extent("width:72pt;height:-36pt"), None);
        assert_eq!(
            crate::support::vml_extent("width:72pt;height:36pt"),
            Some((72.0, 36.0))
        );
    }

    /// `Table N:` labels count the whole package, so a header's table takes the
    /// next number instead of repeating the body's.
    #[test]
    fn docx_numbers_tables_across_parts() {
        let body = r#"<w:p><w:r><w:t>Body</w:t></w:r></w:p>
<w:tbl><w:tblGrid><w:gridCol/></w:tblGrid>
<w:tr><w:tc><w:p><w:r><w:t>A</w:t></w:r></w:p></w:tc></w:tr>
</w:tbl>
<w:sectPr><w:headerReference w:type="default" r:id="rId1"/></w:sectPr>"#;
        let bytes = package(
            body,
            &[
                (
                    "word/_rels/document.xml.rels",
                    &rels(&rel("rId1", "header", "header1.xml")),
                ),
                (
                    "word/header1.xml",
                    r"<w:hdr><w:tbl><w:tblGrid><w:gridCol/></w:tblGrid>
<w:tr><w:tc><w:p><w:r><w:t>H</w:t></w:r></w:p></w:tc></w:tr>
</w:tbl></w:hdr>",
                ),
            ],
        );
        assert_eq!(
            text_of(&bytes),
            "Body\n\
             Table 1: 1 row, 1 column\n  R1: C1: A\n\
             Header (default):\n  Table 2: 1 row, 1 column\n    R1: C1: H"
        );
    }

    /// The summary covers the whole package, not only the body — while a part,
    /// or a definition, that shows nothing shows none of its revisions either:
    /// it never names a change the text does not carry.
    #[test]
    fn docx_summarises_revisions_from_every_part() {
        let empty_body = r#"<w:p><w:r><w:t>Body</w:t></w:r></w:p>
<w:sectPr><w:headerReference w:type="default" r:id="rId1"/></w:sectPr>"#;
        let empty = package(
            empty_body,
            &[
                (
                    "word/_rels/document.xml.rels",
                    &rels(&format!(
                        "{}{}",
                        rel("rId1", "header", "header1.xml"),
                        rel("rId2", "footnotes", "footnotes.xml"),
                    )),
                ),
                // A header whose only content renders nothing, though it holds
                // a counted revision, shows none of it.
                (
                    "word/header1.xml",
                    r#"<w:hdr><w:p><w:r><w:tbl><w:tblPr><w:tblPrChange w:author="Anna"/></w:tblPr></w:tbl></w:r></w:p></w:hdr>"#,
                ),
                // An unreferenced footnote that renders nothing is not shown.
                (
                    "word/footnotes.xml",
                    r#"<w:footnotes><w:footnote w:id="1"><w:p><w:tbl><w:tblPr><w:tblPrChange w:author="Anna"/></w:tblPr></w:tbl></w:p></w:footnote></w:footnotes>"#,
                ),
            ],
        );

        let revised_body = r#"<w:p><w:r><w:t>Body</w:t></w:r><w:r><w:footnoteReference w:id="1"/></w:r></w:p>
<w:sectPr><w:headerReference w:type="default" r:id="rId1"/></w:sectPr>"#;
        let revised = package(
            revised_body,
            &[
                (
                    "word/_rels/document.xml.rels",
                    &rels(&format!(
                        "{}{}",
                        rel("rId1", "header", "header1.xml"),
                        rel("rId2", "footnotes", "footnotes.xml"),
                    )),
                ),
                (
                    "word/header1.xml",
                    r#"<w:hdr><w:p><w:ins w:author="Anna"><w:r><w:t>Draft</w:t></w:r></w:ins></w:p></w:hdr>"#,
                ),
                (
                    "word/footnotes.xml",
                    r#"<w:footnotes><w:footnote w:id="1"><w:p><w:del w:author="Anna"><w:r><w:delText>gone</w:delText></w:r></w:del></w:p></w:footnote></w:footnotes>"#,
                ),
            ],
        );

        let cases: Vec<(&str, Vec<u8>, &str)> = vec![
            ("a part and a definition that render nothing", empty, "Body"),
            (
                "a revision in a header and in a footnote",
                revised,
                "Unaccepted tracked changes: 1 insertion, 1 deletion (authors: Anna).\n\n\
                 Body[footnote 1]\n\
                 Header (default):\n  [ins 1]Draft[/ins 1]\n\
                 Footnote 1:\n  [del 2]gone[/del 2]",
            ),
        ];
        for (label, bytes, expected) in cases {
            assert_eq!(text_of(&bytes), expected, "{label}");
        }
    }

    /// A note is numbered in Word's display order, its definition is a labelled
    /// block, a comment's range is not repeated at its point reference, and a
    /// note part's separator entries are not text.
    #[test]
    fn docx_reads_footnotes_endnotes_and_comments() {
        let body = r#"<w:p>\
<w:r><w:t xml:space="preserve">Claim </w:t></w:r>\
<w:r><w:endnoteReference w:id="1"/></w:r>\
<w:commentRangeStart w:id="2"/>\
<w:r><w:t>here</w:t></w:r>\
<w:commentRangeEnd w:id="2"/>\
<w:r><w:commentReference w:id="2"/></w:r>\
<w:r><w:footnoteReference w:id="1"/></w:r>\
<w:r><w:commentReference w:id="7"/></w:r></w:p>"#;
        let footnotes = r#"<w:footnotes>\
<w:footnote w:id="-1"><w:p><w:r><w:t>separator</w:t></w:r></w:p></w:footnote>\
<w:footnote w:type="continuationSeparator" w:id="0"><w:p><w:r><w:t>continued</w:t></w:r></w:p></w:footnote>\
<w:footnote w:id="1"><w:p><w:r><w:t>see the appendix</w:t></w:r></w:p></w:footnote>\
</w:footnotes>"#;
        let endnotes = r#"<w:endnotes>\
<w:endnote w:id="1"><w:p><w:r><w:t>appendix A</w:t></w:r></w:p></w:endnote>\
</w:endnotes>"#;
        let comments = r#"<w:comments>\
<w:comment w:id="2" w:author="Ivan Petrov"><w:p><w:r><w:t>needs a citation</w:t></w:r></w:p></w:comment>\
<w:comment w:id="6" w:author="Anna"><w:p><w:r><w:t>orphan</w:t></w:r></w:p></w:comment>\
</w:comments>"#;
        let bytes = package(
            body,
            &[
                (
                    "word/_rels/document.xml.rels",
                    &rels(&rel("rId5", "footnotes", "notes/footnotes.xml")),
                ),
                ("word/notes/footnotes.xml", footnotes),
                ("word/endnotes.xml", endnotes),
                ("word/comments.xml", comments),
            ],
        );
        assert_eq!(
            text_of(&bytes),
            "Claim [endnote i][comment 1 starts]here[comment 1 ends][footnote 1][comment ?]\n\
             Footnote 1:\n  see the appendix\n\
             Endnote i:\n  appendix A\n\
             Comment 1 (Ivan Petrov):\n  needs a citation\n\
             Comment 2 (Anna, not referenced in the text):\n  orphan"
        );
    }

    #[test]
    fn docx_marks_hidden_text_and_reads_a_comment_reply() {
        let body = r#"<w:p><w:r><w:t xml:space="preserve">Show </w:t></w:r>\
<w:r><w:rPr><w:vanish/></w:rPr><w:t>secret</w:t></w:r>\
<w:r><w:t>.</w:t></w:r>\
<w:commentRangeStart w:id="1"/><w:r><w:t>text</w:t></w:r>\
<w:commentRangeEnd w:id="1"/></w:p>"#;
        let comments = r#"<w:comments xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main" \
xmlns:w14="http://schemas.microsoft.com/office/word/2010/wordml">\
<w:comment w:id="1" w:author="Anna"><w:p w14:paraId="11111111"><w:r><w:t>Needs a citation</w:t></w:r></w:p></w:comment>\
<w:comment w:id="2" w:author="Ivan"><w:p w14:paraId="22222222"><w:r><w:t>Agreed</w:t></w:r></w:p></w:comment>\
</w:comments>"#;
        let extended = r#"<w15:commentsEx xmlns:w15="http://schemas.microsoft.com/office/word/2012/wordml">\
<w15:commentEx w15:paraId="11111111"/><w15:commentEx w15:paraId="22222222" w15:paraIdParent="11111111"/>\
</w15:commentsEx>"#;
        let rels = rels(&format!(
            "{}{}",
            rel("rId2", "comments", "comments.xml"),
            r#"<Relationship Id="rId3" Type="http://schemas.microsoft.com/office/2011/relationships/commentsExtended" Target="commentsExtended.xml"/>"#,
        ));
        let bytes = package(
            body,
            &[
                ("word/_rels/document.xml.rels", &rels),
                ("word/comments.xml", comments),
                ("word/commentsExtended.xml", extended),
            ],
        );
        let text = text_of(&bytes);
        assert!(text.contains("[hidden]secret[/hidden]"), "{text}");
        assert!(
            text.contains("Comment 2 (Ivan, reply to Comment 1):"),
            "{text}"
        );
        assert!(!text.contains("not referenced in the text"), "{text}");
    }

    #[test]
    fn docx_reads_an_authorless_comment_without_an_empty_author_slot() {
        let body = r"<w:p><w:r><w:t>text</w:t></w:r></w:p>";
        let comments = concat!(
            r#"<w:comments xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main">"#,
            r#"<w:comment w:id="1" w:author=""><w:p><w:r><w:t>orphan</w:t></w:r></w:p></w:comment>"#,
            r#"</w:comments>"#,
        );
        let rels = rels(&rel("rId2", "comments", "comments.xml"));
        let bytes = package(
            body,
            &[
                ("word/_rels/document.xml.rels", &rels),
                ("word/comments.xml", comments),
            ],
        );
        let text = text_of(&bytes);
        assert!(
            text.contains("Comment 1 (not referenced in the text):"),
            "{text}"
        );
        assert!(!text.contains("(,"), "{text}");
    }

    /// A comment reply is delivered directly under the comment it answers, even when the
    /// part or the references meet the reply first.
    #[test]
    fn docx_delivers_a_comment_reply_under_the_comment_it_answers() {
        let body = r#"<w:p>\
<w:commentRangeStart w:id="2"/><w:r><w:t>text</w:t></w:r><w:commentRangeEnd w:id="2"/>\
<w:r><w:commentReference w:id="2"/></w:r>\
<w:r><w:commentReference w:id="1"/></w:r></w:p>"#;
        let comments = r#"<w:comments xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main" \
xmlns:w14="http://schemas.microsoft.com/office/word/2010/wordml">\
<w:comment w:id="2" w:author="Ivan"><w:p w14:paraId="22222222"><w:r><w:t>Agreed</w:t></w:r></w:p></w:comment>\
<w:comment w:id="1" w:author="Anna"><w:p w14:paraId="11111111"><w:r><w:t>Needs a citation</w:t></w:r></w:p></w:comment>\
</w:comments>"#;
        let extended = r#"<w15:commentsEx xmlns:w15="http://schemas.microsoft.com/office/word/2012/wordml">\
<w15:commentEx w15:paraId="22222222" w15:paraIdParent="11111111"/>\
<w15:commentEx w15:paraId="11111111"/>\
</w15:commentsEx>"#;
        let rels = rels(&format!(
            "{}{}",
            rel("rId2", "comments", "comments.xml"),
            r#"<Relationship Id="rId3" Type="http://schemas.microsoft.com/office/2011/relationships/commentsExtended" Target="commentsExtended.xml"/>"#,
        ));
        let bytes = package(
            body,
            &[
                ("word/_rels/document.xml.rels", &rels),
                ("word/comments.xml", comments),
                ("word/commentsExtended.xml", extended),
            ],
        );
        let text = text_of(&bytes);
        let parent = text.find("Comment 2 (Anna):").expect("parent block");
        let reply = text
            .find("Comment 1 (Ivan, reply to Comment 2):")
            .expect("reply block");
        assert!(parent < reply, "{text}");
        assert!(text.contains("Needs a citation"), "{text}");
        assert!(text.contains("Agreed"), "{text}");
    }

    #[test]
    fn hidden_text_does_not_merge_with_a_visible_literal_close_mark() {
        let close = mark("docx_hidden_close");
        let body = format!(
            r#"<w:p><w:r><w:t xml:space="preserve">see {close}</w:t></w:r><w:r><w:rPr><w:vanish/></w:rPr><w:t>secret</w:t></w:r></w:p>"#
        );
        let text = text_of(&package(&body, &[]));
        assert_eq!(text, format!("see {close}[hidden]secret[/hidden]"));
    }

    #[test]
    fn hidden_text_comes_from_a_style_or_the_document_default() {
        let styles = concat!(
            r#"<w:styles xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main">"#,
            r#"<w:docDefaults><w:rPrDefault><w:rPr><w:vanish/></w:rPr></w:rPrDefault></w:docDefaults>"#,
            r#"<w:style w:type="character" w:styleId="Secret"><w:rPr><w:vanish/></w:rPr></w:style>"#,
            r#"<w:style w:type="character" w:styleId="Deep"><w:basedOn w:val="Secret"/></w:style>"#,
            r#"<w:style w:type="paragraph" w:styleId="ParaSecret"><w:rPr><w:vanish/></w:rPr></w:style>"#,
            r#"</w:styles>"#,
        );
        let body = concat!(
            r#"<w:p><w:r><w:rPr><w:rStyle w:val="Deep"/></w:rPr><w:t>a</w:t></w:r></w:p>"#,
            r#"<w:p><w:pPr><w:pStyle w:val="ParaSecret"/></w:pPr><w:r><w:t>b</w:t></w:r></w:p>"#,
            r#"<w:p><w:pPr><w:pStyle w:val="ParaSecret"/></w:pPr>\
<w:r><w:rPr><w:vanish w:val="0"/></w:rPr><w:t>c</w:t></w:r></w:p>"#,
            r#"<w:p><w:r><w:t>d</w:t></w:r></w:p>"#,
        );
        let text = text_of(&package(body, &[("word/styles.xml", styles)]));
        assert_eq!(
            text,
            "[hidden]a[/hidden]\n[hidden]b[/hidden]\nc\n[hidden]d[/hidden]"
        );
        let mark_only = package(
            r"<w:p><w:pPr><w:rPr><w:vanish/></w:rPr></w:pPr>\
<w:r><w:t>kept</w:t></w:r></w:p>",
            &[],
        );
        assert_eq!(text_of(&mark_only), "kept");
    }

    #[test]
    fn hidden_text_toggles_across_the_style_levels_and_direct_formatting_wins() {
        let styles = concat!(
            r#"<w:styles xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main">"#,
            r#"<w:docDefaults><w:rPrDefault><w:rPr><w:vanish/></w:rPr></w:rPrDefault></w:docDefaults>"#,
            r#"<w:style w:type="paragraph" w:default="1" w:styleId="Normal"><w:name w:val="Normal"/></w:style>"#,
            r#"<w:style w:type="paragraph" w:styleId="HiddenPara"><w:rPr><w:vanish/></w:rPr></w:style>"#,
            r#"<w:style w:type="paragraph" w:styleId="VisiblePara"><w:rPr><w:vanish w:val="0"/></w:rPr></w:style>"#,
            r#"<w:style w:type="character" w:styleId="HiddenChar"><w:rPr><w:vanish/></w:rPr></w:style>"#,
            r#"<w:style w:type="character" w:styleId="VisibleChar"><w:rPr><w:vanish w:val="0"/></w:rPr></w:style>"#,
            r#"</w:styles>"#,
        );
        let body = concat!(
            r#"<w:p><w:r><w:t>defaults</w:t></w:r></w:p>"#,
            r#"<w:p><w:pPr><w:pStyle w:val="VisiblePara"/></w:pPr><w:r><w:t>visible</w:t></w:r></w:p>"#,
            r#"<w:p><w:pPr><w:pStyle w:val="HiddenPara"/></w:pPr><w:r><w:rPr><w:rStyle w:val="HiddenChar"/></w:rPr><w:t>toggled off</w:t></w:r></w:p>"#,
            r#"<w:p><w:pPr><w:pStyle w:val="HiddenPara"/></w:pPr><w:r><w:rPr><w:rStyle w:val="VisibleChar"/></w:rPr><w:t>toggled on</w:t></w:r></w:p>"#,
            r#"<w:p><w:pPr><w:pStyle w:val="HiddenPara"/></w:pPr><w:r><w:rPr><w:vanish w:val="0"/></w:rPr><w:t>direct</w:t></w:r></w:p>"#,
        );
        assert_eq!(
            text_of(&package(body, &[("word/styles.xml", styles)])),
            "[hidden]defaults[/hidden]\nvisible\ntoggled off\n[hidden]toggled on[/hidden]\ndirect"
        );
    }

    #[test]
    fn hidden_text_comes_from_the_default_paragraph_and_table_styles() {
        let styles = concat!(
            r#"<w:styles xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main">"#,
            r#"<w:style w:type="paragraph" w:default="1" w:styleId="Default">"#,
            r#"<w:rPr><w:vanish/></w:rPr></w:style>"#,
            r#"<w:style w:type="paragraph" w:styleId="Plain"/>"#,
            r#"<w:style w:type="paragraph" w:styleId="PlainOff">"#,
            r#"<w:rPr><w:vanish w:val="0"/></w:rPr></w:style>"#,
            r#"<w:style w:type="table" w:default="1" w:styleId="DefaultTable">"#,
            r#"<w:rPr><w:vanish/></w:rPr></w:style>"#,
            r#"<w:style w:type="table" w:styleId="Secret">"#,
            r#"<w:rPr><w:vanish/></w:rPr></w:style>"#,
            r#"</w:styles>"#,
        );
        let body = concat!(
            r#"<w:p><w:r><w:t>a</w:t></w:r></w:p>"#,
            r#"<w:p><w:pPr><w:pStyle w:val="Plain"/></w:pPr><w:r><w:t>b</w:t></w:r></w:p>"#,
            r#"<w:tbl><w:tblPr><w:tblStyle w:val="Secret"/></w:tblPr><w:tr><w:tc>"#,
            r#"<w:p><w:pPr><w:pStyle w:val="Plain"/></w:pPr><w:r><w:t>c</w:t></w:r></w:p>"#,
            r#"</w:tc></w:tr></w:tbl>"#,
            r#"<w:tbl><w:tr><w:tc><w:p><w:pPr><w:pStyle w:val="Plain"/></w:pPr>"#,
            r#"<w:r><w:t>d</w:t></w:r></w:p></w:tc></w:tr></w:tbl>"#,
            r#"<w:tbl><w:tblPr><w:tblStyle w:val="Secret"/></w:tblPr><w:tr><w:tc>"#,
            r#"<w:p><w:pPr><w:pStyle w:val="PlainOff"/></w:pPr><w:r><w:t>e</w:t></w:r></w:p>"#,
            r#"</w:tc></w:tr></w:tbl>"#,
        );
        let text = text_of(&package(body, &[("word/styles.xml", styles)]));
        assert!(text.contains("[hidden]a[/hidden]"), "{text}");
        assert!(text.contains("\nb\n"), "{text}");
        assert!(text.contains("[hidden]c[/hidden]"), "{text}");
        assert!(text.contains("[hidden]d[/hidden]"), "{text}");
        assert!(text.contains("[hidden]e[/hidden]"), "{text}");
    }

    #[test]
    fn hidden_text_follows_table_conditional_regions() {
        let styles = concat!(
            r#"<w:styles xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main">"#,
            r#"<w:style w:type="table" w:styleId="Cond">"#,
            r#"<w:tblStylePr w:type="firstRow"><w:rPr><w:vanish/></w:rPr></w:tblStylePr>"#,
            r#"<w:tblStylePr w:type="lastRow"><w:rPr><w:vanish/></w:rPr></w:tblStylePr>"#,
            r#"<w:tblStylePr w:type="firstCol"><w:rPr><w:vanish/></w:rPr></w:tblStylePr>"#,
            r#"<w:tblStylePr w:type="band1Horz"><w:rPr><w:vanish/></w:rPr></w:tblStylePr>"#,
            r#"</w:style></w:styles>"#,
        );
        let cell = |text: &str| format!(r"<w:tc><w:p><w:r><w:t>{text}</w:t></w:r></w:p></w:tc>");
        let mut rows = String::new();
        for (a, b) in [
            ("ha", "hb"),
            ("hc", "hd"),
            ("visible1", "visible2"),
            ("hg", "hh"),
        ] {
            rows.push_str("<w:tr>");
            rows.push_str(&cell(a));
            rows.push_str(&cell(b));
            rows.push_str("</w:tr>");
        }
        let body = format!(
            concat!(
                r#"<w:tbl><w:tblPr><w:tblStyle w:val="Cond"/>"#,
                r#"<w:tblLook w:firstRow="1" w:lastRow="1" w:firstColumn="1"/>"#,
                r#"</w:tblPr>{rows}</w:tbl>"#,
            ),
            rows = rows
        );
        let text = text_of(&package(&body, &[("word/styles.xml", styles)]));
        for hidden in ["ha", "hb", "hc", "hd", "visible1", "hg", "hh"] {
            assert!(
                text.contains(&format!("[hidden]{hidden}[/hidden]")),
                "{hidden} is hidden by its conditional region: {text}"
            );
        }
        assert!(
            text.contains("visible2"),
            "the band2 cell is visible: {text}"
        );
        assert!(!text.contains("[hidden]visible2[/hidden]"), "{text}");
    }

    #[test]
    fn hidden_text_comes_from_a_whole_table_region() {
        let styles = concat!(
            r#"<w:styles xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main">"#,
            r#"<w:style w:type="table" w:styleId="Whole">"#,
            r#"<w:tblStylePr w:type="wholeTable"><w:rPr><w:vanish/></w:rPr></w:tblStylePr>"#,
            r#"</w:style></w:styles>"#,
        );
        let body = concat!(
            r#"<w:tbl><w:tblPr><w:tblStyle w:val="Whole"/></w:tblPr>"#,
            r#"<w:tr><w:tc><w:p><w:r><w:t>Whole</w:t></w:r></w:p></w:tc></w:tr></w:tbl>"#,
        );
        let text = text_of(&package(body, &[("word/styles.xml", styles)]));
        assert!(text.contains("[hidden]Whole[/hidden]"), "{text}");
    }

    #[test]
    fn hidden_text_follows_a_vertical_merge_span() {
        let styles = concat!(
            r#"<w:styles xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main">"#,
            r#"<w:style w:type="table" w:styleId="Cond">"#,
            r#"<w:tblStylePr w:type="lastRow"><w:rPr><w:vanish/></w:rPr></w:tblStylePr>"#,
            r#"</w:style></w:styles>"#,
        );
        let body = concat!(
            r#"<w:tbl><w:tblPr><w:tblStyle w:val="Cond"/>"#,
            r#"<w:tblLook w:lastRow="1"/></w:tblPr>"#,
            r#"<w:tblGrid><w:gridCol/></w:tblGrid>"#,
            r#"<w:tr><w:tc><w:tcPr><w:vMerge w:val="restart"/></w:tcPr>"#,
            r#"<w:p><w:r><w:t>Merged</w:t></w:r></w:p></w:tc></w:tr>"#,
            r#"<w:tr><w:tc><w:tcPr><w:vMerge/></w:tcPr><w:p/></w:tc></w:tr>"#,
            r#"</w:tbl>"#,
        );
        let text = text_of(&package(body, &[("word/styles.xml", styles)]));
        assert!(text.contains("[hidden]Merged[/hidden]"), "{text}");
    }

    #[test]
    fn hidden_text_ignores_tracked_property_change_geometry() {
        let styles = concat!(
            r#"<w:styles xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main">"#,
            r#"<w:style w:type="table" w:styleId="Cond">"#,
            r#"<w:tblStylePr w:type="lastCol"><w:rPr><w:vanish/></w:rPr></w:tblStylePr>"#,
            r#"</w:style></w:styles>"#,
        );
        let body = concat!(
            r#"<w:tbl><w:tblPr><w:tblStyle w:val="Cond"/>"#,
            r#"<w:tblLook w:lastColumn="1"/></w:tblPr>"#,
            r#"<w:tblGrid><w:gridCol/>"#,
            r#"<w:tblGridChange w:id="1"><w:tblGrid><w:gridCol/><w:gridCol/></w:tblGrid></w:tblGridChange>"#,
            r#"<w:gridCol/></w:tblGrid>"#,
            r#"<w:tr><w:tc><w:p><w:r><w:t>First</w:t></w:r></w:p></w:tc>"#,
            r#"<w:tc><w:tcPr><w:tcPrChange w:id="2"><w:tcPr><w:gridSpan w:val="2"/></w:tcPr></w:tcPrChange></w:tcPr>"#,
            r#"<w:p><w:r><w:t>Second</w:t></w:r></w:p></w:tc></w:tr></w:tbl>"#,
        );
        let text = text_of(&package(body, &[("word/styles.xml", styles)]));
        assert!(text.contains("[hidden]Second[/hidden]"), "{text}");
    }

    #[test]
    fn a_tbl_look_none_flag_is_off() {
        let styles = concat!(
            r#"<w:styles xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main">"#,
            r#"<w:style w:type="table" w:styleId="Cond">"#,
            r#"<w:tblStylePr w:type="firstRow"><w:rPr><w:vanish/></w:rPr></w:tblStylePr>"#,
            r#"</w:style></w:styles>"#,
        );
        let body = concat!(
            r#"<w:tbl><w:tblPr><w:tblStyle w:val="Cond"/>"#,
            r#"<w:tblLook w:firstRow="none"/></w:tblPr>"#,
            r#"<w:tr><w:tc><w:p><w:r><w:t>Shown</w:t></w:r></w:p></w:tc></w:tr></w:tbl>"#,
        );
        let text = text_of(&package(body, &[("word/styles.xml", styles)]));
        assert!(!text.contains("[hidden]Shown[/hidden]"), "{text}");
    }

    #[test]
    fn a_hidden_run_does_not_number_its_note_reference() {
        let body = concat!(
            r#"<w:p><w:r><w:rPr><w:vanish/></w:rPr><w:t>hidden</w:t>"#,
            r#"<w:footnoteReference w:id="1"/></w:r>"#,
            r#"<w:r><w:footnoteReference w:id="2"/></w:r></w:p>"#,
        );
        let footnotes = concat!(
            r#"<w:footnotes>"#,
            r#"<w:footnote w:id="1"><w:p><w:r><w:t>one</w:t></w:r></w:p></w:footnote>"#,
            r#"<w:footnote w:id="2"><w:p><w:r><w:t>two</w:t></w:r></w:p></w:footnote>"#,
            r#"</w:footnotes>"#,
        );
        let text = text_of(&package(body, &[("word/footnotes.xml", footnotes)]));
        assert!(
            text.starts_with("[hidden]hidden[/hidden][footnote 1]\n"),
            "{text}"
        );
    }

    #[test]
    fn docx_numbers_footnotes_in_the_stated_format_and_restart() {
        let body = r#"<w:p><w:r><w:t>First</w:t></w:r><w:r><w:footnoteReference w:id="9"/></w:r>\
<w:r><w:footnoteReference w:id="3"/></w:r></w:p>\
<w:p><w:pPr><w:sectPr><w:footnotePr><w:numFmt w:val="lowerRoman"/>\
<w:numRestart w:val="eachSect"/></w:footnotePr></w:sectPr></w:pPr></w:p>\
<w:p><w:r><w:t>Second</w:t></w:r><w:r><w:footnoteReference w:id="12"/></w:r></w:p>"#;
        let footnotes = r#"<w:footnotes>\
<w:footnote w:id="9"><w:p><w:r><w:t>nine</w:t></w:r></w:p></w:footnote>\
<w:footnote w:id="3"><w:p><w:r><w:t>three</w:t></w:r></w:p></w:footnote>\
<w:footnote w:id="12"><w:p><w:r><w:t>twelve</w:t></w:r></w:p></w:footnote>\
</w:footnotes>"#;
        let settings = r#"<w:settings><w:footnotePr><w:numFmt w:val="lowerRoman"/>\
<w:numRestart w:val="eachSect"/></w:footnotePr></w:settings>"#;
        let bytes = package(
            body,
            &[
                ("word/footnotes.xml", footnotes),
                ("word/settings.xml", settings),
            ],
        );
        let text = text_of(&bytes);
        assert!(
            text.starts_with("First[footnote i][footnote ii]\nSecond[footnote i]\n"),
            "{text}"
        );
    }

    #[test]
    fn a_single_section_body_level_sect_pr_numbers_its_notes() {
        let body = r#"<w:p><w:r><w:t>Body</w:t></w:r>\
<w:r><w:footnoteReference w:id="1"/></w:r></w:p>\
<w:sectPr><w:footnotePr><w:numFmt w:val="lowerRoman"/></w:footnotePr></w:sectPr>"#;
        let footnotes = r#"<w:footnotes><w:footnote w:id="1">\
<w:p><w:r><w:t>note</w:t></w:r></w:p></w:footnote></w:footnotes>"#;
        let text = text_of(&package(body, &[("word/footnotes.xml", footnotes)]));
        assert!(text.starts_with("Body[footnote i]\n"), "{text}");
    }

    #[test]
    fn each_section_uses_its_own_note_numbering() {
        let body = r#"<w:p><w:r><w:t>One</w:t></w:r>\
<w:r><w:footnoteReference w:id="1"/></w:r></w:p>\
<w:p><w:pPr><w:sectPr><w:footnotePr><w:numFmt w:val="lowerRoman"/>\
</w:footnotePr></w:sectPr></w:pPr></w:p>\
<w:p><w:r><w:t>Two</w:t></w:r><w:r><w:footnoteReference w:id="2"/></w:r></w:p>\
<w:sectPr><w:footnotePr><w:numFmt w:val="upperLetter"/>\
<w:numRestart w:val="eachSect"/></w:footnotePr></w:sectPr>"#;
        let footnotes = r#"<w:footnotes>\
<w:footnote w:id="1"><w:p><w:r><w:t>one</w:t></w:r></w:p></w:footnote>\
<w:footnote w:id="2"><w:p><w:r><w:t>two</w:t></w:r></w:p></w:footnote></w:footnotes>"#;
        let text = text_of(&package(body, &[("word/footnotes.xml", footnotes)]));
        assert!(
            text.starts_with("One[footnote i]\nTwo[footnote A]\n"),
            "{text}"
        );
    }

    #[test]
    fn each_page_restart_resets_at_a_page_break_before() {
        let body = r#"<w:p><w:r><w:footnoteReference w:id="1"/></w:r></w:p>\
<w:p><w:pPr><w:pageBreakBefore/></w:pPr><w:r><w:footnoteReference w:id="2"/></w:r></w:p>"#;
        let footnotes = r#"<w:footnotes>\
<w:footnote w:id="1"><w:p><w:r><w:t>one</w:t></w:r></w:p></w:footnote>\
<w:footnote w:id="2"><w:p><w:r><w:t>two</w:t></w:r></w:p></w:footnote></w:footnotes>"#;
        let settings = r#"<w:settings><w:footnotePr><w:numFmt w:val="lowerRoman"/>\
<w:numRestart w:val="eachPage"/></w:footnotePr></w:settings>"#;
        let text = text_of(&package(
            body,
            &[
                ("word/footnotes.xml", footnotes),
                ("word/settings.xml", settings),
            ],
        ));
        assert!(text.starts_with("[footnote i]\n[footnote i]\n"), "{text}");
    }

    #[test]
    fn each_page_restart_resets_at_a_next_page_section() {
        let body = r#"<w:p><w:r><w:footnoteReference w:id="1"/></w:r></w:p>\
<w:p><w:pPr><w:sectPr><w:type w:val="continuous"/></w:sectPr></w:pPr></w:p>\
<w:p><w:r><w:footnoteReference w:id="2"/></w:r></w:p>\
<w:sectPr><w:type w:val="nextPage"/></w:sectPr>"#;
        let footnotes = r#"<w:footnotes>\
<w:footnote w:id="1"><w:p><w:r><w:t>one</w:t></w:r></w:p></w:footnote>\
<w:footnote w:id="2"><w:p><w:r><w:t>two</w:t></w:r></w:p></w:footnote></w:footnotes>"#;
        let settings = r#"<w:settings><w:footnotePr><w:numFmt w:val="lowerRoman"/>\
<w:numRestart w:val="eachPage"/></w:footnotePr></w:settings>"#;
        let text = text_of(&package(
            body,
            &[
                ("word/footnotes.xml", footnotes),
                ("word/settings.xml", settings),
            ],
        ));
        assert!(text.starts_with("[footnote i]\n[footnote i]\n"), "{text}");
    }

    #[test]
    fn a_section_inside_a_property_change_is_not_a_section() {
        let body = r#"<w:p><w:pPr><w:pPrChange><w:pPr><w:sectPr>\
<w:footnotePr><w:numFmt w:val="upperRoman"/></w:footnotePr></w:sectPr></w:pPr></w:pPrChange></w:pPr>\
<w:r><w:footnoteReference w:id="1"/></w:r></w:p>\
<w:sectPr><w:footnotePr><w:numFmt w:val="lowerRoman"/></w:footnotePr></w:sectPr>"#;
        let footnotes = r#"<w:footnotes><w:footnote w:id="1">\
<w:p><w:r><w:t>note</w:t></w:r></w:p></w:footnote></w:footnotes>"#;
        let text = text_of(&package(body, &[("word/footnotes.xml", footnotes)]));
        assert!(
            text.contains("[footnote i]") && !text.contains("[footnote I]"),
            "{text}"
        );
    }

    #[test]
    fn a_section_states_the_start_of_a_continuous_restart() {
        let body = r#"<w:p><w:r><w:t>Body</w:t></w:r>\
<w:r><w:footnoteReference w:id="1"/></w:r></w:p>\
<w:sectPr><w:footnotePr><w:numFmt w:val="lowerRoman"/>\
<w:numStart w:val="5"/></w:footnotePr></w:sectPr>"#;
        let footnotes = r#"<w:footnotes><w:footnote w:id="1">\
<w:p><w:r><w:t>note</w:t></w:r></w:p></w:footnote></w:footnotes>"#;
        let text = text_of(&package(body, &[("word/footnotes.xml", footnotes)]));
        assert!(text.starts_with("Body[footnote v]\n"), "{text}");
    }

    #[test]
    fn each_page_restart_resets_at_an_explicit_page_break() {
        let body = r#"<w:p><w:r><w:footnoteReference w:id="1"/></w:r>\
<w:r><w:br w:type="page"/></w:r>\
<w:r><w:footnoteReference w:id="2"/></w:r>\
<w:r><w:cr/></w:r>\
<w:r><w:lastRenderedPageBreak/></w:r>\
<w:r><w:footnoteReference w:id="3"/></w:r></w:p>"#;
        let footnotes = r#"<w:footnotes>\
<w:footnote w:id="1"><w:p><w:r><w:t>one</w:t></w:r></w:p></w:footnote>\
<w:footnote w:id="2"><w:p><w:r><w:t>two</w:t></w:r></w:p></w:footnote>\
<w:footnote w:id="3"><w:p><w:r><w:t>three</w:t></w:r></w:p></w:footnote></w:footnotes>"#;
        let settings = r#"<w:settings><w:footnotePr><w:numFmt w:val="lowerRoman"/>\
<w:numRestart w:val="eachPage"/></w:footnotePr></w:settings>"#;
        let text = text_of(&package(
            body,
            &[
                ("word/footnotes.xml", footnotes),
                ("word/settings.xml", settings),
            ],
        ));
        assert!(
            text.starts_with("[footnote i]\n[footnote i]\n[footnote i]\n"),
            "{text}"
        );
    }

    #[test]
    fn a_text_box_section_does_not_shift_the_sections_after_it() {
        let body = r#"<w:p><w:r><w:t>One</w:t></w:r><w:r><w:footnoteReference w:id="1"/></w:r></w:p>\
<w:p><w:r><w:drawing><w:txbxContent><w:p><w:pPr><w:sectPr><w:footnotePr>\
<w:numFmt w:val="upperLetter"/></w:footnotePr></w:sectPr></w:pPr>\
<w:r><w:t>box</w:t></w:r></w:p></w:txbxContent></w:drawing></w:r></w:p>\
<w:p><w:pPr><w:sectPr><w:footnotePr><w:numFmt w:val="lowerRoman"/>\
</w:footnotePr></w:sectPr></w:pPr></w:p>\
<w:p><w:r><w:t>Two</w:t></w:r><w:r><w:footnoteReference w:id="2"/></w:r></w:p>\
<w:sectPr><w:footnotePr><w:numFmt w:val="lowerRoman"/></w:footnotePr></w:sectPr>"#;
        let footnotes = r#"<w:footnotes>\
<w:footnote w:id="1"><w:p><w:r><w:t>one</w:t></w:r></w:p></w:footnote>\
<w:footnote w:id="2"><w:p><w:r><w:t>two</w:t></w:r></w:p></w:footnote></w:footnotes>"#;
        let text = text_of(&package(body, &[("word/footnotes.xml", footnotes)]));
        assert!(
            text.starts_with("One[footnote i]\n[text box]\n  box\nTwo[footnote ii]\n"),
            "{text}"
        );
    }

    #[test]
    fn a_note_reference_matches_its_definition_whatever_its_id_spacing() {
        let body = r#"<w:p><w:r><w:footnoteReference w:id=" 09 "/></w:r></w:p>"#;
        let footnotes = r#"<w:footnotes><w:footnote w:id="9">\
<w:p><w:r><w:t>nine</w:t></w:r></w:p></w:footnote></w:footnotes>"#;
        let text = text_of(&package(body, &[("word/footnotes.xml", footnotes)]));
        assert!(text.starts_with("[footnote 1]\n"), "{text}");
        assert!(text.contains("Footnote 1:\n  nine"), "{text}");
    }

    /// A comment range runs inside one part — after a header or a notes part as
    /// much as beside another body block — and a referenced definition is
    /// reported even when it holds nothing: its anchor would otherwise name a
    /// block that is not there. One nothing references and that holds nothing
    /// stays out.
    #[test]
    fn docx_resets_a_comment_range_between_parts() {
        let between_body = r#"<w:p><w:commentRangeStart w:id="2"/>\
<w:r><w:t>body</w:t></w:r>\
<w:commentRangeEnd w:id="2"/>\
</w:p>\
<w:sectPr><w:headerReference w:type="default" r:id="rId1"/></w:sectPr>"#;
        let between = package(
            between_body,
            &[
                (
                    "word/_rels/document.xml.rels",
                    &rels(&format!(
                        "{}{}",
                        rel("rId1", "header", "header1.xml"),
                        rel("rId2", "comments", "comments.xml"),
                    )),
                ),
                (
                    "word/header1.xml",
                    r#"<w:hdr><w:p><w:r><w:commentReference w:id="2"/></w:r></w:p></w:hdr>"#,
                ),
                (
                    "word/comments.xml",
                    r#"<w:comments><w:comment w:id="2" w:author="Ivan Petrov"><w:p><w:r><w:t>note</w:t></w:r></w:p></w:comment></w:comments>"#,
                ),
            ],
        );

        let notes_body = r#"<w:p><w:commentRangeStart w:id="2"/>\
<w:r><w:t>body</w:t></w:r>\
<w:r><w:footnoteReference w:id="1"/></w:r></w:p>"#;
        let before_notes = package(
            notes_body,
            &[
                (
                    "word/_rels/document.xml.rels",
                    &rels(&rel("rId5", "footnotes", "footnotes.xml")),
                ),
                (
                    "word/footnotes.xml",
                    r#"<w:footnotes><w:footnote w:id="1">\
<w:p><w:r><w:commentReference w:id="2"/></w:r></w:p></w:footnote></w:footnotes>"#,
                ),
                (
                    "word/comments.xml",
                    r#"<w:comments><w:comment w:id="2" w:author="Ivan Petrov">\
<w:p><w:r><w:t>note</w:t></w:r></w:p></w:comment></w:comments>"#,
                ),
            ],
        );

        let empty_body = r#"<w:p><w:r><w:t>Text</w:t></w:r>\
<w:r><w:footnoteReference w:id="1"/></w:r>\
<w:r><w:footnoteReference w:id="2"/></w:r></w:p>"#;
        let empty_definition = package(
            empty_body,
            &[
                (
                    "word/_rels/document.xml.rels",
                    &rels(&rel("rId5", "footnotes", "footnotes.xml")),
                ),
                (
                    "word/footnotes.xml",
                    "<w:footnotes>\
<w:footnote w:id=\"1\"><w:p/></w:footnote>\
<w:footnote w:id=\"2\"><w:p><w:r><w:t>note</w:t></w:r></w:p></w:footnote>\
<w:footnote w:id=\"3\"><w:p/></w:footnote>\
</w:footnotes>",
                ),
            ],
        );

        let cases: Vec<(&str, Vec<u8>, &str)> = vec![
            (
                "a range opened in the body and a point in a header",
                between,
                "[comment 1 starts]body[comment 1 ends]\n\
                 Header (default):\n  [comment 1]\n\
                 Comment 1 (Ivan Petrov):\n  note",
            ),
            (
                "a range opened in the body and a point in a footnote",
                before_notes,
                "[comment 1 starts]body[footnote 1]\n\
                 Footnote 1:\n  [comment 1]\n\
                 Comment 1 (Ivan Petrov):\n  note",
            ),
            (
                "a referenced definition with no text",
                empty_definition,
                "Text[footnote 1][footnote 2]\n\
                 Footnote 1:\n\
                 Footnote 2:\n  note",
            ),
        ];
        for (label, bytes, expected) in cases {
            assert_eq!(text_of(&bytes), expected, "{label}");
        }
    }

    /// Every marker the walk raises, and the summary line that tallies them:
    /// `w:moveFrom`/`w:moveTo` are one move, not two — one moved range is one
    /// move whatever number of marks it brackets, and a range that brackets no
    /// moved content is no move the text shows.
    #[test]
    fn docx_names_tracked_changes_and_their_authors() {
        let cases = [
            (
                "every marker, with moveFrom and moveTo one move",
                r#"<w:p>\
<w:pPr><w:pPrChange w:author="Anna"/></w:pPr>\
<w:r><w:rPr><w:rPrChange w:author="Ivan Petrov"/></w:rPr><w:t>kept</w:t></w:r>\
<w:ins w:author="Ivan Petrov"><w:r><w:t xml:space="preserve"> added</w:t></w:r></w:ins>\
<w:del w:author="Anna"><w:r><w:delText xml:space="preserve"> gone</w:delText></w:r></w:del>\
<w:moveFrom w:author="Anna"><w:r><w:t xml:space="preserve"> away</w:t></w:r></w:moveFrom>\
<w:moveTo w:author="Anna"><w:r><w:t xml:space="preserve"> here</w:t></w:r></w:moveTo>\
<w:ins w:author="Ivan Petrov"/></w:p>"#,
                "Unaccepted tracked changes: 2 insertions, 1 deletion, 1 move, \
                 2 formatting changes (authors: Anna, Ivan Petrov).\n\n\
                 [fmt 2]kept[ins 3] added[/ins 3][del 4] gone[/del 4]\
                 [moved-away 5] away[/moved-away 5][moved-here 5] here[/moved-here 5]\
                 [ins 6][/ins 6][fmt ¶ 1]",
            ),
            (
                "a move bracketed by range marks",
                r#"<w:p>\
<w:moveFromRangeStart w:id="1" w:author="Anna" w:name="move1"/>\
<w:moveFrom w:author="Anna"><w:r><w:t>away</w:t></w:r></w:moveFrom>\
<w:moveTo w:author="Anna"><w:r><w:t>here</w:t></w:r></w:moveTo>\
<w:moveToRangeEnd w:id="2"/>\
<w:moveTo w:author="Anna"><w:r><w:t> and there</w:t></w:r></w:moveTo>\
</w:p>"#,
                "Unaccepted tracked changes: 1 move (authors: Anna).\n\n\
                 [moved-away 1]away[/moved-away 1][moved-here 1]here[/moved-here 1]\
                 [moved-here 1] and there[/moved-here 1]",
            ),
            (
                "a move bracketed only by range marks",
                r#"<w:moveFromRangeStart w:id="1" w:author="Anna" w:name="move1"/>\
<w:p><w:r><w:t>Plain</w:t></w:r></w:p>\
<w:moveFromRangeEnd w:id="1"/>"#,
                "Unaccepted tracked changes: 1 move (authors: Anna).\n\n\
                 [moved-away 1]Plain[/moved-away 1]",
            ),
            (
                "a move range the part never closes",
                r#"<w:moveFromRangeStart w:id="1" w:author="Anna" w:name="move1"/>\
<w:p><w:r><w:t>Plain</w:t></w:r></w:p>"#,
                "Unaccepted tracked changes: 1 move (authors: Anna).\n\n\
                 [moved-away 1]Plain[/moved-away 1]",
            ),
        ];
        for (label, body, expected) in cases {
            assert_eq!(text_of(&package(body, &[])), expected, "{label}");
        }
    }

    /// The paragraph mark's own revision is marked at the paragraph's end, a
    /// `w:sectPr/w:sectPrChange` is the section's, and the document's own last
    /// section lives in `w:body/w:sectPr`, where no paragraph is open: its
    /// revision is marked in the flow rather than only counted.
    #[test]
    fn docx_marks_the_paragraph_and_section_marks() {
        let cases = [
            (
                "a paragraph's own mark and a section inside it",
                r#"<w:p><w:pPr>\
<w:rPr><w:del w:author="Anna"/></w:rPr>\
<w:pPrChange w:author="Anna"/>\
<w:sectPr><w:sectPrChange w:author="Anna"/></w:sectPr>\
</w:pPr><w:r><w:t>Text</w:t></w:r></w:p>"#,
                "Unaccepted tracked changes: 1 deletion, 2 formatting changes \
                 (authors: Anna).\n\n\
                 Text[del ¶ 1][fmt ¶ 2][fmt section 3]",
            ),
            (
                "the document's last section",
                r#"<w:p><w:r><w:t>Body</w:t></w:r></w:p><w:sectPr><w:sectPrChange w:author="Anna"/></w:sectPr>"#,
                "Unaccepted tracked changes: 1 formatting change (authors: Anna).\n\n\
                 Body\n[fmt section 1]",
            ),
        ];
        for (label, body, expected) in cases {
            assert_eq!(text_of(&package(body, &[])), expected, "{label}");
        }
    }

    /// A heading's level comes from the paragraph's own `w:outlineLvl` — where
    /// the body-text value suppresses the style — or from its style chain, and a
    /// style id may name a heading even when the package states no styles at all.
    /// A heading that printed nothing gets no mark, and one whose only content
    /// is a block is marked on the line that block opens.
    #[test]
    fn docx_marks_a_heading_from_its_own_level_or_its_style() {
        let styles = concat!(
            r#"<w:styles xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main">"#,
            r#"<w:style w:type="paragraph" w:styleId="Normal"><w:name w:val="Normal"/></w:style>"#,
            r#"<w:style w:type="paragraph" w:styleId="H2"><w:name w:val="Heading 2"/></w:style>"#,
            r#"<w:style w:type="paragraph" w:styleId="Mine"><w:basedOn w:val="H2"/></w:style>"#,
            r#"<w:style w:type="paragraph" w:styleId="Q"><w:pPr><w:outlineLvl w:val="2"/></w:pPr></w:style>"#,
            r#"</w:styles>"#,
        );
        let styled_body = concat!(
            // (a) a style id that names a heading on its own.
            r#"<w:p><w:pPr><w:pStyle w:val="Heading1"/></w:pPr><w:r><w:t>A</w:t></w:r></w:p>"#,
            // (b) the paragraph's own outline level.
            r#"<w:p><w:pPr><w:outlineLvl w:val="1"/></w:pPr><w:r><w:t>B</w:t></w:r></w:p>"#,
            // (c) an ordinary style, and no style at all.
            r#"<w:p><w:pPr><w:pStyle w:val="Normal"/></w:pPr><w:r><w:t>C</w:t></w:r></w:p>"#,
            r#"<w:p><w:r><w:t>D</w:t></w:r></w:p>"#,
            // (d) the body-text outline level overrides the heading style.
            r#"<w:p><w:pPr><w:pStyle w:val="Heading2"/><w:outlineLvl w:val="9"/></w:pPr>"#,
            r#"<w:r><w:t>E</w:t></w:r></w:p>"#,
            // (e) a style whose name is a heading name.
            r#"<w:p><w:pPr><w:pStyle w:val="H2"/></w:pPr><w:r><w:t>F</w:t></w:r></w:p>"#,
            // (f) a style based on one that names a heading.
            r#"<w:p><w:pPr><w:pStyle w:val="Mine"/></w:pPr><w:r><w:t>G</w:t></w:r></w:p>"#,
            // (g) a style whose own properties carry an outline level.
            r#"<w:p><w:pPr><w:pStyle w:val="Q"/></w:pPr><w:r><w:t>H</w:t></w:r></w:p>"#,
            // (h) a style the part does not define and whose id is no heading.
            r#"<w:p><w:pPr><w:pStyle w:val="Nope"/></w:pPr><w:r><w:t>I</w:t></w:r></w:p>"#,
        );
        let with_styles = package(
            styled_body,
            &[
                (
                    "word/_rels/document.xml.rels",
                    &rels(&rel("rId9", "styles", "styles.xml")),
                ),
                ("word/styles.xml", styles),
            ],
        );

        let inline_body = concat!(
            r#"<w:p><w:r><w:t>before</w:t></w:r></w:p>"#,
            r#"<w:p><w:pPr><w:pStyle w:val="Heading1"/></w:pPr></w:p>"#,
            // A leading break opens an empty first line: the mark goes with the
            // heading's text, not on that empty line.
            r#"<w:p><w:pPr><w:outlineLvl w:val="0"/></w:pPr><w:r><w:br/><w:t>broken</w:t></w:r></w:p>"#,
            r#"<w:p><w:pPr><w:outlineLvl w:val="0"/></w:pPr><w:r><mc:AlternateContent>"#,
            r#"<mc:Choice Requires="wps"><w:drawing><wps:txbx><w:txbxContent>"#,
            r#"<w:p><w:r><w:t>boxed</w:t></w:r></w:p>"#,
            r#"</w:txbxContent></wps:txbx></w:drawing></mc:Choice>"#,
            r#"</mc:AlternateContent></w:r></w:p>"#,
            r#"<w:p><w:r><w:t>after</w:t></w:r></w:p>"#,
        );
        let inline = package(inline_body, &[]);

        let cases: Vec<(&str, Vec<u8>, &str)> = vec![
            (
                "a level from the paragraph, its style chain or its style id",
                with_styles,
                "[heading 1] A\n\
                 [heading 2] B\n\
                 C\n\
                 D\n\
                 E\n\
                 [heading 2] F\n\
                 [heading 2] G\n\
                 [heading 3] H\n\
                 I",
            ),
            (
                "a heading that printed a block or nothing",
                inline,
                "before\n[heading 1] broken\n[heading 1] [text box]\n  boxed\nafter",
            ),
        ];
        for (label, bytes, expected) in cases {
            assert_eq!(text_of(&bytes), expected, "{label}");
        }
    }

    /// A link shows the address it points at after its own text, an anchor alone
    /// reads as a link inside the document, a target the rels do not declare
    /// leaves the text alone — an anchor beside it included, since `internal`
    /// would be a claim the link does not make — and a part the link sits in
    /// resolves through that part's own relationships.
    #[test]
    fn docx_shows_a_hyperlink_s_address_with_its_text() {
        let body = concat!(
            r#"<w:p><w:hyperlink r:id="rId1"><w:r><w:t>ext</w:t></w:r></w:hyperlink></w:p>"#,
            r#"<w:p><w:hyperlink w:anchor="top"><w:r><w:t>here</w:t></w:r></w:hyperlink></w:p>"#,
            r#"<w:p><w:hyperlink r:id="rId9"><w:r><w:t>lost</w:t></w:r></w:hyperlink></w:p>"#,
            r#"<w:p><w:hyperlink r:id="rId9" w:anchor="top"><w:r><w:t>lost here</w:t></w:r></w:hyperlink></w:p>"#,
            r#"<w:p><w:hyperlink r:id="rId1" w:anchor="frag"><w:r><w:t>both</w:t></w:r></w:hyperlink></w:p>"#,
            r#"<w:p><w:hyperlink r:id="rId2"><w:r><w:t>body</w:t></w:r></w:hyperlink></w:p>"#,
            // A link whose content is a picture alone: the reading prints no
            // inline picture, so the address is what it can say about the link.
            r#"<w:p><w:hyperlink r:id="rId1"><w:r><w:drawing/></w:r></w:hyperlink></w:p>"#,
            // A link whose content is a block: the address opens the line after
            // the block rather than the block's own inner line.
            r#"<w:p><w:hyperlink r:id="rId1"><w:r><mc:AlternateContent>"#,
            r#"<mc:Choice Requires="wps"><w:drawing><wps:txbx><w:txbxContent>"#,
            r#"<w:p><w:r><w:t>boxed</w:t></w:r></w:p>"#,
            r#"</w:txbxContent></wps:txbx></w:drawing></mc:Choice>"#,
            r#"</mc:AlternateContent></w:r></w:hyperlink></w:p>"#,
            r#"<w:sectPr><w:headerReference w:type="default" r:id="rId3"/></w:sectPr>"#,
        );
        let body_rels = rels(&format!(
            "{}{}{}",
            rel("rId1", "hyperlink", "https://example.com/a"),
            rel("rId2", "hyperlink", "https://body.example/b"),
            rel("rId3", "header", "header1.xml"),
        ));
        let header = r#"<w:hdr><w:p><w:hyperlink r:id="rId2"><w:r><w:t>head</w:t></w:r></w:hyperlink></w:p></w:hdr>"#;
        let header_rels = rels(&rel("rId2", "hyperlink", "https://header.example/c"));
        let bytes = package(
            body,
            &[
                ("word/_rels/document.xml.rels", &body_rels),
                ("word/header1.xml", header),
                ("word/_rels/header1.xml.rels", &header_rels),
            ],
        );
        assert_eq!(
            text_of(&bytes),
            "ext (link: https://example.com/a)\n\
             here (link: internal)\n\
             lost\n\
             lost here\n\
             both (link: https://example.com/a#frag)\n\
             body (link: https://body.example/b)\n\
             (link: https://example.com/a)\n\
             [text box]\n  boxed\n(link: https://example.com/a)\n\
             Header (default):\n  head (link: https://header.example/c)"
        );
    }

    /// A document-controlled address is bounded: the mark never lets a target's
    /// length decide the shape of the line its text stands on.
    #[test]
    fn docx_bounds_a_link_address() {
        let target = "x".repeat(400);
        let body =
            r#"<w:p><w:hyperlink r:id="rId1"><w:r><w:t>long</w:t></w:r></w:hyperlink></w:p>"#;
        let bytes = package(
            body,
            &[(
                "word/_rels/document.xml.rels",
                &rels(&rel("rId1", "hyperlink", &target)),
            )],
        );
        let text = text_of(&bytes);
        let address = text
            .strip_prefix("long (link: ")
            .and_then(|rest| rest.strip_suffix(')'))
            .expect("a link mark");
        assert_eq!(
            address,
            format!("{}…", "x".repeat(max_link_target_chars() - 1))
        );
    }

    /// Word writes a text box twice — as an `mc:Choice` and as the
    /// `mc:Fallback` beside it — and reading both would report it twice, in the
    /// body and in a header alike.
    #[test]
    fn docx_reads_a_word_text_box_once() {
        let body = r#"<w:p><w:r><mc:AlternateContent>\
<mc:Choice Requires="wps"><w:drawing><wps:txbx><w:txbxContent>\
<w:p><w:r><w:t>one</w:t></w:r></w:p><w:p><w:r><w:t>two</w:t></w:r></w:p>\
</w:txbxContent></wps:txbx></w:drawing></mc:Choice>\
<mc:Fallback><w:pict><v:textbox><w:txbxContent>\
<w:p><w:r><w:t>one</w:t></w:r></w:p><w:p><w:r><w:t>two</w:t></w:r></w:p>\
</w:txbxContent></v:textbox></w:pict></mc:Fallback>\
</mc:AlternateContent></w:r><w:r><w:t>after</w:t></w:r></w:p>"#;

        let header_body = r#"<w:p><w:r><w:t>Body</w:t></w:r></w:p>
<w:sectPr><w:headerReference w:type="default" r:id="rId1"/></w:sectPr>"#;
        let choice = r#"<mc:Choice Requires="wps"><w:drawing><wps:txbx><w:txbxContent>\
<w:p><w:r><w:t>box</w:t></w:r></w:p></w:txbxContent></wps:txbx></w:drawing></mc:Choice>"#;
        let fallback = r"<mc:Fallback><w:pict><v:textbox><w:txbxContent>\
<w:p><w:r><w:t>box</w:t></w:r></w:p></w:txbxContent></v:textbox></w:pict></mc:Fallback>";
        let header = format!(
            "<w:hdr><w:p><w:r><mc:AlternateContent>{choice}{fallback}</mc:AlternateContent></w:r></w:p></w:hdr>"
        );
        let header_box = package(
            header_body,
            &[
                (
                    "word/_rels/document.xml.rels",
                    &rels(&rel("rId1", "header", "header1.xml")),
                ),
                ("word/header1.xml", &header),
            ],
        );

        let cases: Vec<(&str, Vec<u8>, &str)> = vec![
            (
                "a body text box written as a choice and a fallback",
                package(body, &[]),
                "[text box]\n  one\n  two\nafter",
            ),
            (
                "a header text box written as a choice and a fallback",
                header_box,
                "Body\nHeader (default):\n  [text box]\n    box",
            ),
        ];
        for (label, bytes, expected) in cases {
            assert_eq!(text_of(&bytes), expected, "{label}");
        }
    }

    /// Only the alternate copy that rendered counts: the `mc:Fallback` is
    /// discarded whether it repeats the choice's revisions or carries them
    /// alone, a copy that rendered nothing yields to the next one, and a
    /// fallback speaks only when no choice has content.
    #[test]
    fn docx_reads_only_the_alternate_copy_that_rendered() {
        let repeated_revisions = r#"<w:p><w:r><mc:AlternateContent>\
<mc:Choice Requires="wps"><w:drawing><wps:txbx><w:txbxContent>\
<w:p><w:ins w:author="Anna"><w:r><w:t>once</w:t></w:r></w:ins></w:p>\
</w:txbxContent></wps:txbx></w:drawing></mc:Choice>\
<mc:Fallback><w:pict><v:textbox><w:txbxContent>\
<w:p><w:ins w:author="Anna"><w:r><w:t>once</w:t></w:r></w:ins></w:p>\
</w:txbxContent></v:textbox></w:pict></mc:Fallback>\
</mc:AlternateContent></w:r></w:p>"#;

        let marker_from_discarded = r#"<w:tbl><w:tblGrid><w:gridCol/></w:tblGrid>
<w:tr><w:tc><w:p><w:r><mc:AlternateContent>\
<mc:Choice Requires="wps"><w:drawing><wps:txbx><w:txbxContent>\
<w:p><w:r><w:t>box</w:t></w:r></w:p></w:txbxContent></wps:txbx></w:drawing></mc:Choice>\
<mc:Fallback><w:pict><v:textbox><w:txbxContent>\
<w:p><w:r><w:t>box</w:t></w:r></w:p></w:txbxContent>\
<w:tblGridChange w:author="QA"/></v:textbox></w:pict></mc:Fallback>\
</mc:AlternateContent></w:r></w:p></w:tc></w:tr>
</w:tbl>"#;

        let empty_choice = r#"<w:p><w:r><mc:AlternateContent>\
<mc:Choice Requires="wps"><w:tbl><w:tblPr><w:tblPrChange w:author="Anna"/></w:tblPr></w:tbl></mc:Choice>\
<mc:Choice Requires="wpg"><w:drawing><wps:txbx><w:txbxContent>\
<w:p><w:ins w:author="Anna"><w:r><w:t>once</w:t></w:r></w:ins></w:p>\
</w:txbxContent></wps:txbx></w:drawing></mc:Choice>\
</mc:AlternateContent></w:r></w:p>"#;

        let fallback_body = r#"<w:p><mc:AlternateContent>\
<mc:Choice Requires="wps"><w:drawing/></mc:Choice>\
<mc:Fallback><w:pict><v:textbox><w:txbxContent><w:p><w:r><w:t>vml</w:t></w:r></w:p>\
</w:txbxContent></v:textbox></w:pict></mc:Fallback>\
</mc:AlternateContent></w:p>"#;

        let later_choice = r#"<w:p><mc:AlternateContent>\
<mc:Choice Requires="wps"><w:drawing/></mc:Choice>\
<mc:Choice Requires="wpg"><w:drawing><wps:txbx><w:txbxContent>\
<w:p><w:r><w:t>second</w:t></w:r></w:p></w:txbxContent></wps:txbx></w:drawing></mc:Choice>\
<mc:Fallback><w:pict><v:textbox><w:txbxContent>\
<w:p><w:r><w:t>vml</w:t></w:r></w:p></w:txbxContent></v:textbox></w:pict></mc:Fallback>\
</mc:AlternateContent></w:p>"#;

        let cases = [
            (
                "revisions of the copy word writes twice",
                repeated_revisions,
                "Unaccepted tracked changes: 1 insertion (authors: Anna).\n\n\
                 [text box]\n  [ins 1]once[/ins 1]",
            ),
            (
                "a discarded copy raises no marker",
                marker_from_discarded,
                "Table 1: 1 row, 1 column\n  R1: C1: [text box]   box",
            ),
            (
                "a copy that rendered nothing is not tallied",
                empty_choice,
                "Unaccepted tracked changes: 1 insertion (authors: Anna).\n\n\
                 [text box]\n  [ins 1]once[/ins 1]",
            ),
            (
                "a choice that renders nothing leaves the fallback",
                fallback_body,
                "[text box]\n  vml",
            ),
            (
                "a later choice that has content",
                later_choice,
                "[text box]\n  second",
            ),
        ];
        for (label, body, expected) in cases {
            assert_eq!(text_of(&package(body, &[])), expected, "{label}");
        }
    }

    #[test]
    fn an_embedded_objects_preview_text_is_not_document_text() {
        let body = r#"<w:p>\
<w:r><w:t xml:space="preserve">before </w:t></w:r>\
<w:r><w:object><v:shape><v:textbox><w:txbxContent>\
<w:p><w:r><w:t>preview</w:t></w:r></w:p>\
</w:txbxContent></v:textbox></v:shape></w:object></w:r>\
<w:r><w:t>after</w:t></w:r></w:p>"#;
        assert_eq!(
            text_of(&package(body, &[])),
            "before \nEmbedded object (embedded part)\nafter"
        );
    }

    #[test]
    fn a_self_closing_word_object_is_named_where_it_sits() {
        let body = r#"<w:p>\
<w:r><w:t xml:space="preserve">before </w:t></w:r>\
<w:r><w:object/></w:r>\
<w:r><w:t>after</w:t></w:r></w:p>"#;
        assert_eq!(
            text_of(&package(body, &[])),
            "before \nEmbedded object (embedded part)\nafter"
        );
    }

    /// A complex field's instruction is reported at its `separate` — the cached
    /// result after it is ordinary text — a field that never separates is
    /// reported at its `end`, and a `w:fldChar begin` a part never closes is
    /// reported where the part ends, with the text it was holding.
    #[test]
    fn docx_reports_field_instructions_and_their_results() {
        let cases = [
            (
                "a field that separates and one that never does",
                r#"<w:p>\
<w:r><w:fldChar w:fldCharType="begin"/></w:r>\
<w:r><w:instrText xml:space="preserve"> PAGE \</w:instrText></w:r>\
<w:r><w:instrText xml:space="preserve">* MERGEFORMAT </w:instrText></w:r>\
<w:r><w:fldChar w:fldCharType="separate"/></w:r>\
<w:r><w:t>7</w:t></w:r>\
<w:r><w:fldChar w:fldCharType="end"/></w:r>\
<w:r><w:fldChar w:fldCharType="begin"/></w:r>\
<w:r><w:instrText>DATE</w:instrText></w:r>\
<w:r><w:fldChar w:fldCharType="end"/></w:r>\
</w:p>"#,
                "[field PAGE \\* MERGEFORMAT]7[field DATE]",
            ),
            (
                "a field a part left open",
                r#"<w:p><w:r><w:t xml:space="preserve">Before </w:t></w:r>\
<w:r><w:fldChar w:fldCharType="begin"/></w:r>\
<w:r><w:instrText>PAGE</w:instrText></w:r>\
<w:r><w:t>After</w:t></w:r></w:p>"#,
                "Before \n[field PAGE]After",
            ),
        ];
        for (label, body, expected) in cases {
            assert_eq!(text_of(&package(body, &[])), expected, "{label}");
        }
    }

    /// A field's instruction is reported up to the cap — with no separator left
    /// dangling when the cap falls between two words.
    #[test]
    fn docx_caps_a_field_instruction_without_a_trailing_space() {
        let instruction = format!("{} bcd", "a".repeat(max_field_instruction_chars() - 1));
        let body = format!(
            r#"<w:p><w:r><w:fldSimple w:instr="{instruction}"><w:r><w:t>x</w:t></w:r></w:fldSimple></w:r></w:p>"#
        );
        assert_eq!(
            text_of(&package(&body, &[])),
            format!("[field {}]x", "a".repeat(max_field_instruction_chars() - 1))
        );
    }

    /// A body that cannot be read as XML is the one part whose failure costs
    /// the whole package.
    #[test]
    fn docx_reports_an_unparsable_body_as_unreadable() {
        let bytes = zip_fixture(&[("word/document.xml", b"<w:document><w:body><w:p></w:body>")]);
        let dir = tempfile::tempdir().expect("tempdir");
        assert!(matches!(
            convert_docx(&bytes, dir.path()),
            DocOutcome::Unreadable { .. }
        ));
    }

    /// A notes part that is named but will not parse costs only its own blocks,
    /// and the walk past it still reaches the body's text.
    #[test]
    fn docx_skips_a_notes_part_it_cannot_parse() {
        let body =
            r#"<w:p><w:r><w:t>Body</w:t></w:r><w:r><w:footnoteReference w:id="1"/></w:r></w:p>"#;
        let bytes = package(
            body,
            &[
                (
                    "word/_rels/document.xml.rels",
                    &rels(&rel("rId5", "footnotes", "footnotes.xml")),
                ),
                ("word/footnotes.xml", "<w:footnotes><w:footnote"),
            ],
        );
        assert_eq!(text_of(&bytes), "Body[footnote ?]");
    }

    /// A package whose body draws eight charts — cached values, table-only values, none at
    /// all, not a chart, the extended schema, a bubble's sizes, an unreproducible format and
    /// one past the reading's bounds — so every chart mark the shared list names is a
    /// spelling a real reading raises.
    fn charts_package() -> Vec<u8> {
        let drawing = |id: &str| {
            format!(
                r#"<w:p><w:drawing><wp:inline><a:graphic><a:graphicData><c:chart r:id="{id}"/></a:graphicData></a:graphic></wp:inline></w:drawing></w:p>"#
            )
        };
        let charts_body: String = (1..=8).fold(String::new(), |body, id| {
            format!("{body}{}", drawing(&format!("rId{id}")))
        });
        let uncached = concat!(
            r#"<c:chartSpace xmlns:c="http://schemas.openxmlformats.org/drawingml/2006/chart"><c:chart><c:plotArea><c:barChart><c:ser>"#,
            r#"<c:val><c:numRef><c:f>Sheet1!$B$2:$B$3</c:f></c:numRef></c:val>"#,
            r#"</c:ser></c:barChart></c:plotArea></c:chart></c:chartSpace>"#,
        );
        let attached = uncached.replace("<c:chart>", r#"<c:externalData r:id="rId9"/><c:chart>"#);
        let bubble = concat!(
            r#"<c:chartSpace xmlns:c="http://schemas.openxmlformats.org/drawingml/2006/chart"><c:chart><c:plotArea><c:bubbleChart><c:ser>"#,
            r#"<c:val><c:numCache><c:pt idx="0"><c:v>10</c:v></c:pt></c:numCache></c:val>"#,
            r#"<c:bubbleSize><c:numCache><c:pt idx="0"><c:v>12</c:v></c:pt></c:numCache></c:bubbleSize>"#,
            r#"</c:ser></c:bubbleChart></c:plotArea></c:chart></c:chartSpace>"#,
        );
        let stored = concat!(
            r#"<c:chartSpace xmlns:c="http://schemas.openxmlformats.org/drawingml/2006/chart"><c:chart><c:plotArea><c:pieChart><c:ser>"#,
            r#"<c:val><c:numCache><c:formatCode>0.00 @</c:formatCode><c:pt idx="0"><c:v>1.5</c:v></c:pt></c:numCache></c:val>"#,
            r#"</c:ser></c:pieChart></c:plotArea></c:chart></c:chartSpace>"#,
        );
        // Past the reading's bounds: more series, points and texts than it prints.
        let mut sers = String::new();
        for series in 0..9 {
            let mut points = String::new();
            for point in 0..if series == 0 { 28 } else { 1 } {
                let _ = write!(points, r#"<c:pt idx="{point}"><c:v>{point}</c:v></c:pt>"#);
            }
            let _ = write!(
                sers,
                r#"<c:ser><c:tx><c:strRef><c:strCache><c:pt idx="0"><c:v>S{series}</c:v></c:pt></c:strCache></c:strRef></c:tx><c:val><c:numCache>{points}</c:numCache></c:val></c:ser>"#
            );
        }
        let mut axes = String::new();
        for axis in 0..7 {
            let _ = write!(
                axes,
                r"<c:catAx><c:title><c:tx><c:rich><a:p><a:r><a:t>Axis {axis}</a:t></a:r></a:p></c:rich></c:tx></c:title></c:catAx>"
            );
        }
        let bounded = format!(
            r#"<c:chartSpace xmlns:c="http://schemas.openxmlformats.org/drawingml/2006/chart"><c:chart><c:plotArea>{axes}<c:barChart><c:barDir val="col"/>{sers}</c:barChart></c:plotArea></c:chart></c:chartSpace>"#
        );
        package(
            &charts_body,
            &[
                (
                    "word/_rels/document.xml.rels",
                    &rels(&{
                        let mut rels = String::new();
                        for id in 1..=8 {
                            let _ = write!(
                                rels,
                                "{}",
                                rel(
                                    &format!("rId{id}"),
                                    "chart",
                                    &format!("charts/chart{id}.xml")
                                )
                            );
                        }
                        rels
                    }),
                ),
                ("word/charts/chart1.xml", COLUMN_CHART),
                ("word/charts/chart2.xml", &attached),
                ("word/charts/chart3.xml", uncached),
                ("word/charts/chart4.xml", "<chart/>"),
                (
                    "word/charts/chart5.xml",
                    r#"<cx:chartSpace xmlns:cx="http://schemas.microsoft.com/office/drawing/2014/chartex"><cx:chartData/></cx:chartSpace>"#,
                ),
                ("word/charts/chart6.xml", bubble),
                ("word/charts/chart7.xml", stored),
                ("word/charts/chart8.xml", &bounded),
            ],
        )
    }

    /// Every mark the shared list names is a spelling this reader really prints:
    /// `docx_marks` is the one statement of the labels a reading may print, so an entry no
    /// reading shows would name a label that is not there.
    #[test]
    fn every_docx_mark_the_shared_list_names_is_a_mark_the_reader_prints() {
        // A body whose one paragraph carries the run-level and paragraph-mark
        // revisions, a field, a comment range and a text box, beside two headers
        // (a part per variant, so both are numbered) and a footnote nothing references.
        let revised = concat!(
            r#"<w:p><w:pPr><w:pPrChange w:author="Anna"/>"#,
            r#"<w:sectPr><w:sectPrChange w:author="Anna"/></w:sectPr></w:pPr>"#,
            r#"<w:commentRangeStart w:id="2"/>"#,
            r#"<w:r><w:rPr><w:rPrChange w:author="Anna"/></w:rPr><w:t>kept</w:t></w:r>"#,
            r#"<w:ins w:author="Anna"><w:r><w:t xml:space="preserve"> added</w:t></w:r></w:ins>"#,
            r#"<w:del w:author="Anna"><w:r><w:delText xml:space="preserve"> gone</w:delText></w:r></w:del>"#,
            r#"<w:moveFrom w:author="Anna"><w:r><w:t xml:space="preserve"> away</w:t></w:r></w:moveFrom>"#,
            r#"<w:moveTo w:author="Anna"><w:r><w:t xml:space="preserve"> here</w:t></w:r></w:moveTo>"#,
            r#"<w:r><w:rPr><w:vanish/></w:rPr><w:t xml:space="preserve"> hidden</w:t></w:r>"#,
            r#"<w:r><w:fldSimple w:instr="PAGE \* MERGEFORMAT"><w:t>1</w:t></w:fldSimple></w:r>"#,
            r#"<w:r><w:pict><v:shape><v:textbox><w:txbxContent><w:p><w:r><w:t>boxed</w:t></w:r></w:p></w:txbxContent></v:textbox></v:shape></w:pict></w:r>"#,
            r#"</w:p>"#,
            // A heading and an anchor-only link: their marks are entries of the
            // shared list too.
            r#"<w:p><w:pPr><w:pStyle w:val="Heading1"/></w:pPr><w:r><w:t>Title</w:t></w:r></w:p>"#,
            r#"<w:p><w:hyperlink w:anchor="top"><w:r><w:t>jump</w:t></w:r></w:hyperlink></w:p>"#,
            r#"<w:sectPr><w:headerReference w:type="first" r:id="rId1"/><w:headerReference w:type="default" r:id="rId2"/></w:sectPr>"#,
        );
        let revised = package(
            revised,
            &[
                (
                    "word/_rels/document.xml.rels",
                    &rels(&format!(
                        "{}{}{}",
                        rel("rId1", "header", "header1.xml"),
                        rel("rId2", "header", "header2.xml"),
                        rel("rId5", "footnotes", "footnotes.xml"),
                    )),
                ),
                (
                    "word/header1.xml",
                    r"<w:hdr><w:p><w:r><w:t>FirstHead</w:t></w:r></w:p></w:hdr>",
                ),
                (
                    "word/header2.xml",
                    r"<w:hdr><w:p><w:r><w:t>DefaultHead</w:t></w:r></w:p></w:hdr>",
                ),
                (
                    "word/footnotes.xml",
                    r#"<w:footnotes><w:footnote w:id="1"><w:p><w:r><w:t>orphan note</w:t></w:r></w:p></w:footnote></w:footnotes>"#,
                ),
                // The conventional comments part, which the body's
                // `commentRangeStart` is numbered from: `[comment 1 starts]`.
                (
                    "word/comments.xml",
                    r#"<w:comments><w:comment w:id="2" w:author="Ivan Petrov"><w:p><w:r><w:t>needs a citation</w:t></w:r></w:p></w:comment></w:comments>"#,
                ),
            ],
        );
        // A paragraph whose own mark carries all four paragraph-mark revisions.
        let paragraph_marks = r#"<w:p><w:pPr><w:rPr><w:ins w:author="Anna"/><w:del w:author="Anna"/><w:moveTo w:author="Anna"/><w:moveFrom w:author="Anna"/></w:rPr></w:pPr><w:r><w:t>P</w:t></w:r></w:p>"#;
        // A revised table: row 1 spans C2-C4, row 2 has a merge-revised cell, and
        // row 4 continues a vertical merge that started at R3C2.
        let tables = concat!(
            r#"<w:tbl><w:tblPr><w:tblPrChange w:author="Anna"/></w:tblPr>"#,
            r#"<w:tblGrid><w:gridCol/><w:gridCol/><w:gridCol/><w:gridCol/></w:tblGrid>"#,
            r#"<w:tr><w:tc><w:p><w:r><w:t>One</w:t></w:r></w:p></w:tc>"#,
            r#"<w:tc><w:tcPr><w:gridSpan w:val="3"/></w:tcPr><w:p><w:r><w:t>Wide</w:t></w:r></w:p></w:tc></w:tr>"#,
            r#"<w:tr><w:tc><w:tcPr><w:cellMerge/></w:tcPr><w:p><w:r><w:t>M</w:t></w:r></w:p></w:tc>"#,
            r#"<w:tc><w:p><w:r><w:t>Two</w:t></w:r></w:p></w:tc>"#,
            r#"<w:tc><w:p><w:r><w:t>Three</w:t></w:r></w:p></w:tc>"#,
            r#"<w:tc><w:p><w:r><w:t>Four</w:t></w:r></w:p></w:tc></w:tr>"#,
            r#"<w:tr><w:tc><w:p><w:r><w:t>A</w:t></w:r></w:p></w:tc>"#,
            r#"<w:tc><w:tcPr><w:vMerge w:val="restart"/></w:tcPr><w:p><w:r><w:t>Origin</w:t></w:r></w:p></w:tc>"#,
            r#"<w:tc><w:p><w:r><w:t>C</w:t></w:r></w:p></w:tc>"#,
            r#"<w:tc><w:p><w:r><w:t>D</w:t></w:r></w:p></w:tc></w:tr>"#,
            r#"<w:tr><w:tc><w:p><w:r><w:t>E</w:t></w:r></w:p></w:tc>"#,
            r#"<w:tc><w:tcPr><w:vMerge/></w:tcPr><w:p/></w:tc>"#,
            r#"<w:tc><w:p><w:r><w:t>G</w:t></w:r></w:p></w:tc>"#,
            r#"<w:tc><w:p><w:r><w:t>H</w:t></w:r></w:p></w:tc></w:tr></w:tbl>"#,
        );

        // Each numbered marker has to show its identity starting at 1, so every kind is
        // witnessed by a document whose first revision is that kind.
        let numbered = [
            r#"<w:p><w:ins w:author="A"><w:r><w:t>a</w:t></w:r></w:ins></w:p>"#,
            r#"<w:p><w:del w:author="A"><w:r><w:delText>b</w:delText></w:r></w:del></w:p>"#,
            r#"<w:p><w:moveFrom w:author="A"><w:r><w:t>c</w:t></w:r></w:moveFrom><w:moveTo w:author="A"><w:r><w:t>d</w:t></w:r></w:moveTo></w:p>"#,
            r#"<w:p><w:r><w:rPr><w:rPrChange w:author="A"/></w:rPr><w:t>e</w:t></w:r></w:p>"#,
            r#"<w:p><w:r><w:t>f</w:t></w:r></w:p><w:sectPr><w:sectPrChange w:author="A"/></w:sectPr>"#,
            r#"<w:p><w:pPr><w:rPr><w:ins w:author="A"/></w:rPr></w:pPr><w:r><w:t>g</w:t></w:r></w:p>"#,
            r#"<w:p><w:pPr><w:rPr><w:del w:author="A"/></w:rPr></w:pPr><w:r><w:t>h</w:t></w:r></w:p>"#,
            r#"<w:p><w:pPr><w:rPr><w:moveTo w:author="A"/><w:moveFrom w:author="A"/></w:rPr></w:pPr><w:r><w:t>i</w:t></w:r></w:p>"#,
            r"<w:tbl><w:tblGrid><w:gridCol/></w:tblGrid><w:tr><w:tc><w:tcPr><w:cellMerge/></w:tcPr><w:p><w:r><w:t>j</w:t></w:r></w:p></w:tc></w:tr></w:tbl>",
        ]
        .into_iter()
        .map(|body| text_of(&package(body, &[])))
        .collect::<Vec<_>>()
        .join("\n");
        let corpus = format!(
            "{}\n{}\n{}\n{}\n{}",
            text_of(&revised),
            text_of(&package(paragraph_marks, &[])),
            text_of(&package(tables, &[])),
            text_of(&charts_package()),
            numbered,
        );

        let marks = crate::vocabulary::docx_marks();
        assert!(!marks.is_empty(), "the shared list of docx marks is empty");
        for mark in marks {
            assert!(
                corpus.contains(mark.example.as_str()),
                "the reader never prints {:?} (entry {})",
                mark.example,
                mark.pattern
            );
        }
    }

    /// The literals of `source` that are shaped like a mark a reading prints: the
    /// ones it carries a character an ordinary sentence of prose does not — a
    /// bracket, a parenthesis or the `¶` a paragraph mark states. This is the
    /// narrowing the scan below rests on, so it is stated once.
    fn mark_literals(source: &str) -> Vec<String> {
        let literal = regex::Regex::new(r#""((?:[^"\\]|\\.)*)""#).expect("the literal pattern");
        literal
            .captures_iter(source)
            .map(|found| found[1].to_owned())
            .filter(|text| text.contains(['[', ']', '(', ')', '¶']))
            .collect()
    }

    /// The list's other direction: the Word reader writes no mark-shaped literal of its own.
    /// Every mark it prints is read from the vocabulary, so a mark-shaped literal left in the
    /// module is a mark restated in code rather than read from its one home. The test module and
    /// line comments are left out, and so is [`crate::reading::output`], which states the Excel
    /// and PowerPoint marks too — its Word names are pinned by
    /// [`every_docx_mark_the_shared_list_names_is_a_mark_the_reader_prints`].
    #[test]
    fn every_docx_mark_the_reader_writes_is_in_the_shared_list() {
        let code = include_str!("docx.rs")
            .split("#[cfg(test)]")
            .next()
            .expect("the reader's own code precedes its tests")
            .lines()
            .filter(|line| !line.trim_start().starts_with("//"))
            .collect::<Vec<_>>()
            .join("\n");
        let candidates = mark_literals(&code);
        assert!(
            candidates.is_empty(),
            "the reader restates a mark instead of reading it from the vocabulary: {candidates:?}"
        );
    }

    #[test]
    fn a_note_number_starts_at_its_stated_value_and_never_overflows() {
        let body = r#"<w:p><w:r><w:footnoteReference w:id="9"/></w:r>\
<w:r><w:footnoteReference w:id="4"/></w:r></w:p>"#;
        let footnotes = r#"<w:footnotes>\
<w:footnote w:id="9"><w:p><w:r><w:t>one</w:t></w:r></w:p></w:footnote>\
<w:footnote w:id="4"><w:p><w:r><w:t>two</w:t></w:r></w:p></w:footnote></w:footnotes>"#;
        let marked = |settings: &str| -> String {
            text_of(&package(
                body,
                &[
                    ("word/footnotes.xml", footnotes),
                    ("word/settings.xml", settings),
                ],
            ))
        };
        let started = marked(
            r#"<w:settings><w:footnotePr><w:numStart w:val="3"/></w:footnotePr></w:settings>"#,
        );
        assert!(
            started.starts_with("[footnote 3][footnote 4]\n"),
            "{started}"
        );
        let huge = marked(
            r#"<w:settings><w:footnotePr><w:numStart w:val="9223372036854775807"/></w:footnotePr></w:settings>"#,
        );
        assert!(
            huge.starts_with("[footnote 9223372036854775807][footnote 9223372036854775807]\n"),
            "{huge}"
        );
        let negative = marked(
            r#"<w:settings><w:footnotePr><w:numStart w:val="-4"/></w:footnotePr></w:settings>"#,
        );
        assert!(
            negative.starts_with("[footnote 0][footnote 1]\n"),
            "{negative}"
        );
    }

    #[test]
    fn a_hidden_run_keeps_its_state_past_a_text_box_it_holds() {
        let body = r"<w:p><w:r><w:rPr><w:vanish/></w:rPr><w:t>before</w:t>\
<w:drawing><w:txbxContent><w:p><w:r><w:t>box</w:t></w:r></w:p></w:txbxContent></w:drawing>\
<w:t>after</w:t></w:r></w:p>";
        let text = text_of(&package(body, &[]));
        assert!(
            text.starts_with("[hidden]before") && text.ends_with("after[/hidden]"),
            "{text}"
        );
    }
}
